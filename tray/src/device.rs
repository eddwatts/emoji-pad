// One opt-in device worker. Disabled = blocked on a channel; disconnected = notification
// driven plus bounded retry. Connected = overlapped read + the firmware's 500 ms heartbeat.
use crate::{hid,engine,updater,protocol::{self,Event}};
use std::{fs,io::{self,Write},path::{Path,PathBuf},os::windows::ffi::OsStrExt, sync::{Arc,Mutex,atomic::{AtomicBool,AtomicU8,AtomicU64,Ordering},mpsc::{self,SyncSender,Receiver}},thread::{self,JoinHandle},time::{Duration,Instant,SystemTime,UNIX_EPOCH}};
#[link(name="kernel32")]
extern "system"{fn MoveFileExW(from:*const u16,to:*const u16,flags:u32)->i32;}
#[link(name="user32")]
extern "system"{fn PostMessageW(hwnd:*mut std::ffi::c_void,msg:u32,w:usize,l:isize)->i32;}
pub const ICON_CHANGED:u32=0x8002;
pub const REFRESH_SD:u32=0x8052;
fn wide(p:&Path)->Vec<u16>{p.as_os_str().encode_wide().chain(Some(0)).collect()}
fn path()->io::Result<PathBuf>{
    let dir=std::env::var_os("LOCALAPPDATA").ok_or_else(||io::Error::other("LOCALAPPDATA unavailable"))?;
    Ok(PathBuf::from(dir).join("EmojiPadRustPreview").join("device-status-v4.txt"))
}
#[derive(Default)]
struct Status{
    state:String,serial:String,firmware:String,board:String,build:String,last:String,deck_sync:String,display:String,maintenance:String,storage:String,history:crate::cdc::HistoryState,
    update_id:u64,update_state:String,update_step:u8,update_percent:Option<u8>,
    boots:u32,uptime:u32,emoji:u64,buttons:u64,pages:u64,invalid:u64,connections:u64,
}
fn clean(s:&str)->String{s.chars().filter(|c|!c.is_control()).take(240).collect()}
impl Status{
    fn begin_update(&mut self){
        self.update_id=self.update_id.wrapping_add(1).max(1);
        self.update_state="active".into();self.update_step=1;self.update_percent=None;
        self.maintenance="Checking selected local package".into();
    }
    fn finish_update(&mut self,state:&str){
        self.update_state=state.into();self.update_percent=None;
        if state=="success"{self.update_step=5;}
    }
    fn text(&self)->String{
        format!("EP_DEVICE_STATUS_V4\npid={}\nstate={}\nserial={}\nfirmware={}\nboard={}\nbuild={}\nboot_count={}\nuptime_ms={}\nemoji={}\nbuttons={}\npages={}\ninvalid={}\nconnections={}\nlast={}\n",
            std::process::id(),clean(&self.state),self.serial,clean(&self.firmware),clean(&self.board),clean(&self.build),self.boots,self.uptime,self.emoji,self.buttons,self.pages,self.invalid,self.connections,clean(&self.last))
    }
}
struct Publisher{path:PathBuf,last:String,actions:engine::Link}
impl Publisher{
    fn publish(&mut self,s:&Status)->io::Result<()> {
        let a=self.actions.snapshot();
        let epoch=self.actions.approval().map_or(0,|(_,epoch)|epoch);
        let text=format!("{}epoch={}\nactions={}\naction_completed={}\naction_failed={}\naction_dropped={}\naction_last={}\nobs={}\ndeck_sync={}\ndisplay={}\n",s.text(),epoch,if a.syncing{"Syncing — host actions paused".into()}else if a.armed{format!("Armed: {} bindings{}",a.count,if a.busy{" (running)"}else{""})}else{"Disarmed — approve from tray menu".into()},a.completed,a.failed,a.dropped,clean(&a.last),self.actions.obs.status(),clean(&s.deck_sync),clean(&s.display));
        let text=text+&format!("maintenance={}\nsd_storage={}\nupdate_id={}\nupdate_state={}\nupdate_step={}\nupdate_percent={}\n",clean(&s.maintenance),clean(&s.storage),s.update_id,s.update_state,s.update_step,s.update_percent.map_or(-1,i32::from))+self.actions.obs.catalogue_lines().as_ref()+&format!("audio_page={}\naudio_bytes={}\naudio_limit={}\naudio_cached={}\naudio_total={}\naudio_warm={}\n",a.audio.page,a.audio.bytes,a.audio.limit,a.audio.cached,a.audio.total,u8::from(a.audio.warm));
        let mut text=text+&format!("stats_history_retention={}\nstats_history_busy={}\nstats_history_notice={}\n",s.history.retention,u8::from(s.history.busy),clean(&s.history.notice));
        if s.state=="Connected — verified heartbeat active"{for day in &s.history.days{text.push_str(&format!("stats_history_day={day}\n"));}}
        if text==self.last{return Ok(());}
        let dir=self.path.parent().ok_or_else(||io::Error::other("Missing status folder"))?;
        fs::create_dir_all(dir)?;
        let nonce=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let temp=self.path.with_extension(format!("{}-{nonce}.tmp",std::process::id()));
        let mut f=fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        let result=(||{
            f.write_all(text.as_bytes())?;
            drop(f);
            if unsafe{MoveFileExW(wide(&temp).as_ptr(),wide(&self.path).as_ptr(),1)}==0{return Err(io::Error::last_os_error());}
            Ok(())
        })();
        if result.is_err(){let _=fs::remove_file(&temp);}
        if result.is_ok(){self.last=text;}
        result
    }
}
struct Flags{options:Mutex<crate::device_options::Options>,enabled:AtomicBool,alive:AtomicBool,paused:AtomicBool,display_on:AtomicBool,phase:AtomicU8,generation:AtomicU64,hwnd:usize,actions:engine::Link,sync_enabled:Arc<AtomicBool>,update_busy:Arc<AtomicBool>,sd_requested:Arc<AtomicBool>,history_requested:Arc<Mutex<Option<crate::cdc::HistoryRequest>>>,update:Mutex<Option<updater::Request>>}
impl Flags{
    fn phase(&self,value:u8){
        if self.phase.swap(value,Ordering::AcqRel)!=value{unsafe{PostMessageW(self.hwnd as *mut std::ffi::c_void,ICON_CHANGED,0,0);}}
    }
    fn active(&self)->bool{ self.alive.load(Ordering::Acquire)&&self.enabled.load(Ordering::Acquire)&&!self.paused.load(Ordering::Acquire) } }
