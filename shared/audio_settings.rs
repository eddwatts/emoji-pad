use std::{fs,io::{Read,Write},path::{Path,PathBuf},os::windows::ffi::OsStrExt,time::{SystemTime,UNIX_EPOCH}};
pub const RELOAD:u32=0x8006;
pub const DEFAULT:usize=30;
pub const LIMITS:[usize;4]=[10,20,30,60];
fn path()->Result<PathBuf,String>{Ok(PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA unavailable")?).join("EmojiPadRustPreview").join("audio-cache-v1.txt"))}
pub fn load()->usize{
    let Ok(p)=path()else{return DEFAULT};
    let Ok(f)=fs::File::open(p)else{return DEFAULT};
    let mut s=String::new();
    if f.take(16).read_to_string(&mut s).is_err(){return DEFAULT}
    s.trim().parse::<usize>().ok().filter(|n|LIMITS.contains(n)).unwrap_or(DEFAULT)
}
#[link(name="kernel32")]extern "system"{fn MoveFileExW(from:*const u16,to:*const u16,flags:u32)->i32;}
fn wide(p:&Path)->Vec<u16>{p.as_os_str().encode_wide().chain(Some(0)).collect()}
pub fn save(limit:usize)->Result<(),String>{
    if !LIMITS.contains(&limit){return Err("Invalid cache limit".into())}
    let p=path()?;fs::create_dir_all(p.parent().ok_or("Settings folder unavailable")?).map_err(|e|e.to_string())?;
    let n=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let temp=p.with_extension(format!("{}-{n}.tmp",std::process::id()));
    let result=(||->Result<(),String>{
        let mut f=fs::OpenOptions::new().create_new(true).write(true).open(&temp).map_err(|e|e.to_string())?;
        f.write_all(limit.to_string().as_bytes()).and_then(|_|f.sync_all()).map_err(|e|e.to_string())?;
        drop(f);
        if unsafe{MoveFileExW(wide(&temp).as_ptr(),wide(&p).as_ptr(),1|8)}==0{return Err(std::io::Error::last_os_error().to_string())}
        Ok(())
    })();
    if result.is_err(){let _=fs::remove_file(temp);}
    result
}
