// Device status is diagnostic-only. No command socket, no USB or service access here.
// A read-only snapshot is published by the tray at state changes / coalesced events.
use std::{io::{self,Read},path::PathBuf,ffi::c_void,ptr};
type H=*mut c_void;
#[link(name="user32")]
extern "system"{fn FindWindowW(class:*const u16,title:*const u16)->H;fn GetWindowThreadProcessId(h:H,pid:*mut u32)->u32;}
#[derive(Default)]
pub struct Snapshot{
    pub history_days:Vec<u32>,pub history_retention:u32,pub history_notice:String,pub history_busy:bool,
    pub audio_page:u8,pub audio_bytes:usize,pub audio_limit:usize,pub audio_cached:usize,pub audio_total:usize,pub audio_warm:bool,
    pub maintenance:String,pub update_id:u64,pub update_state:String,pub update_step:u8,pub update_percent:Option<u8>,pub storage:String,pub pid:u32,pub process_started:u64,pub epoch:u64,pub display:String,pub obs:String,pub obs_current:String,pub obs_scenes:Vec<String>,pub obs_inputs:Vec<String>,pub deck_sync:String,pub state:String,pub serial:String,pub firmware:String,pub board:String,pub build:String,pub boot_count:String,pub uptime_ms:String,
    pub actions:String,pub action_completed:String,pub action_failed:String,pub action_dropped:String,pub action_last:String,
    pub emoji:String,pub buttons:String,pub pages:String,pub invalid:String,pub connections:String,pub last:String,
}
impl Snapshot{
    // This is a physical-device decision. It deliberately has no library serial,
    // approval, or deck-loaded input; maintenance has its own identity checks.
    pub fn firmware_offer_ready(&self)->bool{
        self.ticket().is_some()&&self.update_state!="active"&&
        !self.actions.starts_with("Syncing")&&!self.actions.ends_with(" (running)")
    }
    pub fn supports_prompt_v4(&self,serial:&str)->bool{
        self.ticket().is_some()&&self.serial==serial&&crate::firmware_release::prompt_v4(&self.firmware)
    }
    pub fn ticket(&self)->Option<crate::onboarding::Ticket>{
        if self.state!="Connected — verified heartbeat active"{return None}
        crate::onboarding::Ticket::new(&self.serial,self.epoch,self.pid)
    }
}
fn path()->io::Result<PathBuf>{
    let dir=std::env::var_os("LOCALAPPDATA").ok_or_else(||io::Error::other("LOCALAPPDATA unavailable"))?;
    Ok(PathBuf::from(dir).join("EmojiPadRustPreview").join("device-status-v4.txt"))
}
fn parse(text:&str,pid:u32)->io::Result<Snapshot>{
    let mut lines=text.lines();
    if lines.next()!=Some("EP_DEVICE_STATUS_V4"){return Err(io::Error::other("Unexpected snapshot format"));}
    let mut s=Snapshot::default();let mut seen_pid=None;
    for line in lines{
        let Some((key,value))=line.split_once('=')else{continue;};
        // Live names are read-only and never truncated into different targets.
        // Bound both count and byte length independently of the tray.
        if matches!(key,"obs_current"|"obs_scene"|"obs_input"){
            if value.len()<=128&&!value.trim().is_empty()&&!value.chars().any(char::is_control){
                match key{
                    "obs_current"=>s.obs_current=value.to_owned(),
                    "obs_scene" if s.obs_scenes.len()<16=>s.obs_scenes.push(value.to_owned()),
                    "obs_input" if s.obs_inputs.len()<16=>s.obs_inputs.push(value.to_owned()),
                    _=>{}
                }
            }continue
        }
        let value:String=value.chars().filter(|c|!c.is_control()).take(240).collect();
        match key{
            "maintenance"=>s.maintenance=value,
            "update_id"=>s.update_id=value.parse().unwrap_or(0),
            "update_state"=>s.update_state=value,
            "update_step"=>s.update_step=value.parse().unwrap_or(0),
            "update_percent"=>s.update_percent=value.parse::<u8>().ok().filter(|&n|n<=100),
            "stats_history_day"=>{if let Ok(day)=value.parse::<u32>(){if crate::stats_history::valid_day(day)&&s.history_days.len()<64&&!s.history_days.contains(&day){s.history_days.push(day);}}},
            "stats_history_retention"=>s.history_retention=value.parse::<u32>().ok().filter(|&n|crate::stats_history::valid_retention(n)).unwrap_or(0),
            "stats_history_busy"=>s.history_busy=value=="1",
            "stats_history_notice"=>s.history_notice=value,
            "sd_storage"=>s.storage=value,
            "audio_page"=>s.audio_page=value.parse().unwrap_or(0),
            "audio_bytes"=>s.audio_bytes=value.parse().unwrap_or(0),
            "audio_limit"=>s.audio_limit=value.parse().unwrap_or(0),
            "audio_cached"=>s.audio_cached=value.parse().unwrap_or(0),
            "audio_total"=>s.audio_total=value.parse().unwrap_or(0),
            "audio_warm"=>s.audio_warm=value=="1",
            "obs"=>s.obs=value,
            "deck_sync"=>s.deck_sync=value,
            "display"=>s.display=value,
            "pid"=>seen_pid=value.parse::<u32>().ok(),
            "epoch"=>s.epoch=value.parse().unwrap_or(0),
            "state"=>s.state=value,"serial"=>s.serial=value,"firmware"=>s.firmware=value,"board"=>s.board=value,"build"=>s.build=value,
            "boot_count"=>s.boot_count=value,"uptime_ms"=>s.uptime_ms=value,
            "actions"=>s.actions=value,"action_completed"=>s.action_completed=value,"action_failed"=>s.action_failed=value,"action_dropped"=>s.action_dropped=value,"action_last"=>s.action_last=value,
            "emoji"=>s.emoji=value,"buttons"=>s.buttons=value,"pages"=>s.pages=value,
            "invalid"=>s.invalid=value,"connections"=>s.connections=value,"last"=>s.last=value,
            _=>{}
        }
    }
    if seen_pid!=Some(pid)||s.state.is_empty(){return Err(io::Error::other("Snapshot does not belong to the running tray"));}
    if s.state!="Connected — verified heartbeat active"||!s.obs.starts_with("Connected"){
        s.obs_current.clear();s.obs_scenes.clear();s.obs_inputs.clear();
    }
    if s.state!="Connected — verified heartbeat active"{s.storage.clear();s.history_days.clear();s.history_retention=0;s.history_notice.clear();s.history_busy=false;}
    // Maintenance survives the normal HID disappearing into ROM and reconnecting.
    if s.update_id==0||!matches!(s.update_state.as_str(),"active"|"success"|"failed"|"cancelled")||!(1..=5).contains(&s.update_step){
        s.update_id=0;s.update_state.clear();s.update_step=0;
    }
    if s.update_state!="active"||s.update_step!=4{s.update_percent=None;}
    s.pid=pid;Ok(s)
}
// Query the creation time of the live tray only when an operation exists.
// PID + creation time + operation counter distinguishes a later tray even
// if Windows reuses a PID. No extra worker or background polling.
fn process_started(pid:u32)->u64{
    #[link(name="kernel32")]extern "system"{
        fn OpenProcess(access:u32,inherit:i32,pid:u32)->H;
        fn GetProcessTimes(h:H,created:*mut u64,exit:*mut u64,kernel:*mut u64,user:*mut u64)->i32;
        fn CloseHandle(h:H)->i32;
    }
    let h=unsafe{OpenProcess(0x1000,0,pid)};
    if h.is_null(){return 0}
    let (mut created,mut exit,mut kernel,mut user)=(0u64,0u64,0u64,0u64);
    let ok=unsafe{GetProcessTimes(h,&mut created,&mut exit,&mut kernel,&mut user)};
    unsafe{CloseHandle(h);}
    if ok!=0{created}else{0}
}
pub fn read()->io::Result<Snapshot>{
    let class:Vec<u16>="EmojiPadRustPreviewTray_v05".encode_utf16().chain(Some(0)).collect();
    let hwnd=unsafe{FindWindowW(class.as_ptr(),ptr::null())};
    if hwnd.is_null(){return Err(io::Error::other("Rust tray not running"));}
    let mut pid=0;
    if unsafe{GetWindowThreadProcessId(hwnd,&mut pid)}==0||pid==0{return Err(io::Error::other("Tray is no longer running"));}
    let f=std::fs::File::open(path()?)?;
    let mut text=String::new();f.take(8193).read_to_string(&mut text)?;
    if text.len()>8192{return Err(io::Error::other("Snapshot exceeds size limit"));}
    let mut snapshot=parse(&text,pid)?;
    if snapshot.update_id!=0{snapshot.process_started=process_started(pid);}
    Ok(snapshot)
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn verified_ticket_requires_live_identity(){
        let x="EP_DEVICE_STATUS_V4\npid=42\nepoch=9\nstate=Connected — verified heartbeat active\nserial=02A1B2C3D4E5\n";
        assert_eq!(parse(x,42).unwrap().ticket(),crate::onboarding::Ticket::new("02A1B2C3D4E5",9,42));
        assert!(parse(x,43).is_err());
        assert!(parse(&x.replace("epoch=9","epoch=0"),42).unwrap().ticket().is_none());
        assert!(parse(&x.replace("Connected — verified heartbeat active","Disconnected"),42).unwrap().ticket().is_none());
        assert!(parse(&x.replace("02A1B2C3D4E5","00000000000A"),42).unwrap().ticket().is_none());
    }
    #[test]fn offer_for_verified_unlinked_board(){
        let x="EP_DEVICE_STATUS_V4\npid=42\nepoch=9\nstate=Connected — verified heartbeat active\nserial=02A1B2C3D4E5\nfirmware=10.16B\nboard=JC4827W543C\nactions=Disarmed — approve from tray menu\ndeck_sync=Deck sync: Export serial does not match paired EmojiPad\n";
        let mut s=parse(x,42).unwrap();
        assert_ne!(s.serial,"02F1E2D3C4B5");
        assert!(!s.supports_prompt_v4("02F1E2D3C4B5"));
        assert!(s.firmware_offer_ready());
        assert!(crate::firmware_release::newer(&s.firmware,"10.17.1"));
        s.actions="Syncing — host actions paused".into();assert!(!s.firmware_offer_ready());
        s.actions="Armed: 1 bindings (running)".into();assert!(!s.firmware_offer_ready());
        s.actions="Disarmed — approve from tray menu".into();
        s.update_state="active".into();assert!(!s.firmware_offer_ready());
        s.update_state.clear();s.epoch=0;assert!(!s.firmware_offer_ready());
    }
    #[test]fn live_obs_catalogue_bounds(){
        let x="EP_DEVICE_STATUS_V4\npid=42\nstate=Connected — verified heartbeat active\nobs=Connected\nobs_current=Main\nobs_scene=Main\nobs_input=Mic=1\n";
        let padded=format!("{x}obs_scene={}\n{}", "X".repeat(129), "obs_input=Input\n".repeat(30));
        let s=parse(&padded,42).unwrap();
        assert_eq!(s.obs_current,"Main");assert_eq!(s.obs_scenes,vec!["Main"]);assert_eq!(s.obs_inputs.len(),16);assert_eq!(s.obs_inputs[0],"Mic=1");
        let s=parse(&x.replace("obs=Connected","obs=Waiting for OBS"),42).unwrap();assert!(s.obs_scenes.is_empty()&&s.obs_inputs.is_empty()&&s.obs_current.is_empty());
        assert!(parse(x,43).is_err());
    }
    #[test]fn audio_cache_snapshot(){
        let s=parse("EP_DEVICE_STATUS_V4\npid=42\nstate=Connected — verified heartbeat active\naudio_page=7\naudio_bytes=1048576\naudio_limit=31457280\naudio_cached=1\naudio_total=2\naudio_warm=1\n",42).unwrap();
        assert_eq!((s.audio_page,s.audio_bytes,s.audio_limit,s.audio_cached,s.audio_total,s.audio_warm),(7,1048576,31457280,1,2,true));
    }
    #[test]fn firmware_progress_survives_rom_disconnect(){
        let x="EP_DEVICE_STATUS_V4\npid=42\nstate=Maintenance — device actions paused\nupdate_id=2\nupdate_state=active\nupdate_step=4\nupdate_percent=71\n";
        let s=parse(x,42).unwrap();
        assert_eq!((s.update_id,s.update_step,s.update_percent),(2,4,Some(71)));
        assert_eq!(parse(&x.replace("71","101"),42).unwrap().update_percent,None);
        assert_eq!(parse(&x.replace("active","success"),42).unwrap().update_percent,None);
        assert_eq!(parse(&x.replace("update_id=2","update_id=0"),42).unwrap().update_state,"");
        assert_eq!(parse(&x.replace("update_step=4","update_step=5"),42).unwrap().update_percent,None);
        let s=parse(&x.replace("active","success").replace("Maintenance — device actions paused","Connected — verified heartbeat active"),42).unwrap();
        assert_eq!(s.update_state,"success");
    }
    #[test]fn snapshot(){let x="EP_DEVICE_STATUS_V4\npid=42\nstate=Connected\nserial=123\nemoji=7\n";assert_eq!(parse(x,42).unwrap().emoji,"7");assert!(parse(x,43).is_err());assert!(parse("bad",42).is_err());}
}

