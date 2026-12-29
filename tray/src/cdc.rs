// Only the verified pad's paired CDC interface is opened, exclusively.
// Serial calls happen on a separate bounded worker, not the HID heartbeat thread.
use std::{ffi::c_void,fs::{File,OpenOptions},io::{Read,Write},os::windows::{fs::OpenOptionsExt,io::AsRawHandle},time::{Duration,Instant}};
use crate::{decks::Result,hid::Candidate};
type H=*mut c_void;
#[repr(C)]
struct Dcb{length:u32,baud:u32,flags:u32,reserved:u16,xon_lim:u16,xoff_lim:u16,byte_size:u8,parity:u8,stop:u8,xon:i8,xoff:i8,error:i8,eof:i8,event:i8,reserved1:u16}
#[repr(C)]
struct Timeouts{interval:u32,read_mul:u32,read_const:u32,write_mul:u32,write_const:u32}
#[link(name="kernel32")]
extern "system"{fn GetCommState(h:H,d:*mut Dcb)->i32;fn SetCommState(h:H,d:*const Dcb)->i32;fn SetCommTimeouts(h:H,t:*const Timeouts)->i32;fn PurgeComm(h:H,flags:u32)->i32;}
pub fn crc32(b:&[u8])->u32{let mut c=0xffffffff;for &v in b{c^=v as u32;for _ in 0..8{c=(c>>1)^(if c&1!=0{0xedb88320}else{0});}}!c}
pub fn frame(op:u8,seq:u32,p:&[u8])->Vec<u8>{let mut b=b"EPD1".to_vec();b.extend_from_slice(&[op,1,0,0]);b.extend_from_slice(&seq.to_le_bytes());b.extend_from_slice(&(p.len() as u32).to_le_bytes());b.extend_from_slice(p);b}
fn u32_at(b:&[u8],i:usize)->u32{u32::from_le_bytes(b[i..i+4].try_into().unwrap())}
#[derive(Debug,PartialEq,Eq)]pub struct Reply{pub status:u32,pub value:u32,pub extra:u32}
fn decode(b:&[u8],op:u8,seq:u32)->Result<Reply>{
    if b.len()!=28||&b[..4]!=b"EPD1"||b[4]!=(op|0x80)||b[5]!=1||b[6]!=0||b[7]!=0||u32_at(b,8)!=seq||u32_at(b,12)!=12{return Err("Unexpected EPD1 reply".into())}
    Ok(Reply{status:u32_at(b,16),value:u32_at(b,20),extra:u32_at(b,24)})
}
pub struct Session{file:File,seq:u32,claimed:bool,max:u32}
impl Session{
    pub fn open(candidate:&Candidate)->Result<Self>{
        let path=candidate.com_path()?;
        let file=OpenOptions::new().read(true).write(true).share_mode(0).open(&path).map_err(|e|format!("Paired CDC open: {e}"))?;
        if candidate.com_path()?!=path{return Err("CDC identity changed during open".into())}
        let h=file.as_raw_handle();
        let mut d:Dcb=unsafe{std::mem::zeroed()};d.length=std::mem::size_of::<Dcb>() as u32;
        let t=Timeouts{interval:50,read_mul:0,read_const:250,write_mul:0,write_const:1500};
        unsafe{
            if GetCommState(h,&mut d)==0{return Err(format!("CDC GetCommState: {}",std::io::Error::last_os_error()))}
            // Binary, DTR enabled, RTS disabled, no software/hardware flow control.
            d.baud=115200;d.flags=1|16;d.byte_size=8;d.parity=0;d.stop=0;
            if SetCommState(h,&d)==0||SetCommTimeouts(h,&t)==0||PurgeComm(h,8)==0{return Err(format!("CDC setup: {}",std::io::Error::last_os_error()))}
        }
        Ok(Self{file,seq:0,claimed:false,max:0})
    }
    fn read_byte(&mut self,deadline:Instant)->Result<u8>{
        let mut b=[0];while Instant::now()<deadline{
            match self.file.read(&mut b){Ok(1)=>return Ok(b[0]),Ok(0)=>{},Ok(_)=>unreachable!(),Err(e)=>return Err(format!("CDC read: {e}"))}
        }Err("CDC reply timeout".into())
    }
    fn packet(&mut self,op:u8,p:&[u8])->Result<(Reply,Vec<u8>)>{
        self.seq=self.seq.wrapping_add(1);let seq=self.seq;
        self.file.write_all(&frame(op,seq,p)).map_err(|e|format!("CDC write: {e}"))?;
        let deadline=Instant::now()+Duration::from_secs(5);
        let mut n=0;
        for _ in 0..65536{let b=self.read_byte(deadline)?;if b==b"EPD1"[n]{n+=1;}else{n=usize::from(b==b'E');}if n==4{break}}
        if n!=4{return Err("CDC magic not found".into())}
        let mut reply=[0;28];reply[..4].copy_from_slice(b"EPD1");
        for v in &mut reply[4..]{*v=self.read_byte(deadline)?;}
        let bytes=u32_at(&reply,12);
        if !(12..=4108).contains(&bytes){return Err("Invalid CDC reply length".into())}
        // Validate the command, sequence and reserved fields before reading data.
        reply[12..16].copy_from_slice(&12u32.to_le_bytes());
        let r=decode(&reply,op,seq)?;
        let mut data=vec![0u8;(bytes-12) as usize];let mut offset=0;
        while offset<data.len(){
            if Instant::now()>=deadline{return Err("CDC data timeout".into())}
            offset+=self.file.read(&mut data[offset..]).map_err(|e|format!("CDC data read: {e}"))?;
        }
        Ok((r,data))
    }
    fn raw(&mut self,op:u8,p:&[u8])->Result<Reply>{
        let(r,data)=self.packet(op,p)?;if !data.is_empty(){return Err("Unexpected CDC payload".into())}Ok(r)
    }
    fn history_data(&mut self,op:u8,p:&[u8])->Result<Vec<u8>>{
        let(r,data)=self.packet(op,p)?;
        if r.status!=0||r.value as usize!=data.len()||r.extra!=crc32(&data){return Err(format!("History response rejected or CRC mismatch ({})",r.status))}
        Ok(data)
    }
    fn cmd(&mut self,op:u8,p:&[u8])->Result<Reply>{let r=self.raw(op,p)?;if r.status!=0{return Err(format!("CDC opcode {op:#04x} rejected: {}",r.status))}Ok(r)}
    fn claim(&mut self)->Result<()> {self.claimed=true;let h=self.cmd(1,&[])?;if h.extra<480*232*2||h.extra>1024*1024{return Err("Unexpected CDC maximum asset size".into())}self.max=h.extra;self.cmd(0x13,&[])?;Ok(())}
    pub fn hello(&mut self,require_v4:bool)->Result<()> {self.claim()?;let cap=self.cmd(0x18,&[])?;if cap.value&14!=14{return Err("Firmware lacks required SDP4 / EMAC capabilities".into())}if require_v4 && cap.value&16==0{return Err("Firmware 10.15B or newer with EMAC v4 support required for default-on-tap prompts; no assets written".into())}Ok(())}
    pub fn matches(&mut self,id:u32,len:u32,crc:u32)->Result<bool>{
        let r=self.raw(0x14,&id.to_le_bytes())?;
        match r.status{0=>Ok(r.value==len&&r.extra==crc),1=>Ok(false),_=>Err(format!("Asset {id:08X} query failed: {}",r.status))}
    }
    pub fn upload(&mut self,id:u32,data:&[u8],active:&impl Fn()->bool)->Result<()>{
        let check=||if active(){Ok(())}else{Err("Deck sync cancelled".to_string())};
        check()?;let len=data.len() as u32;if len==0||len>self.max{return Err("Invalid asset size".into())}let crc=crc32(data);
        let mut begin=Vec::new();for v in [id,len,crc]{begin.extend_from_slice(&v.to_le_bytes());}
        self.cmd(0x10,&begin)?;
        for (i,chunk) in data.chunks(4096).enumerate(){check()?;let pos=i*4096;let mut p=(pos as u32).to_le_bytes().to_vec();p.extend_from_slice(chunk);let r=self.cmd(0x11,&p)?;if r.value!=(pos+chunk.len()) as u32{return Err("CDC chunk offset mismatch".into())}}
        check()?;let r=self.cmd(0x12,&[])?;if r.value!=len||r.extra!=crc||!self.matches(id,len,crc)?{return Err("CDC commit/readback CRC mismatch".into())}Ok(())
    }
    pub fn release(&mut self)->Result<()> {if self.claimed{self.claimed=false;self.cmd(0x15,&[])?;}Ok(())}
}
impl Drop for Session{fn drop(&mut self){if self.claimed{let _=self.release();}}}
#[test]fn vectors(){assert_eq!(crc32(b"123456789"),0xcbf43926);assert_eq!(std::mem::size_of::<Dcb>(),28);assert_eq!(&frame(0x14,1,&[0,0,0,0])[..16],b"EPD1\x14\x01\0\0\x01\0\0\0\x04\0\0\0");let mut b=frame(0x94,1,&[0;12]);assert!(decode(&b,0x14,1).is_ok());b[5]=2;assert!(decode(&b,0x14,1).is_err());}

