// User-session action worker. No action execution on the HID or window thread.
use crate::actions::{self,Action,Backend,Profile,Result};
use std::{ffi::c_void,mem,ptr,path::{Path,PathBuf},process::Command,sync::{Arc,Mutex,mpsc::{self,Sender}},thread::{self,JoinHandle},time::{Duration,Instant}};

type H=*mut c_void;
#[repr(C)]#[derive(Clone,Copy)]
struct Keyboard{vk:u16,scan:u16,flags:u32,time:u32,extra:usize}
#[repr(C)]#[derive(Clone,Copy)]
struct Mouse{dx:i32,dy:i32,data:u32,flags:u32,time:u32,extra:usize}
#[repr(C)]#[derive(Clone,Copy)]
union Payload{key:Keyboard,mouse:Mouse}
#[repr(C)]#[derive(Clone,Copy)]
struct Input{kind:u32,payload:Payload}
#[link(name="user32")]
extern "system"{
    fn SendInput(count:u32,input:*const Input,size:i32)->u32;
    fn GetForegroundWindow()->H;
    fn FindWindowW(class:*const u16,title:*const u16)->H;
    fn GetWindowThreadProcessId(h:H,pid:*mut u32)->u32;
    fn GetAsyncKeyState(key:i32)->i16;
    fn OpenInputDesktop(flags:u32,inherit:i32,access:u32)->H;
    fn GetUserObjectInformationW(h:H,index:i32,info:*mut c_void,len:u32,needed:*mut u32)->i32;
    fn CloseDesktop(h:H)->i32;
}
#[link(name="kernel32")]
extern "system"{
    fn GetCurrentProcess()->H;
    fn CloseHandle(h:H)->i32;
    fn GetSystemDirectoryW(buffer:*mut u16,size:u32)->u32;
    fn GetDriveTypeW(root:*const u16)->u32;
}
#[link(name="advapi32")]
extern "system"{
    fn OpenProcessToken(process:H,access:u32,token:*mut H)->i32;
    fn GetTokenInformation(token:H,class:u32,info:*mut u32,len:u32,needed:*mut u32)->i32;
}
#[link(name="shell32")]
extern "system"{
    fn ShellExecuteW(hwnd:H,verb:*const u16,file:*const u16,args:*const u16,dir:*const u16,show:i32)->H;
}
#[link(name="ole32")]
extern "system"{fn CoInitializeEx(p:H,flags:u32)->i32;fn CoUninitialize();}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
pub fn ordinary_user()->bool{
    let mut h=ptr::null_mut();let mut elevated=1;let mut needed=0;
    unsafe{
        if OpenProcessToken(GetCurrentProcess(),8,&mut h)==0{return false;}
        let ok=GetTokenInformation(h,20,&mut elevated,4,&mut needed)!=0;
        CloseHandle(h);ok&&elevated==0
    }
}
// Fail closed on the lock screen, UAC secure desktop or an unavailable session.
pub fn interactive_desktop()->bool{
    unsafe{
        let h=OpenInputDesktop(0,0,1);
        if h.is_null(){return false;}
        let mut buf=[0u16;128];let mut needed=0;
        let ok=GetUserObjectInformationW(h,2,buf.as_mut_ptr().cast(),256,&mut needed)!=0;
        CloseDesktop(h);
        ok&&String::from_utf16_lossy(&buf[..buf.iter().position(|&x|x==0).unwrap_or(buf.len())]).eq_ignore_ascii_case("Default")
    }
}
#[derive(Clone,Copy,PartialEq,Eq)]
struct Focus{hwnd:usize,thread:u32,pid:u32}
fn foreground()->Option<Focus>{
    let hwnd=unsafe{GetForegroundWindow()};if hwnd.is_null(){return None;}
    let mut pid=0;let thread=unsafe{GetWindowThreadProcessId(hwnd,&mut pid)};
    // Do not let a host macro type into Studio (including its consent modal).
    let title:Vec<u16>=crate::onboarding::STUDIO_TITLE.encode_utf16().chain(Some(0)).collect();
    let studio=unsafe{FindWindowW(ptr::null(),title.as_ptr())};let mut studio_pid=0;
    if !studio.is_null(){unsafe{GetWindowThreadProcessId(studio,&mut studio_pid);}}
    (thread!=0&&pid!=0&&pid!=std::process::id()&&pid!=studio_pid).then_some(Focus{hwnd:hwnd as usize,thread,pid})
}
#[derive(Default)]
struct State{
    // A successful boot diagnostic creates a session. A disconnect clears both approval and serial.
    serial:Option<String>,epoch:u64,profile:Option<Arc<Profile>>,busy:bool,
    completed:u64,failed:u64,dropped:u64,last:String,
    audio_page:u8,cache_limit:usize,audio:crate::sound::Stats,audio_signal:Option<(u64,u8,usize,bool)>,audio_wakeup:bool,
    allow_restore:bool, syncing:bool, sync_new_profile:bool, deck_ready:bool, deck_ready_after:Option<Instant>, approved_hash:Option<[u8;32]>,
}
#[derive(Clone)]
pub struct Link{state:Arc<Mutex<State>>,tx:Sender<Message>,pub obs:crate::obs::Link,session_notifications:bool}
pub struct Engine{pub link:Link,worker:Option<JoinHandle<()>>,_obs:crate::obs::Controller}
enum Message{Refresh,Execute(Job),Quit}
struct Job{epoch:u64,focus:Option<Focus>,action:Action}
#[derive(Default)]
pub struct Snapshot{pub armed:bool,pub busy:bool,pub syncing:bool,pub count:usize,pub completed:u64,pub failed:u64,pub dropped:u64,pub last:String,pub audio:crate::sound::Stats}
impl Engine{
    pub fn new(session_notifications:bool)->std::io::Result<Self>{
        let obs=crate::obs::Controller::new()?;
        let state=Arc::new(Mutex::new(State{allow_restore:true,cache_limit:crate::audio_settings::load()*crate::sound::MIB,..Default::default()}));let (tx,rx)=mpsc::channel::<Message>();
        let s=state.clone();
        let worker=thread::Builder::new().name("EmojiPad host actions".into()).spawn(move||{
            let mut sound=crate::sound::Player::default();
            let valid_sound=|epoch:u64|{
                let g=s.lock().unwrap();
                g.epoch==epoch&&g.serial.is_some()&&g.profile.is_some()&&g.deck_ready&&!g.syncing&&interactive_desktop()
            };
            let mut last_plan=None;
            loop{
                // Reuse the verified action worker: no extra resident audio thread until
                // Rodio opens the output. While cold and idle, wait on messages.
                let (key,profile)={
                    let g=s.lock().unwrap();
                    let valid=g.serial.is_some()&&g.profile.is_some()&&g.deck_ready&&!g.syncing&&interactive_desktop();
                    let key=(g.epoch,g.audio_page,g.cache_limit,valid);
                    (key,if last_plan!=Some(key)&&valid{g.profile.clone()}else{None})
                };
                if last_plan!=Some(key){
                    let (epoch,page,limit,valid)=key;
                    let mut paths=Vec::new();let mut enabled=false;
                    if let Some(p)=profile{
                        enabled=!p.cache_disabled_pages.contains(&page);
                        for b in p.bindings.iter().filter(|b|b.page==page){
                            if let Action::Sound{value,..}=&b.action{if !paths.contains(value){paths.push(value.clone());}}
                        }
                    }
                    sound.configure(valid.then_some(epoch),page,limit,enabled,paths);
                    last_plan=Some(key);
                }
                sound.reap();
                s.lock().unwrap().audio=sound.stats();
                let next=match rx.try_recv(){
                    Ok(m)=>m,Err(mpsc::TryRecvError::Disconnected)=>break,
                    Err(mpsc::TryRecvError::Empty)=>{
                        if sound.pending(){
                            sound.preload_one(||{
                                let g=s.lock().unwrap();
                                !g.busy&&g.epoch==key.0&&g.audio_page==key.1&&g.cache_limit==key.2&&g.profile.is_some()&&g.deck_ready&&!g.syncing&&interactive_desktop()
                            });
                            continue
                        }
                        if sound.active(){
                            match rx.recv_timeout(Duration::from_millis(100)){
                                Ok(m)=>m,Err(mpsc::RecvTimeoutError::Timeout)=>continue,Err(_)=>break
                            }
                        }else{match rx.recv(){Ok(m)=>m,Err(_)=>break}}
                    }
                };
                let job=match next{Message::Quit=>break,Message::Refresh=>{s.lock().unwrap().audio_wakeup=false;continue},Message::Execute(job)=>job};
                let result=match &job.action{
                    Action::Sound{value,volume}=>sound.play(value,*volume,||valid_sound(job.epoch)),
                    Action::SoundStop=>{if valid_sound(job.epoch){sound.stop();Ok(())}else{Err("Sound cancelled".into())}},
                    _=>if let Some(focus)=job.focus{
                        let mut backend=WindowsBackend{state:&s,epoch:job.epoch,focus,held:Vec::new(),inputs:0,deadline:Instant::now()+actions::MAX_TIME};
                        actions::execute(&job.action,&mut backend)
                    }else{Err("No eligible focused window".into())},
                };
                let mut g=s.lock().unwrap();g.busy=false;
                match result{
                    Ok(())=>{g.completed=g.completed.saturating_add(1);g.last="Host action completed".into();}
                    Err(e)=>{g.failed=g.failed.saturating_add(1);g.last=format!("Host action stopped: {e}");}
                }
            }
        })?;
        Ok(Self{link:Link{state,tx,obs:obs.link.clone(),session_notifications},worker:Some(worker),_obs:obs})
    }
}
impl Drop for Engine{
    fn drop(&mut self){
        self.link.disconnect();
        // Do not abandon a macro with held keys on normal shutdown.
        let _=self.link.tx.send(Message::Quit);
        if let Some(w)=self.worker.take(){let _=w.join();}
    }
}
impl Link{
    pub fn connect(&self,serial:&str){
        let publication=crate::live_publish::Lock::try_acquire().ok().flatten();
        let (epoch,restore)={
            let mut g=self.state.lock().unwrap();g.epoch=g.epoch.wrapping_add(1);g.serial=Some(serial.into());g.audio_page=0;g.profile=None;g.approved_hash=None;g.deck_ready=publication.is_some()&&!crate::decks::requires_sync();g.deck_ready_after=None;
            self.obs.demand(None);g.last="Host actions disarmed — approve profile from tray".into();(g.epoch,g.allow_restore)
        };
        if publication.is_none()||!restore||!self.session_notifications||!ordinary_user()||!interactive_desktop(){return;}
        if let Ok(path)=actions::profile_path(){
            if let Ok((p,hash))=actions::load_hashed(&path){
                if p.serial.eq_ignore_ascii_case(serial)&&crate::trust::matches(serial,hash){
                    let mut g=self.state.lock().unwrap();
                    if g.epoch==epoch&&g.allow_restore&&!g.busy{
                        g.epoch=g.epoch.wrapping_add(1);self.obs.demand(Some(&p));g.approved_hash=Some(hash);g.profile=Some(Arc::new(p));g.last="Remembered exact profile approved automatically".into();
                    }
                }
            }
        }
    }
    pub fn disconnect(&self){let mut g=self.state.lock().unwrap();if g.serial.is_some()||g.profile.is_some(){g.epoch=g.epoch.wrapping_add(1);g.serial=None;g.audio_page=0;g.profile=None;self.obs.demand(None);g.last="Host actions disarmed on disconnect".into();}drop(g);self.audio_refresh();}
    pub fn disarm(&self){let mut g=self.state.lock().unwrap();g.epoch=g.epoch.wrapping_add(1);g.profile=None;self.obs.demand(None);g.last="Host actions disarmed".into();drop(g);self.audio_refresh();}
    pub fn forget(&self)->Result<()>{
        let mut g=self.state.lock().unwrap();g.allow_restore=false;g.epoch=g.epoch.wrapping_add(1);g.profile=None;g.approved_hash=None;g.deck_ready=false;g.deck_ready_after=None;self.obs.demand(None);g.last="Host actions disarmed; remembered approval revoked".into();
        crate::trust::forget()
    }
    pub fn approval(&self)->Option<(String,u64)>{let g=self.state.lock().unwrap();Some((g.serial.clone()?,g.epoch))}
    pub fn arm(&self,p:Profile,epoch:u64,hash:Option<[u8;32]>)->Result<()>{
        if !self.session_notifications||!ordinary_user()||!interactive_desktop(){return Err("Run the tray in an unlocked ordinary Windows session".into());}
        p.validate()?;
        let mut g=self.state.lock().unwrap();
        if g.epoch!=epoch{return Err("Connection or approval state changed; try again".into());}
        if !g.serial.as_ref().is_some_and(|s|s.eq_ignore_ascii_case(&p.serial)){return Err("Profile USB serial does not match a verified connected pad".into());}
        if g.busy||g.syncing{return Err("Wait for the previous action or deck sync to finish".into());}
        // Forget previous approval even when choosing the temporary emoji-only mode.
        crate::trust::forget()?;
        if let Some(hash)=hash{crate::trust::remember(&p.serial,hash)?;}
        g.approved_hash=hash;g.deck_ready=!crate::decks::requires_sync();g.deck_ready_after=None;g.allow_restore=hash.is_some();g.epoch=g.epoch.wrapping_add(1);self.obs.demand(Some(&p));g.profile=Some(Arc::new(p));
        g.last=if hash.is_some(){"Host actions armed; exact profile remembered"}else{"Emoji typing armed for this connection only"}.into();Ok(())
    }
    pub fn approved_digest(&self)->Option<[u8;32]>{let g=self.state.lock().unwrap();if g.profile.is_some(){g.approved_hash}else{None}}
    pub fn begin_sync(&self,serial:&str,hash:[u8;32])->Option<u64>{
        let mut g=self.state.lock().unwrap();
        if g.syncing||g.busy||g.profile.is_none()||g.approved_hash!=Some(hash)||g.serial.as_deref()!=Some(serial)||!self.session_notifications||!ordinary_user()||!interactive_desktop(){return None}
        // A crash or power loss mid-transfer must never restore the old approval.
        if crate::trust::forget().is_err(){return None}
        g.syncing=true;g.sync_new_profile=false;g.deck_ready=false;g.epoch=g.epoch.wrapping_add(1);Some(g.epoch)
    }
    // Called only by the paired CDC worker under the publication mutex, after
    // validating the bundle and exact profile and (for changed actions) receipt.
    pub fn begin_published_sync(&self,serial:&str,profile:Profile,hash:[u8;32],base:[u8;32])->Option<u64>{
        let mut g=self.state.lock().unwrap();
        if g.syncing||g.busy||!g.allow_restore||g.serial.as_deref()!=Some(serial)||profile.serial!=serial
            ||!self.session_notifications||!ordinary_user()||!interactive_desktop(){return None}
        if g.profile.is_some()&&g.approved_hash!=Some(base)&&g.approved_hash!=Some(hash){return None}
        // Recheck after acquiring the engine lock: Cancel/forget might have
        // revoked the old approval while the worker was inspecting files.
        if !crate::trust::matches(serial,base)||crate::trust::forget().is_err(){return None}
        g.syncing=true;g.sync_new_profile=true;g.deck_ready=false;g.deck_ready_after=None;g.epoch=g.epoch.wrapping_add(1);
        g.approved_hash=Some(hash);g.profile=Some(Arc::new(profile));self.obs.demand(None);
        g.last="Trusted Studio publication — syncing new profile".into();Some(g.epoch)
    }
    // No new deck-button jobs once a committed revision is waiting to sync.
    // An already-running host macro may finish against its previous snapshot.
    pub fn pending_publication(&self){
        let mut g=self.state.lock().unwrap();g.deck_ready=false;g.deck_ready_after=None;
    }
    // An unexpected replacement is never activated by the live worker.
    pub fn invalidate_publication(&self)->Result<()>{
        let mut g=self.state.lock().unwrap();
        g.deck_ready=false;g.deck_ready_after=None;g.epoch=g.epoch.wrapping_add(1);
        g.profile=None;g.approved_hash=None;g.allow_restore=false;self.obs.demand(None);
        g.last="Deck changed outside Studio; review and approve again".into();
        crate::trust::forget()
    }
    pub fn sync_active(&self,epoch:u64)->bool{
        let g=self.state.lock().unwrap();g.syncing&&g.epoch==epoch&&g.profile.is_some()&&interactive_desktop()
    }
    pub fn finish_sync(&self,epoch:u64,success:bool)->bool{
        let mut g=self.state.lock().unwrap();g.syncing=false;
        let remembered=success&&g.epoch==epoch&&g.profile.is_some()&&match (&g.serial,g.approved_hash){
            (Some(serial),Some(hash))=>crate::trust::remember(serial,hash).is_ok(),_=>false
        };
        if !remembered{g.epoch=g.epoch.wrapping_add(1);g.profile=None;g.allow_restore=false;g.approved_hash=None;self.obs.demand(None);g.last="Deck sync interrupted or failed; review before reapproving".into();let _=crate::trust::forget();}
        g.deck_ready=remembered;g.deck_ready_after=remembered.then(||Instant::now()+Duration::from_millis(500));
        if remembered {if g.sync_new_profile{self.obs.demand(g.profile.as_deref());}g.last="Verified deck synced; host buttons ready".into();}
        remembered
    }
    pub fn snapshot(&self)->Snapshot{
        let g=self.state.lock().unwrap();Snapshot{armed:g.profile.is_some(),busy:g.busy,syncing:g.syncing,count:g.profile.as_ref().map_or(0,|p|p.bindings.len()),completed:g.completed,failed:g.failed,dropped:g.dropped,last:g.last.clone(),audio:g.audio.clone()}
    }
    pub fn emoji(&self,text:String){self.dispatch(false,|p|p.emoji.then_some(Action::Text{value:text}));}
    pub fn deck_ready(&self)->bool{let g=self.state.lock().unwrap();g.deck_ready&&!g.syncing}
    pub fn clicker_allowed(&self)->bool{
        let g=self.state.lock().unwrap();
        g.serial.is_some()&&g.profile.is_some()&&g.approved_hash.is_some()&&g.deck_ready&&!g.syncing&&self.session_notifications&&interactive_desktop()
    }
    pub fn audio_refresh(&self){
        let mut g=self.state.lock().unwrap();
        let k=(g.epoch,g.audio_page,g.cache_limit,g.serial.is_some()&&g.profile.is_some()&&g.deck_ready&&!g.syncing&&interactive_desktop());
        if g.audio_signal!=Some(k){g.audio_signal=Some(k);if !g.audio_wakeup{g.audio_wakeup=true;let _=self.tx.send(Message::Refresh);}}
    }
    pub fn page(&self,page:u8){let mut g=self.state.lock().unwrap();if g.serial.is_some(){g.audio_page=page;}drop(g);self.audio_refresh();}
    pub fn cache_limit(&self,mib:usize){self.state.lock().unwrap().cache_limit=mib*crate::sound::MIB;self.audio_refresh();}
    pub fn button(&self,page:u8,id:u16){self.page(page);self.dispatch(true,|p|p.bindings.iter().find(|b|b.page==page&&b.id==id).map(|b|b.action.clone()));}
    fn dispatch(&self,deck_button:bool,action:impl FnOnce(&Profile)->Option<Action>){
        let mut g=self.state.lock().unwrap();
        if g.syncing{return;}
        if deck_button&&(!g.deck_ready||g.deck_ready_after.is_some_and(|t|Instant::now()<t)){g.last="Host buttons waiting for verified deck sync".into();return;}
        let Some(p)=g.profile.as_ref()else{return;};
        if g.busy{g.dropped=g.dropped.saturating_add(1);return;}
        let Some(action)=action(p)else{return;};
        if !interactive_desktop(){g.dropped=g.dropped.saturating_add(1);return;}
        if let Action::Obs{command,target}=&action{
            if self.obs.submit(command.clone(),target.clone()){g.last="OBS command submitted — see OBS status".into();}
            else{g.dropped=g.dropped.saturating_add(1);g.last="OBS command dropped (offline or busy)".into();}
            return;
        }
        let focus=if matches!(&action,Action::Sound{..}|Action::SoundStop){None}else{
            let Some(focus)=foreground()else{g.dropped=g.dropped.saturating_add(1);g.last="No eligible focused window".into();return;};
            Some(focus)
        };
        let job=Job{epoch:g.epoch,focus,action};
        if self.tx.send(Message::Execute(job)).is_ok(){g.busy=true;g.last="Host action running".into();}
        else{g.dropped=g.dropped.saturating_add(1);}
    }
}
fn make_key(vk:u16,scan:u16,flags:u32)->Input{Input{kind:1,payload:Payload{key:Keyboard{vk,scan,flags,time:0,extra:0}}}}
fn vk_input(vk:u16,up:bool)->Input{
    let extended=matches!(vk,0x21..=0x2e|0x5b|0x5c|0xa3|0xa5|0xad..=0xb3);
    make_key(vk,0,(if up{2}else{0})|(if extended{1}else{0}))
}
fn send(inputs:&[Input])->usize{(unsafe{SendInput(inputs.len() as u32,inputs.as_ptr(),mem::size_of::<Input>() as i32)}) as usize}
struct WindowsBackend<'a>{state:&'a Mutex<State>,epoch:u64,focus:Focus,held:Vec<u16>,inputs:u32,deadline:Instant}
impl WindowsBackend<'_>{
    fn guard(&self,g:&State)->Result<()>{
        if g.epoch!=self.epoch||g.profile.is_none()||g.serial.is_none(){return Err("Cancelled".into());}
        if Instant::now()>=self.deadline{return Err("Action time limit reached".into());}
        if !interactive_desktop()||foreground()!=Some(self.focus){return Err("Focused window changed".into());}
        Ok(())
    }
}
impl Backend for WindowsBackend<'_>{
    fn check(&self)->Result<()>{self.guard(&self.state.lock().unwrap())}
    fn down(&mut self,k:u16)->Result<()>{
        let g=self.state.lock().unwrap();self.guard(&g)?;
        if self.inputs>=8192{return Err("Action input budget reached".into());}
        if self.held.contains(&k){return Err("Key already held by this macro".into());}
        if unsafe{GetAsyncKeyState(k as i32)}<0{return Err("Key already held; release physical keys first".into());}
        if send(&[vk_input(k,false)])!=1{return Err("Windows rejected key down".into());}
        self.held.push(k);self.inputs+=1;Ok(())
    }
    fn up(&mut self,k:u16)->Result<()>{
        let g=self.state.lock().unwrap();self.guard(&g)?;
        let i=self.held.iter().position(|&v|v==k).ok_or("Key not held by this macro")?;
        if send(&[vk_input(k,true)])!=1{return Err("Windows rejected key release".into());}
        self.held.remove(i);Ok(())
    }
    fn text(&mut self,s:&str)->Result<()>{
        if !self.held.is_empty(){return Err("Release macro keys before typing text".into());}
        for c in s.chars(){
            let g=self.state.lock().unwrap();self.guard(&g)?;
            if [0x10,0x11,0x12,0x5b,0x5c].iter().any(|&k|unsafe{GetAsyncKeyState(k)}<0){return Err("Release modifier keys before typing".into());}
            if self.inputs>=8192{return Err("Action input budget reached".into());}
            let mut utf16=[0u16;2];let units=c.encode_utf16(&mut utf16);
            // Keep each Unicode scalar together; a focus/cancellation check between scalars.
            let mut events=[make_key(0,0,0);4];
            for (i,&u) in units.iter().enumerate(){events[i*2]=make_key(0,u,4);events[i*2+1]=make_key(0,u,6);}
            let inputs=&events[..units.len()*2];let sent=send(inputs);
            if sent!=inputs.len(){
                if sent%2==1&&sent<inputs.len(){let _=send(&inputs[sent..sent+1]);}
                return Err("Windows rejected Unicode input (check target integrity)".into());
            }
            self.inputs+=1;
        }Ok(())
    }
    fn wait(&mut self,ms:u32)->Result<()>{
        let end=Instant::now()+Duration::from_millis(ms as u64);
        loop{self.check()?;let left=end.saturating_duration_since(Instant::now());if left.is_zero(){return Ok(());}thread::sleep(left.min(Duration::from_millis(25)));}
    }
    fn launch(&mut self,s:&str)->Result<()>{
        actions::launch_ok(s)?;
        let path=if matches!(s.to_ascii_lowercase().as_str(),"notepad.exe"|"calc.exe"|"mspaint.exe"){
            let mut buf=[0u16;32768];let len=unsafe{GetSystemDirectoryW(buf.as_mut_ptr(),buf.len() as u32)} as usize;
            if len==0||len>=buf.len(){return Err("Windows system directory unavailable".into());}
            PathBuf::from(String::from_utf16_lossy(&buf[..len])).join(s)
        }else{PathBuf::from(s)};
        let root=path.to_string_lossy();if root.len()<3||!root.is_char_boundary(3)||unsafe{GetDriveTypeW(wide(&root[..3]).as_ptr())}!=3{return Err("Launch target must be on a fixed local drive".into());}
        if !path.is_file(){return Err("Configured EXE not found".into());}
        // Canonicalize, ensure the final target still resides on a local fixed drive, and
        // avoid PATH lookup / command-line arguments / shell execution for EXEs.
        let real=path.canonicalize().map_err(|_|"Cannot resolve configured EXE")?;
        let resolved=real.to_string_lossy();
        let name=resolved.strip_prefix(r"\\?\").unwrap_or(&resolved);
        actions::launch_ok(name)?;
        if unsafe{GetDriveTypeW(wide(&name[..3]).as_ptr())}!=3{return Err("Resolved target is not local".into());}
        let path=Path::new(name);self.check()?;
        drop(Command::new(path).current_dir(path.parent().ok_or("Invalid EXE directory")?).spawn().map_err(|_|"Could not start configured EXE")?);Ok(())
    }
    fn url(&mut self,s:&str)->Result<()>{
        let url=actions::website(s)?;self.check()?;
        if unsafe{CoInitializeEx(ptr::null_mut(),2|4)}<0{return Err("Shell COM initialization failed".into());}
        struct Com; impl Drop for Com{fn drop(&mut self){unsafe{CoUninitialize();}}}
        let _com=Com; self.check()?;
        // No locks across potential shell callbacks. Only a previously validated HTTP(S) URI.
        let result=unsafe{ShellExecuteW(ptr::null_mut(),wide("open").as_ptr(),wide(&url).as_ptr(),ptr::null(),ptr::null(),1)} as isize;
        if result<=32{return Err("Windows could not open website".into());}Ok(())
    }
}
impl Drop for WindowsBackend<'_>{
    fn drop(&mut self){
        // Release only keys our own successful key-down calls acquired, even after
        // disconnect, focus switch, cancellation or an interpreter error.
        for k in self.held.drain(..).rev(){let _=send(&[vk_input(k,true)]);}
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn abi(){assert_eq!(mem::size_of::<Keyboard>(),24);assert_eq!(mem::size_of::<Mouse>(),32);assert_eq!(mem::size_of::<Input>(),40);}
}
