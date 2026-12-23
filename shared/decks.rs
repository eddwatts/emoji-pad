// Native deck metadata; original files and compiled artwork are immutable.
use serde::{Deserialize,Serialize};
use std::{collections::BTreeSet,fs,io::{Read},path::{Path,PathBuf}};
pub type Result<T>=std::result::Result<T,String>;
#[derive(Clone,Debug,Deserialize,Serialize)]
pub struct Asset {pub length:u32,pub crc:u32,pub sha256:String}
#[derive(Clone,Debug,Deserialize,Serialize)]
pub struct Button {pub id:u16,pub label:String,pub action:String,pub value:String,pub plugin:String,pub command:String,pub target:String}
#[derive(Clone,Debug,Deserialize,Serialize)]
pub struct Page {pub page:u8,pub name:String,pub visibility:String,pub exe:String,pub nav_mode:u8,pub nav:String,pub image:Asset,pub manifest:Asset,pub buttons:Option<Vec<Button>>}
#[derive(Clone,Debug,Deserialize,Serialize)]
pub struct Bundle {pub version:u32,pub serial:String,pub actions_sha256:String,pub selected:u8,pub pages:Vec<Page>}
#[derive(Clone,Debug,Deserialize,Serialize,PartialEq,Eq)]
pub struct Rule {pub page:u8,pub visibility:String,pub exe:String}
#[derive(Clone,Debug,Deserialize,Serialize,PartialEq,Eq)]
pub struct Rules {pub version:u32,pub pages:Vec<Rule>}
fn hex(s:&str,n:usize)->bool{s.len()==n&&s.bytes().all(|c|c.is_ascii_hexdigit())}
pub fn root()->Result<PathBuf>{Ok(PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA unavailable")?).join("EmojiPadRustPreview").join("deck-v5"))}
pub fn read_limited(p:&Path,max:usize)->Result<Vec<u8>>{
    let mut b=Vec::new();fs::File::open(p).map_err(|e|format!("{}: {e}",p.display()))?.take(max as u64+1).read_to_end(&mut b).map_err(|e|e.to_string())?;
    if b.len()>max{return Err("File exceeds limit".into())}Ok(b)
}
pub fn exe_name(s:&str)->Option<String>{
    let name=s.rsplit(['\\','/']).next()?;
    if s.len()>1024||s.chars().any(|c|c.is_control()||c=='"')||name.len()<5||!name.to_ascii_lowercase().ends_with(".exe"){return None}
    Some(name.to_ascii_lowercase())
}
impl Bundle{
    pub fn load(root:&Path)->Result<Self>{
        Self::from_bytes(&read_limited(&root.join("bundle.json"),2*1024*1024)?)
    }
    pub fn from_bytes(bytes:&[u8])->Result<Self>{
        let b:Self=serde_json::from_slice(bytes).map_err(|e|e.to_string())?;
        if b.version!=1||!hex(&b.serial,12)||!hex(&b.actions_sha256,64)||b.pages.is_empty()||b.pages.len()>32{return Err("Invalid bundle header".into())}
        let mut ids=BTreeSet::new();
        for p in &b.pages{
            if p.page==0||!ids.insert(p.page)||p.name.is_empty()||p.name.len()>24||!p.name.bytes().all(|c|(32..127).contains(&c))||
            p.nav_mode>2||p.nav.len()!=1536||p.image.length!=480*232*2||p.manifest.length<48||p.manifest.length>48+40*24+65536||!hex(&p.image.sha256,64)||!hex(&p.manifest.sha256,64){return Err("Invalid page metadata".into())}
            if let Some(buttons)=&p.buttons {
                let mut ids=BTreeSet::new();
                if buttons.len()>24||buttons.iter().any(|x|x.id==0||!ids.insert(x.id)||x.label.chars().count()>50||x.action.len()>32){return Err("Invalid button metadata".into())}
            }
        }
        if !ids.contains(&b.selected){return Err("Invalid selected deck".into())}
        b.defaults().validate(&b)?;Ok(b)
    }
    pub fn defaults(&self)->Rules{Rules{version:1,pages:self.pages.iter().map(|p|Rule{page:p.page,visibility:p.visibility.clone(),exe:p.exe.clone()}).collect()}}
    pub fn page(&self,id:u8)->&Page{self.pages.iter().find(|p|p.page==id).expect("validated page ID")}
}
impl Rules{
    pub fn load(root:&Path,b:&Bundle)->Result<Self>{
        let p=root.join("visibility.json");
        let r=if !p.exists(){b.defaults()}else{serde_json::from_slice(&read_limited(&p,65536)?).map_err(|e|e.to_string())?};
        r.validate(b)?;Ok(r)
    }
    pub fn validate(&self,b:&Bundle)->Result<()>{
        let ids:BTreeSet<_>=self.pages.iter().map(|p|p.page).collect();
        let expected:BTreeSet<_>=b.pages.iter().map(|p|p.page).collect();
        if self.version!=1||ids!=expected||self.pages.len()!=b.pages.len()||
           !self.pages.iter().any(|p|p.visibility=="show")||
           self.pages.iter().any(|p|!matches!(p.visibility.as_str(),"show"|"hide"|"auto")||p.exe.len()>1024||p.exe.chars().any(char::is_control)||(p.visibility=="auto"&&exe_name(&p.exe).is_none())){
            return Err("Invalid visibility rules; keep at least one Show deck; Auto needs an EXE".into())
        }Ok(())
    }
    pub fn plan(&self,running:&BTreeSet<String>,selected:u8)->(Vec<u8>,Vec<u8>,u8){
        let visible=|p:&Rule|p.visibility=="show"||(p.visibility=="auto"&&exe_name(&p.exe).is_some_and(|n|running.contains(&n)));
        let candidates:Vec<_>=self.pages.iter().filter(|x|visible(x)).map(|x|x.page).collect();
        let selected=if candidates.contains(&selected){selected}else{self.pages.iter().find(|p|p.visibility=="show").unwrap().page};
        let mut resident:Vec<_>=candidates.iter().copied().take(16).collect();
        if !resident.contains(&selected){*resident.last_mut().unwrap()=selected;}
        for r in self.pages.iter().filter(|p|p.visibility=="auto"&&!visible(p)){
            if resident.len()==16{break}resident.push(r.page);
        }
        let visible=candidates.into_iter().filter(|p|resident.contains(p)).collect();
        (resident,visible,selected)
    }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn process_names(){assert_eq!(exe_name(r"C:\Program Files\obs-studio\bin\64bit\OBS64.exe").as_deref(),Some("obs64.exe"));assert!(exe_name("obs64.exe --arg").is_none());}
 #[test]fn visible_fallback(){let r=Rules{version:1,pages:vec![Rule{page:1,visibility:"show".into(),exe:"".into()},Rule{page:7,visibility:"auto".into(),exe:"obs64.exe".into()}]};let mut run=BTreeSet::new();assert_eq!(r.plan(&run,7),(vec![1,7],vec![1],1));run.insert("obs64.exe".into());assert_eq!(r.plan(&run,7),(vec![1,7],vec![1,7],7));}
}

// An edited bundle requires verified sync on each new USB session. The guard is
// persistent so a power loss or interrupted publication is fail-closed.
pub fn edit_guard()->Result<PathBuf>{Ok(root()?.with_file_name("native-edited.guard"))}
pub fn requires_sync()->bool{
    match edit_guard().and_then(|p|fs::metadata(p).map(|_|true).or_else(|e|if e.kind()==std::io::ErrorKind::NotFound{Ok(false)}else{Err(e)}).map_err(|e|e.to_string())){Ok(v)=>v,Err(_)=>true}
}
