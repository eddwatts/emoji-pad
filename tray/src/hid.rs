// Native Windows HID transport. No serial access, no feature writes.
use crate::protocol::{self,LEN};
use std::{cell::UnsafeCell,collections::BTreeMap,ffi::c_void,io,mem,ptr,time::Duration};
type Raw=*mut c_void;
#[repr(C)]
#[derive(Clone,Copy,Default)]
pub struct Guid{a:u32,b:u16,c:u16,d:[u8;8]}
#[repr(C)]
#[derive(Default)]
struct Interface{size:u32,guid:Guid,flags:u32,reserved:usize}
#[repr(C)]
#[derive(Default)]
struct Dev{size:u32,guid:Guid,inst:u32,reserved:usize}
#[repr(C)]
struct Attr{size:u32,vid:u16,pid:u16,version:u16}
#[repr(C)]
#[derive(Clone,Copy)]
struct Caps{usage:u16,page:u16,input:u16,output:u16,feature:u16,rest:[u16;27]}
#[repr(C)]
struct Overlapped{internal:usize,internal_high:usize,offset:u32,offset_high:u32,event:Raw}
#[repr(C)]
struct Filter{size:u32,kind:u32,reserved:u32,guid:Guid,name:[u16;1]}
#[link(name="kernel32")]
extern "system" {
    fn CreateFileW(path:*const u16,access:u32,share:u32,security:Raw,disposition:u32,flags:u32,template:Raw)->Raw;
    fn CloseHandle(h:Raw)->i32;
    fn CreateEventW(attrs:Raw,manual:i32,initial:i32,name:*const u16)->Raw;
    fn ResetEvent(h:Raw)->i32;
    fn WaitForSingleObject(h:Raw,ms:u32)->u32;
    fn ReadFile(h:Raw,buf:*mut u8,len:u32,read:*mut u32,overlapped:*mut Overlapped)->i32;
    fn WriteFile(h:Raw,buf:*const u8,len:u32,written:*mut u32,overlapped:*mut Overlapped)->i32;
    fn GetOverlappedResult(h:Raw,overlapped:*mut Overlapped,n:*mut u32,wait:i32)->i32;
    fn CancelIoEx(h:Raw,overlapped:*mut Overlapped)->i32;
}
#[link(name="setupapi")]
extern "system" {
    fn SetupDiGetClassDevsW(guid:*const Guid,enumerator:Raw,hwnd:Raw,flags:u32)->Raw;
    fn SetupDiEnumDeviceInterfaces(set:Raw,dev:Raw,guid:*const Guid,index:u32,data:*mut Interface)->i32;
    fn SetupDiGetDeviceInterfaceDetailW(set:Raw,data:*mut Interface,detail:Raw,size:u32,needed:*mut u32,dev:*mut Dev)->i32;
    fn SetupDiDestroyDeviceInfoList(set:Raw)->i32;
}
#[link(name="cfgmgr32")]
extern "system" {
    fn CM_Get_Parent(parent:*mut u32,child:u32,flags:u32)->u32;
    fn CM_Get_Device_ID_Size(len:*mut u32,dev:u32,flags:u32)->u32;
    fn CM_Get_Device_IDW(dev:u32,buf:*mut u16,len:u32,flags:u32)->u32;
}
#[link(name="hid")]
extern "system" {
    fn HidD_GetHidGuid(guid:*mut Guid);
    fn HidD_GetAttributes(h:Raw,attrs:*mut Attr)->u8;
    fn HidD_GetPreparsedData(h:Raw,data:*mut Raw)->u8;
    fn HidD_FreePreparsedData(data:Raw)->u8;
    fn HidP_GetCaps(data:Raw,caps:*mut Caps)->i32;
    fn HidD_GetFeature(h:Raw,data:*mut u8,len:u32)->u8;
}
#[link(name="user32")]
extern "system" {
    fn RegisterDeviceNotificationW(recipient:Raw,filter:Raw,flags:u32)->Raw;
    fn UnregisterDeviceNotification(handle:Raw)->i32;
}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
fn decoded(s:&[u16])->String{String::from_utf16_lossy(&s[..s.iter().position(|&c|c==0).unwrap_or(s.len())])}
fn good(h:Raw)->bool{!h.is_null()&&h as isize != -1}
fn err()->io::Error{io::Error::last_os_error()}
struct Handle(Raw);
impl Drop for Handle{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
struct Set(Raw);
impl Drop for Set{fn drop(&mut self){unsafe{SetupDiDestroyDeviceInfoList(self.0);}}}
pub struct Notification(Raw);
impl Drop for Notification{fn drop(&mut self){unsafe{UnregisterDeviceNotification(self.0);}}}
pub fn notify(hwnd:Raw)->Option<Notification>{
    let mut guid=Guid::default();unsafe{HidD_GetHidGuid(&mut guid);}
    let mut f=Filter{size:mem::size_of::<Filter>() as u32,kind:5,reserved:0,guid,name:[0]};
    let h=unsafe{RegisterDeviceNotificationW(hwnd,(&mut f as *mut Filter).cast(),0)};
    if h.is_null(){None}else{Some(Notification(h))}
}
fn open(path:&str,access:u32,share:u32,flags:u32)->io::Result<Handle>{
    let h=unsafe{CreateFileW(wide(path).as_ptr(),access,share,ptr::null_mut(),3,flags,ptr::null_mut())};
    if good(h){Ok(Handle(h))}else{Err(err())}
}
fn interfaces_for(guid:Guid)->io::Result<Vec<(String,u32)>> {interfaces_for_mode(guid,false)}
fn interfaces_for_mode(guid:Guid,strict:bool)->io::Result<Vec<(String,u32)>> {
    let raw=unsafe{SetupDiGetClassDevsW(&guid,ptr::null_mut(),ptr::null_mut(),0x12)};
    if !good(raw){return Err(err());}
    let set=Set(raw);let mut out=Vec::new();
    for index in 0..4096 {
        let mut data=Interface{size:mem::size_of::<Interface>() as u32,..Default::default()};
        if unsafe{SetupDiEnumDeviceInterfaces(set.0,ptr::null_mut(),&guid,index,&mut data)}==0 {
            if err().raw_os_error()==Some(259){return Ok(out);}return Err(err());
        }
        let mut needed=0;
        unsafe{SetupDiGetDeviceInterfaceDetailW(set.0,&mut data,ptr::null_mut(),0,&mut needed,ptr::null_mut());}
        if !(8..=65536).contains(&needed){if strict{return Err(io::Error::other("Incomplete maintenance interface scan"))}continue;}
        let mut detail=vec![0u64;(needed as usize+7)/8];detail[0]=8; // x64 SP_DEVICE_INTERFACE_DETAIL_DATA_W.cbSize
        let mut dev=Dev{size:mem::size_of::<Dev>() as u32,..Default::default()};
        if unsafe{SetupDiGetDeviceInterfaceDetailW(set.0,&mut data,detail.as_mut_ptr().cast(),needed,&mut needed,&mut dev)}==0{if strict{return Err(err())}continue;}
        let path=decoded(unsafe{std::slice::from_raw_parts(detail.as_ptr().cast::<u16>().add(2),detail.len()*4-2)});
        out.push((path,dev.inst));
    }
    Err(io::Error::other("Too many HID interfaces; refusing incomplete scan"))
}
fn interfaces()->io::Result<Vec<(String,u32)>>{let mut guid=Guid::default();unsafe{HidD_GetHidGuid(&mut guid);}interfaces_for(guid)}
// Registry COM name from the explicitly enumerated device instance, never
// obtained by opening generic serial ports. Shared with maintenance only.
fn instance_id(inst:u32)->Result<String,String>{
    let mut len=0;
    if unsafe{CM_Get_Device_ID_Size(&mut len,inst,0)}!=0||len==0||len>4096{return Err("Cannot read USB instance identity".into())}
    let mut buf=vec![0u16;len as usize+1];
    if unsafe{CM_Get_Device_IDW(inst,buf.as_mut_ptr(),len+1,0)}!=0{return Err("USB instance disappeared".into())}
    Ok(decoded(&buf))
}
pub(crate) fn registry_string(sub:&str,name:&str)->Result<Option<String>,String>{
    #[link(name="advapi32")]extern "system"{
        fn RegOpenKeyExW(k:Raw,sub:*const u16,opts:u32,access:u32,out:*mut Raw)->i32;
        fn RegQueryValueExW(k:Raw,n:*const u16,r:Raw,kind:*mut u32,data:*mut u8,len:*mut u32)->i32;
        fn RegCloseKey(k:Raw)->i32;
    }
    struct Key(Raw);impl Drop for Key{fn drop(&mut self){unsafe{RegCloseKey(self.0);}}}
    let mut h=ptr::null_mut();
    let result=unsafe{RegOpenKeyExW(0x80000002u32 as i32 as isize as Raw,wide(sub).as_ptr(),0,0x20119,&mut h)};
    if matches!(result,2|3){return Ok(None)}if result!=0{return Err(format!("Registry open failed ({result})"))}
    let h=Key(h);let mut kind=0;let mut buf=[0u16;512];let mut size=(buf.len()*2) as u32;
    let result=unsafe{RegQueryValueExW(h.0,wide(name).as_ptr(),ptr::null_mut(),&mut kind,buf.as_mut_ptr().cast(),&mut size)};
    if matches!(result,2|3){return Ok(None)}if result!=0||kind!=1||size<2||size>1024||size%2!=0{return Err("Invalid registry value".into())}
    Ok(Some(decoded(&buf[..size as usize/2])))
}
const COM_GUID:Guid=Guid{a:0x86e0d1e0,b:0x8089,c:0x11d0,d:[0x9c,0xe4,0x08,0x00,0x3e,0x30,0x1f,0x73]};
fn com_names(serial:&str)->Result<Vec<String>,String>{
    let mut names=std::collections::BTreeSet::new();
    for (path,inst) in interfaces_for_mode(COM_GUID,true).map_err(|e|e.to_string())?{
        let physical=parent(inst);
        if physical.is_none()&&path.to_ascii_lowercase().contains("vid_303a&pid_1001"){return Err("Incomplete ESP32 COM identity scan".into())}
        if !physical.is_some_and(|(_,s)|s==serial){continue}
        let id=instance_id(inst)?;
        let key=format!(r"SYSTEM\CurrentControlSet\Enum\{id}\Device Parameters");
        let port=registry_string(&key,"PortName")?.ok_or("Matched COM has no PortName")?.to_ascii_uppercase();
        if !valid_com(&port){return Err("Invalid matched COM name".into())}
        names.insert(port);
    }
    Ok(names.into_iter().collect())
}
pub fn valid_com(s:&str)->bool{s.strip_prefix("COM").is_some_and(|n|!n.is_empty()&&n.len()<=6&&!n.starts_with('0')&&n.bytes().all(|b|b.is_ascii_digit()))}
pub fn rom_port(serial:&str)->Result<Option<String>,String>{
    // VID/PID is also used by the normal composite application. Require
    // disappearance of ALL HID interfaces for the target, not just control.
    let mut guid=Guid::default();unsafe{HidD_GetHidGuid(&mut guid);}
    for (p,i) in interfaces_for_mode(guid,true).map_err(|e|e.to_string())?{
        let physical=parent(i);
        if physical.is_none()&&p.to_ascii_lowercase().contains("vid_303a&pid_1001"){return Err("Incomplete ESP32 HID identity scan".into())}
        if physical.is_some_and(|(_,s)|s==serial){return Ok(None)}
    }
    let names=com_names(serial)?;
    Ok(if names.len()==1{names.into_iter().next()}else{None})
}
pub fn unique_factory_rom()->Result<(String,String),String>{
    let mut physicals=BTreeMap::new();
    for (p,i) in interfaces_for_mode(COM_GUID,true).map_err(|e|e.to_string())?{
        if let Some((parent,serial))=parent(i){physicals.insert(parent,serial);}
        else if p.to_ascii_lowercase().contains("vid_303a&pid_1001"){return Err("Incomplete ROM device identity".into())}
    }
    let mut guid=Guid::default();unsafe{HidD_GetHidGuid(&mut guid);}
    for (p,i) in interfaces_for_mode(guid,true).map_err(|e|e.to_string())?{
        if parent(i).is_some()||p.to_ascii_lowercase().contains("vid_303a&pid_1001"){return Err("Disconnect all working EmojiPads and other ESP32 USB devices first".into())}
    }
    if physicals.len()!=1{return Err("Connect exactly one new ESP32-S3 in manual ROM BOOT mode; disconnect other ESP32 devices".into())}
    let serial=physicals.into_values().next().unwrap();
    if !crate::updater::valid_serial(&serial){return Err("Invalid ROM MAC".into())}
    let port=rom_port(&serial)?.ok_or("No unique matching ROM COM port")?;
    Ok((serial,port))
}
fn parent(mut inst:u32)->Option<(u32,String)>{
    for _ in 0..16 {
        let mut len=0;
        if unsafe{CM_Get_Device_ID_Size(&mut len,inst,0)}!=0||len==0||len>4096{return None;}
        let mut buf=vec![0u16;len as usize+1];
        if unsafe{CM_Get_Device_IDW(inst,buf.as_mut_ptr(),len+1,0)}!=0{return None;}
        if let Some(s)=protocol::physical_serial(&decoded(&buf)){return Some((inst,s));}
        let mut next=0;if unsafe{CM_Get_Parent(&mut next,inst,0)}!=0||next==inst{return None;}inst=next;
    }None
}
fn caps(h:&Handle)->Option<Caps>{
    let mut attr=Attr{size:mem::size_of::<Attr>() as u32,vid:0,pid:0,version:0};
    let mut pp=ptr::null_mut();
    if unsafe{HidD_GetAttributes(h.0,&mut attr)}==0||attr.vid!=0x303a||attr.pid!=0x1001||
        unsafe{HidD_GetPreparsedData(h.0,&mut pp)}==0{return None;}
    let mut c:Caps=unsafe{mem::zeroed()};let status=unsafe{HidP_GetCaps(pp,&mut c)};
    unsafe{HidD_FreePreparsedData(pp);}
    (status==0x00110000).then_some(c)
}
fn control(c:Caps)->bool{c.page==0xff00&&c.usage==1&&c.input==64&&c.output==64&&c.feature==64}
fn telemetry(c:Caps)->bool{c.page==0xff00&&c.usage==0x51&&c.input==0&&c.output==0&&c.feature==17}
#[derive(Default)]
struct Group{serial:String,controls:Vec<String>,telemetry:Vec<String>}
#[derive(Clone)]
pub struct Candidate{pub serial:String,path:String,telemetry:String,parent:u32}
pub fn scan()->Result<Candidate,String>{
    let mut groups:BTreeMap<u32,Group>=BTreeMap::new();
    for (path,inst) in interfaces().map_err(|e|format!("HID enumeration: {e}"))? {
        if !path.to_ascii_lowercase().contains("vid_303a&pid_1001"){continue;}
        let Some((physical,serial))=parent(inst)else{continue;};
        let Ok(h)=open(&path,0,3,0)else{continue;};
        let Some(c)=caps(&h)else{continue;};
        if !control(c)&&!telemetry(c){continue;}
        let g=groups.entry(physical).or_default();g.serial=serial;
        if control(c){g.controls.push(path);}else{g.telemetry.push(path);}
    }
    // Require exactly one paired physical device. Never guess the first generic ESP32.
    let mut candidates=Vec::new();
    for (physical,mut g) in groups {
        if g.controls.is_empty()||g.telemetry.is_empty(){continue;}
        if g.controls.len()!=1||g.telemetry.len()!=1{return Err("Ambiguous control/telemetry collections; no writes".into());}
        candidates.push(Candidate{serial:g.serial,path:g.controls.pop().unwrap(),telemetry:g.telemetry.pop().unwrap(),parent:physical});
    }
    if candidates.len()!=1{return Err(if candidates.is_empty(){"Waiting for a paired EmojiPad control + telemetry device".into()}else{"Multiple EmojiPads detected; disconnect extras".into()});}
    Ok(candidates.pop().unwrap())
}
impl Candidate{
    pub fn normal_com_name(&self)->Result<String,String>{
        self.com_path()?;let names=com_names(&self.serial)?;
        if names.len()!=1{return Err("Expected one named normal COM port".into())}Ok(names.into_iter().next().unwrap())
    }
    pub fn com_path(&self)->Result<String,String>{
        // Exact COM interface class, same Windows USB physical parent and serial as verified HID.
        let guid=Guid{a:0x86e0d1e0,b:0x8089,c:0x11d0,d:[0x9c,0xe4,0x08,0x00,0x3e,0x30,0x1f,0x73]};
        let mut paths=interfaces_for(guid).map_err(|e|e.to_string())?.into_iter()
            .filter(|(_,inst)|parent(*inst).is_some_and(|(id,s)|id==self.parent&&s==self.serial))
            .map(|(p,_)|p).collect::<Vec<_>>();
        if paths.len()!=1{return Err(format!("Expected exactly one CDC interface paired with EmojiPad; found {}",paths.len()))}
        if !self.present().map_err(|e|e.to_string())?{return Err("Verified HID disappeared".into())}
        Ok(paths.pop().unwrap())
    }