// Read-only SD diagnostics. Do not infer card presence from zero free space,
// or combine its capacity with the flash partition. All values are MiB.
#[derive(Debug,PartialEq,Eq)]
pub enum Storage{Unavailable,Mounted{free:u32,total:u32}}
impl Storage{
    pub fn label(&self)->String{
        match self{
            Self::Unavailable=>"Unavailable — no mounted SD cache".into(),
            Self::Mounted{free,total}=>{
                let used=*total-*free;
                if *total==0{format!("Mounted · {free} MiB free / {total} MiB total (below 1 MiB resolution)")}
                else{format!("Mounted · {free} MiB free / {total} MiB total · {used} MiB used")}
            }
        }
    }
}
fn sd_values(status:&Reply,capacity:Option<&Reply>)->Result<Storage>{
    if status.status!=0{return Err("SD status rejected".into())}
    match status.value{
        0 if status.extra==0=>Ok(Storage::Unavailable),
        1=>{
            let r=capacity.ok_or("SD capacity reply missing")?;
            if r.status!=0||r.extra!=status.extra||r.value>r.extra{return Err("SD capacity changed or invalid; refresh again".into())}
            Ok(Storage::Mounted{free:r.value,total:r.extra})
        },_=>Err("Invalid SD availability reply".into()),
    }
}
pub fn read_storage(candidate:&Candidate,active:&impl Fn()->bool)->Result<Storage>{
    let check=||if active(){Ok(())}else{Err("SD check cancelled".to_string())};
    check()?;let mut c=Session::open(candidate)?;
    check()?;c.claim()?;
    check()?;let state=c.cmd(0x19,&[])?;
    let capacity=if state.value==1{check()?;Some(c.cmd(0x1a,&[])?)}else{None};
    let result=sd_values(&state,capacity.as_ref());
    c.release()?;check()?;result
}
#[test]fn sd_capacity_vectors(){
    let card=Reply{status:0,value:1,extra:7500};
    let missing=Reply{status:0,value:0,extra:0};
    let full=Reply{status:0,value:0,extra:7500};
    let free=Reply{status:0,value:7000,extra:7500};
    assert_eq!(sd_values(&missing,None).unwrap(),Storage::Unavailable);
    assert_eq!(sd_values(&card,Some(&full)).unwrap(),Storage::Mounted{free:0,total:7500});
    assert_eq!(sd_values(&card,Some(&free)).unwrap().label(),"Mounted · 7000 MiB free / 7500 MiB total · 500 MiB used");
    assert!(sd_values(&card,None).is_err());
    assert!(sd_values(&card,Some(&Reply{status:0,value:7501,extra:7500})).is_err());
    assert!(sd_values(&card,Some(&Reply{status:0,value:10,extra:6000})).is_err());
    assert!(sd_values(&Reply{status:0,value:2,extra:0},None).is_err());
}


