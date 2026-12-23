// On-demand maintenance only. No resident worker, downloader, shell command,
// generic COM probing, firmware write implementation or service privilege.
use crate::{decks::{self,Result},hid,protocol::{self,Event},live_publish};
use std::{ffi::c_void,fs::{self,File},io::{Read,Seek,SeekFrom,Write},path::{Path,PathBuf},os::windows::process::CommandExt,process::{Command,Stdio},thread,time::{Duration,Instant,SystemTime,UNIX_EPOCH}};
pub const OPEN:u32=0x8050; // only opens native interactive UI; conveys no path/mode/consent
pub const CHANGED:u32=0x8051;
pub const PROVISION:u32=0x8054;
pub const RECOVERY:u32=0x8053; // opens local recovery picker only
const MAX_PACKAGE:usize=5*1024*1024;
pub struct Request{pub serial:String,pub epoch:u64,pub path:PathBuf,pub factory_board:Option<String>,pub bundled:bool,pub replace_existing:bool}
pub struct Prepared{
    pub serial:String,pub version:String,pub installed:String,pub write:bool,
    path:PathBuf,hash:String,helper:PathBuf,log:PathBuf,board:String,factory:bool,replace_existing:bool,
    _lock:live_publish::Lock,_awake:Awake,
}
#[link(name="kernel32")]extern "system"{fn SetThreadExecutionState(flags:u32)->u32;}
struct Awake;
impl Awake{fn new()->Result<Self>{if unsafe{SetThreadExecutionState(0x80000001)}==0{Err("Could not request Windows sleep prevention".into())}else{Ok(Self)}}}
impl Drop for Awake{fn drop(&mut self){unsafe{SetThreadExecutionState(0x80000000);}}}
pub fn valid_serial(s:&str)->bool{s.len()==12&&s.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_lowercase())&&s!="000000000000"&&s!="00000000000A"&&s!="FFFFFFFFFFFF"}
fn normalize(s:&str)->Option<String>{
    let s=s.to_ascii_uppercase();
    let bytes=s.as_bytes();
    if valid_serial(&s){return Some(s)}
    if bytes.len()==17&&matches!(bytes[2],b':'|b'-')&&bytes.iter().enumerate().all(|(i,b)|if i%3==2 {*b==bytes[2]}else{b.is_ascii_hexdigit()}){
        let clean=s.replace(':',"").replace('-',"");if valid_serial(&clean){return Some(clean)}
    }None
}
fn registered_check(serial:&str)->Result<()>{
    if !valid_serial(serial){return Err("Invalid physical MAC".into())}
    let reg=hid::registry_string(r"SOFTWARE\EmojiPadSensorService\MiniIPMI","UsbSerialNumber")?;
    let registered=match reg{Some(x) if !x.trim().is_empty()=>Some(normalize(&x).ok_or("Invalid Mini-IPMI registration; no update")?),_=>None};
    if registered.as_deref()==Some(serial){return Err("Target is registered as Mini-IPMI; update refused".into())}
    let running=crate::deck_sync::running_processes()?;
    for (pid,name) in running{
        if matches!(name.as_str(),"emojipadtray.exe"|"emojipadrusttraypreview.exe")&&pid!=std::process::id(){return Err("Exit other EmojiPad tray instances before firmware maintenance".into())}
        if registered.is_none()&&matches!(name.as_str(),"emojipadsensorservice.exe"|"emojipadrustsensorservice.exe"|"emoji-sensor-service.exe"){
            if !crate::deck_sync::rom_safe_service(pid){
                return Err("Sensor service may probe unknown ROM COM ports. Stop it temporarily or upgrade to the new service with Mini-IPMI enrollment disabled.".into())
            }
        }
    }
    Ok(())
}
use crate::firmware_release::{self as release,BOARD_C,BOARD_R};
fn board_for_version(s:&str)->Option<&'static str>{release::legacy_board(s)}
fn valid_version(s:&str)->bool{release::parse(s).is_some()}
fn package_board(output:&str,version:&str)->Result<String>{
    let mut matches=output.lines().filter_map(|l|l.strip_prefix("BOARD="));
    let board=matches.next().ok_or("Board missing; rebuild the firmware updater helper")?.trim_end_matches('\r');
    if matches.next().is_some()||!release::valid_board(version,board){return Err("Invalid or ambiguous package board".into())}
    Ok(board.into())
}
fn require_matching_board(installed:&str,actual:&str,board:&str)->Result<()>{
    if !release::valid_board(installed,actual)||actual!=board{return Err(format!("Wrong or unknown firmware board: installed {installed} identifies {actual}, package is {board}. No reset or write attempted."))}
    Ok(())
}
fn command(helper:&Path,mode:&str,path:&Path,hash:&str)->Command{
    let mut c=Command::new(helper);
    c.current_dir(helper.parent().unwrap()).creation_flags(0x08000000).arg(mode).arg(path).arg("--sha256").arg(hash).stdin(Stdio::null());c
}
fn marker(s:&str)->bool{s.lines().any(|l|l.trim_end_matches('\r')=="EMOJIPAD_SUCCESS")}
fn version(s:&str)->Result<String>{
    let mut values=s.lines().filter_map(|l|l.strip_prefix("VERSION="));
    let v=values.next().ok_or("Package version missing")?.trim_end_matches('\r');
    if values.next().is_some()||!valid_version(v){return Err("Unsupported or ambiguous firmware version".into())}Ok(v.into())
}
fn new_log()->Result<PathBuf>{
    let dir=decks::root()?.parent().ok_or("No maintenance log directory")?.join("firmware-logs");fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
    let nonce=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let path=dir.join(format!("update-{}-{nonce}.log",std::process::id()));
    fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e|e.to_string())?;
    Ok(path)
}
fn append(log:&Path,msg:&str)->Result<()>{
    let mut f=fs::OpenOptions::new().append(true).open(log).map_err(|e|e.to_string())?;
    writeln!(f,"{msg}").and_then(|_|f.sync_all()).map_err(|e|e.to_string())
}
fn tail(log:&Path)->Result<String>{
    let mut f=File::open(log).map_err(|e|e.to_string())?;
    let n=f.metadata().map_err(|e|e.to_string())?.len();
    f.seek(SeekFrom::Start(n.saturating_sub(32768))).map_err(|e|e.to_string())?;
    let mut buf=Vec::new();f.take(32768).read_to_end(&mut buf).map_err(|e|e.to_string())?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}