    pub fn present(&self)->io::Result<bool>{
        Ok(interfaces()?.iter().any(|(p,inst)|p.eq_ignore_ascii_case(&self.path)&&parent(*inst).is_some_and(|(id,s)|id==self.parent&&s==self.serial)))
    }
    pub fn connect(&self)->Result<Session,String>{
        // Telemetry collection is used only for a read-only capability check. Its service-owned
        // feature channel remains shared and is never written by the tray.
        let probe=open(&self.telemetry,0x80000000,3,0).map_err(|e|format!("Read-only telemetry identity: {e}"))?;
        if !caps(&probe).is_some_and(telemetry){return Err("Telemetry descriptor mismatch".into());}
        let mut report=[0;17];report[0]=0x21;
        if unsafe{HidD_GetFeature(probe.0,report.as_mut_ptr(),17)}==0||!protocol::telemetry_identity(&report){return Err("EPTM identity check failed; no control writes".into());}
        drop(probe);
        if !self.present().map_err(|e|format!("Presence check: {e}"))?{return Err("Device changed during verification".into());}
        // No sharing of the control interface. Fail closed if the old tray owns it;
        // do not fall back to a shared handle or touch any other collection.
        let handle=open(&self.path,0xc0000000,0,0x40000000).map_err(|e|format!("Control HID unavailable: {e}. Exit the old tray first."))?;
        if !caps(&handle).is_some_and(control){return Err("Control descriptor changed; no writes".into());}
        Session::new(handle).map_err(|e|e.to_string())
    }
}
// Stable boxes retain the OVERLAPPED and data buffers until the operation completes
// or is cancelled AND drained. Only the worker owns/accesses this session.
struct Operation {
    raw:Raw,event:Handle,ov:Box<UnsafeCell<Overlapped>>,
    buf:Box<UnsafeCell<[u8;LEN]>>,pending:bool,done:Option<u32>,
}
impl Operation {
    fn new(raw:Raw)->io::Result<Self>{
        let event=unsafe{CreateEventW(ptr::null_mut(),1,0,ptr::null())};
        if event.is_null(){return Err(err());}
        Ok(Self{raw,event:Handle(event),ov:Box::new(UnsafeCell::new(Overlapped{internal:0,internal_high:0,offset:0,offset_high:0,event})),buf:Box::new(UnsafeCell::new([0;LEN])),pending:false,done:None})
    }
    fn start(&mut self,write:Option<[u8;LEN]>)->io::Result<()>{
        if self.pending||self.done.is_some(){return Err(io::Error::other("Operation already active"));}
        if unsafe{ResetEvent(self.event.0)}==0{return Err(err());}
        unsafe{*self.ov.get()=Overlapped{internal:0,internal_high:0,offset:0,offset_high:0,event:self.event.0};*self.buf.get()=write.unwrap_or([0;LEN]);}
        let ok=unsafe{if write.is_some(){WriteFile(self.raw,self.buf.get().cast(),LEN as u32,ptr::null_mut(),self.ov.get())}
            else{ReadFile(self.raw,self.buf.get().cast(),LEN as u32,ptr::null_mut(),self.ov.get())}};
        if ok!=0{let mut n=0; if unsafe{GetOverlappedResult(self.raw,self.ov.get(),&mut n,0)}==0{return Err(err());} self.done=Some(n);return Ok(());}
        let e=err();if e.raw_os_error()==Some(997){self.pending=true;Ok(())}else{Err(e)}
    }
    fn poll(&mut self,timeout:Duration)->io::Result<Option<u32>>{
        if let Some(n)=self.done.take(){return Ok(Some(n));}
        if !self.pending{return Err(io::Error::other("No pending operation"));}
        let ms=timeout.as_millis().min(u32::MAX as u128-1) as u32;
        match unsafe{WaitForSingleObject(self.event.0,ms)}{
            258=>return Ok(None),
            0=>{},
            _=>return Err(err())
        }
        let mut n=0;
        if unsafe{GetOverlappedResult(self.raw,self.ov.get(),&mut n,0)}==0{
            let e=err();
            if e.raw_os_error()==Some(996){return Ok(None);}
            self.pending=false;return Err(e);
        }
        self.pending=false;Ok(Some(n))
    }
}
impl Drop for Operation {
    fn drop(&mut self){
        if self.pending{
            unsafe{CancelIoEx(self.raw,self.ov.get());let mut n=0;GetOverlappedResult(self.raw,self.ov.get(),&mut n,1);}
            self.pending=false;
        }
    }
}
pub struct Session{read:Operation,write:Operation,_handle:Handle} // operations drop BEFORE the handle
impl Session {
    fn new(handle:Handle)->io::Result<Self>{
        let read=Operation::new(handle.0)?;let write=Operation::new(handle.0)?;
        Ok(Self{read,write,_handle:handle})
    }
    pub fn send(&mut self,report:[u8;LEN])->io::Result<()>{
        self.write.start(Some(report))?;
        match self.write.poll(Duration::from_millis(1000))?{
            Some(n) if n as usize==LEN=>Ok(()),
            _=>Err(io::Error::other("HID write incomplete or timed out")),
        }
    }
    pub fn recv(&mut self,timeout:Duration)->io::Result<Option<[u8;LEN]>>{
        if !self.read.pending&&self.read.done.is_none(){self.read.start(None)?;}
        match self.read.poll(timeout)?{
            None=>Ok(None),
            Some(n) if n as usize==LEN=>Ok(Some(unsafe{*self.read.buf.get()})),
            Some(_)=>Err(io::Error::other("Unexpected HID report length")),
        }
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn win64_layout(){assert_eq!(mem::size_of::<Interface>(),32);assert_eq!(mem::size_of::<Dev>(),32);assert_eq!(mem::size_of::<Caps>(),64);assert_eq!(mem::size_of::<Attr>(),12);assert_eq!(mem::size_of::<Overlapped>(),32);assert_eq!(mem::size_of::<Filter>(),32);}
}
