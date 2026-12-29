// Native SCM lifecycle. No .NET runtime or background GUI.
use crate::{protocol::Snapshot,sensor::Mode,win::Sampler};
use std::{ffi::c_void,fs,io::{Read,Write},path::PathBuf,ptr,sync::{Arc,Mutex,OnceLock,atomic::{AtomicBool,AtomicU32,Ordering}},thread,time::{Duration,Instant,SystemTime,UNIX_EPOCH}};
type Raw=*mut c_void;
static STOP:AtomicBool=AtomicBool::new(false);
static GEN:AtomicU32=AtomicU32::new(0);
static SUSPENDED:AtomicBool=AtomicBool::new(false);
static SERVICE:AtomicBool=AtomicBool::new(false);
static LOG_LOCK:Mutex<()>=Mutex::new(());
static LIFE:crate::wake::Signal=crate::wake::Signal::new();
static USB:crate::wake::Signal=crate::wake::Signal::new();
static HID_WAKE:crate::wake::Signal=crate::wake::Signal::new();
static SAMPLE:crate::wake::Signal=crate::wake::Signal::new();
static SNAPSHOT:crate::wake::Signal=crate::wake::Signal::new();
static STOP_EVENT:OnceLock<usize>=OnceLock::new();
const NAME:&str="PCStatsSensorService";
pub fn stopping()->bool{STOP.load(Ordering::Acquire)}
pub fn generation()->u32{GEN.load(Ordering::Acquire)}
pub fn suspended()->bool{SUSPENDED.load(Ordering::Acquire)}
pub fn pause(d:Duration){
    let token=LIFE.token();
    if !stopping(){LIFE.wait(token,d);}
}
pub fn usb_token()->u64{USB.token()}
pub fn usb_changed(){USB.notify();HID_WAKE.notify();}
pub fn hid_token()->u64{HID_WAKE.token()}
pub fn hid_pause(token:u64,d:Duration){if !stopping(){HID_WAKE.wait(token,d);}}
pub fn usb_pause(token:u64,d:Duration){if !stopping(){USB.wait(token,d);}}
fn lifecycle_changed(){
    LIFE.notify();USB.notify();HID_WAKE.notify();SAMPLE.notify();SNAPSHOT.notify();
}
fn stop(){
    STOP.store(true,Ordering::Release);
    if let Some(h)=STOP_EVENT.get(){unsafe{SetEvent(*h as Raw);}}
    lifecycle_changed();
}
// Process-lifetime, manual-reset event (no handle close race with SCM callback).
pub fn stop_event()->Result<Raw,String>{
    let h=*STOP_EVENT.get_or_init(||unsafe{CreateEventW(ptr::null_mut(),1,0,ptr::null())} as usize);
    if h==0{return Err("Cannot create service shutdown event".into())}
    if stopping(){unsafe{SetEvent(h as Raw);}}
    Ok(h as Raw)
}
fn base()->Result<PathBuf,String>{std::env::current_exe().map_err(|e|e.to_string())?.parent().map(|p|p.to_owned()).ok_or("Executable directory not found".into())}
pub fn log(s:&str){
    if !SERVICE.load(Ordering::Relaxed){println!("{s}");return;}
    // Bounded, service-directory log, serialized within the process. Installed
    // only under protected Program Files; no arbitrary configured log path.
    let _guard=LOG_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let Ok(dir)=base()else{return;};let p=dir.join("service.log");
    if fs::metadata(&p).is_ok_and(|m|m.len()>1024*1024){
        let prev=dir.join("service.previous.log");let _=fs::remove_file(&prev);let _=fs::rename(&p,prev);
    }
    if let Ok(mut f)=fs::OpenOptions::new().create(true).append(true).open(p){
        let time=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let _=writeln!(f,"{time} {s}");
    }
}
#[derive(Clone,Debug)]
pub struct Config{
    pub interval:Duration,pub efficiency_mode:bool,pub cpu_mode:Mode,pub nvml_fallback:bool,pub hid:bool,
    pub mini_ipmi:bool,pub enroll:bool,pub pipe:bool,pub network_alias:Option<String>,
}
impl Default for Config{
    fn default()->Self{Self{interval:Duration::from_secs(1),efficiency_mode:true,cpu_mode:Mode::Auto,nvml_fallback:true,hid:true,mini_ipmi:true,enroll:false,pipe:true,network_alias:None}}
}
impl Config{
    fn load()->Result<Self,String>{
        let mut c=Self::default();let path=base()?.join("service.conf");
        let file=match fs::File::open(path){Ok(f)=>f,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(c),Err(e)=>return Err(e.to_string())};
        let mut input=String::new();
        file.take(16385).read_to_string(&mut input).map_err(|e|e.to_string())?;
        if input.len()>16384{return Err("service.conf is too large".into());}
        for (i,l) in input.lines().enumerate(){
            let l=l.trim().trim_start_matches('\u{feff}');if l.is_empty()||l.starts_with('#'){continue;}
            let (k,v)=l.split_once('=').ok_or_else(||format!("Malformed config line {}",i+1))?;
            let (k,v)=(k.trim(),v.trim());
            let boolean=||v.parse::<bool>().map_err(|_|format!("{k} must be true or false"));
            match k{
                "interval_ms"=>{let n=v.parse::<u64>().map_err(|_|"Invalid interval_ms")?;if !(1000..=3000).contains(&n){return Err("interval_ms must be 1000..3000 (firmware heartbeat expiry is 6s)".into());}c.interval=Duration::from_millis(n);}
                "efficiency_mode"=>c.efficiency_mode=boolean()?,
                "cpu_mode"=>{c.cpu_mode=Mode::parse(v)?;if c.cpu_mode==Mode::Acpi{return Err("Use native or auto; ACPI is diagnostic only in the service".into());}}
                "nvml_fallback"=>c.nvml_fallback=boolean()?,
                "emojipad"=>c.hid=boolean()?,
                "mini_ipmi"=>c.mini_ipmi=boolean()?,
                "mini_ipmi_enroll"=>c.enroll=boolean()?,
                "legacy_pipe"=>c.pipe=boolean()?,
                "network_alias"=>c.network_alias=(!v.is_empty()).then(||v.to_owned()),
                _=>return Err(format!("Unknown service setting: {k}")),
            }
        }Ok(c)
    }
}
pub struct Shared{
    pub hid:AtomicBool,pub serial:AtomicBool,
    pipe_demand:Mutex<Option<Instant>>,latest:Mutex<Option<(Instant,u32,Snapshot)>>,
    latest_sequence:std::sync::atomic::AtomicU64,
    cable_readings:Mutex<Option<(Instant,crate::protocol::CableReadings)>>,
}
impl Shared{
    fn new()->Self{Self{hid:AtomicBool::new(false),serial:AtomicBool::new(false),pipe_demand:Mutex::new(None),latest:Mutex::new(None),latest_sequence:std::sync::atomic::AtomicU64::new(0),cable_readings:Mutex::new(None)}}
    pub fn set_cables(&self,reading:Option<crate::protocol::CableReadings>){
        *self.cable_readings.lock().unwrap()=reading.map(|r|(Instant::now(),r));
    }
    pub fn cables(&self)->Option<crate::protocol::CableReadings> {
        if suspended(){return None;}
        self.cable_readings.lock().unwrap().as_ref()
           .filter(|(t,_)|t.elapsed()<Duration::from_secs(5)).map(|(_,v)|*v)
    }
    pub fn request(&self){
        let mut d=self.pipe_demand.lock().unwrap();
        let fresh=d.is_none_or(|t|t.elapsed()>=Duration::from_secs(15));
        *d=Some(Instant::now());drop(d);
        if fresh{SAMPLE.notify();}
    }
    pub fn set_hid(&self,value:bool){if self.hid.swap(value,Ordering::AcqRel)!=value{SAMPLE.notify();}}
    pub fn set_serial(&self,value:bool){if self.serial.swap(value,Ordering::AcqRel)!=value{SAMPLE.notify();}}
    pub fn wait_latest(&self,timeout:Duration)->Option<Snapshot>{
        let until=Instant::now()+timeout;
        loop{
            let token=SNAPSHOT.token();
            if stopping()||suspended(){return None;}
            if let Some(s)=self.latest(){return Some(s);}
            let left=until.saturating_duration_since(Instant::now());
            if left.is_zero(){return None;}
            SNAPSHOT.wait(token,left);
        }
    }
    pub fn latest_sequence(&self)->u64{self.latest_sequence.load(Ordering::Acquire)}
    pub fn latest(&self)->Option<Snapshot>{
        if suspended(){return None;}
        self.latest.lock().unwrap().as_ref().filter(|(t,g,_)|t.elapsed()<Duration::from_secs(5)&&*g==generation()).map(|(_,_,s)|s.clone())
    }
    fn demanded(&self)->bool{
        self.hid.load(Ordering::Relaxed)||self.serial.load(Ordering::Relaxed)||self.pipe_demand.lock().unwrap().is_some_and(|t|t.elapsed()<Duration::from_secs(15))
    }
    fn clear(&self){*self.latest.lock().unwrap()=None;self.set_cables(None);}
}
#[repr(C)]
#[derive(Clone,Copy)]
struct Status{kind:u32,state:u32,accepted:u32,exit:u32,specific:u32,checkpoint:u32,hint:u32}
#[repr(C)]
struct Entry{name:*mut u16,main:Option<unsafe extern "system" fn(u32,*mut *mut u16)>}
#[link(name="advapi32")]
extern "system"{
    fn StartServiceCtrlDispatcherW(table:*const Entry)->i32;
    fn RegisterServiceCtrlHandlerExW(name:*const u16,handler:unsafe extern "system" fn(u32,u32,Raw,Raw)->u32,context:Raw)->Raw;
    fn SetServiceStatus(handle:Raw,status:*const Status)->i32;
    fn OpenSCManagerW(machine:*const u16,database:*const u16,access:u32)->Raw;
    fn OpenServiceW(scm:Raw,name:*const u16,access:u32)->Raw;
    fn QueryServiceStatus(service:Raw,status:*mut Status)->i32;
    fn CloseServiceHandle(handle:Raw)->i32;
}
#[link(name="kernel32")]
extern "system"{fn SetConsoleCtrlHandler(handler:Option<unsafe extern "system" fn(u32)->i32>,add:i32)->i32;fn GetLastError()->u32;
    fn CreateMutexW(attrs:*const c_void,owner:i32,name:*const u16)->Raw;
    fn CloseHandle(handle:Raw)->i32;
    fn CreateEventW(attrs:Raw,manual:i32,initial:i32,name:*const u16)->Raw;
    fn SetEvent(h:Raw)->i32;
}
static STATUS:Mutex<Option<(usize,Status)>>=Mutex::new(None);
fn status(state:u32,exit:u32){
    let mut guard=STATUS.lock().unwrap();
    if let Some((h,s))=&mut *guard{
        s.state=state;s.exit=exit;s.accepted=if state==4{1|4|0x40}else{0};s.checkpoint=if state==2||state==3{s.checkpoint+1}else{0};s.hint=if state==2||state==3{10000}else{0};
        unsafe{SetServiceStatus(*h as Raw,s);}
    }
}
unsafe extern "system" fn control(code:u32,event:u32,_:Raw,_:Raw)->u32{
    match code{
        1|5=>{stop();status(3,0);}
        4=>{if let Some((h,s))=*STATUS.lock().unwrap(){unsafe{SetServiceStatus(h as Raw,&s);}}}
        13=>match event{
            4=>{SUSPENDED.store(true,Ordering::Release);GEN.fetch_add(1,Ordering::AcqRel);lifecycle_changed();}
            7|18=>{SUSPENDED.store(false,Ordering::Release);GEN.fetch_add(1,Ordering::AcqRel);lifecycle_changed();}
            _=>{}
        },
        _=>return 120,
    }0
}
unsafe extern "system" fn service_main(_:u32,_:*mut *mut u16){
    let name:Vec<u16>=NAME.encode_utf16().chain(Some(0)).collect();
    let h=unsafe{RegisterServiceCtrlHandlerExW(name.as_ptr(),control,ptr::null_mut())};
    if h.is_null(){return;}
    *STATUS.lock().unwrap()=Some((h as usize,Status{kind:0x10,state:2,accepted:0,exit:0,specific:0,checkpoint:0,hint:10000}));
    status(2,0);
    let result=Config::load().and_then(run);
    match result{Ok(())=>status(1,0),Err(e)=>{log(&e);status(1,1);}}
}
pub fn dispatch()->Result<(),String>{
    SERVICE.store(true,Ordering::Release);
    let mut name:Vec<u16>=NAME.encode_utf16().chain(Some(0)).collect();
    let entries=[Entry{name:name.as_mut_ptr(),main:Some(service_main)},Entry{name:ptr::null_mut(),main:None}];
    if unsafe{StartServiceCtrlDispatcherW(entries.as_ptr())}==0{return Err(format!("StartServiceCtrlDispatcher: {} (use --console for manual tests)",unsafe{GetLastError()}));}
    Ok(())
}
unsafe extern "system" fn console_control(code:u32)->i32{if code<=2||code==5||code==6{stop();1}else{0}}
fn ensure_stopped()->Result<(),String>{
    struct Sc(Raw);
    impl Drop for Sc{fn drop(&mut self){unsafe{CloseServiceHandle(self.0);}}}
    let manager=unsafe{OpenSCManagerW(ptr::null(),ptr::null(),1)};
    if manager.is_null(){return Err(format!("Cannot verify old service status: {}",unsafe{GetLastError()}));}
    let manager=Sc(manager);
    let name:Vec<u16>=NAME.encode_utf16().chain(Some(0)).collect();
    let svc=unsafe{OpenServiceW(manager.0,name.as_ptr(),4)};
    if svc.is_null(){let e=unsafe{GetLastError()};return if e==1060{Ok(())}else{Err(format!("Cannot verify old service status: {e}"))};}
    let svc=Sc(svc);let mut s:Status=unsafe{std::mem::zeroed()};
    if unsafe{QueryServiceStatus(svc.0,&mut s)}==0{return Err("Could not query the Windows service".into());}
    if s.state!=1{return Err("Existing sensor service is not stopped. Use Test-Service.ps1 (administrator).".into());}
    Ok(())
}
struct Instance(Raw);
impl Drop for Instance{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
fn instance()->Result<Instance,String>{
    let name:Vec<u16>=r"Global\EmojiPadRustSensorService_v03".encode_utf16().chain(Some(0)).collect();
    let h=unsafe{CreateMutexW(ptr::null(),0,name.as_ptr())};
    let e=unsafe{GetLastError()};
    if h.is_null(){return Err(format!("Cannot acquire service single-instance guard: {e}"));}
    let h=Instance(h);
    if e==183{return Err("Another Rust telemetry instance is already active".into());}
    Ok(h)
}
pub fn console()->Result<(),String>{
    ensure_stopped()?;
    if unsafe{SetConsoleCtrlHandler(Some(console_control),1)}==0{return Err("Unable to register Ctrl+C handler".into());}
    run(Config::load()?)
}
fn run(config:Config)->Result<(),String>{
    let _instance=instance()?;
    log(&format!("Rust sensor service {} started: {config:?}",env!("CARGO_PKG_VERSION")));
    crate::win::configure_efficiency(config.efficiency_mode);
    if SERVICE.load(Ordering::Relaxed){
        if let Err(e)=crate::usb::publish_rom_policy(!config.mini_ipmi||!config.enroll){log(&e);}
    }
    // Subscribe before initial enumeration; the workers retain timed recovery
    // if registration fails or an interface notification is missed.
    stop_event()?;
    let notifications=crate::usb::Notifications::new(config.hid||config.mini_ipmi,config.mini_ipmi);
    let mut workers=Vec::new();let shared=Arc::new(Shared::new());
    // Do not advertise SCM Running until the configured pipe owns its name.
    // A legacy service or another process may already own it. Fail startup
    // synchronously so the installer can restore the previous service.
    if config.pipe {
        let (ready_tx,ready_rx)=std::sync::mpsc::sync_channel(1);
        let s=shared.clone();
        let worker=thread::Builder::new().name("EmojiPad sensor pipe".into()).spawn(move||crate::pipe::worker(s,ready_tx)).map_err(|e|e.to_string())?;
        let ready=ready_rx.recv_timeout(Duration::from_secs(5)).map_err(|e|format!("Pipe startup: {e}" )).and_then(|r|r);
        if let Err(e)=ready{stop();return Err(e);}
        workers.push(worker);
    }
    if config.hid {let (c,s,notify)=(config.clone(),shared.clone(),notifications.hid_active());workers.push(thread::spawn(move||crate::usb::hid_worker(c,s,notify)));}
    if config.mini_ipmi{let(c,s,notify)=(config.clone(),shared.clone(),notifications.com_active());workers.push(thread::spawn(move||crate::usb::serial_worker(c,s,notify)));}
    if SERVICE.load(Ordering::Relaxed){status(4,0);}
    let mut sampler=None;let mut gen=generation();
    let mut last_poll=Instant::now();let mut demand_at=Instant::now();let mut report_at=Instant::now();
    let mut error=None;
    while !stopping(){
        let sample_token=SAMPLE.token();
        if last_poll.elapsed()>Duration::from_secs(15){GEN.fetch_add(1,Ordering::AcqRel);lifecycle_changed();}
        if gen!=generation(){
            gen=generation();sampler=None;shared.clear();log("Power/resume or long scheduling gap: resetting sensor baselines");
        }
        last_poll=Instant::now();
        if suspended(){sampler=None;shared.clear();pause(config.interval);continue;}
        if workers.iter().any(thread::JoinHandle::is_finished){error=Some("A telemetry worker exited unexpectedly".to_string());break;}
        if shared.demanded(){
            demand_at=Instant::now();
            if sampler.is_none(){match Sampler::new(config.clone()){Ok(s)=>sampler=Some(s),Err(e)=>{error=Some(e);break;}}}
            if let Some(s)=&mut sampler{
                let sample=s.sample();
                if !SERVICE.load(Ordering::Relaxed){
                    log(&format!("CPU {:?}% {:?} C | GPU {:?}% {:?} C | RAM {:?} GiB | VRAM {:?} GiB | down/up {:?}/{:?} MiB/s | {}",sample.cpu_load,sample.cpu_temp,sample.gpu_load,sample.gpu_temp,sample.ram,sample.vram,sample.down,sample.up,crate::win::own_memory()));
                }
                if gen==generation()&&!suspended(){
                    *shared.latest.lock().unwrap()=Some((Instant::now(),gen,sample));
                    shared.latest_sequence.fetch_add(1,Ordering::Release);
                    SNAPSHOT.notify();HID_WAKE.notify();
                }
            }
        }else if demand_at.elapsed()>Duration::from_secs(120){sampler=None;shared.clear();}
        if report_at.elapsed()>=Duration::from_secs(60){
            log(&format!("health: HID={}, Mini-IPMI={}, sampler={}, {}",shared.hid.load(Ordering::Relaxed),shared.serial.load(Ordering::Relaxed),sampler.is_some(),crate::win::own_memory()));
            if let Some(s)=shared.latest(){log(protocol_health(&s).as_str());}
            report_at=Instant::now();
        }
        // No hardware or recent pipe demand: no periodic sample is needed.
        // Keep the watchdog tick below its 15s scheduling-gap threshold.
        // A new verified device or first GET wakes this wait immediately.
        let delay=if shared.demanded(){config.interval}else{Duration::from_secs(10)};
        if !stopping(){SAMPLE.wait(sample_token,delay);}
    }
    stop();shared.clear();drop(sampler);drop(notifications);
    // Bounded shutdown even if a driver fails to return from a synchronous USB
    // request. Returning from main terminates remaining OS threads/handles.
    let deadline=Instant::now()+Duration::from_secs(5);
    while workers.iter().any(|t|!t.is_finished())&&Instant::now()<deadline{thread::sleep(Duration::from_millis(50));}
    for w in workers {if w.is_finished(){let _=w.join();}else{log("Worker did not stop within 5s; Windows will close its handles at process exit");}}
    log("Rust sensor service stopped");
    match error {Some(e)=>Err(e),None=>Ok(())}
}

fn protocol_health(s:&Snapshot)->String{format!("sample: {} / {} | {}",s.cpu_name,s.gpu_name,crate::protocol::scarab(s).trim_end())}
