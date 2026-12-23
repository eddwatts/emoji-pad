// No Slint dependency, no idle thread/polling. One outstanding request,
// with a bounded response channel and an exact review digest.
use crate::dialog_ipc::{self as wire,Prompt,Reply};
use std::{fs,io::Write,os::windows::ffi::OsStrExt,sync::{Mutex,mpsc::{self,Receiver,SyncSender},atomic::{AtomicU64,Ordering}},time::{Duration,Instant,SystemTime,UNIX_EPOCH}};
use std::ffi::c_void;
#[link(name="kernel32")]extern "system"{fn MoveFileExW(a:*const u16,b:*const u16,flags:u32)->i32;}
#[link(name="user32")]extern "system"{fn PostMessageW(h:*mut c_void,m:u32,w:usize,l:isize)->i32;}
struct Pending{prompt:Prompt,hash:[u8;32],sender:SyncSender<usize>}
static SLOT:Mutex<Option<Pending>>=Mutex::new(None);
static ID:AtomicU64=AtomicU64::new(1);
pub struct Ticket{pub id:u64,pub rx:Receiver<usize>,pub deadline:Instant}
fn clear(id:u64){
    let mut slot=SLOT.lock().unwrap();
    if slot.as_ref().is_some_and(|p|p.prompt.id==id){*slot=None;if let Ok(p)=wire::path(){let _=fs::remove_file(p);}}
}
impl Drop for Ticket{fn drop(&mut self){clear(self.id);}}
pub fn busy()->bool{SLOT.lock().unwrap().is_some()}
pub fn cancel(){let mut slot=SLOT.lock().unwrap();if let Some(p)=slot.take(){let _=p.sender.try_send(0);if let Ok(p)=wire::path(){let _=fs::remove_file(p);}}}
pub fn begin(title:&str,body:&str,buttons:&[&str],danger:bool)->Result<Ticket,String>{
    let mut slot=SLOT.lock().unwrap();if slot.is_some(){return Err("Another dialog is active".into())}
    let id=(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as u64).wrapping_add(ID.fetch_add(1,Ordering::Relaxed)).max(1);
    let p=Prompt{tray_pid:std::process::id(),id,expires:wire::now()+wire::TTL,title:title.into(),body:body.into(),buttons:buttons.iter().map(|x|(*x).into()).collect(),danger};
    if !p.valid(){return Err("Invalid dialog".into())}
    let bytes=serde_json::to_vec(&p).map_err(|e|e.to_string())?;if bytes.len()>wire::MAX{return Err("Dialog too large".into())}
    let path=wire::path()?;fs::create_dir_all(path.parent().ok_or("Missing dialog folder")?).map_err(|e|e.to_string())?;
    let temp=path.with_extension(format!("{}-{id}.tmp",std::process::id()));
    let result=(||->Result<(),String>{
        let mut f=fs::OpenOptions::new().create_new(true).write(true).open(&temp).map_err(|e|e.to_string())?;
        f.write_all(&bytes).map_err(|e|e.to_string())?;drop(f);
        let a:Vec<u16>=temp.as_os_str().encode_wide().chain(Some(0)).collect();
        let b:Vec<u16>=path.as_os_str().encode_wide().chain(Some(0)).collect();
        if unsafe{MoveFileExW(a.as_ptr(),b.as_ptr(),1)}==0{return Err(std::io::Error::last_os_error().to_string())}Ok(())
    })();
    if result.is_err(){let _=fs::remove_file(&temp);}result?;
    let (sender,rx)=mpsc::sync_channel(1);*slot=Some(Pending{prompt:p,hash:wire::digest(&bytes),sender});
    Ok(Ticket{id,rx,deadline:Instant::now()+Duration::from_secs(wire::TTL)})
}
pub fn accept(r:Reply)->bool{
    let mut slot=SLOT.lock().unwrap();let Some(p)=slot.as_ref()else{return false};
    if r.pid!=std::process::id()||!p.prompt.accepts(p.hash,&r){return false}
    if r.choice!=0&&(!crate::engine::ordinary_user()||!crate::engine::interactive_desktop()){return false}
    // Consume before the sender can proceed; replay gets rejected.
    let p=slot.take().unwrap();if let Ok(path)=wire::path(){let _=fs::remove_file(path);}
    p.sender.try_send(r.choice).is_ok()
}
// Called by the existing device worker only, during maintenance review.
// Its active predicate includes the session generation and device enable state.
pub fn ask(title:&str,body:&str,buttons:&[&str],danger:bool,active:&impl Fn()->bool)->usize{
    if !active(){return 0}
    let Ok(ticket)=begin(title,body,buttons,danger)else{return 0};
    let Some((h,_))=wire::tray_window()else{return 0};
    if unsafe{PostMessageW(h,wire::SHOW,0,0)}==0{return 0}
    while active()&&crate::engine::interactive_desktop()&&Instant::now()<ticket.deadline{
        match ticket.rx.recv_timeout(Duration::from_millis(250)){
            Ok(n)=>return if active()&&crate::engine::interactive_desktop(){n}else{0},
            Err(mpsc::RecvTimeoutError::Disconnected)=>return 0,
            Err(mpsc::RecvTimeoutError::Timeout)=>{}
        }
    }0
}
