use crate::{math::{rate,Stats}, sensor::{CpuSensor,Mode}, nvml::{Nvml,Device}};
use std::{collections::{BTreeMap, HashMap}, ffi::c_void, io, mem, ptr, slice, thread, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
type Handle = *mut c_void;
// Win32 SDK values. Selecting only EXECUTION_SPEED leaves timer-resolution
// handling, memory/I/O priority and CPU affinity unchanged.
const NORMAL_PRIORITY_CLASS:u32=0x0000_0020;
const BELOW_NORMAL_PRIORITY_CLASS:u32=0x0000_4000;
const PROCESS_POWER_THROTTLING:i32=4; // PROCESS_INFORMATION_CLASS::ProcessPowerThrottling
const PROCESS_POWER_THROTTLING_CURRENT_VERSION:u32=1;
const PROCESS_POWER_THROTTLING_EXECUTION_SPEED:u32=1;
#[repr(C)]
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct ProcessPowerThrottlingState {
    version:u32,
    control_mask:u32,
    state_mask:u32,
}
const _:()=assert!(mem::size_of::<ProcessPowerThrottlingState>()==12);
fn efficiency_policy(enabled:bool)->(u32,ProcessPowerThrottlingState){
    let mask=if enabled{PROCESS_POWER_THROTTLING_EXECUTION_SPEED}else{0};
    let priority=if enabled{BELOW_NORMAL_PRIORITY_CLASS}else{NORMAL_PRIORITY_CLASS};
    (priority,ProcessPowerThrottlingState{
        version:PROCESS_POWER_THROTTLING_CURRENT_VERSION,control_mask:mask,state_mask:mask,
    })
}


#[repr(C)]
#[derive(Default, Clone, Copy)]
struct FileTime { low: u32, high: u32 }
impl FileTime { fn ticks(self) -> u64 { (u64::from(self.high) << 32) | u64::from(self.low) } }
#[repr(C)]
#[derive(Default)]
struct MemoryStatus {
    length: u32, load: u32, total: u64, available: u64,
    total_page: u64, available_page: u64, total_virtual: u64, available_virtual: u64, extended_virtual: u64,
}
#[repr(C)]
#[derive(Default)]
struct ProcessMemory {
    cb: u32, faults: u32, peak_ws: usize, ws: usize,
    peak_paged: usize, paged: usize, peak_nonpaged: usize, nonpaged: usize,
    pagefile: usize, peak_pagefile: usize, private: usize,
}
#[link(name="kernel32")]
extern "system" {
    fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
    fn GetCurrentProcess() -> Handle;
    fn SetPriorityClass(process:Handle,priority:u32)->i32;
    fn GetPriorityClass(process:Handle)->u32;
    fn SetProcessInformation(process:Handle,class:i32,information:*mut c_void,size:u32)->i32;
    fn GetProcessTimes(h: Handle, creation: *mut FileTime, exit: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn K32GetProcessMemoryInfo(h: Handle, counters: *mut ProcessMemory, bytes: u32) -> i32;
}
// Applied once per service/console start, never to diagnostic probes or any
// other process. The two requests are independent and intentionally nonfatal.
// An unsupported power-throttling class must not disable telemetry.
pub(crate) fn configure_efficiency(enabled:bool){
    let (priority,mut power)=efficiency_policy(enabled);
    let process=unsafe{GetCurrentProcess()};
    let desired=if enabled{"BelowNormal"}else{"Normal"};
    if unsafe{SetPriorityClass(process,priority)}==0{
        let err=io::Error::last_os_error();
        crate::runtime::log(&format!("scheduler: priority {desired} request failed: {err}; continuing"));
    }else{
        crate::runtime::log(&format!("scheduler: priority {desired} requested; actual=0x{:08X}",unsafe{GetPriorityClass(process)}));
    }
    // Both masks zero return control to Windows rather than forcing HighQoS.
    let policy=if enabled{"EcoQoS"}else{"system-managed power policy"};
    if unsafe{SetProcessInformation(process,PROCESS_POWER_THROTTLING,
        (&mut power as *mut ProcessPowerThrottlingState).cast(),mem::size_of::<ProcessPowerThrottlingState>() as u32)}==0{
        let err=io::Error::last_os_error();
        crate::runtime::log(&format!("scheduler: {policy} request unavailable: {err}; continuing"));
    }else{
        crate::runtime::log(&format!("scheduler: {policy} request accepted; CPU affinity Windows-managed"));
    }
}
#[cfg(test)]
mod efficiency_tests{
    use super::*;
    #[test]
    fn policy_uses_only_execution_speed(){
        let (priority,state)=efficiency_policy(true);
        assert_eq!(priority,0x4000);
        assert_eq!(state,ProcessPowerThrottlingState{version:1,control_mask:1,state_mask:1});
        assert_eq!(mem::size_of::<ProcessPowerThrottlingState>(),12);
        assert_eq!(mem::align_of::<ProcessPowerThrottlingState>(),4);
    }
    #[test]
    fn opt_out_returns_to_normal_and_system_managed(){
        let (priority,state)=efficiency_policy(false);
        assert_eq!(priority,0x20);
        assert_eq!(state,ProcessPowerThrottlingState{version:1,control_mask:0,state_mask:0});
    }
}
fn system_times() -> Option<(u64,u64)> {
    let (mut i,mut k,mut u) = (FileTime::default(),FileTime::default(),FileTime::default());
    (unsafe{GetSystemTimes(&mut i,&mut k,&mut u)} != 0).then(||(i.ticks(),k.ticks()+u.ticks()))
}
fn process_time() -> Option<u64> {
    let (mut c,mut e,mut k,mut u) = (FileTime::default(),FileTime::default(),FileTime::default(),FileTime::default());
    (unsafe{GetProcessTimes(GetCurrentProcess(),&mut c,&mut e,&mut k,&mut u)} != 0).then(|| k.ticks()+u.ticks())
}
// Return the process creation FILETIME using the same Win32 declaration used
// for CPU accounting. This is an uptime-independent token for the ROM policy.
pub(crate) fn process_creation_ticks() -> Option<u64> {
    let (mut c,mut e,mut k,mut u) = (FileTime::default(),FileTime::default(),FileTime::default(),FileTime::default());
    (unsafe{GetProcessTimes(GetCurrentProcess(),&mut c,&mut e,&mut k,&mut u)} != 0).then(|| c.ticks())
}
fn memory() -> Option<(u64,u64)> {
    let mut m = MemoryStatus {length: mem::size_of::<MemoryStatus>() as u32,..Default::default()};
    (unsafe{GlobalMemoryStatusEx(&mut m)} != 0 && m.total > 0 && m.available <= m.total).then(||(m.total-m.available,m.total))
}
fn process_memory() -> Option<(u64,u64)> {
    let mut m = ProcessMemory {cb:mem::size_of::<ProcessMemory>() as u32,..Default::default()};
    (unsafe{K32GetProcessMemoryInfo(GetCurrentProcess(),&mut m,mem::size_of::<ProcessMemory>() as u32)} != 0)
        .then(||(m.ws as u64,m.private as u64))
}
// __cpuid was unsafe on the supported older Rust toolchain.
#[allow(unused_unsafe)]
fn cpu_identity() -> (String,String,u32,bool) {
    use std::arch::x86_64::__cpuid;
    let (zero,one,ext) = unsafe{(__cpuid(0),__cpuid(1),__cpuid(0x80000000))};
    let vendor = String::from_utf8_lossy(&[zero.ebx.to_le_bytes(),zero.edx.to_le_bytes(),zero.ecx.to_le_bytes()].concat()).into_owned();
    let base = (one.eax >> 8) & 0xf;
    let family = base + if base==0xf {(one.eax>>20)&0xff} else {0};
    let p = if zero.eax >= 6 {(unsafe{__cpuid(6)}).eax & (1<<6) != 0} else {false};
    let mut bytes = Vec::new();
    if ext.eax >= 0x80000004 {
        for n in 0x80000002..=0x80000004 {
            let t = unsafe{__cpuid(n)};
            bytes.extend([t.eax.to_le_bytes(),t.ebx.to_le_bytes(),t.ecx.to_le_bytes(),t.edx.to_le_bytes()].concat());
        }
    }
    let name = String::from_utf8_lossy(&bytes).trim_matches(|c:char|c=='\0'||c.is_whitespace()).to_string();
    (vendor,name,family,p)
}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
fn decode(s:&[u16])->String {String::from_utf16_lossy(&s[..s.iter().position(|&x|x==0).unwrap_or(s.len())])}

// Windows' graphics kernel exposes per-adapter temperature and memory capacity.
// No extra GPU driver is installed, and no GPU management/write APIs are called.
#[repr(C)]
#[derive(Default,Clone,Copy)]
struct AdapterInfo { handle:u32, luid_low:u32, luid_high:i32, sources:u32, precise:i32 }
#[repr(C)]
struct EnumAdapters { count:u32, adapters:[AdapterInfo;16] }
#[repr(C)]
struct QueryAdapter { handle:u32, kind:u32, data:*mut c_void, size:u32 }
#[repr(C)]
#[derive(Default)]
struct AdapterPerf { physical:u32, memory_freq:u64, max_freq:u64, max_oc:u64, mem_bw:u64, pcie_bw:u64, fan:u32, power:u32, temp:u32, power_override:u8 }
#[repr(C)]
struct CloseAdapter { handle:u32 }
#[link(name="gdi32")]
extern "system" {
    fn D3DKMTEnumAdapters(adapters:*mut EnumAdapters)->i32;
    fn D3DKMTQueryAdapterInfo(query:*mut QueryAdapter)->i32;
    fn D3DKMTCloseAdapter(close:*mut CloseAdapter)->i32;
}
fn adapter_query<T>(handle:u32,kind:u32,data:&mut T)->Result<(),i32>{
    let mut q=QueryAdapter{handle,kind,data:(data as *mut T).cast(),size:mem::size_of::<T>() as u32};
    let s=unsafe{D3DKMTQueryAdapterInfo(&mut q)};
    if s==0 {Ok(())}else{Err(s)}
}
struct Gpu { handle:u32, luid:String, name:String, total:Option<u64>, shared:Option<u64>, dedicated_system:Option<u64>, pci:Option<[u32;3]>, nvml:Option<Device> }
impl Drop for Gpu {fn drop(&mut self){unsafe{D3DKMTCloseAdapter(&mut CloseAdapter{handle:self.handle});}}}
impl Gpu {
    fn enumerate()->Result<Vec<Self>,String>{
        let mut list=EnumAdapters{count:16,adapters:[AdapterInfo::default();16]};
        let status=unsafe{D3DKMTEnumAdapters(&mut list)};
        if status!=0 { return Err(format!("GPU enumeration unavailable: NTSTATUS 0x{:08X}",status as u32)); }
        let mut result=Vec::new();
        for a in list.adapters.iter().take(list.count.min(16) as usize) {
            if a.handle==0 {continue;}
            let luid=format!("luid_0x{:08x}_0x{:08x}",a.luid_high as u32,a.luid_low);
            let mut gpu=Gpu{handle:a.handle,luid,name:String::new(),total:None,shared:None,dedicated_system:None,pci:None,nvml:None};
            let mut kind=0u32;
            if adapter_query(a.handle,15,&mut kind).is_ok() && (kind&4!=0 || kind&1==0) {continue;}
            let mut registry=[[0u16;260];4];
            if adapter_query(a.handle,8,&mut registry).is_ok() {gpu.name=decode(&registry[0]);}
            if gpu.name.to_ascii_lowercase().contains("basic render") {continue;}
            if gpu.name.is_empty(){gpu.name=format!("Adapter {}",gpu.luid);}
            let mut segments=[0u64;3];
            if adapter_query(a.handle,3,&mut segments).is_ok() {
                gpu.total=Some(segments[0]);
                gpu.dedicated_system=Some(segments[1]);
                gpu.shared=Some(segments[2]);
            }
            let mut pci=[0u32;3];
            if adapter_query(a.handle,6,&mut pci).is_ok() && pci[0]<=255 && pci[1]<=31 && pci[2]<=7 {
                gpu.pci=Some(pci);
            }
            result.push(gpu);
        }
        result.sort_by(|a,b|a.luid.cmp(&b.luid));
        Ok(result)
    }
    fn dedicated_capacity(&self)->Option<u64>{self.total?.checked_add(self.dedicated_system?)}
    fn temp(&self)->Result<Option<f64>,i32>{
        let mut p=AdapterPerf::default(); // physical adapter 0 (single GPU per logical adapter)
        adapter_query(self.handle,62,&mut p)?;
        // Drivers reporting 0 or an implausible value give us no usable reading.
        Ok((1..=1500).contains(&p.temp).then_some(p.temp as f64/10.0))
    }
}

// PDH wildcard counters are collected from the existing Windows WDDM provider.
// GetFormattedCounterArray writes both items and UTF-16 strings into our aligned buffer.
#[repr(C)]
struct CounterValue{status:u32,value:f64}
#[repr(C)]
struct CounterItem{name:*const u16, value:CounterValue}
#[link(name="pdh")]
extern "system" {
    fn PdhOpenQueryW(source:*const u16,data:usize,query:*mut Handle)->u32;
    fn PdhAddEnglishCounterW(query:Handle,path:*const u16,data:usize,counter:*mut Handle)->u32;
    fn PdhCollectQueryData(query:Handle)->u32;
    fn PdhGetFormattedCounterArrayW(counter:Handle,format:u32,bytes:*mut u32,count:*mut u32,items:*mut CounterItem)->u32;
    fn PdhCloseQuery(query:Handle)->u32;
}
struct Pdh {query:Handle,engine:Handle,vram:Handle,shared:Handle}
impl Drop for Pdh{fn drop(&mut self){unsafe{PdhCloseQuery(self.query);}}}
impl Pdh{
    fn new()->Option<Self> {
        let mut q=ptr::null_mut();
        let status=unsafe{PdhOpenQueryW(ptr::null(),0,&mut q)};
        if status!=0 {eprintln!("PDH open failed 0x{status:08X}");return None;}
        let mut result=Self{query:q,engine:ptr::null_mut(),vram:ptr::null_mut(),shared:ptr::null_mut()};
        let add=|s:&str|{
            let mut h=ptr::null_mut();
            let status=unsafe{PdhAddEnglishCounterW(q,wide(s).as_ptr(),0,&mut h)};
            if status!=0 { eprintln!("PDH {s}: unavailable (0x{status:08X})"); ptr::null_mut() }else{h}
        };
        result.engine=add(r"\GPU Engine(*)\Utilization Percentage");
        result.vram=add(r"\GPU Adapter Memory(*)\Dedicated Usage");
        result.shared=add(r"\GPU Adapter Memory(*)\Shared Usage");
        Some(result)
    }
    fn collect(&self)->bool {unsafe{PdhCollectQueryData(self.query)==0}}
    fn array(&self, h:Handle)->Option<Vec<(String,f64)>> {
        if h.is_null(){return None;}
        for _ in 0..3 {
            let(mut bytes,mut count)=(0u32,0u32);
            let flags=0x200|0x8000; // PDH_FMT_DOUBLE | NOCAP100
            let st=unsafe{PdhGetFormattedCounterArrayW(h,flags,&mut bytes,&mut count,ptr::null_mut())};
            if st==0 && bytes==0 {return Some(vec![]);}
            if st!=0x800007D2 || bytes==0 || bytes>32*1024*1024 {return None;}
            let mut buf=vec![0u64;(bytes as usize+7)/8];
            let p=buf.as_mut_ptr().cast::<CounterItem>();
            let st=unsafe{PdhGetFormattedCounterArrayW(h,flags,&mut bytes,&mut count,p)};
            if st==0x800007D2 {continue;}
            if st!=0 || count as usize>buf.len()*8/mem::size_of::<CounterItem>() {return None;}
            let mut out=Vec::new();
            let start=buf.as_ptr() as usize;
            let end=start+buf.len()*8;
            for item in unsafe{slice::from_raw_parts(p,count as usize)} {
                if item.value.status>1 || !item.value.value.is_finite() || item.value.value<0.0 {continue;}
                let addr=item.name as usize;
                if addr<start || addr>=end || addr%2!=0 {continue;}
                let max=(end-addr)/2;
                // Only read through the NUL, and never beyond the allocated buffer.
                let s=unsafe{slice::from_raw_parts(item.name,max)};
                if let Some(n)=s.iter().position(|&c|c==0) {
                    out.push((String::from_utf16_lossy(&s[..n]).to_ascii_lowercase(),item.value.value));
                }
            }
            return Some(out);
        }
        None
    }
}
fn gpu_load(entries:&[(String,f64)],luid:&str)->Option<f64>{
    // Each instance represents one process on an engine. Sum processes per
    // physical engine, then use the busiest engine, not the sum of all engines.
    let mut engines:HashMap<&str,f64>=HashMap::new();
    for (name,val) in entries {
        if let Some((_,suffix))=name.split_once(luid) {
            if suffix.starts_with("_phys_0_eng_") { *engines.entry(suffix).or_default()+=*val; }
        }
    }
    engines.values().copied().reduce(f64::max).map(|x|x.clamp(0.0,100.0))
}
fn gpu_vram(entries:&[(String,f64)],luid:&str)->Option<f64>{
    let key=format!("{luid}_phys_0");
    entries.iter().find(|(n,_)|n==&key).map(|(_,v)|*v)
}

// IP Helper table uses SDK-defined x64 alignment. All counters are 64-bit.
#[repr(C)]
struct Guid {a:u32,b:u16,c:u16,d:[u8;8]}
#[repr(C)]
struct IfRow {
    luid:u64,index:u32,guid:Guid,alias:[u16;257],desc:[u16;257],
    addr_len:u32,addr:[u8;32],permanent:[u8;32],
    mtu:u32,kind:u32,tunnel:u32,media:u32,physical:u32,access:u32,direction:u32,
    flags:u8,oper:u32,admin:u32,connect:u32,network:Guid,connection:u32,
    tx_speed:u64,rx_speed:u64,in_octets:u64,in_ucast:u64,in_nucast:u64,in_discard:u64,in_errors:u64,in_unknown:u64,
    in_ucast_octets:u64,in_multicast_octets:u64,in_broadcast_octets:u64,
    out_octets:u64,out_ucast:u64,out_nucast:u64,out_discard:u64,out_errors:u64,
    out_ucast_octets:u64,out_multicast_octets:u64,out_broadcast_octets:u64,out_qlen:u64,
}
#[repr(C)]
struct IfTable {count:u32,rows:[IfRow;1]}
#[link(name="iphlpapi")]
extern "system" {
    fn GetIfTable2(table:*mut *mut IfTable)->u32;
    fn FreeMibTable(table:*mut c_void);
}
struct NetRow {name:String,rx:u64,tx:u64,kind:u32,speed:u64}
fn net_snapshot()->Option<BTreeMap<u64,NetRow>>{
    let mut p=ptr::null_mut();
    if unsafe{GetIfTable2(&mut p)}!=0 || p.is_null(){return None;}
    let count=unsafe{(*p).count} as usize;
    let mut result=BTreeMap::new();
    if count<=16384 {
        let rows=unsafe{slice::from_raw_parts(ptr::addr_of!((*p).rows).cast::<IfRow>(),count)};
        for r in rows {
            // Physical, operational interfaces only: avoid loopback and common tunnel double counts.
            if r.flags&1==0 || r.flags&2!=0 || r.oper!=1 || r.kind==24 || r.kind==131 {continue;}
            result.insert(r.luid,NetRow{name:decode(&r.alias),rx:r.in_octets,tx:r.out_octets,kind:r.kind,speed:r.rx_speed.max(r.tx_speed)});
        }
    }
    unsafe{FreeMibTable(p.cast());}
    (count<=16384).then_some(result)
}

fn pct(v:Option<f64>)->String{v.map(|v|format!("{v:.2}%")).unwrap_or_else(||"N/A".into())}
fn temp(v:Option<f64>)->String{v.map(|v|format!("{v:.1} C")).unwrap_or_else(||"N/A".into())}
fn mib(v:f64)->String{format!("{:.2} MiB",v/1048576.0)}
fn throughput(v:f64)->String{format!("{:.2} Mbps",v*8.0/1e6)}
fn ratio(used:u64,total:u64)->String{format!("{} / {} ({:.1}%)",mib(used as f64),mib(total as f64),100.0*used as f64/total as f64)}
fn usage(before:Option<(u64,u64)>,after:Option<(u64,u64)>)->Option<f64>{
    let ((oi,ot),(ni,nt))=(before?,after?);
    let total=nt.checked_sub(ot)?;
    let idle=ni.checked_sub(oi)?;
    (total>0 && idle<=total).then(||100.0*(total-idle) as f64/total as f64)
}
fn process_usage(before:Option<u64>,after:Option<u64>,old_sys:Option<(u64,u64)>,sys:Option<(u64,u64)>)->Option<f64>{
    let total=sys?.1.checked_sub(old_sys?.1)?;
    let used=after?.checked_sub(before?)?;
    (total>0).then(||100.0*used as f64/total as f64)
}
fn gpu_mem(used:Option<f64>,total:Option<u64>)->String{
    match (used,total) {
        (Some(u),Some(t)) if t>0=>format!("{} / {} ({:.1}%)",mib(u),mib(t as f64),u*100.0/t as f64),
        (Some(u),Some(0))=>format!("{} / 0 MiB (no reported capacity)",mib(u)),
        (Some(u),_)=>format!("{} / N/A",mib(u)),
        _=>format!("N/A / {}",total.map(|t|mib(t as f64)).unwrap_or_else(||"N/A".into())),
    }
}
fn gpu_fingerprint(gpus:&[Gpu])->Vec<(String,String,Option<u64>,Option<u64>,Option<u64>,Option<[u32;3]>)>{
    gpus.iter().map(|g|(g.luid.clone(),g.name.clone(),g.total,g.dedicated_system,g.shared,g.pci)).collect()
}
fn connect_nvml(gpus:&mut [Gpu],nvml:&mut Option<Nvml>){
    // Drop old handles before replacing NVML context. Only query NVIDIA cards.
    for g in gpus.iter_mut(){g.nvml=None;}
    *nvml=None;
    if !gpus.iter().any(|g|g.name.to_ascii_lowercase().contains("nvidia")){return;}
    match Nvml::open(){
        Ok(lib)=>{
            let mut counts=HashMap::new();
            for g in gpus.iter(){if let Some(p)=g.pci{*counts.entry(p).or_insert(0usize)+=1;}}
            for g in gpus.iter_mut(){
                if !g.name.to_ascii_lowercase().contains("nvidia"){continue;}
                match g.pci {
                    Some(p) if counts.get(&p)==Some(&1)=>match lib.device(p,&g.name){
                        Ok(d)=>{g.nvml=Some(d);crate::runtime::log(&format!("NVML mapped to {}",g.name));}
                        Err(e)=>crate::runtime::log(&format!("NVML unavailable for {}: {e}",g.name)),
                    },
                    _=>crate::runtime::log(&format!("NVML unavailable for {}: missing or ambiguous PCI address",g.name)),
                }
            }
            if gpus.iter().any(|g|g.nvml.is_some()){*nvml=Some(lib);}
        }
        Err(e)=>crate::runtime::log(&format!("NVML unavailable: {e}")),
    }
}
fn describe_gpus(gpus:&[Gpu]){
    if gpus.is_empty(){println!("No hardware GPU enumerated.");}
    for g in gpus{
        println!("GPU: {} ({}) | dedicated video={} | dedicated system={} | shared system={}",
            g.name,g.luid,
            g.total.map(|t|mib(t as f64)).unwrap_or_else(||"N/A".into()),
            g.dedicated_system.map(|t|mib(t as f64)).unwrap_or_else(||"N/A".into()),
            g.shared.map(|t|mib(t as f64)).unwrap_or_else(||"N/A".into()));
    }
}
#[derive(Default)]
struct Summary{
    cpu:Stats,ws:Stats,private:Stats,interval:Stats,
    temperatures:BTreeMap<String,Stats>,missing_cpu:u64,
    gpu_temps:BTreeMap<String,Stats>,gpu_missing:u64,
}
impl Summary{
    fn print(&self,count:u64,elapsed:f64){
        fn stats(name:&str,s:&Stats,unit:&str){
            if s.count==0{println!("  SUMMARY {name}: N/A");}
            else{println!("  SUMMARY {name}: avg {:.4}{unit}, min {:.4}{unit}, max {:.4}{unit}, n={}",s.mean,s.min,s.max,s.count);}
        }
        println!("\n=== Cumulative summary: {count} samples, {elapsed:.1} s ===");
        stats("probe CPU",&self.cpu,"%");
        stats("working set",&self.ws," MiB");
        stats("private bytes",&self.private," MiB");
        stats("interval",&self.interval," s");
        println!("  SUMMARY CPU temp missing: {}",self.missing_cpu);
        for (source,s) in &self.temperatures{stats(&format!("CPU temp [{source}]"),s," C");}
        println!("  SUMMARY GPU temp missing (adapter samples): {}",self.gpu_missing);
        for (source,s) in &self.gpu_temps{stats(&format!("GPU temp [{source}]"),s," C");}
        println!("=== End summary ===");
    }
}
pub fn run()->Result<(),String>{

    // Verify the manually declared x64 SDK structures before calling native APIs.
    if mem::size_of::<AdapterInfo>()!=20 || mem::size_of::<QueryAdapter>()!=24 || mem::size_of::<AdapterPerf>()!=64 ||
       mem::size_of::<CounterItem>()!=24 || mem::size_of::<IfRow>()!=1352 || mem::offset_of!(IfTable,rows)!=8 ||
       mem::size_of::<MemoryStatus>()!=64 || mem::size_of::<ProcessMemory>()!=80 {
        return Err("Unexpected Win32 ABI layout; refusing hardware calls".into());
    }
    let mut samples=30u32;let mut interval=2000u64;let mut mode=Mode::Auto;let mut gpu_on=true;
    let mut compare=false;let mut zone:Option<String>=None;let mut nvml_on=false;let mut nvml_compare=false;
    let mut retry=30u64;let mut rescan=60u64;let mut summary_every=60u64;let mut simulate=0u64;
    let mut args=std::env::args().skip(2);
    while let Some(a)=args.next(){
        match a.as_str(){
            "--pawnio"=>mode=Mode::Pawnio,
            "--native-only"=>mode=Mode::Native,
            "--driver-free"|"--acpi-only"=>mode=Mode::Acpi,
            "--cpu-mode"=>mode=Mode::parse(&args.next().ok_or("Missing CPU mode")?)?,
            "--acpi-compare"=>compare=true,
            "--acpi-zone"=>zone=Some(args.next().ok_or("Missing exact ACPI zone name")?),
            "--nvml"=>nvml_on=true,
            "--nvml-compare"=>{nvml_on=true;nvml_compare=true;},
            "--no-gpu"=>gpu_on=false,
            "--samples"=>samples=args.next().ok_or("Missing sample count")?.parse().map_err(|_|"Invalid sample count")?,
            "--interval-ms"=>interval=args.next().ok_or("Missing interval")?.parse().map_err(|_|"Invalid interval")?,
            "--retry-seconds"=>retry=args.next().ok_or("Missing retry seconds")?.parse().map_err(|_|"Invalid retry seconds")?,
            "--rescan-seconds"=>rescan=args.next().ok_or("Missing rescan seconds")?.parse().map_err(|_|"Invalid rescan seconds")?,
            "--summary-every"=>summary_every=args.next().ok_or("Missing summary sample count")?.parse().map_err(|_|"Invalid summary count")?,
            "--simulate-pawnio-loss-after"=>simulate=args.next().ok_or("Missing simulated loss sample")?.parse().map_err(|_|"Invalid simulated loss count")?,
            "--help"|"-h"=>{
                println!("PC Stats Sensor Service v{}\n  --cpu-mode auto|native|acpi|pawnio (default auto)\n  --native-only | --driver-free | --pawnio (aliases)\n  --acpi-compare | --acpi-zone EXACT_INSTANCE_NAME\n  --nvml | --nvml-compare | --no-gpu\n  --samples 30 (0=continuous) | --interval-ms 2000\n  --retry-seconds 30 | --rescan-seconds 60 | --summary-every 60\n  --simulate-pawnio-loss-after N (probe-only test; never stops the driver)",env!("CARGO_PKG_VERSION"));
                return Ok(())
            },
            _=>return Err(format!("Unknown option {a}; use --help")),
        }
    }
    if !(500..=60000).contains(&interval){return Err("Interval must be 500..60000 ms".into());}
    if !(5..=3600).contains(&retry)||!(5..=3600).contains(&rescan){return Err("Retry/rescan seconds must be 5..3600".into());}
    if summary_every==0{return Err("Summary sample count must be positive".into());}
    if mode==Mode::Native && (compare||zone.is_some()){return Err("Native baseline cannot use ACPI; choose auto or acpi mode".into());}
    if mode==Mode::Pawnio && zone.is_some(){return Err("Strict PawnIO mode does not use ACPI fallback; choose auto".into());}
    if simulate!=0 && !mode.allows_pawnio(){return Err("Simulated loss requires auto or pawnio mode".into());}
    if !gpu_on && nvml_on{return Err("NVML requires GPU discovery".into());}
    let (vendor,name,family,package)=cpu_identity();
    println!("PC Stats Rust Telemetry Probe v{} (x64)\nCPU: {name} | {vendor} family 0x{family:X}",env!("CARGO_PKG_VERSION"));
    println!("CPU mode: {mode:?} | retry {retry}s | GPU rescan {rescan}s | no driver installed/modified");
    if let Some(z)=&zone{println!("ACPI user-selected zone: {z} (not independently verified by probe)");}
    else{println!("ACPI zones are diagnostics only unless explicitly selected after validation.");}
    let mut cpu=CpuSensor::new(mode,vendor,family,package,Duration::from_secs(retry),compare,zone);
    let mut gpus=if gpu_on{match Gpu::enumerate(){Ok(g)=>g,Err(e)=>{println!("{e}");vec![]}}}else{vec![]};
    if gpu_on{describe_gpus(&gpus);}
    let mut pdh=if gpu_on && !gpus.is_empty(){Pdh::new()}else{None};
    if let Some(p)=&pdh {p.collect();}
    let mut nvml=None;
    if nvml_on{connect_nvml(&mut gpus,&mut nvml);}
    let mut last_rescan=Instant::now();
    let mut pdh_needs_reset=false;
    let mut net_names:Vec<(u64,String)>=Vec::new();
    let mut summary=Summary::default();
    let started=Instant::now();
    let mut old_system=system_times();
    let mut old_process=process_time();
    let mut old_net=net_snapshot();
    let mut old_time=Instant::now();
    let mut count=0u64;
    loop{
        thread::sleep(Duration::from_millis(interval));
        let now=Instant::now();
        let elapsed=now.duration_since(old_time).as_secs_f64();
        let sys=system_times(); let proc=process_time();let net=net_snapshot();
        count+=1;
        println!("\n[{count}] unix={} interval={elapsed:.2}s",SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs());
        if simulate>0 && count==simulate{cpu.simulate_loss(Duration::from_secs(retry));}
        let ct=cpu.sample();
        println!("  CPU  {} | {} [{}]",pct(usage(old_system,sys)),temp(ct.temp),ct.source);
        if let Some(t)=ct.temp{summary.temperatures.entry(ct.source.clone()).or_default().add(t);}else{summary.missing_cpu+=1;}
        if let Some(reading)=ct.acpi{
            match reading.result{
                Ok(zones)=>{
                    println!("  ACPI diagnostic: {} zone(s) | age {:.1}s",zones.len(),reading.when.elapsed().as_secs_f64());
                    for z in zones{println!("    {} | {} | raw {:?}",z.name,temp(z.temp),z.raw);}
                },
                Err(e)=>println!("  ACPI diagnostic unavailable: {e}"),
            }
        }
        println!("  RAM  {}",memory().map(|(u,t)|ratio(u,t)).unwrap_or_else(||"N/A".into()));
        // Refresh graphics handles even after a driver reset with unchanged LUIDs.
        // Keep existing PDH query/baseline when the topology/counters are unchanged.
        let mut warming_pdh=false;
        if gpu_on && last_rescan.elapsed()>=Duration::from_secs(rescan){
            last_rescan=Instant::now();
            let old=gpu_fingerprint(&gpus);
            gpus=match Gpu::enumerate(){Ok(g)=>g,Err(e)=>{println!("{e}");vec![]}};
            let changed=old!=gpu_fingerprint(&gpus);
            if changed{println!("  GPU topology changed");describe_gpus(&gpus);}
            if changed||pdh_needs_reset||pdh.is_none(){
                pdh=if gpus.is_empty(){None}else{Pdh::new()};
                if let Some(p)=&pdh{p.collect();warming_pdh=true;}
                pdh_needs_reset=false;
                println!("  GPU PDH counters refreshed");
            }
            // Refresh optional NVML mappings at each rescan so lost devices can recover.
            if nvml_on{connect_nvml(&mut gpus,&mut nvml);}
        }
        let (engines,vram,shared)=if let Some(p)=&pdh {
            if !warming_pdh && p.collect(){(p.array(p.engine),p.array(p.vram),p.array(p.shared))}
            else{(None,None,None)}
        }else{(None,None,None)};
        if !warming_pdh && gpu_on && !gpus.is_empty(){
            pdh_needs_reset=engines.is_none()||vram.is_none()||shared.is_none();
        }
        for g in &gpus {
            let wddm=match g.temp(){Ok(t)=>t,Err(s)=>{println!("  {} WDDM temp: NTSTATUS 0x{:08X}",g.name,s as u32);None}};
            let nv=if wddm.is_none() || nvml_compare {
                if let (Some(lib),Some(dev))=(&nvml,g.nvml){
                    match lib.temperature(dev){
                        Ok(t)=>t,
                        Err(code)=>{println!("  {} NVML temp error {code}",g.name);None}
                    }
                }else{None}
            }else{None};
            let (gt,source)=if wddm.is_some(){(wddm,"WDDM")}else if nv.is_some(){(nv,"NVML")}else{(None,"unavailable")};
            if nvml_compare && g.nvml.is_some(){println!("  GPU comparison {}: WDDM {} / NVML {}",g.name,temp(wddm),temp(nv));}
            if let Some(t)=gt{summary.gpu_temps.entry(format!("{} / {source}",g.name)).or_default().add(t);}
            else{summary.gpu_missing+=1;}
            let load=engines.as_ref().and_then(|v|gpu_load(v,&g.luid));
            let used=vram.as_ref().and_then(|v|gpu_vram(v,&g.luid));
            let shared_used=shared.as_ref().and_then(|v|gpu_vram(v,&g.luid));
            println!("  GPU  {} | {} | {} [{}] | dedicated {} | shared {}",g.name,pct(load),temp(gt),source,gpu_mem(used,g.dedicated_capacity()),gpu_mem(shared_used,g.shared));
        }
        if let Some(current)=&net{
            let names:Vec<_>=current.iter().map(|(id,n)|(*id,n.name.clone())).collect();
            if names!=net_names{
                println!("  Network topology changed: {:?}",names.iter().map(|(_,n)|n).collect::<Vec<_>>());
                net_names=names;
            }
        }
        match (&old_net,&net) {
            (Some(prev),Some(curr))=>{
                let(mut rx,mut tx,mut seen)=(0.0,0.0,0usize);
                for (id,n) in curr {
                    if let Some(b)=prev.get(id) {if let (Some(r),Some(t))=(rate(n.rx,b.rx,elapsed),rate(n.tx,b.tx,elapsed)){
                        rx+=r;tx+=t;seen+=1;
                        println!("  NET  {} | down {} / up {}",n.name,throughput(r),throughput(t));
                    }}
                }
                if seen>0 {println!("  NET TOTAL (physical) down {} / up {}",throughput(rx),throughput(tx));}
                else{println!("  NET  N/A (no stable active physical interfaces)");}
            },_=>println!("  NET  N/A")
        }
        let own_cpu=process_usage(old_process,proc,old_system,sys);
        if let Some(v)=own_cpu{summary.cpu.add(v);}
        let own_mem=process_memory();
        if let Some((ws,p))=own_mem{summary.ws.add(ws as f64/1048576.0);summary.private.add(p as f64/1048576.0);}
        summary.interval.add(elapsed);
        let self_cpu=pct(own_cpu);
        let self_mem=own_mem.map(|(ws,p)|format!("working set {} | private bytes {}",mib(ws as f64),mib(p as f64))).unwrap_or_else(||"memory N/A".into());
        println!("  PROBE CPU {self_cpu} | {self_mem}");
        let done=samples!=0 && count>=u64::from(samples);
        if done||count%summary_every==0{summary.print(count,started.elapsed().as_secs_f64());}
        { use io::Write; let _=io::stdout().flush(); }
        old_time=now;old_system=sys;old_process=proc;old_net=net;
        if done{break;}
    }
    Ok(())
}

// Single shared service sampler; consumers never poll hardware independently.
pub struct Sampler{
    config:crate::runtime::Config,
    name:String,cpu_vendor:crate::protocol::Vendor,cpu:CpuSensor,gpus:Vec<Gpu>,pdh:Option<Pdh>,nvml:Option<Nvml>,
    next_scan:Instant,next_nvml:Instant,previous_system:Option<(u64,u64)>,
    previous_net:Option<BTreeMap<u64,NetRow>>,previous_time:Instant,
    pdh_reset:bool,missing_native:u8,last_gpu_source:String,
}
impl Sampler {
    pub fn new(config:crate::runtime::Config)->Result<Self,String>{
        if mem::size_of::<AdapterInfo>()!=20 || mem::size_of::<QueryAdapter>()!=24 || mem::size_of::<AdapterPerf>()!=64 ||
           mem::size_of::<CounterItem>()!=24 || mem::size_of::<IfRow>()!=1352 || mem::offset_of!(IfTable,rows)!=8 ||
           mem::size_of::<MemoryStatus>()!=64 || mem::size_of::<ProcessMemory>()!=80 {
            return Err("Unexpected Win32 ABI layout; refusing hardware calls".into());
        }
        let (vendor,name,family,package)=cpu_identity();
        let cpu_vendor=crate::protocol::cpu_vendor(&vendor);
        let cpu=CpuSensor::new(config.cpu_mode,vendor,family,package,Duration::from_secs(30),false,None);
        Ok(Self{config,name,cpu_vendor,cpu,gpus:vec![],pdh:None,nvml:None,next_scan:Instant::now(),next_nvml:Instant::now(),
            previous_system:system_times(),previous_net:None,previous_time:Instant::now(),pdh_reset:false,missing_native:0,last_gpu_source:String::new()})
    }
    pub fn sample(&mut self)->crate::protocol::Snapshot {
        use crate::{protocol::Snapshot,runtime::log};
        const GIB:f64=1073741824.0;
        let now=Instant::now();
        let elapsed=now.duration_since(self.previous_time).as_secs_f64();
        let sys=system_times();
        let mut s=Snapshot{cpu_name:self.name.clone(),cpu_vendor:self.cpu_vendor,cpu_load:if elapsed<30.0{usage(self.previous_system,sys)}else{None},cpu_temp:self.cpu.sample().temp,
            ram:memory().map(|(u,t)|(u as f64/GIB,t as f64/GIB)),..Default::default()};
        let mut warming=false;
        if now>=self.next_scan{
            self.next_scan=now+Duration::from_secs(60);
            let old=gpu_fingerprint(&self.gpus);
            let mut fresh=Gpu::enumerate().unwrap_or_else(|e|{log(&e);vec![]});
            let changed=old!=gpu_fingerprint(&fresh);
            if changed{
                // Old vendor handles must not outlive their context.
                for g in &mut self.gpus{g.nvml=None;}
                self.nvml=None;self.next_nvml=now;self.missing_native=0;
            }else{
                // The same ordered PCI/LUID identity retains its NVML mapping.
                // Refresh the native D3D handles without reloading the DLL.
                for (new,old) in fresh.iter_mut().zip(&self.gpus){new.nvml=old.nvml;}
            }
            self.gpus=fresh;
            if changed{log(&format!("GPU adapters: {:?}",self.gpus.iter().map(|g|&g.name).collect::<Vec<_>>()));}
            if changed||self.pdh_reset||self.pdh.is_none(){
                self.pdh=if self.gpus.is_empty(){None}else{Pdh::new()};
                if let Some(p)=&self.pdh{p.collect();warming=true;}
                self.pdh_reset=false;
            }
        }
        let (engines,vram,shared)=if let Some(p)=&self.pdh {
            if !warming&&p.collect(){(p.array(p.engine),p.array(p.vram),p.array(p.shared))}else{(None,None,None)}
        }else{(None,None,None)};
        if !warming&&!self.gpus.is_empty(){self.pdh_reset=engines.is_none()||vram.is_none()||shared.is_none();}
        // Stable choice: adapter with largest dedicated video memory; no switching
        // between CPUs/GPUs according to instantaneous load.
        let gpu_index=self.gpus.iter().enumerate().max_by_key(|(_,g)|g.total.unwrap_or(0)).map(|(i,_)|i);
        if let Some(i)=gpu_index {
            let wddm=self.gpus[i].temp().ok().flatten();
            if wddm.is_some(){self.missing_native=0;}
            else{self.missing_native=self.missing_native.saturating_add(1);}
            if self.config.nvml_fallback&&self.missing_native>=3&&self.gpus[i].nvml.is_none()&&now>=self.next_nvml&&self.gpus[i].name.to_ascii_lowercase().contains("nvidia"){
                self.next_nvml=now+Duration::from_secs(60);
                connect_nvml(&mut self.gpus,&mut self.nvml);
            }
            let g=&self.gpus[i];
            s.gpu_name=g.name.clone();
            let nv_result=if wddm.is_none(){self.nvml.as_ref().zip(g.nvml).map(|(l,d)|l.temperature(d))}else{None};
            let nv_error=nv_result.as_ref().is_some_and(|r|r.is_err());
            let nv=nv_result.and_then(|r|r.ok().flatten());
            s.gpu_temp=wddm.or(nv);
            let source=if wddm.is_some(){"WDDM"}else if nv.is_some(){"NVML"}else{"unavailable"};
            if source!=self.last_gpu_source{log(&format!("GPU temperature: {} / {source}",g.name));self.last_gpu_source=source.to_owned();}
            s.gpu_load=engines.as_ref().and_then(|v|gpu_load(v,&g.luid));
            // Preserve dedicated VRAM semantics. Shared iGPU memory is used
            // only when the adapter has no dedicated capacity at all.
            let (used,total)=if g.dedicated_capacity().unwrap_or(0)>0{
                (vram.as_ref().and_then(|v|gpu_vram(v,&g.luid)),g.dedicated_capacity())
            }else{(shared.as_ref().and_then(|v|gpu_vram(v,&g.luid)),g.shared)};
            s.vram=used.zip(total).filter(|(u,t)|*t>0&&*u>=0.0&&*u<=*t as f64).map(|(u,t)|(u/GIB,t as f64/GIB));
            if nv_error{
                // A driver reset can invalidate the mapping with no topology
                // change. Drop it and allow a bounded reconnect, not a busy loop.
                for g in &mut self.gpus{g.nvml=None;}
                self.nvml=None;self.next_nvml=now+Duration::from_secs(60);
                log("NVML temperature query failed; retry in 60 seconds");
            }
        }
        if self.config.mini_ipmi {
            let net=net_snapshot();
            if let Some(rows)=&net {
                // Physical active interface. An exact alias can override automatic
                // fastest-link selection (e.g. a disconnected-from-internet LAN).
                let selected=rows.iter().filter(|(_,n)|self.config.network_alias.as_ref().is_none_or(|a|a.eq_ignore_ascii_case(&n.name)))
                    .max_by_key(|(_,n)|n.speed);
                if let Some((id,n))=selected{
                    s.net_type=if n.kind==71{"Wi-Fi"}else{"LAN"}.into();
                    s.net_speed=if n.speed>0{format!("{} Mbps",n.speed/1_000_000)}else{"N/A".into()};
                    if (0.1..30.0).contains(&elapsed) {
                        if let Some(b)=self.previous_net.as_ref().and_then(|p|p.get(id)){
                            s.down=rate(n.rx,b.rx,elapsed).map(|v|v/1048576.0);
                            s.up=rate(n.tx,b.tx,elapsed).map(|v|v/1048576.0);
                        }
                    }
                }
            }
            self.previous_net=net;
        }
        self.previous_system=sys;self.previous_time=now;s
    }
}
pub fn own_memory()->String{process_memory().map(|(ws,p)|format!("working set {:.2} MiB, private {:.2} MiB",ws as f64/1048576.0,p as f64/1048576.0)).unwrap_or_else(||"memory N/A".into())}
