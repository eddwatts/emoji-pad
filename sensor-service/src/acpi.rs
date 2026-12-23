// Native, local WMI diagnostic. No PowerShell processes, no driver installation.
// COM objects are created, used and released only on the worker thread.
use std::{ffi::c_void, mem, ptr, slice, sync::{Arc, Mutex, atomic::{AtomicBool,Ordering}}, thread, time::{Duration,Instant}};
use crate::math::acpi_temperature;
type Raw = *mut c_void;

#[repr(C)]
struct Guid { a:u32,b:u16,c:u16,d:[u8;8] }
const CLSID_LOCATOR:Guid=Guid{a:0x4590f811,b:0x1d3a,c:0x11d0,d:[0x89,0x1f,0,0xaa,0,0x4b,0x2e,0x24]};
const IID_LOCATOR:Guid=Guid{a:0xdc12a687,b:0x737f,c:0x11cf,d:[0x88,0x4d,0,0xaa,0,0x4b,0x2e,0x24]};
#[link(name="ole32")]
extern "system" {
    fn CoInitializeEx(reserved:Raw, flags:u32)->i32;
    fn CoUninitialize();
    fn CoInitializeSecurity(sd:Raw, count:i32, services:Raw, reserved:Raw, auth:u32, imp:u32, authlist:Raw, caps:u32, reserved3:Raw)->i32;
    fn CoCreateInstance(clsid:*const Guid, outer:Raw, context:u32, iid:*const Guid, result:*mut Raw)->i32;
    fn CoSetProxyBlanket(proxy:Raw, authn:u32, authz:u32, principal:*const u16, level:u32, imp:u32, identity:Raw, caps:u32)->i32;
}
#[link(name="oleaut32")]
extern "system" {
    fn SysAllocString(s:*const u16)->*mut u16;
    fn SysFreeString(s:*mut u16);
    fn SysStringLen(s:*const u16)->u32;
    fn VariantClear(v:*mut Variant)->i32;
}
fn check(hr:i32,desc:&str)->Result<(),String>{
    if hr<0 {Err(format!("{desc}: HRESULT 0x{:08X}",hr as u32))} else {Ok(())}
}
struct Apartment;
impl Apartment {
    fn init()->Result<Self,String>{
        check(unsafe{CoInitializeEx(ptr::null_mut(),0)},"CoInitializeEx")?;
        let apartment=Self;
        let hr=unsafe{CoInitializeSecurity(ptr::null_mut(),-1,ptr::null_mut(),ptr::null_mut(),0,3,ptr::null_mut(),0,ptr::null_mut())};
        // RPC_E_TOO_LATE means security was already initialized in this process.
        if hr as u32!=0x80010119 {check(hr,"CoInitializeSecurity")?;}
        Ok(apartment)
    }
}
impl Drop for Apartment {fn drop(&mut self){unsafe{CoUninitialize();}}}

struct Com(Raw);
impl Com {
    fn wrap(p:Raw)->Result<Self,String>{if p.is_null(){Err("WMI returned null interface".into())}else{Ok(Self(p))}}
    // Slots below follow the SDK wbemcli.h interface declaration order.
    unsafe fn slot(&self,i:usize)->Raw{*(*(self.0 as *const *const Raw)).add(i)}
    fn blanket(&self)->Result<(),String>{
        check(unsafe{CoSetProxyBlanket(self.0,10,0,ptr::null(),3,3,ptr::null_mut(),0)},"CoSetProxyBlanket")
    }
}
impl Drop for Com {
    fn drop(&mut self){unsafe{
        let f:unsafe extern "system" fn(Raw)->u32=mem::transmute(self.slot(2));
        f(self.0);
    }}
}
struct Bstr(*mut u16);
impl Bstr {
    fn new(text:&str)->Result<Self,String>{
        let w:Vec<u16>=text.encode_utf16().chain(Some(0)).collect();
        let p=unsafe{SysAllocString(w.as_ptr())};
        if p.is_null(){Err("SysAllocString failed".into())}else{Ok(Self(p))}
    }
}
impl Drop for Bstr {fn drop(&mut self){unsafe{SysFreeString(self.0);}}}

