// Optional read-only CPU temperature via the official, installed PawnIO library.
// No driver install, no write operations, no custom module or generic ioctl CLI.
use crate::math::{amd_temperature, intel_temperature};
use std::{ffi::c_void, io::{self,Read}, mem, os::windows::ffi::OsStrExt, path::PathBuf, ptr};

type Handle = *mut c_void;
type Open = unsafe extern "system" fn(*mut Handle) -> i32;
type Load = unsafe extern "system" fn(Handle, *const u8, usize) -> i32;
type Execute = unsafe extern "system" fn(Handle, *const u8, *const u64, usize, *mut u64, usize, *mut usize) -> i32;
type Close = unsafe extern "system" fn(Handle) -> i32;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;
    fn GetProcAddress(module: Handle, name: *const u8) -> *mut c_void;
    fn FreeLibrary(module: Handle) -> i32;
    fn CreateMutexW(attrs: *const c_void, owner: i32, name: *const u16) -> Handle;
    fn WaitForSingleObject(handle: Handle, ms: u32) -> u32;
    fn ReleaseMutex(handle: Handle) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
}

// Re-check the pinned official release modules at runtime, not just at download.
// BCryptHash is available on the Windows 10/11 systems targeted by this probe.
#[link(name="bcrypt")]
extern "system" {
    fn BCryptOpenAlgorithmProvider(handle:*mut Handle,id:*const u16,implementation:*const u16,flags:u32)->i32;
    fn BCryptHash(handle:Handle,secret:*const u8,secret_len:u32,input:*const u8,input_len:u32,output:*mut u8,output_len:u32)->i32;
    fn BCryptCloseAlgorithmProvider(handle:Handle,flags:u32)->i32;
}
fn verify_module(filename:&str,data:&[u8])->Result<(),String>{
    let expected=match filename{
        "AMDFamily17.bin"=>"DAE74615761B78BDF064DFB3E136252DDCC6FC727D88F14738D0E5800D427A91",
        "IntelMSR.bin"=>"D6ED85D65AB17A22F813EF98207D6D537155EE2DED5976A21CB48413C9B92E5F",
        _=>return Err("Unexpected module filename".into()),
    };
    let algorithm:Vec<u16>="SHA256".encode_utf16().chain(Some(0)).collect();
    let mut h=ptr::null_mut();
    let r=unsafe{BCryptOpenAlgorithmProvider(&mut h,algorithm.as_ptr(),ptr::null(),0)};
    if r<0 || h.is_null(){return Err(format!("SHA256 provider unavailable: NTSTATUS 0x{:08X}",r as u32));}
    let mut digest=[0u8;32];
    let r=unsafe{BCryptHash(h,ptr::null(),0,data.as_ptr(),data.len() as u32,digest.as_mut_ptr(),32)};
    unsafe{BCryptCloseAlgorithmProvider(h,0);}
    if r<0{return Err(format!("Module hash failed: NTSTATUS 0x{:08X}",r as u32));}
    let actual=digest.iter().map(|b|format!("{b:02X}")).collect::<Vec<_>>().join("");
    if actual!=expected{return Err(format!("{filename} SHA256 mismatch; use Fetch-PawnIO-Modules.ps1 to retrieve the pinned modules"));}
    Ok(())
}

struct Library(Handle);
impl Drop for Library {
    fn drop(&mut self) { if !self.0.is_null() { unsafe { FreeLibrary(self.0); } } }
}
impl Library {
    fn symbol(&self, name: &[u8]) -> Result<*mut c_void, String> {
        let p = unsafe { GetProcAddress(self.0, name.as_ptr()) };
        if p.is_null() { Err(format!("Missing PawnIO export {}", String::from_utf8_lossy(&name[..name.len()-1]))) } else { Ok(p) }
    }
}

struct CpuMutex(Handle);
impl CpuMutex {
    fn acquire() -> Result<Self,String> {
        let name: Vec<u16> = "Global\\Access_PCI\0".encode_utf16().collect();
        let h = unsafe { CreateMutexW(ptr::null(), 0, name.as_ptr()) };
        if h.is_null() { return Err(format!("PCI coordination mutex: {}", io::Error::last_os_error())); }
        match unsafe { WaitForSingleObject(h, 250) } {
            0 | 0x80 => Ok(Self(h)),
            result => { unsafe { CloseHandle(h); } Err(format!("PCI coordination unavailable (0x{result:X})")) }
        }
    }
}
impl Drop for CpuMutex { fn drop(&mut self) { unsafe { ReleaseMutex(self.0); CloseHandle(self.0); } } }

#[derive(Clone, Copy)]
enum Vendor { Amd, Intel }

