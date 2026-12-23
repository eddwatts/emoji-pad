// Optional NVIDIA vendor fallback. This loads the existing graphics driver's
// read-only NVML query interface, not a new kernel driver. No settings APIs.
use std::{ffi::{c_void,CString},mem,os::windows::ffi::OsStrExt,path::PathBuf,ptr};
type Raw=*mut c_void;
type Init=unsafe extern "C" fn()->i32;
type Shutdown=unsafe extern "C" fn()->i32;
type Lookup=unsafe extern "C" fn(*const i8,*mut Raw)->i32;
type Name=unsafe extern "C" fn(Raw,*mut i8,u32)->i32;
type Temp=unsafe extern "C" fn(Raw,u32,*mut u32)->i32;
#[link(name="kernel32")]
extern "system" {
    fn LoadLibraryExW(name:*const u16,file:Raw,flags:u32)->Raw;
    fn GetProcAddress(module:Raw,name:*const u8)->Raw;
    fn FreeLibrary(module:Raw)->i32;
}
struct Lib(Raw);
impl Drop for Lib{fn drop(&mut self){unsafe{FreeLibrary(self.0);}}}
impl Lib{
    fn open()->Result<Self,String>{
        // SYSTEM32 only; never load a DLL from cwd or arbitrary PATH.
        let s:Vec<u16>="nvml.dll".encode_utf16().chain(Some(0)).collect();
        let h=unsafe{LoadLibraryExW(s.as_ptr(),ptr::null_mut(),0x800)};
        if !h.is_null(){return Ok(Self(h));}
        let root=std::env::var_os("ProgramW6432").or_else(||std::env::var_os("ProgramFiles")).ok_or("Program Files unavailable")?;
        let path=PathBuf::from(root).join("NVIDIA Corporation").join("NVSMI").join("nvml.dll");
        let s:Vec<u16>=path.as_os_str().encode_wide().chain(Some(0)).collect();
        let h=unsafe{LoadLibraryExW(s.as_ptr(),ptr::null_mut(),0x100|0x800)};
        if h.is_null(){Err("NVIDIA NVML not installed in System32 or NVSMI".into())}else{Ok(Self(h))}
    }
    fn symbol(&self,n:&[u8])->Result<Raw,String>{
        let p=unsafe{GetProcAddress(self.0,n.as_ptr())};
        if p.is_null(){Err(format!("NVML export unavailable: {}",String::from_utf8_lossy(&n[..n.len()-1])))}else{Ok(p)}
    }
}
#[derive(Clone,Copy)]
pub struct Device(Raw);
pub struct Nvml { _lib:Lib,shutdown:Shutdown,lookup:Lookup,name:Name,temp:Temp }
impl Nvml {
    pub fn open()->Result<Self,String>{
        let lib=Lib::open()?;
        let init:Init=unsafe{mem::transmute(lib.symbol(b"nvmlInit_v2\0")?)};
        let shutdown:Shutdown=unsafe{mem::transmute(lib.symbol(b"nvmlShutdown\0")?)};
        let lookup:Lookup=unsafe{mem::transmute(lib.symbol(b"nvmlDeviceGetHandleByPciBusId_v2\0")?)};
        let name:Name=unsafe{mem::transmute(lib.symbol(b"nvmlDeviceGetName\0")?)};
        let temp:Temp=unsafe{mem::transmute(lib.symbol(b"nvmlDeviceGetTemperature\0")?)};
        let code=unsafe{init()};
        if code!=0{return Err(format!("NVML init error {code}"));}
        Ok(Self{_lib:lib,shutdown,lookup,name,temp})
    }
    pub fn device(&self,bdf:[u32;3],expected_name:&str)->Result<Device,String>{
        // D3DKMT exposes bus/device/function, but not PCI domain. Only try the
        // conventional domain 0 and require the same device name as the WDDM adapter.
        if bdf[0]>255||bdf[1]>31||bdf[2]>7{return Err("Invalid PCI address".into());}
        if !expected_name.to_ascii_lowercase().contains("nvidia"){return Err("Not an NVIDIA adapter".into());}
        let bus=CString::new(format!("00000000:{:02x}:{:02x}.{}",bdf[0],bdf[1],bdf[2])).map_err(|e|e.to_string())?;
        let mut d=ptr::null_mut();
        let code=unsafe{(self.lookup)(bus.as_ptr().cast(),&mut d)};
        if code!=0 || d.is_null(){return Err(format!("No NVML match at {bus:?}: {code}"));}
        let mut name=[0u8;256];
        let code=unsafe{(self.name)(d,name.as_mut_ptr().cast(),name.len() as u32)};
        if code!=0{return Err(format!("NVML name query error {code}"));}
        let end=name.iter().position(|&c|c==0).unwrap_or(name.len());
        let n=String::from_utf8_lossy(&name[..end]);
        if !n.trim().eq_ignore_ascii_case(expected_name.trim()){
            return Err(format!("NVML name mismatch: WDDM={expected_name}, NVML={n}"));
        }
        Ok(Device(d))
    }
    pub fn temperature(&self,d:Device)->Result<Option<f64>,i32>{
        let mut t=0u32;
        let code=unsafe{(self.temp)(d.0,0,&mut t)};
        if code!=0{return Err(code);}
        Ok((1..=150).contains(&t).then_some(t as f64))
    }
}
impl Drop for Nvml{fn drop(&mut self){unsafe{(self.shutdown)();}}}
