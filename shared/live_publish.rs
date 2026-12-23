// Local Studio/tray publication protocol. A receipt is a current-user DPAPI
// consent chain, not an authentication boundary against same-user malware.
use crate::{decks::{self,Result},trust};
use sha2::{Digest,Sha256};
use std::{ffi::c_void,fs,path::Path,ptr};
type H=*mut c_void;
#[link(name="kernel32")]
extern "system"{
    fn CreateMutexW(attrs:H,owner:i32,name:*const u16)->H;
    fn OpenMutexW(access:u32,inherit:i32,name:*const u16)->H;
    fn WaitForSingleObject(h:H,ms:u32)->u32;
    fn ReleaseMutex(h:H)->i32;
    fn CloseHandle(h:H)->i32;
}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
const CAPABILITY:&str=r"Local\EmojiPadRustLivePublish_v2";
const LOCK:&str=r"Local\EmojiPadRustDeckPublication_v1";
pub struct Handle(H);
impl Drop for Handle{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
pub fn advertise()->Result<Handle>{
    let h=unsafe{CreateMutexW(ptr::null_mut(),0,wide(CAPABILITY).as_ptr())};
    if h.is_null(){Err("Cannot advertise live publisher support".into())}else{Ok(Handle(h))}
}
pub fn supported()->bool{
    let h=unsafe{OpenMutexW(0x00100000,0,wide(CAPABILITY).as_ptr())};
    if h.is_null(){false}else{drop(Handle(h));true}
}
pub struct Lock(Handle);
impl Drop for Lock{fn drop(&mut self){unsafe{ReleaseMutex(self.0.0);}}}
impl Lock{
    pub fn try_acquire()->Result<Option<Self>>{
        let h=unsafe{CreateMutexW(ptr::null_mut(),0,wide(LOCK).as_ptr())};
        if h.is_null(){return Err("Cannot open publication mutex".into())}
        let handle=Handle(h);
        // WAIT_ABANDONED also grants ownership. Validate the complete snapshot
        // before using any files; a crashed publisher may leave mismatched files.
        match unsafe{WaitForSingleObject(h,0)}{0|0x80=>Ok(Some(Self(handle))),258=>Ok(None),_=>Err("Cannot acquire publication mutex".into())}
    }
    pub fn acquire()->Result<Self>{Self::try_acquire()?.ok_or("Deck sync or publication in progress — try again shortly".into())}
}
pub fn hash(bytes:&[u8])->[u8;32]{Sha256::digest(bytes).into()}
pub fn hex(hash:[u8;32])->String{hash.iter().map(|x|format!("{x:02x}")).collect()}
pub const RECEIPT:&str="studio-publication-v1.dpapi";
const DOMAIN:&[u8]=b"EmojiPad-Studio-publication-v1\0";
fn receipt(serial:&str,base:[u8;32],actions:[u8;32],bundle:[u8;32])->Vec<u8>{
    let mut v=DOMAIN.to_vec();v.extend_from_slice(serial.to_ascii_uppercase().as_bytes());v.extend_from_slice(&base);v.extend_from_slice(&actions);v.extend_from_slice(&bundle);v
}
fn decode(bytes:&[u8],serial:&str,actions:[u8;32],bundle:[u8;32])->Option<[u8;32]>{
    if serial.len()!=12||bytes.len()!=DOMAIN.len()+12+96{return None}
    let start=DOMAIN.len()+12;
    let base=bytes[start..start+32].try_into().ok()?;
    (bytes==receipt(serial,base,actions,bundle).as_slice()).then_some(base)
}
// Only an exact existing approval, or an unbroken chain rooted in that
// approval, may authorise the next publication. Imports/restores do not create receipts.
pub fn approved_base(root:&Path,serial:&str,actions:[u8;32],bundle:[u8;32])->Option<[u8;32]>{
    if trust::matches(serial,actions){return Some(actions)}
    receipt_base(root,serial,actions,bundle).filter(|&base|trust::matches(serial,base))
}
pub fn receipt_base(root:&Path,serial:&str,actions:[u8;32],bundle:[u8;32])->Option<[u8;32]>{
    let b=decks::read_limited(&root.join(RECEIPT),65536).ok()?;
    decode(&trust::unprotect(&b).ok()?,serial,actions,bundle)
}
pub fn protect_receipt(serial:&str,base:[u8;32],actions:[u8;32],bundle:[u8;32])->Result<Vec<u8>>{
    trust::protect(&receipt(serial,base,actions,bundle))
}
// Missing pause marker means ON (fresh installs and upgrades from v0.6.1).
// The old enable-only marker is intentionally left untouched for rollback.
fn setting()->Result<std::path::PathBuf>{Ok(decks::root()?.with_file_name("auto-sync-v2.paused"))}
fn auto_sync_at(p:&Path)->bool{
    matches!(fs::symlink_metadata(p),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}
pub fn auto_sync()->bool{setting().is_ok_and(|p|auto_sync_at(&p))}
fn set_auto_sync_at(p:&Path,enabled:bool)->Result<()>{
    if enabled{
        match fs::remove_file(p){Ok(())=>Ok(()),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),Err(e)=>Err(e.to_string())}
    }else{
        use std::io::Write;
        fs::create_dir_all(p.parent().ok_or("Missing settings folder")?).map_err(|e|e.to_string())?;
        // Never truncate an existing marker. Its existence alone means paused.
        match fs::OpenOptions::new().write(true).create_new(true).open(p){
            Ok(mut f)=>{f.write_all(b"Automatic deck sync paused\n").and_then(|_|f.sync_all()).map_err(|e|e.to_string())},
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>Ok(()),
            Err(e)=>Err(e.to_string())
        }
    }
}
pub fn set_auto_sync(enabled:bool)->Result<()>{set_auto_sync_at(&setting()?,enabled)}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn sync_default_and_persistent_pause(){
        let dir=std::env::temp_dir().join(format!("EmojiPad-sync-setting-test-{}",std::process::id()));
        fs::create_dir_all(&dir).unwrap();let p=dir.join("paused");
        set_auto_sync_at(&p,true).unwrap();
        assert!(auto_sync_at(&p));
        set_auto_sync_at(&p,false).unwrap();assert!(!auto_sync_at(&p));
        set_auto_sync_at(&p,false).unwrap();assert!(!auto_sync_at(&p));
        set_auto_sync_at(&p,true).unwrap();assert!(auto_sync_at(&p));
        set_auto_sync_at(&p,true).unwrap();assert!(auto_sync_at(&p));
        fs::remove_dir(&dir).unwrap();
    }
    #[test]fn receipt_binds_exact_serial_and_both_digests(){
        let a=[1;32];let b=[2;32];let c=[3;32];let v=receipt("AAAAAAAAAAAA",a,b,c);
        assert_eq!(decode(&v,"aaaaaaaaaaaa",b,c),Some(a));
        assert_eq!(decode(&v,"BBBBBBBBBBBB",b,c),None);
        assert_eq!(decode(&v,"AAAAAAAAAAAA",a,c),None);
        assert_eq!(decode(&v,"AAAAAAAAAAAA",b,a),None);
        assert_eq!(decode(&v[..v.len()-1],"AAAAAAAAAAAA",b,c),None);
    }
    #[test]fn receipt_dpapi_roundtrip(){
        let v=protect_receipt("AAAAAAAAAAAA",[1;32],[2;32],[3;32]).unwrap();
        assert_eq!(decode(&trust::unprotect(&v).unwrap(),"AAAAAAAAAAAA",[2;32],[3;32]),Some([1;32]));
    }
}