pub struct CpuTemp {
    handle: Handle,
    exec: Execute,
    close: Close,
    vendor: Vendor,
    intel_target: Option<u64>,
    _lib: Library,
}

impl Drop for CpuTemp {
    fn drop(&mut self) { unsafe { (self.close)(self.handle); } }
}

impl CpuTemp {
    pub fn open(vendor: &str, family: u32, intel_package: bool) -> Result<Self, String> {
        let (kind, file) = match vendor {
            "AuthenticAMD" if matches!(family, 0x17 | 0x19 | 0x1a) => (Vendor::Amd, "AMDFamily17.bin"),
            "GenuineIntel" if intel_package => (Vendor::Intel, "IntelMSR.bin"),
            _ => return Err("CPU family/package thermal capability not supported by this probe".into()),
        };
        // Use the x64 official installation path, never DLL search through the current directory.
        let program_files = std::env::var_os("ProgramW6432").or_else(|| std::env::var_os("ProgramFiles"))
            .ok_or("Program Files path unavailable")?;
        let lib_path = PathBuf::from(program_files).join("PawnIO").join("PawnIOLib.dll");
        if !lib_path.is_file(){return Err("PawnIO not installed (official DLL not found)".into());}
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let base = exe.parent().ok_or("No executable directory")?;
        let candidate = base.join("modules").join(file);
        let module_file = std::fs::File::open(&candidate).map_err(|e| format!("{}: {e}; run Fetch-PawnIO-Modules.ps1 first", candidate.display()))?;
        let mut data=Vec::new();
        module_file.take(1024*1024+1).read_to_end(&mut data).map_err(|e|e.to_string())?;
        if data.is_empty() || data.len() > 1024 * 1024 { return Err("Unexpected module size".into()); }
        verify_module(file,&data)?;
        let wide: Vec<u16> = lib_path.as_os_str().encode_wide().chain(Some(0)).collect();
        let lib = Library(unsafe { LoadLibraryExW(wide.as_ptr(), ptr::null_mut(), 0x100 | 0x800) });
        if lib.0.is_null() { return Err(format!("Official PawnIO DLL not available at {}: {}", lib_path.display(), io::Error::last_os_error())); }
        let open: Open = unsafe { mem::transmute(lib.symbol(b"pawnio_open\0")?) };
        let load: Load = unsafe { mem::transmute(lib.symbol(b"pawnio_load\0")?) };
        let exec: Execute = unsafe { mem::transmute(lib.symbol(b"pawnio_execute\0")?) };
        let close: Close = unsafe { mem::transmute(lib.symbol(b"pawnio_close\0")?) };
        let mut handle = ptr::null_mut();
        let hr = unsafe { open(&mut handle) };
        if hr < 0 || handle.is_null() || handle as isize == -1 {
            return Err(format!("PawnIO open: HRESULT 0x{:08X}; is official driver installed and this console elevated?", hr as u32));
        }
        let hr = unsafe { load(handle, data.as_ptr(), data.len()) };
        if hr < 0 { unsafe { close(handle); } return Err(format!("PawnIO module rejected: HRESULT 0x{:08X}", hr as u32)); }
        let mut result = Self { handle, exec, close, vendor: kind, intel_target: None, _lib: lib };
        if matches!(kind, Vendor::Intel) {
            result.intel_target = Some(result.read(b"ioctl_read_msr\0", 0x1a2)?);
        }
        Ok(result)
    }

    fn read(&self, name: &[u8], register: u64) -> Result<u64,String> {
        let mut value = 0u64;
        let mut written = 0usize;
        let hr = unsafe { (self.exec)(self.handle, name.as_ptr(), &register, 1, &mut value, 1, &mut written) };
        if hr < 0 || written != 1 { return Err(format!("Read failed (HRESULT 0x{:08X}, values {written})", hr as u32)); }
        Ok(value)
    }

    pub fn sample(&self) -> Result<f64, String> {
        match self.vendor {
            Vendor::Amd => {
                let _lock = CpuMutex::acquire()?;
                let value = self.read(b"ioctl_read_smn\0", 0x00059800)? as u32;
                amd_temperature(value).ok_or_else(|| format!("AMD Tctl invalid (0x{value:08X})"))
            }
            Vendor::Intel => {
                let status = self.read(b"ioctl_read_msr\0", 0x1b1)?;
                intel_temperature(self.intel_target.unwrap_or(0), status)
                    .ok_or_else(|| format!("Intel package sensor invalid (status 0x{status:X})"))
            }
        }
    }

    pub fn label(&self) -> &'static str {
        match self.vendor { Vendor::Amd => "AMD Tctl", Vendor::Intel => "Intel package" }
    }
}
