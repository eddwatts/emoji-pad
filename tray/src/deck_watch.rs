// Watch the parent directory, not the live deck directory: Studio atomically
// replaces deck-v5, and a watch on the old directory could miss the new one.
// Share deletion; no extra worker/thread and no watch on a file used by Studio.
use std::{ffi::c_void,io,os::windows::ffi::OsStrExt,path::Path,ptr,time::{Duration,Instant}};
type H=*mut c_void;
#[repr(C)]struct Overlapped{internal:usize,internal_high:usize,offset:u32,offset_high:u32,event:H}
#[link(name="kernel32")]extern "system"{
    fn CreateFileW(path:*const u16,access:u32,share:u32,security:H,disposition:u32,flags:u32,template:H)->H;
    fn CreateEventW(attrs:H,manual:i32,initial:i32,name:*const u16)->H;
    fn CloseHandle(h:H)->i32;
    fn ResetEvent(h:H)->i32;
    fn ReadDirectoryChangesW(h:H,buffer:H,size:u32,subtree:i32,filter:u32,bytes:*mut u32,overlapped:H,completion:H)->i32;
    fn WaitForSingleObject(h:H,ms:u32)->u32;
    fn GetOverlappedResult(h:H,overlapped:H,bytes:*mut u32,wait:i32)->i32;
    fn CancelIoEx(h:H,overlapped:H)->i32;
}
struct Handle(H);
impl Drop for Handle{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
fn relevant(path:&str)->bool{
    let path=path.to_ascii_lowercase();
    path=="deck-v5"||path.starts_with("deck-v5\\")||path.starts_with("deck-v5/")||
    matches!(path.as_str(),"actions-v3.json"|"native-edited.guard"|"auto-sync-v2.paused")
}
// FILE_NOTIFY_INFORMATION records. Invalid, partial or overflowed records
// conservatively force a rescan, never permit a cached sync on ambiguity.
fn dirty(bytes:&[u8])->bool{
    if bytes.is_empty(){return true;}
    let mut i=0;
    loop{
        let Some(head)=bytes.get(i..i+12)else{return true;};
        let next=u32::from_le_bytes(head[0..4].try_into().unwrap()) as usize;
        let len=u32::from_le_bytes(head[8..12].try_into().unwrap()) as usize;
        if len==0||len%2!=0||len>bytes.len().saturating_sub(i+12){return true;}
        let name=String::from_utf16_lossy(&bytes[i+12..i+12+len].chunks_exact(2).map(|p|u16::from_le_bytes([p[0],p[1]])).collect::<Vec<_>>());
        if relevant(&name){return true;}
        if next==0{return false;}
        if next<12+len||next%4!=0||next>=bytes.len()-i{return true;}
        i+=next;
    }
}
pub struct Watch{dir:Handle,event:Handle,ov:Box<Overlapped>,buffer:Box<[u32;4096]>,pending:bool}
impl Watch{
    pub fn new(parent:&Path)->io::Result<Self>{
        let wide:Vec<u16>=parent.as_os_str().encode_wide().chain(Some(0)).collect();
        // FILE_LIST_DIRECTORY, READ|WRITE|DELETE sharing, BACKUP_SEMANTICS|OVERLAPPED.
        let d=unsafe{CreateFileW(wide.as_ptr(),1,7,ptr::null_mut(),3,0x02000000|0x40000000,ptr::null_mut())};
        if d.is_null()||d as isize == -1{return Err(io::Error::last_os_error());}
        let dir=Handle(d);let h=unsafe{CreateEventW(ptr::null_mut(),1,0,ptr::null())};
        if h.is_null(){return Err(io::Error::last_os_error());}
        let mut w=Self{dir,event:Handle(h),ov:Box::new(Overlapped{internal:0,internal_high:0,offset:0,offset_high:0,event:h}),buffer:Box::new([0;4096]),pending:false};
        w.arm()?;Ok(w)
    }
    fn arm(&mut self)->io::Result<()>{
        *self.ov=Overlapped{internal:0,internal_high:0,offset:0,offset_high:0,event:self.event.0};
        if unsafe{ResetEvent(self.event.0)}==0{return Err(io::Error::last_os_error());}
        // FILE_NAME, DIR_NAME, SIZE, LAST_WRITE. Never watch last-access time.
        let ok=unsafe{ReadDirectoryChangesW(self.dir.0,self.buffer.as_mut_ptr().cast(),16384,1,1|2|8|16,ptr::null_mut(),(&mut *self.ov as *mut Overlapped).cast(),ptr::null_mut())};
        if ok==0{return Err(io::Error::last_os_error());}
        self.pending=true;Ok(())
    }
    pub fn wait(&mut self,timeout:Duration)->io::Result<bool>{
        let until=Instant::now()+timeout;
        loop{
            let ms=until.saturating_duration_since(Instant::now()).as_millis().min(u32::MAX as u128-1) as u32;
            match unsafe{WaitForSingleObject(self.event.0,ms)}{
                258=>return Ok(false),
                0=>{},
                _=>return Err(io::Error::last_os_error()),
            }
            let mut bytes=0;
            let ok=unsafe{GetOverlappedResult(self.dir.0,(&mut *self.ov as *mut Overlapped).cast(),&mut bytes,1)};
            self.pending=false;
            // ERROR_NOTIFY_ENUM_DIR (overflow) also requires full rescan.
            let changed=if ok==0{
                let e=io::Error::last_os_error();
                if e.raw_os_error()!=Some(1022){return Err(e);}
                true
            }else if bytes>16384{true}else{
                dirty(unsafe{std::slice::from_raw_parts(self.buffer.as_ptr().cast::<u8>(),bytes as usize)})
            };
            self.arm()?;
            if changed{return Ok(true);}
            // Ignore our own status writes without extending the control tick.
            if Instant::now()>=until{return Ok(false);}
        }
    }
}
impl Drop for Watch{
    fn drop(&mut self){
        if self.pending{
            let ov=(&mut *self.ov as *mut Overlapped).cast();
            let mut bytes=0;
            // Complete cancellation before dropping the stable heap buffers.
            unsafe{CancelIoEx(self.dir.0,ov);GetOverlappedResult(self.dir.0,ov,&mut bytes,1);}
        }
    }
}
#[cfg(test)]mod tests{
    use super::*;
    fn record(name:&str)->Vec<u8>{let n:Vec<_>=name.encode_utf16().flat_map(u16::to_le_bytes).collect();let mut b=vec![0;12];b[8..12].copy_from_slice(&(n.len() as u32).to_le_bytes());b.extend(n);b}
    #[test]fn recognizes_replacement_and_visibility_but_not_status(){
        for n in ["deck-v5","DECK-V5\\bundle.json","deck-v5\\visibility.json","actions-v3.json"]{assert!(dirty(&record(n)));}
        for n in ["device-status-v4.txt","device-status-v4.123.tmp","deck-v5-1.bak","deck-v5-1.tmp\\bundle.json"]{assert!(!dirty(&record(n)));}
    }
    #[test]fn malformed_notifications_force_rescan(){assert!(dirty(&[]));assert!(dirty(&[0;11]));let mut b=record("status");b[0]=2;assert!(dirty(&b));}
    #[test]fn watcher_abi(){assert_eq!(std::mem::size_of::<Overlapped>(),32);}
    #[test]fn sees_directory_replacement(){
        let parent=std::env::temp_dir().join(format!("EmojiPad-watch-test-{}",std::process::id()));
        std::fs::create_dir_all(parent.join("deck-v5")).unwrap();
        let mut w=Watch::new(&parent).unwrap();
        std::fs::rename(parent.join("deck-v5"),parent.join("old")).unwrap();
        std::fs::create_dir(parent.join("deck-v5")).unwrap();
        assert!(w.wait(Duration::from_secs(3)).unwrap());
        drop(w);std::fs::remove_dir_all(parent).unwrap();
    }
}
