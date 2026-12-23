// One local, bounded Studio -> tray consent exchange. No listener thread,
// network endpoint or persisted command queue. Same-user Windows IPC, not
// an authentication boundary against software already running as that user.
use crate::decks::{self,Result};
use std::{ffi::c_void,fs,io::{self,Write},path::{Path,PathBuf},ptr};
type H=*mut c_void;
pub const CLASS:&str="EmojiPadRustPreviewTray_v05";
pub const STUDIO_TITLE:&str="EmojiPad Studio";
pub const VERIFIED:u32=0x8003;
pub const CLAIM:u32=0x8004;
pub const COPYDATA:u32=0x004a;
const APPROVAL_TAG:usize=0x45504231; // EPB1
const PACKET_LEN:usize=88;
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Ticket{pub serial:String,pub epoch:u64,pub tray_pid:u32}
pub fn valid_serial(s:&str)->bool{
    s.len()==12&&s.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'A'..=b'F'))
        &&s!="000000000000"&&s!="00000000000A"
}
impl Ticket{
    pub fn new(serial:&str,epoch:u64,tray_pid:u32)->Option<Self>{
        (valid_serial(serial)&&epoch!=0&&tray_pid!=0).then(||Self{serial:serial.into(),epoch,tray_pid})
    }
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Consent{pub ticket:Ticket,pub actions:[u8;32],pub bundle:[u8;32]}
impl Consent{
    fn encode(&self)->[u8;PACKET_LEN]{
        let mut b=[0;PACKET_LEN];b[..8].copy_from_slice(&self.ticket.epoch.to_le_bytes());
        b[8..12].copy_from_slice(&self.ticket.tray_pid.to_le_bytes());
        b[12..24].copy_from_slice(self.ticket.serial.as_bytes());
        b[24..56].copy_from_slice(&self.actions);b[56..88].copy_from_slice(&self.bundle);b
    }
    fn decode(b:&[u8])->Option<Self>{
        if b.len()!=PACKET_LEN{return None}
        let ticket=Ticket::new(std::str::from_utf8(&b[12..24]).ok()?,u64::from_le_bytes(b[..8].try_into().ok()?),u32::from_le_bytes(b[8..12].try_into().ok()?))?;
        Some(Self{ticket,actions:b[24..56].try_into().ok()?,bundle:b[56..88].try_into().ok()?})
    }
    pub fn matches(&self,ticket:&Ticket,actions:[u8;32],bundle:[u8;32])->bool{
        &self.ticket==ticket&&self.actions==actions&&self.bundle==bundle
    }
}
#[repr(C)]struct CopyData{tag:usize,size:u32,data:*const u8}
#[link(name="user32")]extern "system"{
    fn FindWindowW(class:*const u16,title:*const u16)->H;
    fn GetWindowThreadProcessId(hwnd:H,pid:*mut u32)->u32;
    fn SendMessageTimeoutW(hwnd:H,msg:u32,w:usize,l:isize,flags:u32,timeout:u32,result:*mut usize)->isize;
}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
fn tray(ticket:&Ticket)->Option<H>{
    let h=unsafe{FindWindowW(wide(CLASS).as_ptr(),ptr::null())};
    let mut pid=0;
    (!h.is_null()&&unsafe{GetWindowThreadProcessId(h,&mut pid)}!=0&&pid==ticket.tray_pid).then_some(h)
}
fn send(h:H,msg:u32,w:usize,l:isize,ms:u32)->Option<usize>{
    let mut result=0;
    // Block re-entrant callbacks; abort if hung, and fail if window exits.
    (unsafe{SendMessageTimeoutW(h,msg,w,l,0x23,ms,&mut result)}!=0).then_some(result)
}
pub fn claim(ticket:&Ticket)->bool{
    tray(ticket).and_then(|h|send(h,CLAIM,ticket.epoch as usize,ticket.tray_pid as isize,150))==Some(1)
}
pub fn approve(consent:&Consent)->Result<bool>{
    let h=tray(&consent.ticket).ok_or("Tray restarted or closed")?;
    let sender=unsafe{FindWindowW(ptr::null(),wide(STUDIO_TITLE).as_ptr())};
    let mut pid=0;
    if sender.is_null()||unsafe{GetWindowThreadProcessId(sender,&mut pid)}==0||pid!=std::process::id(){return Err("Studio window is unavailable".into())}
    let bytes=consent.encode();let packet=CopyData{tag:APPROVAL_TAG,size:PACKET_LEN as u32,data:bytes.as_ptr()};
    // Busy publication is the only retryable reply. Unknown delivery status,
    // stale consent, or an explicit rejection must never be retried silently.
    for _ in 0..8{
        match send(h,COPYDATA,sender as usize,&packet as *const CopyData as isize,3000){
            Some(1)=>return Ok(true),Some(2)=>return Ok(false),
            Some(3)=>std::thread::sleep(std::time::Duration::from_millis(100)),
            Some(_)=>return Err("Tray rejected approval: device, profile, session or publication changed. Review and approve from the tray.".into()),
            None=>return Err("Tray did not confirm approval. Check Device link or tray status before retrying.".into())
        }
    }
    Err("Tray publication is busy. Review and approve from the tray.".into())
}
// Called solely from the WM_COPYDATA handler; Windows marshals this bounded
// packet across processes. No pointer is retained after the message returns.
pub unsafe fn receive(w:usize,l:isize)->Option<Consent>{
    if l==0||w==0||FindWindowW(ptr::null(),wide(STUDIO_TITLE).as_ptr())!=w as H{return None}
    let p=&*(l as *const CopyData);
    if p.tag!=APPROVAL_TAG||p.size as usize!=PACKET_LEN||p.data.is_null(){return None}
    Consent::decode(std::slice::from_raw_parts(p.data,PACKET_LEN))
}
fn marker(parent:&Path,serial:&str)->Result<PathBuf>{
    if !valid_serial(serial){return Err("Invalid new device serial".into())}
    Ok(parent.join(format!("onboarding-offered-v1-{serial}.txt")))
}
// One-time durable offer per serial, separate from approval. Closing the
// dialogue/Studio or selecting No never creates a trust record.
fn reserve_at(parent:&Path,serial:&str)->Result<Option<PathBuf>>{
    let path=marker(parent,serial)?;fs::create_dir_all(parent).map_err(|e|e.to_string())?;
    match fs::OpenOptions::new().write(true).create_new(true).open(&path){
        Ok(mut f)=>{
            let r=f.write_all(b"Studio onboarding offered. Link manually in Device link if deferred.\n").and_then(|_|f.sync_all());
            if let Err(e)=r{drop(f);let _=fs::remove_file(&path);return Err(e.to_string())}
            Ok(Some(path))
        },
        Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>Ok(None),
        Err(e)=>Err(e.to_string()),
    }
}
pub fn reserve(serial:&str)->Result<Option<PathBuf>>{
    let root=decks::root()?;reserve_at(root.parent().ok_or("Missing data folder")?,serial)
}
// Auto-offer only for genuinely new/other boards, never merely because an
// existing matching library's actions were revoked or sync was paused.
pub fn needs_offer(root:&Path,profile:&Path,serial:&str)->bool{
    if !valid_serial(serial){return false}
    match decks::Bundle::load(root){
        Ok(b)=>b.serial!=serial,
        Err(_)=>[root.join("bundle.json"),profile.to_owned()].iter().all(|p|matches!(fs::symlink_metadata(p),Err(e) if e.kind()==io::ErrorKind::NotFound))
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn consent_exact_session_and_digests(){
        let t=Ticket::new("02A1B2C3D4E5",9,11).unwrap();
        let c=Consent{ticket:t.clone(),actions:[1;32],bundle:[2;32]};
        assert_eq!(Consent::decode(&c.encode()),Some(c.clone()));
        assert!(c.matches(&t,[1;32],[2;32]));
        assert!(!c.matches(&Ticket{epoch:10,..t.clone()},[1;32],[2;32]));
        assert!(!c.matches(&Ticket{tray_pid:12,..t.clone()},[1;32],[2;32]));
        assert!(!c.matches(&Ticket{serial:"AAAAAAAAAAAA".into(),..t.clone()},[1;32],[2;32]));
        assert!(!c.matches(&t,[3;32],[2;32]));assert!(!c.matches(&t,[1;32],[3;32]));
        assert!(Consent::decode(&c.encode()[..87]).is_none());
        assert!(Ticket::new("00000000000A",9,11).is_none());
    }
    #[test]fn offer_once_per_device_and_preserve_partial_profile(){
        let dir=std::env::temp_dir().join(format!("EmojiPad-onboarding-test-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let root=dir.join("deck-v5");let profile=dir.join("actions-v3.json");
        assert!(needs_offer(&root,&profile,"02A1B2C3D4E5"));
        assert!(reserve_at(&dir,"02A1B2C3D4E5").unwrap().is_some());
        assert!(reserve_at(&dir,"02A1B2C3D4E5").unwrap().is_none());
        assert!(reserve_at(&dir,"AAAAAAAAAAAA").unwrap().is_some());
        fs::write(&profile,b"existing profile").unwrap();
        assert!(!needs_offer(&root,&profile,"02A1B2C3D4E5"));
        assert_eq!(fs::read(&profile).unwrap().as_slice(),b"existing profile");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]fn known_board_is_not_an_offer_even_without_approval(){
        let dir=std::env::temp_dir().join(format!("EmojiPad-known-board-test-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(&dir).unwrap();
        let asset=decks::Asset{length:480*232*2,crc:0,sha256:"0".repeat(64)};
        let b=decks::Bundle{version:1,serial:"02A1B2C3D4E5".into(),actions_sha256:"0".repeat(64),selected:1,pages:vec![decks::Page{page:1,name:"Everyday".into(),visibility:"show".into(),exe:String::new(),nav_mode:0,nav:"A".repeat(1536),image:asset,manifest:decks::Asset{length:48,crc:0,sha256:"0".repeat(64)},buttons:None}]};
        fs::write(dir.join("bundle.json"),serde_json::to_vec(&b).unwrap()).unwrap();
        assert!(!needs_offer(&dir,&dir.join("actions-v3.json"),"02A1B2C3D4E5"));
        assert!(needs_offer(&dir,&dir.join("actions-v3.json"),"AAAAAAAAAAAA"));
        assert!(!needs_offer(&dir,&dir.join("actions-v3.json"),"00000000000A"));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]fn copydata_abi(){assert_eq!(std::mem::size_of::<CopyData>(),24);}
}
