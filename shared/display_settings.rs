// Shared, narrowly scoped display preference. Editing this file can only
// affect the pad backlight; it cannot approve actions or write deck data.
use std::{fs,io::{Read,Write},path::{Path,PathBuf},os::windows::ffi::OsStrExt,time::{SystemTime,UNIX_EPOCH}};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Mode{FollowWindows,AlwaysOn,ManualOn,ManualOff}
impl Mode{
    pub fn parse(s:&str)->Option<Self>{Some(match s.trim(){"follow"=>Self::FollowWindows,"always"=>Self::AlwaysOn,"manual_on"=>Self::ManualOn,"manual_off"=>Self::ManualOff,_=>return None})}
    pub fn key(self)->&'static str{match self{Self::FollowWindows=>"follow",Self::AlwaysOn=>"always",Self::ManualOn=>"manual_on",Self::ManualOff=>"manual_off"}}
    pub fn label(self)->&'static str{match self{Self::FollowWindows=>"Follow Windows",Self::AlwaysOn=>"Always on",Self::ManualOn=>"Manual — on",Self::ManualOff=>"Manual — off"}}
    pub fn from_label(s:&str)->Option<Self>{[Self::FollowWindows,Self::AlwaysOn,Self::ManualOn,Self::ManualOff].into_iter().find(|m|m.label()==s)}
    pub fn desired(self,windows:Option<bool>)->bool{match self{Self::FollowWindows=>windows.unwrap_or(true),Self::AlwaysOn|Self::ManualOn=>true,Self::ManualOff=>false}}
}
pub const RELOAD:u32=0x8005;
fn path()->Result<PathBuf,String>{Ok(PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA unavailable")?).join("EmojiPadRustPreview").join("display-power-v1.txt"))}
pub fn load()->Mode{
    let Ok(p)=path()else{return Mode::AlwaysOn};
    match fs::File::open(p){
        Ok(f)=>{let mut s=String::new();if f.take(64).read_to_string(&mut s).is_ok(){Mode::parse(&s).unwrap_or(Mode::AlwaysOn)}else{Mode::AlwaysOn}},
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Mode::FollowWindows,
        Err(_)=>Mode::AlwaysOn,
    }
}
#[link(name="kernel32")]extern "system"{fn MoveFileExW(from:*const u16,to:*const u16,flags:u32)->i32;}
fn wide(p:&Path)->Vec<u16>{p.as_os_str().encode_wide().chain(Some(0)).collect()}
pub fn save(mode:Mode)->Result<(),String>{
    let p=path()?;fs::create_dir_all(p.parent().ok_or("Settings folder unavailable")?).map_err(|e|e.to_string())?;
    let n=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let temp=p.with_extension(format!("{}-{n}.tmp",std::process::id()));
    let result=(||->Result<(),String>{
        let mut f=fs::OpenOptions::new().create_new(true).write(true).open(&temp).map_err(|e|e.to_string())?;
        f.write_all(mode.key().as_bytes()).and_then(|_|f.sync_all()).map_err(|e|e.to_string())?;
        drop(f);
        if unsafe{MoveFileExW(wide(&temp).as_ptr(),wide(&p).as_ptr(),1|8)}==0{return Err(std::io::Error::last_os_error().to_string())}
        Ok(())
    })();
    if result.is_err(){let _=fs::remove_file(temp);}
    result
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn safe_display_policy(){
        assert!(Mode::FollowWindows.desired(None));assert!(!Mode::FollowWindows.desired(Some(false)));assert!(Mode::FollowWindows.desired(Some(true)));
        assert!(Mode::AlwaysOn.desired(Some(false)));assert!(!Mode::ManualOff.desired(Some(true)));
        for m in [Mode::AlwaysOn,Mode::FollowWindows,Mode::ManualOn,Mode::ManualOff]{assert_eq!(Mode::parse(m.key()),Some(m));assert_eq!(Mode::from_label(m.label()),Some(m));}
        assert!(Mode::parse("bad").is_none());
    }
}