#[repr(C)]
struct Variant {vt:u16,r1:u16,r2:u16,r3:u16,data:[u64;2]}
impl Variant {
    fn empty()->Self{Self{vt:0,r1:0,r2:0,r3:0,data:[0;2]}}
    fn string(&self)->Option<String>{
        if self.vt!=8 || self.data[0]==0 {return None;}
        let p=self.data[0] as *const u16;
        let len=unsafe{SysStringLen(p)} as usize;
        if len>4096{return None;}
        Some(String::from_utf16_lossy(unsafe{slice::from_raw_parts(p,len)}))
    }
    fn number(&self)->Option<u32>{
        // WMI CIM_UINT32 is commonly transported in VT_I4, not VT_UI4.
        match self.vt {
            2=>(self.data[0] as i16).try_into().ok(),
            3=>(self.data[0] as i32).try_into().ok(),
            17=>Some(self.data[0] as u8 as u32),
            18=>Some(self.data[0] as u16 as u32),
            19=>Some(self.data[0] as u32),
            _=>None
        }
    }
}
impl Drop for Variant {fn drop(&mut self){unsafe{VariantClear(self);}}}

struct Wmi(Com);
impl Wmi {
    fn connect()->Result<Self,String>{
        if mem::size_of::<Variant>()!=24 || mem::align_of::<Variant>()!=8 {return Err("Unexpected VARIANT ABI".into());}
        let mut p=ptr::null_mut();
        check(unsafe{CoCreateInstance(&CLSID_LOCATOR,ptr::null_mut(),1,&IID_LOCATOR,&mut p)},"CoCreateInstance IWbemLocator")?;
        let locator=Com::wrap(p)?;
        let ns=Bstr::new("ROOT\\WMI")?;
        let mut service=ptr::null_mut();
        let connect:unsafe extern "system" fn(Raw,*mut u16,*mut u16,*mut u16,*mut u16,i32,*mut u16,Raw,*mut Raw)->i32=unsafe{mem::transmute(locator.slot(3))};
        check(unsafe{connect(locator.0,ns.0,ptr::null_mut(),ptr::null_mut(),ptr::null_mut(),0x80,ptr::null_mut(),ptr::null_mut(),&mut service)},"ConnectServer ROOT/WMI")?;
        let service=Com::wrap(service)?;
        service.blanket()?;
        Ok(Self(service))
    }
    fn query(&self)->Result<Vec<Zone>,String>{
        let lang=Bstr::new("WQL")?;
        let query=Bstr::new("SELECT InstanceName, CurrentTemperature FROM MSAcpi_ThermalZoneTemperature")?;
        let exec:unsafe extern "system" fn(Raw,*mut u16,*mut u16,i32,Raw,*mut Raw)->i32=unsafe{mem::transmute(self.0.slot(20))};
        let mut enumerator=ptr::null_mut();
        // RETURN_IMMEDIATELY | FORWARD_ONLY
        check(unsafe{exec(self.0.0,lang.0,query.0,0x30,ptr::null_mut(),&mut enumerator)},"ACPI ExecQuery")?;
        let enumerator=Com::wrap(enumerator)?;
        // WMI enumerator uses Next with a finite timeout, not WBEM_INFINITE.
        let next:unsafe extern "system" fn(Raw,i32,u32,*mut Raw,*mut u32)->i32=unsafe{mem::transmute(enumerator.slot(4))};
        let deadline=Instant::now()+Duration::from_secs(3);
        let mut zones=Vec::new();
        for _ in 0..128 {
            if Instant::now()>=deadline{return Err("ACPI query deadline exceeded".into());}
            let mut row=ptr::null_mut(); let mut returned=0;
            let hr=unsafe{next(enumerator.0,500,1,&mut row,&mut returned)};
            check(hr,"ACPI enumeration")?;
            if returned==0 {
                if hr==0x40004 {continue;} // WBEM_S_TIMEDOUT
                return Ok(zones);
            }
            let row=Com::wrap(row)?;
            let name=property(&row,"InstanceName")?.string().unwrap_or_default();
            if name.is_empty(){continue;}
            let raw=property(&row,"CurrentTemperature")?.number();
            zones.push(Zone{name,temp:raw.and_then(acpi_temperature),raw});
        }
        Err("ACPI enumeration exceeded 128 zones".into())
    }
}
fn property(row:&Com,name:&str)->Result<Variant,String>{
    let wide:Vec<u16>=name.encode_utf16().chain(Some(0)).collect();
    let get:unsafe extern "system" fn(Raw,*const u16,i32,*mut Variant,*mut i32,*mut i32)->i32=unsafe{mem::transmute(row.slot(4))};
    let mut v=Variant::empty();
    check(unsafe{get(row.0,wide.as_ptr(),0,&mut v,ptr::null_mut(),ptr::null_mut())},name)?;
    Ok(v)
}