#[test]fn sd_snapshot_clears_on_disconnect(){
    let text="EP_DEVICE_STATUS_V4\npid=42\nepoch=9\nstate=Connected — verified heartbeat active\nserial=02A1B2C3D4E5\nsd_storage=Mounted · 7000 MiB free / 7500 MiB total · 500 MiB used\n";
    assert!(parse(text,42).unwrap().storage.contains("7000 MiB"));
    assert!(parse(&text.replace("Connected — verified heartbeat active","Disconnected"),42).unwrap().storage.is_empty());
}

#[test]fn history_snapshot_bounds_and_disconnect(){
    let text="EP_DEVICE_STATUS_V4\npid=42\nepoch=9\nstate=Connected — verified heartbeat active\nserial=02A1B2C3D4E5\nstats_history_retention=7\nstats_history_day=19675\nstats_history_day=19675\nstats_history_day=1\nstats_history_day=0\nstats_history_busy=1\nstats_history_notice=Reading\n";
    let s=parse(text,42).unwrap();
    assert_eq!(s.history_days,vec![19675,0]);assert_eq!(s.history_retention,7);assert!(s.history_busy);
    let s=parse(&text.replace("Connected — verified heartbeat active","Disconnected"),42).unwrap();
    assert!(s.history_days.is_empty()&&s.history_retention==0&&!s.history_busy&&s.history_notice.is_empty());
}
