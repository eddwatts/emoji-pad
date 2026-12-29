// Exact Stage 10.15 feature collection + registered Mini-IPMI hardware CDC.
// No firmware update, no generic COM writes, no power/reset commands.
use crate::{protocol::{self,Lines},runtime::{self,Config,Shared}};
use std::{collections::{BTreeMap,BTreeSet},ffi::c_void,io,mem,ptr,sync::Arc,time::{Duration,Instant,SystemTime,UNIX_EPOCH}};
type Raw=*mut c_void;
#[repr(C)]
#[derive(Clone,Copy,Default)]
struct Guid{a:u32,b:u16,c:u16,d:[u8;8]}
const COM:Guid=Guid{a:0x86e0d1e0,b:0x8089,c:0x11d0,d:[0x9c,0xe4,0x08,0x00,0x3e,0x30,0x1f,0x73]};
const PORTS:Guid=Guid{a:0x4d36e978,b:0xe325,c:0x11ce,d:[0xbf,0xc1,0x08,0x00,0x2b,0xe1,0x03,0x18]};
#[repr(C)]
#[derive(Default)]
struct Interface{size:u32,guid:Guid,flags:u32,reserved:usize}
#[repr(C)]
#[derive(Default)]
struct Dev{size:u32,guid:Guid,inst:u32,reserved:usize}
#[repr(C)]
struct Attr{size:u32,vid:u16,pid:u16,version:u16}
#[repr(C)]
struct Caps{usage:u16,page:u16,input:u16,output:u16,feature:u16,rest:[u16;27]}
#[repr(C)]
struct Dcb{length:u32,baud:u32,flags:u32,reserved:u16,xon_lim:u16,xoff_lim:u16,byte_size:u8,parity:u8,stop_bits:u8,xon:i8,xoff:i8,error:i8,eof:i8,event:i8,reserved1:u16}
#[repr(C)]
struct Timeouts{interval:u32,read_mult:u32,read_const:u32,write_mult:u32,write_const:u32}
#[link(name="kernel32")]
extern "system"{
    fn CreateFileW(path:*const u16,access:u32,share:u32,security:Raw,disposition:u32,flags:u32,template:Raw)->Raw;
    fn CloseHandle(h:Raw)->i32;
    fn GetCommState(h:Raw,dcb:*mut Dcb)->i32;
    fn SetCommState(h:Raw,dcb:*const Dcb)->i32;
    fn SetCommTimeouts(h:Raw,timeouts:*const Timeouts)->i32;
    fn ReadFile(h:Raw,buf:*mut u8,len:u32,read:*mut u32,overlapped:Raw)->i32;
    fn WriteFile(h:Raw,buf:*const u8,len:u32,written:*mut u32,overlapped:Raw)->i32;
}
#[link(name="setupapi")]
extern "system"{
    fn SetupDiGetClassDevsW(guid:*const Guid,enumerator:Raw,hwnd:Raw,flags:u32)->Raw;
    fn SetupDiEnumDeviceInterfaces(set:Raw,dev:Raw,guid:*const Guid,index:u32,data:*mut Interface)->i32;
    fn SetupDiGetDeviceInterfaceDetailW(set:Raw,data:*mut Interface,detail:Raw,size:u32,needed:*mut u32,dev:*mut Dev)->i32;
    fn SetupDiEnumDeviceInfo(set:Raw,index:u32,dev:*mut Dev)->i32;
    fn SetupDiDestroyDeviceInfoList(set:Raw)->i32;
    fn SetupDiOpenDevRegKey(set:Raw,dev:*mut Dev,scope:u32,profile:u32,kind:u32,access:u32)->Raw;
}
#[link(name="cfgmgr32")]
extern "system"{
    fn CM_Register_Notification(filter:*const NotifyFilter,context:Raw,callback:unsafe extern "system" fn(Raw,Raw,u32,Raw,u32)->u32,out:*mut Raw)->u32;
    fn CM_Unregister_Notification(handle:Raw)->u32;
    fn CM_Get_Parent(parent:*mut u32,child:u32,flags:u32)->u32;
    fn CM_Get_Device_ID_Size(len:*mut u32,dev:u32,flags:u32)->u32;
    fn CM_Get_Device_IDW(dev:u32,buf:*mut u16,len:u32,flags:u32)->u32;
}
#[link(name="hid")]
extern "system"{
    fn HidD_GetHidGuid(guid:*mut Guid);
    fn HidD_GetAttributes(h:Raw,attrs:*mut Attr)->u8;
    fn HidD_GetPreparsedData(h:Raw,data:*mut Raw)->u8;
    fn HidD_FreePreparsedData(data:Raw)->u8;
    fn HidP_GetCaps(data:Raw,caps:*mut Caps)->i32;
    fn HidD_GetFeature(h:Raw,data:*mut u8,len:u32)->u8;
    fn HidD_SetFeature(h:Raw,data:*const u8,len:u32)->u8;
}
#[link(name="advapi32")]
extern "system"{
    fn RegOpenKeyExW(key:Raw,sub:*const u16,options:u32,access:u32,out:*mut Raw)->i32;
    fn RegCreateKeyExW(key:Raw,sub:*const u16,reserved:u32,class:*mut u16,options:u32,access:u32,security:Raw,out:*mut Raw,disposition:*mut u32)->i32;
    fn RegQueryValueExW(key:Raw,name:*const u16,reserved:Raw,kind:*mut u32,data:*mut u8,len:*mut u32)->i32;
    fn RegSetValueExW(key:Raw,name:*const u16,reserved:u32,kind:u32,data:*const u8,len:u32)->i32;
    fn RegCloseKey(key:Raw)->i32;
}
// SDK CM_NOTIFY_FILTER: 4 DWORD header and union containing
// WCHAR InstanceId[MAX_DEVICE_ID_LEN (200)] or HANDLE or GUID.
#[repr(C)]union NotifyData{class:Guid,alignment:[usize;50]}
#[repr(C)]struct NotifyFilter{size:u32,flags:u32,kind:u32,reserved:u32,data:NotifyData}
unsafe extern "system" fn notification(_:Raw,_:Raw,action:u32,_:Raw,_:u32)->u32{
    if action==0||action==1{runtime::usb_changed();} // interface arrival/removal
    0
}
struct Notification(Raw);
impl Notification{
    fn register(guid:Guid)->Option<Self>{
        let mut filter=NotifyFilter{size:mem::size_of::<NotifyFilter>() as u32,flags:0,kind:0,reserved:0,data:NotifyData{alignment:[0;50]}};
        filter.data.class=guid;
        let mut h=ptr::null_mut();
        if unsafe{CM_Register_Notification(&filter,ptr::null_mut(),notification,&mut h)}==0&&!h.is_null(){Some(Self(h))}else{None}
    }
}
impl Drop for Notification{fn drop(&mut self){unsafe{CM_Unregister_Notification(self.0);}}}
pub struct Notifications{hid:Option<Notification>,com:Option<Notification>}
impl Notifications{
    pub fn new(hid:bool,com:bool)->Self{
        let mut guid=Guid::default();unsafe{HidD_GetHidGuid(&mut guid);}
        let r=Self{hid:if hid{Notification::register(guid)}else{None},com:if com{Notification::register(COM)}else{None}};
        if hid{runtime::log(if r.hid.is_some(){"HID notifications active; periodic discovery fallback 30s"}else{"HID notifications unavailable; discovery fallback 4s"});}
        if com{runtime::log(if r.com.is_some()&&r.hid.is_some(){"COM notifications active; periodic discovery fallback 30s"}else{"COM notifications unavailable; discovery fallback 4s"});}
        r
    }
    pub fn hid_active(&self)->bool{self.hid.is_some()}
    pub fn com_active(&self)->bool{self.com.is_some()&&self.hid.is_some()}
}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
fn decoded(s:&[u16])->String{String::from_utf16_lossy(&s[..s.iter().position(|&c|c==0).unwrap_or(s.len())])}
fn err()->String{io::Error::last_os_error().to_string()}
fn good(h:Raw)->bool{!h.is_null()&&h as isize != -1}
struct Handle(Raw);
impl Drop for Handle{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
struct Set(Raw);
impl Drop for Set{fn drop(&mut self){unsafe{SetupDiDestroyDeviceInfoList(self.0);}}}
struct Key(Raw);
impl Drop for Key{fn drop(&mut self){unsafe{RegCloseKey(self.0);}}}
fn open(path:&str,access:u32,share:u32)->Result<Handle,String>{
    let h=unsafe{CreateFileW(wide(path).as_ptr(),access,share,ptr::null_mut(),3,0,ptr::null_mut())};
    if good(h){Ok(Handle(h))}else{Err(err())}
}
fn interfaces(guid:&Guid)->Result<(Set,Vec<(String,Dev)>),String>{
    let set=unsafe{SetupDiGetClassDevsW(guid,ptr::null_mut(),ptr::null_mut(),0x12)};
    if !good(set){return Err(err());}
    let set=Set(set);let mut out=Vec::new();
    for index in 0..4096{
        let mut data=Interface{size:mem::size_of::<Interface>() as u32,..Default::default()};
        if unsafe{SetupDiEnumDeviceInterfaces(set.0,ptr::null_mut(),guid,index,&mut data)}==0{
            if io::Error::last_os_error().raw_os_error()==Some(259){break;}return Err(err());
        }
        let mut needed=0;
        unsafe{SetupDiGetDeviceInterfaceDetailW(set.0,&mut data,ptr::null_mut(),0,&mut needed,ptr::null_mut());}
        if !(8..=65536).contains(&needed){continue;}
        let mut detail=vec![0u64;(needed as usize+7)/8];detail[0]=8;
        let mut dev=Dev{size:mem::size_of::<Dev>() as u32,..Default::default()};
        if unsafe{SetupDiGetDeviceInterfaceDetailW(set.0,&mut data,detail.as_mut_ptr().cast(),needed,&mut needed,&mut dev)}==0{continue;}
        let path=decoded(unsafe{std::slice::from_raw_parts(detail.as_ptr().cast::<u16>().add(2),detail.len()*4-2)});
        out.push((path,dev));
    }
    Ok((set,out))
}
fn parent_serial(mut inst:u32)->Option<String>{
    for _ in 0..16{
        let mut len=0;
        if unsafe{CM_Get_Device_ID_Size(&mut len,inst,0)}!=0||len==0||len>4096{return None;}
        let mut buf=vec![0u16;len as usize+1];
        if unsafe{CM_Get_Device_IDW(inst,buf.as_mut_ptr(),len+1,0)}!=0{return None;}
        if let Some(s)=protocol::physical_serial(&decoded(&buf)){return Some(s);}
        let mut parent=0;
        if unsafe{CM_Get_Parent(&mut parent,inst,0)}!=0||parent==inst{return None;}inst=parent;
    }None
}
fn caps(path:&str)->Option<Caps>{
    let h=open(path,0,3).ok()?;
    let mut attr=Attr{size:mem::size_of::<Attr>() as u32,vid:0,pid:0,version:0};
    let mut pp=ptr::null_mut();
    if unsafe{HidD_GetAttributes(h.0,&mut attr)}==0||attr.vid!=0x303a||unsafe{HidD_GetPreparsedData(h.0,&mut pp)}==0{return None;}
    let mut c:Caps=unsafe{mem::zeroed()};
    let status=unsafe{HidP_GetCaps(pp,&mut c)};
    unsafe{HidD_FreePreparsedData(pp);}
    (status==0x00110000).then_some(c)
}
fn hid_scan()->Result<(Vec<String>,BTreeSet<String>),String>{
    let mut guid=Guid::default();unsafe{HidD_GetHidGuid(&mut guid);}
    let (_set,items)=interfaces(&guid)?;
    let mut paths=Vec::new();let mut pads=BTreeSet::new();
    for (path,dev) in items{
        if !path.to_ascii_lowercase().contains("vid_303a"){continue;}
        let Some(c)=caps(&path) else {continue;};
        let telemetry=c.page==0xff00&&c.usage==0x51&&c.feature==17;
        if telemetry || (c.page==0xff00&&c.usage==1&&c.input==64&&c.output==64&&c.feature==64){
            if let Some(s)=parent_serial(dev.inst){pads.insert(s);}
        }
        if telemetry&&c.input==0&&c.output==0{paths.push(path);}
    }Ok((paths,pads))
}
fn verified_hid(path:&str)->Result<(Handle,bool,bool),String>{
    let h=open(path,0xc0000000,3)?;let mut cap=[0u8;17];cap[0]=0x21;
    if unsafe{HidD_GetFeature(h.0,cap.as_mut_ptr(),17)}!=0&&protocol::capability(&cap){Ok((h,protocol::identity_capability(&cap),protocol::extended_capability(&cap)))}
    else{Err("HID feature signature missing".into())}
}
fn reg_string(key:Raw,name:&str)->Result<Option<String>,String>{
    let(mut kind,mut bytes)=(0,0);let w=wide(name);
    let r=unsafe{RegQueryValueExW(key,w.as_ptr(),ptr::null_mut(),&mut kind,ptr::null_mut(),&mut bytes)};
    if r==2{return Ok(None);}
    if r!=0||kind!=1||bytes<2||bytes>8192||bytes%2!=0{return Err(format!("Registry read {name}: {r} or invalid type/size"));}
    let mut buf=vec![0u16;bytes as usize/2];
    let r=unsafe{RegQueryValueExW(key,w.as_ptr(),ptr::null_mut(),&mut kind,buf.as_mut_ptr().cast(),&mut bytes)};
    if r!=0||kind!=1{return Err(format!("Registry read {name}: {r}"));}
    Ok(Some(decoded(&buf)))
}
fn candidate(set:Raw,dev:&mut Dev,out:&mut BTreeMap<String,String>)->Result<(),String>{
    let Some(s)=parent_serial(dev.inst)else{return Ok(());};
    let k=unsafe{SetupDiOpenDevRegKey(set,dev,1,0,1,0x20019)};
    if !good(k){return Ok(());}let k=Key(k);
    if let Ok(Some(p))=reg_string(k.0,"PortName"){
        let p=p.trim().to_ascii_uppercase();
        if p.strip_prefix("COM").is_some_and(|n| !n.is_empty()&&n.bytes().all(|b|b.is_ascii_digit())&&n.parse::<u32>().is_ok_and(|n|n>0)){
            if out.get(&p).is_some_and(|prior|prior!=&s){return Err(format!("Conflicting USB identities for {p}; refusing COM discovery"));}
            out.insert(p,s);
        }
    }
    Ok(())
}
fn com_scan()->Result<BTreeMap<String,String>,String>{
    let mut out=BTreeMap::new();
    if let Ok((set,mut items))=interfaces(&COM){for (_,d) in &mut items{candidate(set.0,d,&mut out)?;}}
    let raw=unsafe{SetupDiGetClassDevsW(&PORTS,ptr::null_mut(),ptr::null_mut(),2)};
    if !good(raw){if out.is_empty(){return Err(err());}return Ok(out);}
    let set=Set(raw);
    for i in 0..4096{
        let mut dev=Dev{size:mem::size_of::<Dev>() as u32,..Default::default()};
        if unsafe{SetupDiEnumDeviceInfo(set.0,i,&mut dev)}==0{break;}
        candidate(set.0,&mut dev,&mut out)?;
    }Ok(out)
}
const REG:&str=r"SOFTWARE\EmojiPadSensorService\MiniIPMI";
fn hklm()->Raw{0x80000002u32 as i32 as isize as Raw}
fn registration()->Result<Option<String>,String>{
    let mut key=ptr::null_mut();
    let r=unsafe{RegOpenKeyExW(hklm(),wide(REG).as_ptr(),0,0x20119,&mut key)};
    if r==2{return Ok(None);}
    if r!=0{return Err(format!("Mini-IPMI registration open failed: {r}"));}
    let key=Key(key);
    match reg_string(key.0,"UsbSerialNumber")? {
        Some(s)=>protocol::normalize_serial(&s).map(Some).ok_or_else(||"Invalid registered USB serial; refusing COM access".into()),
        None=>Ok(None)
    }
}
fn register(s:&str)->Result<(),String>{
    let mut key=ptr::null_mut();
    let r=unsafe{RegCreateKeyExW(hklm(),wide(REG).as_ptr(),0,ptr::null_mut(),0,0x102,ptr::null_mut(),&mut key,ptr::null_mut())};
    if r!=0{return Err(format!("Mini-IPMI registration create failed: {r}"));}
    let key=Key(key);let value=wide(s);
    let r=unsafe{RegSetValueExW(key.0,wide("UsbSerialNumber").as_ptr(),0,1,value.as_ptr().cast(),(value.len()*2) as u32)};
    if r!=0{return Err(format!("Mini-IPMI registration write failed: {r}"));}Ok(())
}
// Published only by the running service, from its loaded configuration.
pub fn publish_rom_policy(safe:bool)->Result<(),String>{
    // Share the ABI-correct FILETIME declaration in win.rs; do not declare
    // GetProcessTimes a second time with an incompatible *mut u64 signature.
    let created=crate::win::process_creation_ticks()
        .ok_or_else(|| "Unable to publish runtime ROM policy".to_string())?;
    let mut key=ptr::null_mut();
    let r=unsafe{RegCreateKeyExW(hklm(),wide(r"SOFTWARE\EmojiPadSensorService\Runtime").as_ptr(),0,ptr::null_mut(),0,0x102,ptr::null_mut(),&mut key,ptr::null_mut())};
    if r!=0{return Err(format!("Runtime policy registry create failed: {r}"))}
    let key=Key(key);
    let value=wide(&if safe{format!("{}:{created}",std::process::id())}else{"disabled".into()});
    let r=unsafe{RegSetValueExW(key.0,wide("NoUnknownComProbe").as_ptr(),0,1,value.as_ptr().cast(),(value.len()*2) as u32)};
    if r!=0{return Err(format!("Runtime policy write failed: {r}"))}Ok(())
}
pub fn list_devices()->Result<(),String>{
    let(paths,pads)=hid_scan()?;let reg=registration()?;
    println!("Registered Mini-IPMI: {:?}",reg);
    for p in paths {println!("EmojiPad HID candidate (metadata only): {p}");}
    for (p,s) in com_scan()?{println!("{p}: {s} {}",if pads.contains(&s){"excluded EmojiPad"}else if reg.as_ref()==Some(&s){"registered Mini-IPMI candidate"}else{"unregistered; not opened"});}
    Ok(())
}
fn serial_open(port:&str)->Result<Handle,String>{
    let h=open(&format!(r"\\.\{port}"),0xc0000000,0)?;
    let mut d:Dcb=unsafe{mem::zeroed()};d.length=mem::size_of::<Dcb>() as u32;
    if unsafe{GetCommState(h.0,&mut d)}==0{return Err(err());}
    d.baud=115200;d.flags=1|0x10;d.byte_size=8;d.parity=0;d.stop_bits=0; // binary, DTR enabled, RTS disabled
    if unsafe{SetCommState(h.0,&d)}==0{return Err(err());}
    let t=Timeouts{interval:u32::MAX,read_mult:0,read_const:0,write_mult:0,write_const:700};
    if unsafe{SetCommTimeouts(h.0,&t)}==0{return Err(err());}
    Ok(h)
}
fn read(h:&Handle,buf:&mut[u8])->Result<usize,String>{
    let mut n=0;
    if unsafe{ReadFile(h.0,buf.as_mut_ptr(),buf.len() as u32,&mut n,ptr::null_mut())}==0{return Err(err());}
    Ok(n as usize)
}
fn write(h:&Handle,s:&str)->Result<(),String>{
    let mut n=0;
    if unsafe{WriteFile(h.0,s.as_ptr(),s.len() as u32,&mut n,ptr::null_mut())}==0||n as usize!=s.len(){return Err(err());}
    Ok(())
}
// A single worker distributes the same snapshot to a bounded set of
// independently verified endpoints. No extra sensor queries or USB workers.
const MAX_HID_DISPLAYS:usize=8;
struct HidDisplay{
    path:String,h:Handle,identity_supported:bool,extra_supported:bool,
    next_host:Instant,next_clock:Instant,host_retry:Instant,
    last_names:Option<[protocol::Identity;2]>,next_names:Instant,retry_names:Instant,
}
impl HidDisplay{
    fn send(&mut self,packet:&[u8;17],names:Option<[protocol::Identity;2]>,cables:Option<protocol::CableReadings>,seq:u8)->bool{
        if unsafe{HidD_SetFeature(self.h.0,packet.as_ptr(),17)}==0{return false;}
        if self.identity_supported{
            if let Some(names)=names{
                let now=Instant::now();
                if now>=self.retry_names&&(self.last_names!=Some(names)||now>=self.next_names){
                    let mut ok=true;
                    'send_names:for (slot,name) in names.into_iter().enumerate(){
                        for p in name.packets(slot as u8){
                            if unsafe{HidD_SetFeature(self.h.0,p.as_ptr(),17)}==0{ok=false;break 'send_names;}
                        }
                    }
                    if ok{self.last_names=Some(names);self.next_names=now+Duration::from_secs(60);}
                    else{
                        // Optional names failing must never suppress valid numeric telemetry.
                        self.retry_names=now+Duration::from_secs(10);
                        runtime::log("EmojiPad optional HID identity write failed; retry in 10s");
                    }
                }
            }
        }
        if self.extra_supported {
            // Optional packets must never break six core readings. The service
            // only uses this path if firmware advertises X/1 in GetFeature.
            let x=protocol::cables_packet(cables,seq);
            let _=unsafe{HidD_SetFeature(self.h.0,x.as_ptr(),17)};
            let now=Instant::now();
            if now>=self.host_retry && now>=self.next_host {
                let mut good=true;
                for p in protocol::host_packets(&protocol::hostname()){
                    if unsafe{HidD_SetFeature(self.h.0,p.as_ptr(),17)}==0 {good=false;break;}
                }
                if good{self.next_host=now+Duration::from_secs(60);}
                else{self.host_retry=now+Duration::from_secs(10);}
            }
            if now>=self.next_clock {
                if let Ok(delta)=SystemTime::now().duration_since(UNIX_EPOCH){
                    let ms=delta.as_millis().min(u128::from(u64::MAX)) as u64;
                    let p=protocol::utc_packet(ms);
                    if unsafe{HidD_SetFeature(self.h.0,p.as_ptr(),17)}!=0 {
                        self.next_clock=now+Duration::from_secs(60);
                    }else{self.next_clock=now+Duration::from_secs(10);}
                }
            }
        }
        true
    }
}
pub fn hid_worker(config:Config,shared:Arc<Shared>,notified:bool){
    let mut seq=0u8;
    let mut connected:Vec<HidDisplay>=Vec::new();
    let mut next_scan=Instant::now();let mut gen=runtime::generation();
    let mut scanned_token=runtime::usb_token();let mut last_sent_sequence=0u64;let mut force_send=true;
    while !runtime::stopping(){
        let wake_token=runtime::hid_token();
        let token=runtime::usb_token();
        if gen!=runtime::generation(){connected.clear();gen=runtime::generation();next_scan=Instant::now();force_send=true;}
        if runtime::suspended(){connected.clear();shared.set_hid(false);runtime::hid_pause(wake_token,config.interval);continue;}
        if token!=scanned_token||Instant::now()>=next_scan {
            let topology_changed=token!=scanned_token;
            let mut retry=true;
            if let Ok((paths,_))=hid_scan(){
                connected.retain(|d|{
                    let present=paths.contains(&d.path);
                    if !present{runtime::log("EmojiPad disconnected");}
                    present
                });
                let mut pending=false;
                for p in paths {
                    if connected.len()>=MAX_HID_DISPLAYS{break;}
                    if connected.iter().any(|d|d.path==p){continue;}
                    if let Ok((h,identity_supported,extra_supported))=verified_hid(&p){
                        let now=Instant::now();
                        runtime::log(&format!("EmojiPad HID verified (identity={identity_supported}): {p}"));
                        connected.push(HidDisplay{path:p,h,identity_supported,extra_supported,
                            last_names:None,next_names:now,retry_names:now,
                            next_host:now,next_clock:now,host_retry:now});
                        force_send=true;
                    }else{pending=true;}
                }
                // Notification can arrive before the driver becomes ready.
                retry=pending||topology_changed;
            }
            scanned_token=token;
            next_scan=Instant::now()+Duration::from_secs(if notified&&!retry{30}else{4});
        }
        shared.set_hid(!connected.is_empty());
        let sample_sequence=shared.latest_sequence();
        if !connected.is_empty() && (force_send || sample_sequence!=last_sent_sequence){
            if let Some(s)=shared.latest(){
                last_sent_sequence=sample_sequence;
                force_send=false;
                let packet=protocol::hid_packet(&s,seq);seq=seq.wrapping_add(1);
                let cables=shared.cables();
                let names=connected.iter().any(|d|d.identity_supported).then(||protocol::identities(&s));
                let before=connected.len();
                connected.retain_mut(|d|d.send(&packet,names,cables,seq));
                if before!=connected.len(){
                    runtime::log("EmojiPad HID write failed; reconnecting affected display");
                    shared.set_hid(!connected.is_empty());next_scan=Instant::now()+config.interval;
                }
            }
        }
        // One wake per completed sample; the discovery timer remains separate.
        runtime::hid_pause(wake_token,next_scan.saturating_duration_since(Instant::now()));
    }
    shared.set_hid(false);
}
pub fn serial_worker(config:Config,shared:Arc<Shared>,notified:bool){
    let mut rejected:BTreeMap<String,Instant>=BTreeMap::new();
    let mut last_error=String::new();
    let mut absent:Option<(Option<String>,u64,u32,Instant)>=None;let mut last_scan_token=None;
    while !runtime::stopping(){
        let token=runtime::usb_token();
        // Registry errors fail closed. No opportunistic scanning on unknown identities.
        if runtime::suspended(){absent=None;runtime::usb_pause(token,config.interval);continue;}
        let result=(||->Result<(),String>{
            let registered=registration()?;
            if registered.is_none()&&!config.enroll{return Err("No registered PC Control device; unknown COM ports will not be opened".into());}
            // Cheap registry check retained every 4s to notice a new enrolment
            // or changed registration. Do not re-enumerate an absent device
            // until arrival, resume, or a bounded fallback scan.
            if absent.as_ref().is_some_and(|(r,t,g,until)|*r==registered&&*t==token&&*g==runtime::generation()&&Instant::now()<*until){return Ok(());}
            absent=None;
            let topology_changed=last_scan_token!=Some(token);last_scan_token=Some(token);
            let (_,pads)=hid_scan()?;let ports=com_scan()?;
            let mut found=false;
            for (port,serial) in ports{
                if runtime::stopping(){break;}
                if pads.contains(&serial)||registered.as_ref().is_some_and(|s|s!=&serial)||rejected.get(&serial).is_some_and(|t|*t>Instant::now()){continue;}
                found=true;
                // A known port can disappear between enumeration and opening.
                // Every open remains receive-only until a valid fresh HELLO.
                let h=match serial_open(&port){Ok(h)=>h,Err(e) if registered.is_some()=>return Err(format!("{port} open: {e}")),Err(_)=>continue};
                let gen=runtime::generation();let deadline=Instant::now()+Duration::from_secs(6);
                let mut lines=Lines::default();let mut buf=[0u8;2048];let mut verified=false;
                while Instant::now()<deadline&&!runtime::stopping()&&gen==runtime::generation(){
                    let n=read(&h,&mut buf)?;
                    if lines.push(&buf[..n]){verified=true;break;}
                    runtime::pause(Duration::from_millis(40));
                }
                if !verified{rejected.insert(serial,Instant::now()+Duration::from_secs(if registered.is_some(){4}else{600}));continue;}
                if registered.is_none(){register(&serial)?;}
                runtime::log(&format!("Mini-IPMI verified: {port}, USB serial {serial}"));
                shared.set_serial(true);
                let mut last_cpu=String::new();let mut last_gpu=String::new();let mut next_names=Instant::now()+Duration::from_secs(60);
                let mut cable_lines=protocol::CableLines::default();
                while !runtime::stopping()&&gen==runtime::generation(){
                    let n=read(&h,&mut buf)?;
                    if lines.push(&buf[..n])||Instant::now()>=next_names{last_cpu.clear();last_gpu.clear();next_names=Instant::now()+Duration::from_secs(60);}
                    if let Some(reading)=cable_lines.push(&buf[..n]){shared.set_cables(Some(reading));}
                    if let Some(s)=shared.latest(){
                        if protocol::hardware_reading(&s){
                            let cpu=protocol::safe_name(&s.cpu_name);let gpu=protocol::safe_name(&s.gpu_name);
                            if !cpu.is_empty()&&cpu!=last_cpu{write(&h,&format!("NAME_CPU={cpu}\n"))?;last_cpu=cpu;}
                            if !gpu.is_empty()&&gpu!=last_gpu{write(&h,&format!("NAME_GPU={gpu}\n"))?;last_gpu=gpu;}
                            write(&h,&protocol::scarab(&s))?;
                            // Read-only request, only after a verified Mini IPMI HELLO.
                            // The request never influences thermal protection.
                            write(&h,"THERMAL_DATA?\n")?;
                        }
                    }
                    runtime::pause(config.interval);
                }
                break; // re-enumerate and re-verify after sleep/reconnect
            }
            if !found&&notified&&!topology_changed{
                // If an eligible port is physically present but in a HELLO
                // cooldown, keep the short retry rather than hiding it.
                if rejected.is_empty(){absent=Some((registered,token,runtime::generation(),Instant::now()+Duration::from_secs(30)));}
            }
            Ok(())
        })();
        shared.set_serial(false);shared.set_cables(None);
        match result{Err(e) if e!=last_error=>{runtime::log(&format!("Mini-IPMI: {e}"));last_error=e;},Ok(())=>last_error.clear(),_=>{}}
        rejected.retain(|_,t|*t>Instant::now());
        runtime::usb_pause(token,Duration::from_secs(4));
    }
}

#[cfg(test)]mod notification_tests{
    use super::*;
    #[test]fn filter_abi(){assert_eq!(mem::size_of::<NotifyFilter>(),416);assert_eq!(mem::offset_of!(NotifyFilter,data),16);}
}
