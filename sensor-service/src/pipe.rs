// Legacy read-only JSONL pipe. Local authenticated users only; no new commands.
// One cancellable overlapped operation at a time. No idle accept polling.
use crate::runtime::{self,Shared};
use std::{ffi::c_void,io,mem,ptr,sync::Arc,time::{Duration,Instant}};
type Raw=*mut c_void;
#[repr(C)]
struct Security{length:u32,descriptor:Raw,inherit:i32}
#[repr(C)]
struct Overlapped{internal:usize,internal_high:usize,offset:u32,offset_high:u32,event:Raw}
#[link(name="advapi32")]
extern "system"{
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(text:*const u16,revision:u32,descriptor:*mut Raw,size:*mut u32)->i32;
}
#[link(name="kernel32")]
extern "system"{
    fn CreateNamedPipeW(name:*const u16,open:u32,mode:u32,max:u32,out:u32,input:u32,timeout:u32,security:*const Security)->Raw;
    fn ConnectNamedPipe(handle:Raw,overlapped:Raw)->i32;
    fn DisconnectNamedPipe(handle:Raw)->i32;
    fn ReadFile(handle:Raw,buf:*mut u8,len:u32,read:*mut u32,overlapped:Raw)->i32;
    fn WriteFile(handle:Raw,buf:*const u8,len:u32,written:*mut u32,overlapped:Raw)->i32;
    fn CreateEventW(attrs:Raw,manual:i32,initial:i32,name:*const u16)->Raw;
    fn ResetEvent(h:Raw)->i32;
    fn WaitForMultipleObjects(count:u32,handles:*const Raw,all:i32,ms:u32)->u32;
    fn GetOverlappedResult(handle:Raw,overlapped:Raw,bytes:*mut u32,wait:i32)->i32;
    fn CancelIoEx(handle:Raw,overlapped:Raw)->i32;
    fn CloseHandle(handle:Raw)->i32;
    fn LocalFree(h:Raw)->Raw;
}
fn error()->i32{io::Error::last_os_error().raw_os_error().unwrap_or(-1)}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
struct Handle(Raw);
impl Drop for Handle{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
fn open()->Result<Handle,String>{
    let mut descriptor=ptr::null_mut();
    let text=wide("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;AU)");
    if unsafe{ConvertStringSecurityDescriptorToSecurityDescriptorW(text.as_ptr(),1,&mut descriptor,ptr::null_mut())}==0{return Err(format!("Pipe ACL: {}",error()));}
    let security=Security{length:mem::size_of::<Security>() as u32,descriptor,inherit:0};
    // FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED | PIPE_ACCESS_DUPLEX.
    // Byte/blocking mode for overlapped I/O; PIPE_REJECT_REMOTE_CLIENTS retained.
    let h=unsafe{CreateNamedPipeW(wide(r"\\.\pipe\EmojiPad.Sensors.v1").as_ptr(),0x80000|0x40000000|3,8,1,65536,4096,1000,&security)};
    let e=error();unsafe{LocalFree(descriptor);}
    if h.is_null()||h as isize == -1{Err(format!("Legacy pipe creation failed ({e}); check that the old sensor service is stopped"))}else{Ok(Handle(h))}
}
struct Io{pipe:Handle,event:Handle,stop:Raw}
impl Io{
    fn new()->Result<Self,String>{
        let pipe=open()?;let stop=runtime::stop_event()?;
        let event=unsafe{CreateEventW(ptr::null_mut(),1,0,ptr::null())};
        if event.is_null(){return Err("Cannot create pipe I/O event".into());}
        Ok(Self{pipe,event:Handle(event),stop})
    }
    // The OVERLAPPED and caller's buffer stay alive until completion, including
    // cancellation. Never free either on timeout or stop before draining I/O.
    fn operation(&self,ms:u32,connect:bool,f:impl FnOnce(Raw)->i32)->Result<u32,i32>{
        if runtime::stopping(){return Err(995);}
        if unsafe{ResetEvent(self.event.0)}==0{return Err(error());}
        let mut ov=Overlapped{internal:0,internal_high:0,offset:0,offset_high:0,event:self.event.0};
        let mut n=0;
        let op=(&mut ov as *mut Overlapped).cast();
        if f(op)!=0{
            return if connect{Ok(0)}else if unsafe{GetOverlappedResult(self.pipe.0,op,&mut n,1)}!=0{Ok(n)}else{Err(error())};
        }
        let e=error();
        if connect&&e==535{return Ok(0);} // client connected before ConnectNamedPipe
        if e!=997{return Err(e);} // ERROR_IO_PENDING
        let handles=[self.stop,self.event.0];
        let wait=unsafe{WaitForMultipleObjects(2,handles.as_ptr(),0,ms)};
        if wait==1{
            return if unsafe{GetOverlappedResult(self.pipe.0,op,&mut n,1)}!=0{Ok(n)}else{Err(error())};
        }
        unsafe{CancelIoEx(self.pipe.0,op);GetOverlappedResult(self.pipe.0,op,&mut n,1);}
        Err(if wait==258{1460}else{995})
    }
    fn accept(&self)->Result<u32,i32>{self.operation(u32::MAX,true,|ov|unsafe{ConnectNamedPipe(self.pipe.0,ov)})}
    fn read(&self,b:&mut[u8],ms:u32)->Result<usize,i32>{
        self.operation(ms,false,|ov|unsafe{ReadFile(self.pipe.0,b.as_mut_ptr(),b.len() as u32,ptr::null_mut(),ov)}).map(|n|n as usize)
    }
    fn write(&self,b:&[u8])->bool{
        self.operation(8000,false,|ov|unsafe{WriteFile(self.pipe.0,b.as_ptr(),b.len() as u32,ptr::null_mut(),ov)})==Ok(b.len() as u32)
    }
    fn disconnect(&self){unsafe{DisconnectNamedPipe(self.pipe.0);}}
}
fn serve(pipe:&Io,shared:&Shared){
    let until=Instant::now()+Duration::from_secs(8);
    let mut req=Vec::with_capacity(8);let mut b=[0u8;16];
    while !runtime::stopping(){
        let left=until.saturating_duration_since(Instant::now());
        if left.is_zero(){return;}
        let Ok(n)=pipe.read(&mut b,left.as_millis().max(1) as u32)else{return;};
        if n==0{return;}
        req.extend_from_slice(&b[..n]);if req.len()>8{return;}
        if req.ends_with(b"\n"){
            if req.as_slice()!=b"GET\n"&&req.as_slice()!=b"GET\r\n"{return;}
            shared.request();
            let json=shared.wait_latest(Duration::from_secs(4)).map(|s|crate::protocol::json(&s)).unwrap_or_else(||"{\"sensors\":[]}\n".into());
            if pipe.write(json.as_bytes()){
                // Valid clients close after receiving one JSON line. An
                // overlapped read observes closure without polling or flushing
                // indefinitely; extra client input is not another command.
                let _=pipe.read(&mut b,8000);
            }
            return;
        }
    }
}
pub fn worker(shared:Arc<Shared>,ready:std::sync::mpsc::SyncSender<Result<(),String>>){
    let pipe=match Io::new(){Ok(p)=>p,Err(e)=>{let _=ready.send(Err(e));return;}};
    if ready.send(Ok(())).is_err(){return;}
    drop(ready);
    runtime::log("Legacy read-only pipe ready: EmojiPad.Sensors.v1 (event-driven)");
    while !runtime::stopping(){
        match pipe.accept(){
            Ok(_)=>serve(&pipe,&shared),
            Err(232|233|109)=>{}, // client disconnected during accept
            Err(_) if runtime::stopping()=>break,
            Err(e)=>{runtime::log(&format!("Pipe accept failed: {e}"));return;}
        }
        pipe.disconnect();
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn overlapped_abi(){assert_eq!(mem::size_of::<Overlapped>(),32);assert_eq!(mem::offset_of!(Overlapped,event),24);}
}