fn inspect(path:&Path,report:&mut impl FnMut(&str))->Result<(PathBuf,String,String,String)>{
    inspect_kind(path,report,false)
}
fn inspect_kind(path:&Path,report:&mut impl FnMut(&str),factory:bool)->Result<(PathBuf,String,String,String)>{
    let helper=std::env::current_exe().map_err(|e|e.to_string())?.parent().ok_or("Missing executable folder")?.join("Updater").join("EmojiPadVerifiedFlash.exe");
    if !helper.is_file(){return Err("Updater helper missing. Run Build-FirmwareUpdater.ps1; no reset attempted.".into())}
    let ext=if factory{"epfactory"}else{"epfw"};
    if !path.is_absolute()||path.extension().and_then(|x|x.to_str()).is_none_or(|x|!x.eq_ignore_ascii_case(ext)){return Err(format!("Choose a trusted local .{ext} package"))}
    let meta=fs::metadata(path).map_err(|e|e.to_string())?;
    if !meta.is_file()||meta.len()>MAX_PACKAGE as u64{return Err("Firmware package is not a regular bounded file".into())}
    let bytes=decks::read_limited(path,MAX_PACKAGE)?;
    let hash=live_publish::hex(live_publish::hash(&bytes));drop(bytes);
    report("Validating package — no device write");
    let out=command(&helper,if factory{"factory-inspect"}else{"inspect"},path,&hash).output().map_err(|e|e.to_string())?;
    let stdout=String::from_utf8_lossy(&out.stdout);
    if !out.status.success()||!marker(&stdout){return Err(format!("Package validation failed: {}",String::from_utf8_lossy(&out.stderr).chars().take(600).collect::<String>()))}
    let version=version(&stdout)?;
    let board=package_board(&stdout,&version)?;
    Ok((helper,hash,version,board))
}
// Recovery is intentionally limited to the previously linked native library.
// The current action profile must match that library, even when not approved.
pub fn recovery_serial()->Result<String>{
    let root=decks::root()?;
    let bundle=decks::Bundle::load(&root)?;
    let (profile,digest)=crate::actions::load_hashed(&crate::actions::profile_path().map_err(|e|e.to_string())?)?;
    if !valid_serial(&bundle.serial)||profile.serial!=bundle.serial||
       live_publish::hex(digest)!=bundle.actions_sha256.to_ascii_lowercase(){
        return Err("Recovery needs a matching, previously linked native deck and action profile".into())
    }
    Ok(bundle.serial)
}
fn factory_target(serial:&str)->Result<String>{
    registered_check(serial)?;
    let root=decks::root()?;
    if root.join("bundle.json").try_exists().map_err(|e|e.to_string())?{
        let bundle=decks::Bundle::load(&root)?;
        if bundle.serial.eq_ignore_ascii_case(serial){return Err("This is already your linked EmojiPad. Use linked firmware recovery instead.".into())}
    }
    let (actual,port)=hid::unique_factory_rom()?;
    if actual!=serial{return Err("Factory target changed; no write".into())}Ok(port)
}
pub fn factory_path(board:&str)->Result<PathBuf>{
    if !matches!(board,BOARD_C|BOARD_R){return Err("Unsupported board".into())}
    let path=std::env::current_exe().map_err(|e|e.to_string())?.parent().ok_or("Missing app folder")?.join("Firmware").join(format!("EmojiPad-{board}.epfactory"));
    if !path.is_file(){return Err("Bundled factory image missing. Install the full EmojiPad package or run Build-FactoryImages.ps1.".into())}Ok(path)
}
pub fn prepare_factory(req:Request,lock:live_publish::Lock,active:&impl Fn()->bool,report:&mut impl FnMut(&str))->Result<Option<Prepared>>{
    if req.epoch!=0||!active()||!crate::engine::ordinary_user()||!crate::engine::interactive_desktop(){return Err("Factory setup requires an unlocked ordinary Windows session".into())}
    let selected=req.factory_board.as_deref().ok_or("Missing physical board choice")?;
    if factory_path(selected)?!=req.path{return Err("Factory image must be the bundled board-specific release".into())}
    let port=factory_target(&req.serial)?;
    let (helper,hash,version,board)=inspect_kind(&req.path,report,true)?;
    if board!=selected||!active()||factory_target(&req.serial)?!=port{return Err("Board image or target changed; no write".into())}
    report("Review physical board and factory setup confirmation");
    let warning=if req.replace_existing{"If not blank, ERASE ALL internal flash, including demo firmware/settings. This is irreversible."}else{"Write only if the ENTIRE internal flash is erased. Nonblank devices will be refused."};
    let consent=crate::dialog::ask("Install factory firmware",&format!("{board}\nUSB ROM MAC: {} ({port})\nRelease: {version}\n\n{warning}\n\nCheck the physical model label: C = GT911, R = XPT2046. ROM cannot distinguish them. Only use on a NEW board you own. SD card is not written. Keep USB connected.",req.serial),&["Cancel","Install firmware"],true,active);
    if consent!=1{return Ok(None)}
    if !active()||!crate::engine::interactive_desktop()||factory_target(&req.serial)?!=port{return Err("Factory target changed before consent".into())}
    let awake=Awake::new()?;let log=new_log()?;
    append(&log,&format!("Factory provisioning {} {port} {board} {version}\nSHA256: {hash}\nReplace existing: {}",req.serial,req.replace_existing))?;
    Ok(Some(Prepared{serial:req.serial,installed:String::new(),version,board,write:true,path:req.path,hash,helper,log,factory:true,replace_existing:req.replace_existing,_lock:lock,_awake:awake}))
}
pub fn prepare_recovery(req:Request,lock:live_publish::Lock,active:&impl Fn()->bool,report:&mut impl FnMut(&str))->Result<Option<Prepared>>{
    if req.epoch!=0||req.serial!=recovery_serial()?||!active()||!crate::engine::ordinary_user()||!crate::engine::interactive_desktop(){
        return Err("Recovery target or interactive session changed; nothing written".into())
    }
    registered_check(&req.serial)?;
    // Require ROM mode already present. Never send a boot command to a
    // guessed/partially connected device and never use a generic COM picker.
    let port=hid::rom_port(&req.serial)?.ok_or("No unique matching ROM COM port. Put the linked pad in BOOT mode manually, then retry.")?;
    let (helper,hash,version,board)=inspect(&req.path,report)?;
    if !active()||hid::rom_port(&req.serial)?.as_deref()!=Some(port.as_str()){return Err("ROM port changed during validation; no write".into())}
    report("Review recovery target and local package");
    let pick=crate::dialog::ask("Recover firmware",&format!("Linked EmojiPad {} ({port})\nBoard: {board}, ESP32-S3, 4 MiB flash\nPackage: {version}\nInstalled firmware: unavailable in ROM mode\n\nROM mode cannot distinguish C (GT911) from R (XPT2046). Check the physical board label against {board}. Confirm ONLY if the label matches and the package is trusted. The helper will verify the ROM MAC, flash size and exact partition table before writing. Only the application partition is written; there is no rollback.\n\nKeep power and USB attached.",req.serial),&["Cancel","Recover application"],true,active);
    if pick!=1{return Ok(None)}
    if !active()||!crate::engine::interactive_desktop()||req.serial!=recovery_serial()?||hid::rom_port(&req.serial)?.as_deref()!=Some(port.as_str()){
        return Err("Recovery target changed before consent; nothing written".into())
    }
    registered_check(&req.serial)?;
    let awake=Awake::new()?;
    let log=new_log()?;
    append(&log,&format!("Manual recovery of linked EmojiPad {} {port}\nPackage: {version} ({board})\nSHA256: {hash}\nWrite: true\n",req.serial))?;
    Ok(Some(Prepared{serial:req.serial,installed:String::new(),version,board,write:true,path:req.path,hash,helper,log,factory:false,replace_existing:false,_lock:lock,_awake:awake}))
}
pub fn prepare(mut req:Request,installed:&str,actual:&str,candidate:&hid::Candidate,lock:live_publish::Lock,active:&impl Fn()->bool,report:&mut impl FnMut(&str))->Result<Option<Prepared>>{
    if req.serial!=candidate.serial||!valid_serial(&req.serial)||!valid_version(installed){return Err("Target or firmware is not supported for verified update".into())}
    if !active()||!crate::engine::ordinary_user()||!crate::engine::interactive_desktop(){return Err("Maintenance requires an unlocked ordinary user session".into())}
    registered_check(&req.serial)?;
    let old=candidate.normal_com_name()?;
    let offered=if req.bundled{
        let dir=std::env::current_exe().map_err(|e|e.to_string())?.parent().ok_or("Missing app folder")?.join("Firmware");
        let v=release::bundled_version(&dir,installed,actual).ok_or("No newer bundled firmware for the connected board")?;
        req.path=release::package_path(&dir,actual).ok_or("Unknown board")?;Some(v)
    }else{None};
    let (helper,hash,version,board)=inspect(&req.path,report)?;
    require_matching_board(installed,actual,&board)?;
    if let Some(v)=offered{if v!=version||!release::newer(installed,&version){return Err("Bundled firmware version changed or is not newer; no reset attempted".into())}}
    if !active()||!candidate.present().map_err(|e|e.to_string())?{return Err("Target changed during validation; no reset attempted".into())}
    report("Review board and package in confirmation dialog");
    let pick=crate::dialog::ask("Firmware update",&format!("Target EmojiPad {} ({old})\nBoard: {board}, ESP32-S3, 4 MiB flash\nInstalled: {installed}\nPackage: {version}\n\nConfirm this is your physical board and a trusted local release. Checksums detect corruption, not publisher authenticity.\n\nVerify only checks compatibility without writing flash (recommended first). Install writes the application partition only; no rollback.\n\nKeep USB devices connected and unchanged. Do not shut down or sleep during the update.",req.serial),&["Cancel","Verify only","Install firmware"],true,active);
    if !matches!(pick,1|2){return Ok(None)}
    if !active()||!crate::engine::interactive_desktop()||!candidate.present().map_err(|e|e.to_string())?{return Err("Connection changed before consent; no reset attempted".into())}
    registered_check(&req.serial)?;
    let awake=Awake::new()?;
    let log=new_log()?;
    append(&log,&format!("Target (previously verified normal HID): {} {old}\nInstalled: {installed}\nPackage: {version} ({board})\nSHA256: {hash}\nWrite: {}\n",req.serial,pick==2))?;
    Ok(Some(Prepared{serial:req.serial,installed:installed.into(),version,board,write:pick==2,path:req.path,hash,helper,log,factory:false,replace_existing:false,_lock:lock,_awake:awake}))
}
pub fn fresh_boot(session:&mut hid::Session,installed:&str,actual:&str,boots:u32)->Result<()>{
    session.send(protocol::diagnostic_query()).map_err(|e|e.to_string())?;
    let end=Instant::now()+Duration::from_secs(4);
    while Instant::now()<end{
        if let Some(r)=session.recv(Duration::from_millis(250)).map_err(|e|e.to_string())?{
            if let Some(Event::Boot{firmware,board,boot_count,..})=protocol::decode(&r){
                return if firmware==installed&&board==actual&&boot_count==boots{Ok(())}else{Err("Firmware restarted/changed during maintenance review".into())}
            }
        }
    }Err("No fresh boot diagnostic; no reset attempted".into())
}
// Track the actual helper phases across bounded log-tail reads. A percentage
// describes application writes only, never elapsed time or overall success.
#[derive(Default)]
struct FlashProgress{step:u8,percent:Option<u8>}
fn write_percent(line:&str)->Option<u8>{
    let (_,writing)=line.split_once("Writing at 0x")?;
    let (before,_)=writing.split_once('%')?;
    let suffix=before.trim_end();
    let start=suffix.rfind(|c:char|!c.is_ascii_digit()&&c!='.'&&c!='-'&&c!='+').map_or(0,|i|i+1);
    let n=suffix.get(start..)?.parse::<f32>().ok()?;
    if (0.0..=100.0).contains(&n){Some(n.floor() as u8)}else{None}
}
impl FlashProgress{
    fn observe(&mut self,log:&str,write:bool){
        for line in log.split(['\r','\n']){
            if write{
                if matches!(line.trim(),"WRITING APPLICATION ONLY"|"WRITING FACTORY IMAGE"|"ERASING EXISTING INTERNAL FLASH"){self.step=self.step.max(4);}
                if let Some(n)=write_percent(line){
                    if self.step<5{self.step=4;self.percent=Some(n);}
                }
            }
            if line.trim()=="FLASH VERIFIED"||line.trim()=="VERIFY ONLY: no flash write"{
                self.step=5;self.percent=None;
            }
        }
        self.step=self.step.max(3);
    }
    fn detail(&self)->&'static str{
        match self.step{
            5=>"Helper verification complete — resetting pad",
            4=>"Writing / verifying application — do not unplug",
            _=>"Checking ROM MAC, flash size and partition table",
        }
    }
}
impl Prepared{
    pub fn before_reset(&self,candidate:&hid::Candidate)->Result<()>{
        registered_check(&self.serial)?;
        if candidate.serial!=self.serial||!candidate.present().map_err(|e|e.to_string())?{return Err("Physical device changed before reset".into())}
        candidate.normal_com_name()?;
        let bytes=decks::read_limited(&self.path,MAX_PACKAGE)?;
        if live_publish::hex(live_publish::hash(&bytes))!=self.hash{return Err("Package changed after review; no reset attempted".into())}
        Ok(())
    }
    pub fn note(&self,s:&str){let _=append(&self.log,s);}
    pub fn log_name(&self)->String{self.log.file_name().map(|n|n.to_string_lossy().into_owned()).unwrap_or_default()}
    pub fn run(&self,active:&impl Fn()->bool,report:&mut impl FnMut(&str,u8,Option<u8>))->Result<String>{
        report("Waiting for matching ROM COM port",2,None);
        let end=Instant::now()+Duration::from_secs(30);let mut last=None;let mut stable=0;let mut scan_error=String::new();
        let port=loop{
            if !active(){return Err("Session disabled before flash; reset the pad manually".into())}
            if Instant::now()>=end{return Err(format!("No unique matching ROM COM port in 30 seconds; reset the selected pad manually. {scan_error}"))}
            let now=match hid::rom_port(&self.serial){Ok(port)=>{scan_error.clear();port},Err(e)=>{scan_error=e;None}};
            stable=if now.is_some()&&now==last{stable+1}else if now.is_some(){1}else{0};last=now;
            if stable>=3{break last.unwrap()}thread::sleep(Duration::from_millis(500));
        };
        registered_check(&self.serial)?;
        if !active()||hid::rom_port(&self.serial)?.as_deref()!=Some(port.as_str()){return Err("ROM port/session changed; no flash write attempted".into())}
        if live_publish::hex(live_publish::hash(&decks::read_limited(&self.path,MAX_PACKAGE)?))!=self.hash{return Err("Package changed after review; no write".into())}
        let output=fs::OpenOptions::new().append(true).open(&self.log).map_err(|e|e.to_string())?;
        let err=output.try_clone().map_err(|e|e.to_string())?;
        append(&self.log,&format!("ROM port: {port}\nStarting verified esptool session"))?;
        if self.factory&&factory_target(&self.serial)?!=port{return Err("Factory target changed; no write".into())}
        let mode=if self.factory{"factory-flash"}else if self.write{"flash"}else{"verify"};
        let mut cmd=command(&self.helper,mode,&self.path,&self.hash);
        cmd.arg("--port").arg(&port).arg("--mac").arg(&self.serial).arg("--board").arg(&self.board);
        if self.factory&&self.replace_existing{cmd.arg("--replace-existing");}
        let mut child=cmd.stdout(Stdio::from(output)).stderr(Stdio::from(err)).spawn().map_err(|e|e.to_string())?;
        // After spawn, never kill the helper on session lock, exit or timeout:
        // it may be writing the single app partition. Tray waits for completion.
        let mut progress=FlashProgress{step:3,percent:None};
        report(if self.factory{"Checking ROM MAC, flash size, and existing flash"}else{progress.detail()},progress.step,None);
        let status=loop{
            match child.try_wait(){
                Ok(Some(s))=>break s,Ok(None)=>{},
                Err(_)=>{break child.wait().map_err(|e|format!("Cannot wait for firmware helper: {e}; inspect log before reconnecting"))?}
            }
            let t=tail(&self.log).unwrap_or_default();
            progress.observe(&t,self.write);
            let detail=if self.factory{match progress.step{5=>"Factory verification complete — resetting board",4=>"Writing / verifying factory image — do not unplug",_=>"Checking ROM MAC, flash size, and existing flash"}}else{progress.detail()};
            report(detail,progress.step,if self.factory{None}else{progress.percent});thread::sleep(Duration::from_millis(350));
        };
        let log=tail(&self.log)?;
        if !status.success()||!marker(&log){
            let reason=log.lines().rev().find(|l|l.starts_with("STOPPED: ")).unwrap_or("Firmware helper stopped");
            return Err(format!("{}. Inspect maintenance log. No automatic retry.",reason.chars().take(350).collect::<String>()))
        }
        report(if self.factory{"Factory flash complete — complete touch calibration if shown; waiting for exact device"}else{"Helper complete — waiting for exact pad and running firmware"},5,None);
        let expected=if self.write{&self.version}else{&self.installed};
        let end=Instant::now()+Duration::from_secs(if self.factory{120}else{30});
        while Instant::now()<end{
            if !active(){return Err("Helper completed; session changed before post-update verification. Reconnect selected pad and inspect diagnostics.".into())}
            if let Ok(c)=hid::scan(){
                if c.serial==self.serial{
                    if let Ok(mut session)=c.connect(){
                        if session.send(protocol::diagnostic_query()).is_ok(){
                            let until=Instant::now()+Duration::from_secs(2);
                            while Instant::now()<until{
                                match session.recv(Duration::from_millis(250)){
                                    Ok(Some(r))=>if let Some(Event::Boot{firmware,board,..})=protocol::decode(&r){
                                        if firmware.as_str()==expected.as_str()&&board==self.board{
                                            return Ok(if self.write{format!("Firmware {firmware} verified and running on {}",self.serial)}else{format!("Verify-only complete; no flash written; {} running {firmware}",self.serial)})
                                        }
                                        return Err(format!("Pad returned with {firmware} ({board}); expected {expected} ({}). No automatic retry.",self.board))
                                    },
                                    Ok(None)=>{},Err(_)=>break,
                                }
                            }
                        }
                    }
                }
            }
            thread::sleep(Duration::from_millis(500));
        }
        Err("Helper succeeded, but exact running firmware not verified. Reset/reconnect selected pad and check diagnostics.".into())
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn real_write_progress_and_phases(){
        let mut p=FlashProgress::default();
        p.observe("Starting verified esptool session",true);
        assert_eq!((p.step,p.percent),(3,None));
        p.observe("WRITING APPLICATION ONLY\rWriting at 0x00012000... ( 37 %)\rWriting at 0x00018000 [====] 48.9% 10/20 bytes",true);
        assert_eq!((p.step,p.percent),(4,Some(48)));
        p.observe("other output",true);
        assert_eq!((p.step,p.percent),(4,Some(48)));
        p.observe("Writing at 0x00020000 (101 %)\nHash progress 99%",true);
        assert_eq!((p.step,p.percent),(4,Some(48)));
        p.observe("Writing at 0x00030000 (100 %)\rFLASH VERIFIED",true);
        assert_eq!((p.step,p.percent),(5,None));
        p.observe("WRITING APPLICATION ONLY\rWriting at 0x00012000 (10 %)",true);
        assert_eq!((p.step,p.percent),(5,None));
        let mut p=FlashProgress::default();
        p.observe("Writing at 0x00012000 (10 %)\nVERIFY ONLY: no flash write",false);
        assert_eq!((p.step,p.percent),(5,None));
        assert_eq!(write_percent("Writing at 0x00012000... ( 0 %)"),Some(0));
        assert_eq!(write_percent("Writing at 0x00012000... (100 %)"),Some(100));
        assert_eq!(write_percent("Writing at 0x00012000... (? %)"),None);
        assert_eq!(write_percent("Writing at 0x00012000... (-1 %)"),None);
        assert_eq!(write_percent("Erasing 50%"),None);
    }
    #[test]fn board_identity_and_mismatch(){
        assert_eq!(board_for_version("10.15C"),Some(BOARD_C));
        assert_eq!(board_for_version("10.15C-R"),Some(BOARD_R));
        assert_eq!(board_for_version("10.16A"),Some(BOARD_C));assert_eq!(board_for_version("10.16A-R"),Some(BOARD_R));
        assert_eq!(board_for_version("10.16B"),Some(BOARD_C));assert_eq!(board_for_version("10.16B-R"),Some(BOARD_R));
        assert_eq!(board_for_version("10.14A1"),Some(BOARD_C));
        assert_eq!(board_for_version("10.15C-X"),None);
        assert_eq!(package_board("BOARD=JC4827W543R\n", "10.15C-R").unwrap(),BOARD_R);
        assert!(package_board("BOARD=JC4827W543C\n","10.15C-R").is_err());
        assert!(package_board("BOARD=JC4827W543R\nBOARD=JC4827W543R\n","10.15C-R").is_err());
        assert!(require_matching_board("10.15B",BOARD_C,BOARD_R).is_err());
        assert!(require_matching_board("10.15C-R",BOARD_R,BOARD_C).is_err());
        assert!(require_matching_board("10.15C-R",BOARD_R,BOARD_R).is_ok());
    }
    #[test]fn identity_and_version(){
        assert_eq!(normalize("02:a1:b2:c3:d4:e5").as_deref(),Some("02A1B2C3D4E5"));
        assert!(normalize("FFFFFFFFFFFF").is_none());assert!(normalize("02-A1:B2:C3:D4:E5").is_none());
        assert!(hid::valid_com("COM11"));for p in ["COM0","COM-3","COM7&","COM01","\\\\.\\COM7"]{assert!(!hid::valid_com(p))}
        assert_eq!(version("VERSION=10.14C\r\nEMOJIPAD_SUCCESS\r\n").unwrap(),"10.14C");
        assert!(version("VERSION=10.12\n").is_err());assert!(version("VERSION=10.14B\nVERSION=10.14C").is_err());
        assert!(!marker("not EMOJIPAD_SUCCESS"));assert!(marker("EMOJIPAD_SUCCESS\r\n"));
    }
}