#[derive(Clone,Debug)]
pub struct Zone { pub name:String, pub temp:Option<f64>, pub raw:Option<u32> }
#[derive(Clone)]
pub struct Reading {pub when:Instant, pub result:Result<Vec<Zone>,String>}
pub struct Worker {
    enabled:Arc<AtomicBool>,
    stop:Arc<AtomicBool>,
    latest:Arc<Mutex<Option<Reading>>>,
}
impl Worker {
    pub fn start()->Result<Self,String>{
        let enabled=Arc::new(AtomicBool::new(true));
        let stop=Arc::new(AtomicBool::new(false));
        let latest=Arc::new(Mutex::new(None));
        let (e,s,l)=(enabled.clone(),stop.clone(),latest.clone());
        let _worker=thread::Builder::new().name("acpi-wmi".into()).spawn(move||{
            let apartment=match Apartment::init(){Ok(a)=>a,Err(err)=>{
                if let Ok(mut slot)=l.lock(){*slot=Some(Reading{when:Instant::now(),result:Err(err)});}
                return;
            }};
            let mut connection:Option<Wmi>=None;
            while !s.load(Ordering::Relaxed) {
                if !e.load(Ordering::Relaxed) {
                    // Free COM proxy while PawnIO is healthy unless comparison is enabled.
                    connection=None;
                    if let Ok(mut slot)=l.lock(){*slot=None;}
                    thread::sleep(Duration::from_secs(1));
                    continue;
                }
                let result=(||{
                    if connection.is_none(){connection=Some(Wmi::connect()?);}
                    connection.as_ref().expect("connection present").query()
                })();
                let failed=result.is_err();
                if failed{connection=None;}
                if let Ok(mut slot)=l.lock(){*slot=Some(Reading{when:Instant::now(),result});}
                // Less frequent diagnostic sampling; do not keep waking a failing provider.
                for _ in 0..(if failed{30}else{5}) {
                    if s.load(Ordering::Relaxed)||!e.load(Ordering::Relaxed){break;}
                    thread::sleep(Duration::from_secs(1));
                }
            }
            drop(connection);
            drop(apartment);
        }).map_err(|e|format!("ACPI worker: {e}"))?;
        Ok(Self{enabled,stop,latest})
    }
    pub fn enable(&self,on:bool){
        let previous=self.enabled.swap(on,Ordering::Relaxed);
        if previous!=on {
            if let Ok(mut slot)=self.latest.lock(){*slot=None;}
        }
    }
    pub fn latest(&self)->Option<Reading>{
        self.latest.lock().ok()?.as_ref().filter(|r|r.result.is_err() || r.when.elapsed()<=Duration::from_secs(12)).cloned()
    }
}
impl Drop for Worker {
    fn drop(&mut self){self.stop.store(true,Ordering::Relaxed);}
}