// History transfers run only on the existing verified deck worker.
#[derive(Clone,Default)]
pub struct HistoryState{pub days:Vec<u32>,pub retention:u32,pub notice:String,pub busy:bool}
#[derive(Clone)]
pub struct HistoryRequest{pub kind:u32,pub value:u32,pub serial:String,pub epoch:u64}
pub fn history(candidate:&Candidate,request:&HistoryRequest,state:&mut HistoryState,active:&impl Fn()->bool,progress:&impl Fn(u32))->Result<()>{
    use crate::stats_history as h;
    let deadline=Instant::now()+Duration::from_secs(240);
    let check=||if active()&&Instant::now()<deadline{Ok(())}else{Err("History request cancelled or timed out".to_string())};
    check()?;let mut c=Session::open(candidate)?;check()?;c.claim()?;
    let caps=c.cmd(0x18,&[])?.value;
    if caps&32==0{return Err("Update the full EmojiPad firmware to 10.17.5 or later".into())}
    if matches!(request.kind,3|4){
        check()?;c.cmd(0x25,&u32::from(request.kind==4).to_le_bytes()).map_err(|e|format!("Baseline needs both live, healthy cable sensors (or clear): {e}"))?;
        c.release()?;check()?;
        state.notice=if request.kind==3{"Cable baseline saved".into()}else{"Cable baseline cleared".into()};return Ok(())
    }
    check()?;let retention=c.cmd(0x20,&[])?.value;
    if !h::valid_retention(retention){return Err("Unexpected retention response".into())}
    state.retention=retention;
    if caps&64!=0&&matches!(request.kind,0|1){
        // Updated 10.17.5 firmware supports an explicit, bounded flush.
        // Older 10.17.5 previews keep their read-only snapshot behaviour.
        let mut complete=false;
        for _ in 0..=256{
            check()?;let remaining=c.cmd(0x26,&[])?.value;
            if remaining>256{return Err("Invalid history flush response".into())}
            if remaining==0{complete=true;break;}
        }
        if !complete{return Err("History buffer still busy; retry refresh/download".into())}
    }
    match request.kind{
        0=>{},
        1=>{
            let day=request.value;
            if !h::valid_day(day){return Err("Invalid recording date".into())}
            let bytes=c.cmd(0x22,&day.to_le_bytes())?.value as usize;
            if bytes<h::HEADER.len()||bytes>h::MAX_BYTES{return Err("Recording unavailable or too large".into())}
            let mut data=Vec::with_capacity(bytes);let mut last_percent=0;progress(0);
            while data.len()<bytes{
                check()?;let len=(bytes-data.len()).min(4096);
                let mut p=Vec::new();for v in [day,data.len() as u32,len as u32]{p.extend_from_slice(&v.to_le_bytes());}
                let chunk=c.history_data(0x23,&p)?;
                if chunk.len()!=len{return Err("History chunk length mismatch".into())}
                data.extend_from_slice(&chunk);
                let percent=(data.len()*100/bytes) as u32;
                if percent>=last_percent+5||percent==100{progress(percent);last_percent=percent;}
            }
            if !h::validate_csv(&data,day){return Err("CSV has invalid or incomplete rows; original retained on SD".into())}
            check()?;c.release()?;check()?;
            let base=crate::decks::root()?;let dir=base.parent().ok_or("Data folder unavailable")?.join("stats-history");
            std::fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
            use std::os::windows::fs::MetadataExt;
            let meta=std::fs::symlink_metadata(&dir).map_err(|e|e.to_string())?;
            if !meta.is_dir()||meta.file_attributes()&0x400!=0{return Err("History destination is not an ordinary folder".into())}
            let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
            let path=dir.join(format!("EmojiPad-{}-{}-{nonce}.csv",h::date(day),candidate.serial));
            let temp=path.with_extension("partial");
            let mut file=OpenOptions::new().write(true).create_new(true).open(&temp).map_err(|e|e.to_string())?;
            let result=file.write_all(&data).and_then(|_|file.sync_all());drop(file);
            if let Err(e)=result.and_then(|_|std::fs::rename(&temp,&path)){let _=std::fs::remove_file(&temp);return Err(e.to_string())}
            state.notice=format!("Downloaded {} ({} bytes). Open recordings folder.",h::date(day),bytes);return Ok(())
        },
        2=>{if !h::valid_retention(request.value){return Err("Invalid retention".into())}check()?;c.cmd(0x24,&request.value.to_le_bytes())?;state.retention=request.value;},
        _=>return Err("Invalid history request".into())
    }
    check()?;let raw=c.history_data(0x21,&[])?;
    if raw.len()%4!=0||raw.len()>256{return Err("Invalid date listing".into())}
    let mut days=Vec::new();for d in raw.chunks_exact(4){let day=u32_at(d,0);if !h::valid_day(day){return Err("Invalid day in listing".into())}days.push(day);}
    days.sort_unstable_by(|a,b|b.cmp(a));days.dedup();
    c.release()?;check()?;
    state.days=days;
    state.notice=match request.kind{2=>format!("Retention set to {} UTC days. Refresh after old files are pruned.",state.retention),_=>format!("{} recording day(s) available",state.days.len())};
    Ok(())
}