pub struct Controller{flags:Arc<Flags>,wake:SyncSender<()>,worker:Option<JoinHandle<()>>}
impl Controller{
    pub fn new(hwnd:usize,actions:engine::Link)->io::Result<Self>{
        let p=path()?;let mut publisher=Publisher{path:p,last:String::new(),actions:actions.clone()};
        let status=Status{state:"Disabled — Connect EmojiPad in tray menu".into(),..Default::default()};
        publisher.publish(&status)?;
        let flags=Arc::new(Flags{options:Mutex::new(crate::device_options::load()),enabled:AtomicBool::new(false),alive:AtomicBool::new(true),paused:AtomicBool::new(false),display_on:AtomicBool::new(true),phase:AtomicU8::new(0),generation:AtomicU64::new(0),hwnd,actions,sync_enabled:Arc::new(AtomicBool::new(crate::live_publish::auto_sync())),update_busy:Arc::new(AtomicBool::new(false)),sd_requested:Arc::new(AtomicBool::new(false)),history_requested:Arc::new(Mutex::new(None)),update:Mutex::new(None)});
        let (wake,rx)=mpsc::sync_channel(1);
        let f=flags.clone();
        let worker=thread::Builder::new().name("EmojiPad control HID".into()).spawn(move||run(&f,rx,publisher,status))?;
        Ok(Self{flags,wake,worker:Some(worker)})
    }
    pub fn reload_options(&self){*self.flags.options.lock().unwrap()=crate::device_options::load();self.wake();}
    pub fn updating(&self)->bool{self.flags.update_busy.load(Ordering::Acquire)}
    pub fn refresh_sd(&self){if self.phase()==2&&!self.updating(){self.flags.sd_requested.store(true,Ordering::Release);}}
    pub fn request_history(&self,epoch:u64,message:u32){
        if self.phase()!=2||self.updating(){return}
        let Some((serial,current))=self.flags.actions.approval() else{return};
        if current!=epoch{return}
        let Some((kind,value))=crate::stats_history::decode(message) else{return};
        let mut pending=self.flags.history_requested.lock().unwrap();
        if pending.is_none(){*pending=Some(crate::cdc::HistoryRequest{kind,value,serial,epoch});}
    }
    pub fn request_update(&self,req:updater::Request)->Result<(),String>{
        let mut queue=self.flags.update.lock().unwrap();
        if req.epoch==0||self.updating()||self.phase()!=2||self.flags.actions.approval()!=Some((req.serial.clone(),req.epoch)){
            return Err("Verified session changed or maintenance already running".into())
        }
        let a=self.flags.actions.snapshot();
        if a.busy||a.syncing{return Err("Wait for host action and deck sync to finish".into())}
        self.flags.update_busy.store(true,Ordering::Release);*queue=Some(req);drop(queue);self.wake();Ok(())
    }
    pub fn request_recovery(&self,req:updater::Request)->Result<(),String>{
        let mut queue=self.flags.update.lock().unwrap();
        if req.epoch!=0||self.updating()||self.phase()!=0||!self.flags.active(){return Err("Recovery requires a disconnected pad in an enabled, unlocked tray session".into())}
        let a=self.flags.actions.snapshot();if a.busy||a.syncing{return Err("Wait for actions and sync to finish".into())}
        self.flags.update_busy.store(true,Ordering::Release);*queue=Some(req);drop(queue);self.wake();Ok(())
    }
    pub fn set_display(&self,on:bool){if self.flags.display_on.swap(on,Ordering::AcqRel)!=on{self.wake();}}
    pub fn sync_enabled(&self)->bool{self.flags.sync_enabled.load(Ordering::Acquire)}
    pub fn set_sync(&self,v:bool){self.flags.sync_enabled.store(v,Ordering::Release);}
    pub fn enabled(&self)->bool{self.flags.enabled.load(Ordering::Acquire)}
    pub fn phase(&self)->u8{if self.flags.active(){self.flags.phase.load(Ordering::Acquire)}else{0}}
    pub fn set_enabled(&self,value:bool){self.flags.enabled.store(value,Ordering::Release);if !value{self.flags.generation.fetch_add(1,Ordering::AcqRel);self.flags.actions.disconnect();self.flags.phase(0);}self.wake();}

