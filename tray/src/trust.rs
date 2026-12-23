// Windows current-user DPAPI. Approval is a local consent record, not a defence
// against malware already executing as this Windows user.
use std::{ffi::c_void,io::{Read,Write},path::PathBuf,ptr,os::windows::ffi::OsStrExt};
use zeroize::Zeroize;
#[repr(C)] struct Blob{len:u32,data:*mut u8}
#[link(name="crypt32")]
extern "system"{
    fn CryptProtectData(input:*const Blob,description:*const u16,entropy:*const Blob,reserved:*mut c_void,prompt:*mut c_void,flags:u32,out:*mut Blob)->i32;
    fn CryptUnprotectData(input:*const Blob,description:*mut *mut u16,entropy:*const Blob,reserved:*mut c_void,prompt:*mut c_void,flags:u32,out:*mut Blob)->i32;
}
#[link(name="kernel32")]
extern "system"{fn LocalFree(p:*mut c_void)->*mut c_void;fn MoveFileExW(from:*const u16,to:*const u16,flags:u32)->i32;}
fn transform(data:&[u8],protect:bool)->Result<Vec<u8>,String>{
    if data.is_empty()||data.len()>65536{return Err("Invalid protected data length".into());}
    let input=Blob{len:data.len() as u32,data:data.as_ptr() as *mut u8};
    let mut out=Blob{len:0,data:ptr::null_mut()};
    unsafe{
        let ok=if protect{CryptProtectData(&input,ptr::null(),ptr::null(),ptr::null_mut(),ptr::null_mut(),1,&mut out)}
        else{CryptUnprotectData(&input,ptr::null_mut(),ptr::null(),ptr::null_mut(),ptr::null_mut(),1,&mut out)};
        if ok==0{return Err("Windows DPAPI operation failed".into());}
        if out.data.is_null(){return Err("Empty DPAPI result".into());}
        let b=std::slice::from_raw_parts_mut(out.data,out.len as usize);
        let result=if b.len()<=65536{Ok(b.to_vec())}else{Err("Protected data exceeds limit".into())};
        b.zeroize();LocalFree(out.data.cast());result
    }
}
pub fn protect(data:&[u8])->Result<Vec<u8>,String>{transform(data,true)}
pub fn unprotect(data:&[u8])->Result<Vec<u8>,String>{transform(data,false)}
fn path()->Result<PathBuf,String>{Ok(crate::actions::profile_path().map_err(|e|e.to_string())?.with_file_name("approval-v4.dpapi"))}
fn record(serial:&str,hash:[u8;32])->Vec<u8>{
    let mut b=b"EmojiPad-approval-v4\0".to_vec();b.extend_from_slice(serial.to_ascii_uppercase().as_bytes());b.extend_from_slice(&hash);b
}
pub fn matches(serial:&str,hash:[u8;32])->bool{
    (||->Result<bool,String>{
        let mut b=Vec::new();std::fs::File::open(path()?).map_err(|e|e.to_string())?.take(65537).read_to_end(&mut b).map_err(|e|e.to_string())?;
        Ok(unprotect(&b)?==record(serial,hash))
    })().unwrap_or(false)
}
pub fn forget()->Result<(),String>{
    match std::fs::remove_file(path()?){Ok(())=>Ok(()),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),Err(e)=>Err(format!("Could not remove remembered approval: {e}. Delete approval-v4.dpapi before restarting."))}
}
pub fn remember(serial:&str,hash:[u8;32])->Result<(),String>{
    let p=path()?;let parent=p.parent().ok_or("Approval folder missing")?;
    std::fs::create_dir_all(parent).map_err(|e|e.to_string())?;
    let b=transform(&record(serial,hash),true)?;
    let tmp=p.with_extension(format!("{}.tmp",std::process::id()));
    let result=(||{
        let mut f=std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(|e|e.to_string())?;
        f.write_all(&b).map_err(|e|e.to_string())?;f.sync_all().map_err(|e|e.to_string())?;drop(f);
        let wide=|p:&std::path::Path|p.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<u16>>();
        if unsafe{MoveFileExW(wide(&tmp).as_ptr(),wide(&p).as_ptr(),1|8)}==0{return Err("Could not save remembered approval".into());}Ok(())
    })();
    if result.is_err(){let _=std::fs::remove_file(tmp);}
    result
}
#[cfg(test)]mod tests{use super::*;#[test]fn record_binds_serial_and_digest(){assert_ne!(record("AAAAAAAAAAAA",[1;32]),record("BBBBBBBBBBBB",[1;32]));assert_ne!(record("AAAAAAAAAAAA",[1;32]),record("AAAAAAAAAAAA",[2;32]));assert_eq!(record("aaaaaaaaaaaa",[1;32]),record("AAAAAAAAAAAA",[1;32]));}#[test]fn dpapi_roundtrip(){let d=b"test approval";assert_eq!(unprotect(&transform(d,true).unwrap()).unwrap(),d);}}
