use serde::{Deserialize, Serialize};
use std::{fs, io::{self, Write}, path::{Path, PathBuf}, os::windows::ffi::OsStrExt};

pub const ACTIONS: [&str; 6] = ["Text", "Shortcut", "Launch app", "Macro", "Media", "Page"];
pub const KINDS: [&str; 5] = ["Type text", "Delay", "Shortcut", "Prompt", "Repeat"];
pub const LIMIT: usize = 20;
#[derive(Clone, Serialize, Deserialize)]
pub struct TileData { pub label: String, pub action: String }
#[derive(Clone, Serialize, Deserialize)]
pub struct BlockData { pub kind: String, pub detail: String }
#[derive(Clone, Serialize, Deserialize)]
pub struct Profile {
    version: u32, pub name: String, pub tiles: Vec<TileData>, pub blocks: Vec<BlockData>,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            version: 1, name: "Sample deck".into(),
            tiles: [("Hello","Text"),("Copy","Shortcut"),("Calculator","Launch app"),
                ("Screenshot","Shortcut"),("My macro","Macro"),("Play / pause","Media")]
                .into_iter().map(|(label,action)| TileData{label:label.into(),action:action.into()}).collect(),
            blocks: [("Type text","Hello!"),("Delay","500 ms"),("Type text","Hello again!")]
                .into_iter().map(|(kind,detail)|BlockData{kind:kind.into(),detail:detail.into()}).collect(),
        }
    }
}
impl Profile {
    fn valid(&self) -> bool {
        self.version == 1 && self.name.chars().count() <= 80 && self.tiles.len() == 6 &&
        self.tiles.iter().all(|t| t.label.chars().count()<=80 && ACTIONS.contains(&t.action.as_str())) &&
        self.blocks.len()<=LIMIT && self.blocks.iter().all(|b| KINDS.contains(&b.kind.as_str()) && b.detail.chars().count()<=160)
    }
    pub fn move_block(&mut self, from: i32, to: i32) -> bool {
        if from < 0 || from as usize >= self.blocks.len() { return false; }
        let to = to.clamp(0,self.blocks.len() as i32-1);
        if from==to {return false}
        let block=self.blocks.remove(from as usize); self.blocks.insert(to as usize,block); true
    }
}
pub fn path() -> io::Result<PathBuf> {
    let dir=std::env::var_os("LOCALAPPDATA").ok_or_else(||io::Error::other("LOCALAPPDATA is unavailable"))?;
    Ok(PathBuf::from(dir).join("EmojiPadRustPreview").join("profile.json"))
}
pub fn load(p: &Path) -> io::Result<Profile> {
    if fs::metadata(p)?.len()>65536 {return Err(io::Error::other("Profile too large"))}
    let data=fs::read(p)?;
    let profile:Profile=serde_json::from_slice(&data).map_err(io::Error::other)?;
    if !profile.valid() {return Err(io::Error::other("Invalid preview profile"))}
    Ok(profile)
}
#[link(name="kernel32")]
extern "system" { fn MoveFileExW(from:*const u16,to:*const u16,flags:u32)->i32; }
fn wide(p:&Path)->Vec<u16>{p.as_os_str().encode_wide().chain(Some(0)).collect()}
pub fn save(p:&Path, profile:&Profile)->io::Result<()>{
    if !profile.valid(){return Err(io::Error::other("Invalid preview data"))}
    fs::create_dir_all(p.parent().ok_or_else(||io::Error::other("Missing profile folder"))?)?;
    let temp=p.with_extension(format!("{}.tmp",std::process::id()));
    let mut f=fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
    let result=(|| {
        let data=serde_json::to_vec_pretty(profile).map_err(io::Error::other)?;
        f.write_all(&data)?; f.sync_all()?; drop(f);
        if unsafe{MoveFileExW(wide(&temp).as_ptr(),wide(p).as_ptr(),1|8)}==0 {return Err(io::Error::last_os_error())}
        Ok(())
    })();
    if result.is_err(){let _=fs::remove_file(temp);}
    result
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn defaults_and_roundtrip(){let p=Profile::default();assert!(p.valid());let data=serde_json::to_vec(&p).unwrap();let q:Profile=serde_json::from_slice(&data).unwrap();assert!(q.valid());}
    #[test] fn bounds(){let mut p=Profile::default();assert!(p.move_block(0,99));assert_eq!(p.blocks[2].detail,"Hello!");assert!(!p.move_block(-1,0));p.tiles.clear();assert!(!p.valid());}
}
