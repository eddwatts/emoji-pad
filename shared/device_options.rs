// Machine-local preferences, never part of a deck/profile. Default clicker off.
use serde::{Deserialize,Serialize};
use std::{fs,io::{Read,Write},path::{Path,PathBuf},os::windows::ffi::OsStrExt,time::{SystemTime,UNIX_EPOCH}};
pub const RELOAD:u32=0x8062;
#[derive(Clone,Copy,Debug,Deserialize,Serialize,PartialEq,Eq)]
#[serde(default,deny_unknown_fields)]
pub struct Options{pub clicker:bool,pub standby:bool}
impl Default for Options{fn default()->Self{Self{clicker:false,standby:true}}}
fn path()->Result<PathBuf,String>{Ok(crate::actions::profile_path().map_err(|e|e.to_string())?.with_file_name("device-options-v1.json"))}
pub fn load()->Options{
    let r=(||->Result<Options,String>{
        let mut b=Vec::new();fs::File::open(path()?).map_err(|e|e.to_string())?.take(4097).read_to_end(&mut b).map_err(|e|e.to_string())?;
        if b.len()>4096{return Err("Invalid preferences".into())}
        serde_json::from_slice(&b).map_err(|e|e.to_string())
    })();r.unwrap_or_default()
}
#[link(name="kernel32")]extern "system"{fn MoveFileExW(from:*const u16,to:*const u16,flags:u32)->i32;}
fn wide(p:&Path)->Vec<u16>{p.as_os_str().encode_wide().chain(Some(0)).collect()}
pub fn atomic_write(p:&Path,bytes:&[u8])->Result<(),String>{
    fs::create_dir_all(p.parent().ok_or("Settings folder unavailable")?).map_err(|e|e.to_string())?;
    let n=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let temp=p.with_extension(format!("{}-{n}.tmp",std::process::id()));
    let result=(||->Result<(),String>{
        let mut f=fs::OpenOptions::new().create_new(true).write(true).open(&temp).map_err(|e|e.to_string())?;
        f.write_all(bytes).and_then(|_|f.sync_all()).map_err(|e|e.to_string())?;drop(f);
        if unsafe{MoveFileExW(wide(&temp).as_ptr(),wide(p).as_ptr(),1|8)}==0{return Err(std::io::Error::last_os_error().to_string())}Ok(())
    })();
    if result.is_err(){let _=fs::remove_file(temp);}result
}
pub fn save(options:Options)->Result<(),String>{atomic_write(&path()?,&serde_json::to_vec(&options).map_err(|e|e.to_string())?)}
#[test] fn defaults_and_invalid(){
    assert_eq!(serde_json::from_str::<Options>("{}").unwrap(),Options{clicker:false,standby:true});
    assert!(serde_json::from_str::<Options>(r#"{"clicker":"true"}"#).is_err());
}