    pub fn pause(&self,value:bool){self.flags.paused.store(value,Ordering::Release);if value{self.flags.generation.fetch_add(1,Ordering::AcqRel);self.flags.actions.disconnect();self.flags.phase(0);}self.wake();}
    pub fn wake(&self){let _=self.wake.try_send(());}
}
impl Drop for Controller{
    fn drop(&mut self){self.flags.alive.store(false,Ordering::Release);self.flags.actions.disconnect();self.wake();if let Some(w)=self.worker.take(){let _=w.join();}}
}
fn set_state(s:&mut Status,p:&mut Publisher,state:String){if state!="Connected — verified heartbeat active"{s.history=Default::default();}s.state=state;let _=p.publish(s);}
fn wait_retry(flags:&Flags,rx:&Receiver<()>){
    if flags.active(){let _=rx.recv_timeout(Duration::from_secs(5));}
}
fn run(flags:&Flags,rx:Receiver<()>,mut pubr:Publisher,mut status:Status){
    while flags.alive.load(Ordering::Acquire){
        // Manual recovery shares the existing USB worker and maintenance
        // state. Epoch zero can never authorise the normal HID update path.
        let recovery={let mut pending=flags.update.lock().unwrap();if pending.as_ref().is_some_and(|r|r.epoch==0){pending.take()}else{None}};
        if let Some(req)=recovery{
            let generation=flags.generation.load(Ordering::Acquire);
            let active=||flags.active()&&flags.generation.load(Ordering::Acquire)==generation&&crate::engine::interactive_desktop();
            status.begin_update();status.serial=req.serial.clone();status.firmware.clear();status.board.clear();status.build.clear();status.display.clear();status.storage.clear();
            flags.actions.disconnect();flags.phase(1);status.deck_sync="Paused for firmware maintenance".into();
            set_state(&mut status,&mut pubr,"Maintenance — device actions paused".into());
            let outcome=(||->Result<Option<String>,String>{
                if !active(){return Err("Recovery cancelled before write: Windows session changed".into())}
                let lock=crate::live_publish::Lock::acquire()?;
                let factory=req.factory_board.is_some();
                let mut report=|msg:&str|{status.maintenance=msg.into();let _=pubr.publish(&status);};
                let prepared=if factory{updater::prepare_factory(req,lock,&active,&mut report)}else{updater::prepare_recovery(req,lock,&active,&mut report)}?;
                let Some(prepared)=prepared else{return Ok(None)};
                let log=prepared.log_name();
                let result=prepared.run(&active,&mut |msg,step,percent|{
                    status.update_step=step;status.update_percent=percent;status.maintenance=format!("{msg} · {log}");
                    let _=pubr.publish(&status);
                });
                let note=match &result{Ok(s)=>s.clone(),Err(e)=>format!("Stopped: {e}")};prepared.note(&note);
                result.map(|_|Some(format!("{note} · log: {log}"))).map_err(|_|format!("{note} · log: {log}"))
            })();
            let (state,notice,msg)=match outcome{Ok(Some(m))=>("success",1,m),Ok(None)=>("cancelled",3,"Cancelled — no maintenance write".into()),Err(e)=>("failed",2,format!("Stopped: {e}"))};
            status.finish_update(state);status.maintenance=msg;flags.phase(0);flags.update_busy.store(false,Ordering::Release);
            set_state(&mut status,&mut pubr,"Maintenance finished — checking connection".into());
            unsafe{PostMessageW(flags.hwnd as *mut std::ffi::c_void,updater::CHANGED,notice,0);}
            continue;
        }
        if !flags.active(){
            if flags.update.lock().unwrap().take().is_some(){
                status.begin_update();status.maintenance="Cancelled — session ended before maintenance".into();status.finish_update("cancelled");
                flags.update_busy.store(false,Ordering::Release);
                unsafe{PostMessageW(flags.hwnd as *mut std::ffi::c_void,updater::CHANGED,3,0);}
            }
            flags.actions.disconnect();flags.phase(0);
            status.serial.clear();status.firmware.clear();status.board.clear();status.build.clear();status.deck_sync.clear();status.display.clear();status.storage.clear();
            set_state(&mut status,&mut pubr,if flags.enabled.load(Ordering::Acquire){"Paused for Windows lock or sleep".into()}else{"Disabled — Connect EmojiPad in tray menu".into()});
            if rx.recv().is_err(){return;}continue;
        }
        let generation=flags.generation.load(Ordering::Acquire);
        let candidate=match hid::scan(){
            Ok(c)=>c,Err(e)=>{flags.phase(0);status.serial.clear();status.firmware.clear();status.board.clear();status.build.clear();status.deck_sync.clear();status.display.clear();status.storage.clear();set_state(&mut status,&mut pubr,e);wait_retry(flags,&rx);continue;}
        };
        if !flags.active()||flags.generation.load(Ordering::Acquire)!=generation||flags.update.lock().unwrap().as_ref().is_some_and(|r|r.epoch==0){continue;}
        flags.phase(1);status.serial=candidate.serial.clone();status.firmware.clear();status.board.clear();status.build.clear();
        set_state(&mut status,&mut pubr,"Verifying EPTM capability and exclusive control access".into());
        let mut session=match candidate.connect(){
            Ok(s)=>s,Err(e)=>{flags.phase(0);set_state(&mut status,&mut pubr,e);wait_retry(flags,&rx);continue;}
        };
        if !flags.active()||flags.generation.load(Ordering::Acquire)!=generation{flags.phase(0);drop(session);continue;}
        set_state(&mut status,&mut pubr,"Waiting for firmware boot diagnostics".into());
        let result=connected(flags,generation,&rx,&mut session,&candidate,&mut status,&mut pubr);
        flags.actions.disconnect();flags.phase(0);
        status.display.clear();status.storage.clear();
        drop(session); // cancel/drain all in-flight I/O and close BEFORE reconnect.
        let message=match result{
            Ok(Some(prepared))=>{
                flags.phase(1);
                let log=prepared.log_name();
                let update_active=||flags.active()&&flags.generation.load(Ordering::Acquire)==generation&&crate::engine::interactive_desktop();
                let outcome=prepared.run(&update_active,&mut |msg,step,percent|{
                    status.update_step=step;status.update_percent=percent;
                    status.maintenance=format!("{msg} · {log}");
                    set_state(&mut status,&mut pubr,"Maintenance — device actions paused".into());
                });
                let msg=match outcome{Ok(s)=>{status.finish_update("success");s},Err(e)=>{status.finish_update("failed");format!("Stopped: {e}")}};
                prepared.note(&msg);
                status.maintenance=format!("{msg} · log: {log}");
                drop(prepared);flags.phase(0);
                "Maintenance finished — reconnecting".into()
            },
            Ok(None)=>"Disconnected — retrying".into(),
            Err(e)=>{if flags.update_busy.load(Ordering::Acquire)&&status.update_state=="active"{status.maintenance=format!("Stopped: {e}");status.finish_update("failed");}format!("Disconnected — {e}")},
        };
        // A queued request that never reached the verified connection must never
        // carry over into another session, even with the same serial.
        let mut pending=flags.update.lock().unwrap();
        if pending.take().is_some(){status.begin_update();status.maintenance="Cancelled — verified session ended before maintenance".into();status.finish_update("cancelled");}
        let was_busy=flags.update_busy.swap(false,Ordering::AcqRel);drop(pending);
        set_state(&mut status,&mut pubr,message);
        if was_busy{
            let notice=match status.update_state.as_str(){"success"=>1,"failed"=>2,"cancelled"=>3,_=>0};
            unsafe{PostMessageW(flags.hwnd as *mut std::ffi::c_void,updater::CHANGED,notice,0);}
        }
        if !flags.active(){continue;}
        wait_retry(flags,&rx);
    }
}
fn connected(flags:&Flags,generation:u64,rx:&Receiver<()>,session:&mut hid::Session,candidate:&hid::Candidate,s:&mut Status,p:&mut Publisher)->io::Result<Option<updater::Prepared>>{
    let start=Instant::now();
    let mut next_diag=start;
    let mut next_heartbeat=start;
    let mut next_presence=start+Duration::from_secs(6);
    let mut ready=false;
    let mut last_display=None;
    let mut activate_at=start;
    let mut sent=crate::obs::Feedback::new();
    let mut last_flush=start;
    let mut dirty=false;
    let mut decks:Option<crate::deck_sync::Worker>=None;
    let active=||flags.active()&&flags.generation.load(Ordering::Acquire)==generation;
    while active(){
        let now=Instant::now();
        let request=if ready{flags.update.lock().unwrap().take()}else{None};
        if let Some(req)=request{
            s.begin_update();let _=p.publish(s);
            if req.epoch==0||!active()||flags.actions.approval()!=Some((req.serial.clone(),req.epoch))||candidate.serial!=req.serial{
                return Err(io::Error::other("Verified session changed; no reset attempted"))
            }
            // Publication lock also protects against an in-flight CDC sync.
            // Acquire before stopping worker, so a transfer cannot begin.
            let lock=crate::live_publish::Lock::acquire().map_err(io::Error::other)?;
            if flags.actions.approval()!=Some((req.serial.clone(),req.epoch))||flags.actions.snapshot().busy||flags.actions.snapshot().syncing{return Err(io::Error::other("Wait for action/transfer completion or retry changed session"))}
            // Close the clicker gate before the blocking review; if the HID
            // write fails, abort the update and allow the firmware timeout.
            session.send(protocol::configured_heartbeat(false,flags.options.lock().unwrap().standby,false))?;
            flags.actions.disconnect();drop(decks.take());flags.phase(1);
            s.deck_sync="Paused for firmware maintenance".into();s.storage.clear();
            s.maintenance="Checking selected local package".into();
            set_state(s,p,"Maintenance — device actions paused".into());
            // No heartbeat or input dispatch while reviewing a firmware package.
            let installed=s.firmware.clone();let board=s.board.clone();let boots=s.boots;
            let result=updater::prepare(req,&installed,&board,candidate,lock,&active,&mut |msg|{
                s.maintenance=msg.into();let _=p.publish(s);
            }).map_err(io::Error::other)?;
            let Some(prepared)=result else{s.maintenance="Cancelled — no reset or write".into();s.finish_update("cancelled");return Ok(None)};
            prepared.before_reset(candidate).map_err(io::Error::other)?;
            updater::fresh_boot(session,&installed,&board,boots).map_err(io::Error::other)?;
            if !active()||!crate::engine::interactive_desktop()||!candidate.present()?{
                return Err(io::Error::other("Connection changed; no reset attempted"))
            }
            s.update_step=2;s.maintenance=format!("Entering ROM — log: {}",prepared.log_name());let _=p.publish(s);
            // The only bootloader write. This still uses the exclusive verified
            // control handle; CDC worker has joined. Run helper AFTER dropping HID.
            prepared.note("Sending BOOT request");
            session.send(protocol::enter_bootloader_for(&board))?;
            return Ok(Some(prepared))
        }
        // Re-check presence on an arrival/removal/resume event, and every six seconds as a fallback.
        if rx.try_recv().is_ok(){next_presence=now;}
        if now>=next_presence{
            if matches!(candidate.present(),Ok(false)){return Err(io::Error::other("Control collection disappeared"));}
            next_presence=now+Duration::from_secs(6);
        }
        if !ready {
            if now.duration_since(start)>=Duration::from_millis(protocol::DIAGNOSTIC_TIMEOUT_MS){return Err(io::Error::other("No v2 boot diagnostic reply; host heartbeat withheld"));}
            if now>=next_diag{
                session.send(protocol::diagnostic_query())?;
                next_diag=Instant::now()+Duration::from_secs(2);
            }
        }else if now>=next_heartbeat{
            let options=*flags.options.lock().unwrap();
            // Gate on the verified desktop, approval and a settled deck, not
            // merely on USB presence. A disabled clicker adds no focus query.
            let clicker=options.clicker&&active()&&flags.actions.clicker_allowed();
            session.send(protocol::configured_heartbeat(clicker,options.standby,false))?;
            flags.actions.audio_refresh();
            next_heartbeat=Instant::now()+Duration::from_millis(protocol::HEARTBEAT_MS);
            // One exclusive writer; cap feedback packets to keep heartbeat/input responsive.
            let snapshot=flags.actions.deck_ready().then(||flags.actions.obs.feedback());
            let empty=crate::obs::Feedback::new();let desired=snapshot.as_deref().unwrap_or(&empty);
            for (&(page,id),&(state,tag)) in desired.iter().filter(|(k,v)|sent.get(*k)!=Some(*v)).take(4).collect::<Vec<_>>(){
                session.send(protocol::feedback(page,id,state,tag.as_str()))?;sent.insert((page,id),(state,tag));
            }
            let stale:Vec<_>=sent.keys().filter(|k|!desired.contains_key(*k)).take(4).copied().collect();
            for (page,id) in stale{session.send(protocol::feedback(page,id,0,""))?;sent.remove(&(page,id));}
        }
        if ready{
            let on=flags.display_on.load(Ordering::Acquire);
            if last_display!=Some(on){
                session.send(protocol::display_power(on))?;
                last_display=Some(on);s.display=if on{"On (requested)"}else{"Off (requested)"}.into();dirty=true;
            }
        }
        if (ready||dirty)&&now.duration_since(last_flush)>=Duration::from_millis(500){
            if let Some(w)=&decks{s.deck_sync=w.status();s.storage=w.storage();s.history=w.history();}
            if p.publish(s).is_ok(){dirty=false;last_flush=Instant::now();}
        }
        // Keep an outstanding read across timeouts; wake only for packets or heartbeat.
        let due=if ready{next_heartbeat}else{next_diag};
        let timeout=due.saturating_duration_since(Instant::now()).min(Duration::from_millis(500));
        let Some(report)=session.recv(timeout)?else{continue;};
        match protocol::decode(&report){
            Some(Event::Boot{firmware,board,build,boot_count,uptime_ms})=>{
                // A diagnostic response proves that the firmware's main loop is running.
                if ready&&(boot_count!=s.boots||uptime_ms<s.uptime||firmware!=s.firmware||board!=s.board){return Err(io::Error::other("Firmware restarted; reverify connection"));}
                s.firmware=firmware;s.board=board;s.build=build;s.boots=boot_count;s.uptime=uptime_ms;
                if !ready{
                    if !active(){break;}
                    let visible_reporting=protocol::reports_visible_page(&s.firmware);
                    session.send(protocol::configured_heartbeat(false,flags.options.lock().unwrap().standby,visible_reporting))?;
                    flags.actions.connect(&candidate.serial);
                    decks=crate::deck_sync::Worker::new(candidate.clone(),flags.actions.clone(),flags.sync_enabled.clone(),flags.sd_requested.clone(),flags.history_requested.clone(),flags.update_busy.clone(),visible_reporting).ok();
                    if let Some(w)=&decks{s.storage=w.storage();s.history=w.history();}else{s.deck_sync="Could not start deck sync worker".into();s.storage="SD reading unavailable — CDC worker did not start".into();}
                    if !active(){flags.actions.disconnect();break;}
                    activate_at=Instant::now()+Duration::from_millis(350);flags.phase(2);ready=true;s.connections=s.connections.saturating_add(1);next_heartbeat=Instant::now()+Duration::from_millis(protocol::HEARTBEAT_MS);
                    s.last="Boot diagnostic received".into();set_state(s,p,"Connected — verified heartbeat active".into());
                    unsafe{PostMessageW(flags.hwnd as *mut std::ffi::c_void,crate::onboarding::VERIFIED,0,0);}
                }else{dirty=true;}
            },
            Some(Event::Emoji(text)) if ready=>{s.emoji=s.emoji.saturating_add(1);s.last=format!("Emoji event ({} Unicode codepoints; content not logged)",text.chars().count());if active()&&Instant::now()>=activate_at{flags.actions.emoji(text); }dirty=true;}
            Some(Event::Button{page,id}) if ready=>{s.buttons=s.buttons.saturating_add(1);s.last=format!("Deck button: page {page}, ID {id}");if active()&&Instant::now()>=activate_at{flags.actions.button(page,id); }dirty=true;}
            Some(Event::Page(page)) if ready=>{flags.actions.page(page);if page!=0{if let Some(w)=&decks{w.page(page);}}s.pages=s.pages.saturating_add(1);s.last=if page==0{"No deck visible — audio cache released when idle".into()}else{format!("Deck page selected: {page}")};dirty=true;}
            None=>{s.invalid=s.invalid.saturating_add(1);dirty=true;}
            _=>{}, // no raw USB command/feature forwarding
        }
    }
    // Revoke device clicker promptly on an orderly exit. Firmware also
    // independently expires the heartbeat and handles standby on cable loss.
    if ready{let options=*flags.options.lock().unwrap();let _=session.send(protocol::configured_heartbeat(false,options.standby,false));}
    if dirty{let _=p.publish(s);}
    Ok(None)
}
