// Native draft model. Imported unknown metadata and exact local macro bytes are
// retained. Nothing is written until an explicit, validated publication.
use crate::{actions::{self,Action,Binding,Profile},decks::{self,Asset,Bundle,Page,Rule,Rules,Result},render,macro_compiler};
use serde::{Deserialize,Serialize};
use serde_json::Value;
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},fs,io::Write,path::{Path,PathBuf},os::windows::{ffi::OsStrExt,fs::MetadataExt},ffi::c_void,ptr,time::{SystemTime,UNIX_EPOCH}};
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="PascalCase")]
pub struct Button{
    pub id:u16,pub x:i32,pub y:i32,pub width:i32,pub height:i32,pub label:String,
    #[serde(default)]pub image_path:String,
    #[serde(default="classic")]pub style:String,
    pub action:String,#[serde(default)]pub action_value:String,
    #[serde(default)]pub macro_xml:String,
    #[serde(default)]pub plugin_id:String,#[serde(default)]pub plugin_action:String,#[serde(default)]pub plugin_target:String,
    #[serde(flatten)]pub extra:BTreeMap<String,Value>,
}
fn classic()->String{"classic".into()}
impl Button{
    pub fn new(id:u16,x:i32,y:i32,w:i32,h:i32)->Self{Self{id,x,y,width:w,height:h,label:"Button".into(),image_path:String::new(),style:classic(),action:"none".into(),action_value:String::new(),macro_xml:String::new(),plugin_id:String::new(),plugin_action:String::new(),plugin_target:String::new(),extra:BTreeMap::new()}}
    pub fn validate(&self)->Result<()>{
        // Match the legacy .NET library: captions may contain line breaks.
        // They are display data, not executable, and the host binding caption is
        // separately sanitised. Never destroy imported label text on load.
        if self.id==0{return Err("Button ID must be nonzero".into())}
        if self.x<0||self.y<0||self.width<16||self.height<16||self.width>480||self.height>232||self.x>480-self.width||self.y>232-self.height{
            return Err(format!("Button {}: position {}, {}, dimensions {}×{} must fit 480×232 (minimum 16×16)",self.id,self.x,self.y,self.width,self.height))
        }
        if self.label.encode_utf16().count()>50{return Err(format!("Button {}: label has {} UTF-16 units (maximum 50)",self.id,self.label.encode_utf16().count()))}
        if !matches!(self.style.as_str(),"classic"|"image"){return Err(format!("Button {}: unsupported artwork style",self.id))}
        Ok(())
    }
    pub fn sound_volume(&self)->Result<u8>{
        match self.extra.get("SoundVolume"){
            None=>Ok(100),
            Some(v)=>v.as_u64().filter(|&n|n<=100).map(|n|n as u8).ok_or("Sound volume must be 0–100".into())
        }
    }
    pub fn action_fields(&self)->(&str,&str,&str,&str,&str,&str){(&self.action,&self.action_value,&self.plugin_id,&self.plugin_action,&self.plugin_target,&self.macro_xml)}
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="PascalCase")]
pub struct Deck{
    pub id:String,pub name:String,pub page_id:u8,pub columns:i32,pub rows:i32,
    pub visibility:String,#[serde(default)]pub auto_executable:String,
    pub background_color:String,#[serde(default)]pub background_path:String,
    pub buttons:Option<Vec<Button>>,#[serde(flatten)]pub extra:BTreeMap<String,Value>,
}
impl Deck{
    pub fn sound_cache(&self)->bool{self.extra.get("SoundCache").and_then(Value::as_bool).unwrap_or(true)}
    pub fn set_sound_cache(&mut self,enabled:bool){if enabled{self.extra.remove("SoundCache");}else{self.extra.insert("SoundCache".into(),Value::Bool(false));}}

    pub fn validate(&self)->Result<()>{
        if self.page_id==0||self.name.trim().is_empty()||self.name.len()>24||!self.name.bytes().all(|c|(32..127).contains(&c))||
          self.background_color.len()!=7||!self.background_color.starts_with('#')||!self.background_color[1..].bytes().all(|c|c.is_ascii_hexdigit())||
          !matches!(self.visibility.as_str(),"show"|"hide"|"auto")||self.auto_executable.len()>1024||self.auto_executable.chars().any(char::is_control)||self.visibility=="auto"&&decks::exe_name(&self.auto_executable).is_none(){return Err("Invalid name, background or visibility; Auto needs an EXE".into())}
        if let Some(b)=&self.buttons{let mut ids=BTreeSet::new();if b.len()>24{return Err("Maximum 24 buttons".into())}for b in b{b.validate().map_err(|e|format!("Page {} ({}) — {e}",self.page_id,self.name))?;if !ids.insert(b.id){return Err("Duplicate button ID".into())}}}Ok(())
    }
    pub fn materialise(&mut self)->&mut Vec<Button>{
        let c=if self.columns==4{4}else{3};
        self.buttons.get_or_insert_with(||{
            (0..c*2).map(|i|{let mut b=Button::new((i+1) as u16,if c==3{28+i%c*160}else{10+i%c*120},12+i/c*116,if c==3{104}else{100},92);b.label=["Notepad","Browser","Calculator","Music","Capture","Settings","Button 7","Button 8"][i as usize].into();if i==0{b.action="launch".into();b.action_value="notepad.exe".into()}b}).collect()
        })
    }
    pub fn blank(page_id:u8)->Self{Self{id:format!("rust-page-{page_id}"),name:format!("Page {page_id}"),page_id,columns:3,rows:2,visibility:"show".into(),auto_executable:String::new(),background_color:"#19304C".into(),background_path:String::new(),buttons:Some(Vec::new()),extra:BTreeMap::new()}}
}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(rename_all="PascalCase")]
struct Library{version:u32,selected_deck_id:String,decks:Vec<Deck>}
pub type Key=(u8,u16);
#[derive(Clone)]
pub struct Draft{
    pub root:PathBuf,pub bundle:Bundle,pub pages:Vec<Deck>,
    pub original:BTreeMap<u8,Deck>,
    pub macros:BTreeMap<Key,Vec<u8>>,pub bindings:BTreeMap<Key,Binding>,
    pub emoji:bool,pub dirty:bool,
    macro_dirty:BTreeSet<u8>,
    // Store baseline digest so an external edit can't be silently overwritten.
    baseline_bundle:String,baseline_rules:Rules,
    pub source_page:BTreeMap<u8,u8>, // duplicate may reuse original navigation artwork
    pub allocated:BTreeSet<u8>,
}
pub fn digest(b:&[u8])->String{Sha256::digest(b).iter().map(|x|format!("{x:02x}")).collect::<Vec<_>>().join("")}
pub fn crc32(b:&[u8])->u32{let mut crc=!0u32;for &x in b{crc^=x as u32;for _ in 0..8{crc=(crc>>1)^if crc&1!=0{0xedb88320}else{0};}}!crc}
fn asset(b:&[u8])->Asset{Asset{length:b.len() as u32,crc:crc32(b),sha256:digest(b)}}
fn read_asset(root:&Path,id:u8,kind:&str,a:&Asset)->Result<Vec<u8>>{
    let bytes=decks::read_limited(&root.join(format!("{id}-{kind}.bin")),a.length as usize)?;
    if bytes.len()!=a.length as usize||crc32(&bytes)!=a.crc||digest(&bytes)!=a.sha256.to_ascii_lowercase(){return Err(format!("Page {id} {kind} checksum mismatch"))}Ok(bytes)
}
fn u16_at(b:&[u8],i:usize)->u16{u16::from_le_bytes([b[i],b[i+1]])}
fn u32_at(b:&[u8],i:usize)->u32{u32::from_le_bytes(b[i..i+4].try_into().unwrap())}
fn macro_blobs(b:&[u8],page:u8,image_crc:u32)->Result<BTreeMap<Key,Vec<u8>>>{
    if b.len()<48||(&b[..4]!=b"SDP3"&& &b[..4]!=b"SDP4")||b[4]!=(if &b[..4]==b"SDP4"{4}else{3})||b[44]!=page||b[5]>24||u32_at(b,8)!=(0x70000000|page as u32)||u32_at(b,12)!=image_crc{return Err("Invalid source manifest".into())}
    let n=b[5] as usize;let base=48+40*n;if b.len()<base{return Err("Truncated manifest".into())}
    let mut v=b.to_vec();v[40..44].fill(0);if crc32(&v)!=u32_at(b,40){return Err("Bad internal manifest CRC".into())}
    let mut entries=Vec::new();let mut ids=BTreeSet::new();
    for j in 0..n{
        let off=48+40*j;let id=u16_at(b,off);if id==0||!ids.insert(id){return Err("Duplicate manifest button ID".into())}
        if b[off+34]&4!=0{let m=u32_at(b,off+35) as usize;if b[4]!=4||m<base||m>=b.len(){return Err("Bad macro offset".into())}entries.push((m,id));}
    }
    entries.sort_unstable();
    if entries.is_empty(){if b.len()!=base{return Err("Unexpected manifest tail".into())}}
    else if entries[0].0!=base{return Err("Unexpected macro padding".into())}
    let mut out=BTreeMap::new();
    for (i,&(start,id)) in entries.iter().enumerate(){let end=entries.get(i+1).map_or(b.len(),|x|x.0);if end<=start||end-start<24||end-start>16384||(end-start-16)%8!=0||&b[start..start+4]!=b"EMAC"||u32_at(b,start+8) as usize!=end-start||crc32(&b[start+16..end])!=u32_at(b,start+12){return Err("Invalid preserved macro bytes".into())}out.insert((page,id),b[start..end].to_vec());}
    Ok(out)
}
fn manifest(d:&Deck,img:&[u8],macros:&BTreeMap<Key,Vec<u8>>)->Result<Vec<u8>>{
    let buttons=d.buttons.as_deref().ok_or("Convert demo layout first")?;
    let mut out=vec![0;48+40*buttons.len()];
    out[5]=buttons.len() as u8;out[8..12].copy_from_slice(&(0x70000000|d.page_id as u32).to_le_bytes());out[12..16].copy_from_slice(&crc32(img).to_le_bytes());out[16..16+d.name.len()].copy_from_slice(d.name.as_bytes());out[44]=d.page_id;
    let base=out.len();
    for (i,b) in buttons.iter().enumerate(){
        let o=48+40*i;
        for (j,v) in [b.id,b.x as u16,b.y as u16,b.width as u16,b.height as u16].into_iter().enumerate(){out[o+j*2..o+j*2+2].copy_from_slice(&v.to_le_bytes())}
        // Labels are baked in the native renderer, including Unicode where the font supports it.
        if b.action=="macro"{
            let m=macros.get(&(d.page_id,b.id)).ok_or("Device macro bytes missing; open its editor and compile the source")?;
            let off=out.len() as u32;out[o+34]=4;out[o+35..o+39].copy_from_slice(&off.to_le_bytes());out.extend_from_slice(m);
        }
    }
    if out.len()-base>65536{return Err("Page macro data exceeds 64 KiB".into())}
    let local=out.len()>base;out[..4].copy_from_slice(if local{b"SDP4"}else{b"SDP3"});out[4]=if local{4}else{3};
    let crc=crc32(&out);out[40..44].copy_from_slice(&crc.to_le_bytes());Ok(out)
}
fn desc(b:&Button)->decks::Button{decks::Button{id:b.id,label:b.label.clone(),action:b.action.clone(),value:b.action_value.clone(),plugin:b.plugin_id.clone(),command:b.plugin_action.clone(),target:b.plugin_target.clone()}}
fn action(b:&Button)->Result<Option<Action>>{
    let v=b.action_value.clone();
    Ok(Some(match b.action.as_str(){
        "none"=>return Ok(None),
        "notepad"=>Action::Launch{value:"notepad.exe".into()},
        "launch"=>Action::Launch{value:v},"text"=>Action::Text{value:v},"url"=>Action::Url{value:v},"hotkey"=>Action::Hotkey{value:v},"media"=>Action::Media{value:v},
        "sound"=>Action::Sound{value:v,volume:b.sound_volume()?},
        "sound_stop"=>Action::SoundStop,
        "plugin" if b.plugin_id=="obs"=>Action::Obs{command:b.plugin_action.clone(),target:b.plugin_target.clone()},
        _=>return Err("This imported action is not yet supported natively".into()),
    }))
}
fn caption(d:&Deck,b:&Button)->String{format!("{}: {}",d.name,b.label).chars().map(|c|if c.is_control(){' '}else{c}).take(100).collect()}
// The existing wire/profile format expects a 12-hex serial. Reserve the
// lowercase marker solely for offline libraries. The tray normalises real
// physical serials to uppercase, and deck sync compares them exactly.
pub const UNPAIRED_SERIAL:&str="00000000000a";
// Exact digests captured from our staged, reviewed commit (not later disk reads).
pub struct PairCommit{pub backup:PathBuf,pub actions:[u8;32],pub bundle:[u8;32]}
pub fn valid_pair_serial(serial:&str)->bool{crate::onboarding::valid_serial(serial)}
fn starter_deck()->Result<(Deck,Profile,BTreeMap<Key,Vec<u8>>)>{
    let mut d=Deck::blank(1);d.name="Everyday".into();
    let mut buttons=Vec::new();let mut bindings=Vec::new();let mut macros=BTreeMap::new();
    for (i,(label,kind,value)) in [
        ("Hello","text","Hello!"),("Copy","hotkey","CTRL+C"),("Paste","hotkey","CTRL+V"),
        ("Notepad","launch","notepad.exe"),("Calculator","launch","calc.exe"),("My macro","macro","")
    ].into_iter().enumerate(){
        let i=i as i32;
        let mut b=Button::new((i+1) as u16,8+i%3*160,8+i/3*116,144,100);
        b.label=label.into();b.action=kind.into();b.action_value=value.into();
        if kind=="macro"{
            b.macro_xml=r#"<macro><text value="Hello!" layout="UK"/></macro>"#.into();
            macros.insert((1,b.id),macro_compiler::compile(&b.macro_xml)?);
        }else if let Some(action)=action(&b)?{bindings.push(Binding{page:1,id:b.id,label:caption(&d,&b),action});}
        buttons.push(b);
    }
    d.buttons=Some(buttons);d.validate()?;
    let profile=Profile{version:1,serial:UNPAIRED_SERIAL.into(),emoji:true,bindings,cache_disabled_pages:Vec::new()};
    profile.validate()?;Ok((d,profile,macros))
}
// No check based on Path::exists(): it hides access errors.
fn present(p:&Path)->Result<bool>{
    match fs::symlink_metadata(p){Ok(_)=>Ok(true),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(false),Err(e)=>Err(format!("{}: {e}",p.display()))}
}
const INIT_PENDING:&str="first-run-actions.pending.json";
pub(crate) fn move_new(from:&Path,to:&Path)->Result<()>{
    // MOVEFILE_WRITE_THROUGH without REPLACE_EXISTING. An existing target
    // always fails, even if another process creates it during setup.
    let wide=|p:&Path|p.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<_>>();
    if unsafe{MoveFileExW(wide(from).as_ptr(),wide(to).as_ptr(),8)}==0{Err(format!("Create {}: {}",to.display(),std::io::Error::last_os_error()))}else{Ok(())}
}
pub(crate) fn first_run_stage(stage:&Path)->Result<()>{
    let (d,profile,macros)=starter_deck()?;
    let profile_bytes=serde_json::to_vec_pretty(&profile).map_err(|e|e.to_string())?;
    let preview=render::render(&d)?;
    preview.save(stage.join("1-preview.png")).map_err(|e|e.to_string())?;
    let img=render::rgb565(&preview);let man=manifest(&d,&img,&macros)?;
    macro_blobs(&man,1,crc32(&img))?;
    let page=Page{page:1,name:d.name.clone(),visibility:"show".into(),exe:String::new(),nav_mode:0,nav:"A".repeat(1536),image:asset(&img),manifest:asset(&man),buttons:d.buttons.as_ref().map(|v|v.iter().map(desc).collect())};
    let bundle=Bundle{version:1,serial:UNPAIRED_SERIAL.into(),actions_sha256:digest(&profile_bytes),selected:1,pages:vec![page]};
    let lib=Library{version:1,selected_deck_id:d.id.clone(),decks:vec![d]};
    write(&stage.join("1-image.bin"),&img)?;
    write(&stage.join("1-manifest.bin"),&man)?;
    write(&stage.join("legacy-library.json"),&serde_json::to_vec_pretty(&lib).map_err(|e|e.to_string())?)?;
    write(&stage.join("bundle.json"),&serde_json::to_vec_pretty(&bundle).map_err(|e|e.to_string())?)?;
    write(&stage.join("visibility.json"),&serde_json::to_vec_pretty(&bundle.defaults()).map_err(|e|e.to_string())?)?;
    // Stage the profile alongside its exact bundle for interrupted setup recovery.
    write(&stage.join(INIT_PENDING),&profile_bytes)?;
    Bundle::load(stage)?;Ok(())
}
const FIRST_RUN_GUARD:&[u8]=b"Native library requires verified deck sync before host actions\n";
pub(crate) fn ensure_guard(guard:&Path)->Result<()>{
    if !present(guard)?{write(guard,FIRST_RUN_GUARD)?;}
    Ok(())
}
fn finish_first_run(root:&Path,pp:&Path,guard:&Path)->Result<()>{
    let pending=root.join(INIT_PENDING);
    if !present(&pending)?{return Err("Existing deck library is missing its matching action profile; restore from backup rather than recreate it.".into())}
    let bundle=Bundle::load(root)?;
    let (profile,hash)=actions::load_hashed(&pending)?;
    let (_,expected,_)=starter_deck()?;
    // Recover only the exact built-in initial profile, not partial imports or
    // user-authored data. Read and validate all seed assets before committing.
    let expected_bytes=serde_json::to_vec_pretty(&expected).map_err(|e|e.to_string())?;
    if bundle.serial!=UNPAIRED_SERIAL||profile.serial!=UNPAIRED_SERIAL||digest(&expected_bytes)!=crate::live_publish::hex(hash)||bundle.actions_sha256!=digest(&expected_bytes){
        return Err("Incomplete first-run library does not match the built-in starter; no files changed.".into())
    }
    let lib:Library=serde_json::from_slice(&decks::read_limited(&root.join("legacy-library.json"),16*1024*1024)?).map_err(|e|e.to_string())?;
    if lib.version!=1||lib.decks.len()!=1||bundle.pages.len()!=1||lib.decks[0]!=starter_deck()?.0||bundle.selected!=1{return Err("Incomplete first-run deck does not match starter".into())}
    Rules::load(root,&bundle)?;
    let page=bundle.page(1);read_asset(root,1,"image",&page.image)?;macro_blobs(&read_asset(root,1,"manifest",&page.manifest)?,1,page.image.crc)?;
    ensure_guard(guard)?;
    move_new(&pending,pp)
}
// Called on Studio startup only. Never replace an existing native library,
// an action profile, or a nonempty incomplete directory.
fn initialise_native(root:&Path,pp:&Path,guard:&Path)->Result<bool>{
    if present(&root.join("bundle.json"))?&&present(pp)?{return Ok(false)}
    let parent=root.parent().ok_or("Missing native library parent")?;
    fs::create_dir_all(parent).map_err(|e|e.to_string())?;
    let mut lock=None;
    for _ in 0..10{
        lock=crate::live_publish::Lock::try_acquire()?;
        if lock.is_some(){break}
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let _publication=lock.ok_or("Deck publication is busy. Reopen Studio shortly.")?;
    initialise_native_locked(root,pp,guard)
}
// Separate filesystem transaction from the production mutex so tests never
// contend with a running tray or modify its publication state.
fn initialise_native_locked(root:&Path,pp:&Path,guard:&Path)->Result<bool>{
    let parent=root.parent().ok_or("Missing native library parent")?;
    if present(&root.join("bundle.json"))?{
        if present(pp)?{return Ok(false)}
        finish_first_run(root,pp,guard)?;return Ok(true)
    }
    if present(pp)?{return Err("An existing native action profile has no matching deck library. Restore the library or deliberately migrate; nothing was overwritten.".into())}
    for entry in fs::read_dir(parent).map_err(|e|e.to_string())?{
        let entry=entry.map_err(|e|e.to_string())?;
        let name=entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name.starts_with("deck-v5-")&&(name.ends_with(".bak")||name.ends_with(".failed")){
            return Err("Previous native deck backup detected; restore it before creating a new library. No files changed.".into())
        }
    }
    if present(guard)?&&decks::read_limited(guard,4096)?.as_slice()!=FIRST_RUN_GUARD{
        return Err("A previous native publication guard exists, but its deck/profile are missing. Restore the library instead of resetting it.".into())
    }
    if present(root)?{
        let m=fs::symlink_metadata(root).map_err(|e|e.to_string())?;
        if !m.is_dir()||m.file_attributes()&0x400!=0{return Err("Native deck path is not an ordinary directory; no files changed".into())}
        // remove_dir, not recursive: a partial or nonempty directory is preserved.
        fs::remove_dir(root).map_err(|_|"Existing native deck directory is not empty or cannot be opened; no starter files were written".to_string())?;
    }
    let tag=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
    let stage=parent.join(format!("deck-v5-init-{}-{tag}.tmp",std::process::id()));
    fs::create_dir(&stage).map_err(|e|e.to_string())?;
    let result=(||{
        first_run_stage(&stage)?;
        ensure_guard(guard)?;
        // Stage -> canonical root is a same-volume, no-replace commit. Profile
        // moves last; if interrupted, the exact pending starter can be recovered.
        move_new(&stage,root)?;
        finish_first_run(root,pp,guard)?;
        Ok(true)
    })();
    if stage.exists(){let _=fs::remove_dir_all(&stage);}
    result
}
impl Draft{
    pub fn open_or_initialise(root:PathBuf)->Result<(Self,bool)>{
        let pp=actions::profile_path().map_err(|e|e.to_string())?;
        let created=initialise_native(&root,&pp,&decks::edit_guard()?)?;
        Ok((Self::open(root)?,created))
    }
    pub fn is_unpaired(&self)->bool{self.bundle.serial==UNPAIRED_SERIAL}
    pub fn pair(&self,serial:&str,selected:u8)->Result<PairCommit>{
        if self.bundle.serial==serial||!valid_pair_serial(serial){return Err("Select a different verified USB serial".into())}
        if self.dirty{return Err("Save your deck edits before pairing".into())}
        let mut paired=self.clone();paired.bundle.serial=serial.into();
        let (backup,_,actions,bundle)=paired.publish_inner(selected,true)?;
        Ok(PairCommit{backup,actions,bundle})
    }
    pub fn open(root:PathBuf)->Result<Self>{
        let pp=actions::profile_path().map_err(|e|e.to_string())?;Self::open_with_profile(root,&pp)
    }
    pub(crate) fn open_with_profile(root:PathBuf,profile_path:&Path)->Result<Self>{
        let bundle=Bundle::load(&root)?;let rules=Rules::load(&root,&bundle)?;
        let lib:Library=serde_json::from_slice(&decks::read_limited(&root.join("legacy-library.json"),16*1024*1024)?).map_err(|e|e.to_string())?;
        if lib.version!=1||lib.decks.len()!=bundle.pages.len(){return Err("Imported library does not match bundle".into())}
        let (profile,hash)=actions::load_hashed(profile_path)?;
        if profile.serial!=bundle.serial||hash.iter().map(|x|format!("{x:02x}")).collect::<Vec<_>>().join("")!=bundle.actions_sha256.to_ascii_lowercase(){return Err("Action file does not match exported bundle. Restore matching files or re-export.".into())}
        let mut pages=Vec::new();let mut original=BTreeMap::new();let mut macros=BTreeMap::new();let mut source_page=BTreeMap::new();
        for r in &rules.pages{
            let mut d=lib.decks.iter().find(|p|p.page_id==r.page).cloned().ok_or("Deck missing")?;
            d.visibility=r.visibility.clone();d.auto_executable=r.exe.clone();d.set_sound_cache(!profile.cache_disabled_pages.contains(&d.page_id));d.validate()?;
            let p=bundle.page(r.page);crate::navigation::load(&mut d,p)?;read_asset(&root,r.page,"image",&p.image)?;
            let m=macro_blobs(&read_asset(&root,r.page,"manifest",&p.manifest)?,r.page,p.image.crc)?;
            for b in d.buttons.as_deref().unwrap_or(&[]){if (b.action=="macro")!=m.contains_key(&(r.page,b.id)){return Err("Macro metadata does not match imported compiled macro".into())}}
            macros.extend(m);source_page.insert(r.page,r.page);original.insert(r.page,d.clone());pages.push(d);
        }
        let baseline_bundle=digest(&decks::read_limited(&root.join("bundle.json"),2*1024*1024)?);
        let allocated=pages.iter().map(|p|p.page_id).collect();
        Ok(Self{root,bundle,pages,original,macros,bindings:profile.bindings.into_iter().map(|b|((b.page,b.id),b)).collect(),emoji:profile.emoji,dirty:false,macro_dirty:BTreeSet::new(),baseline_bundle,baseline_rules:rules,source_page,allocated})
    }
    pub fn art_unchanged(&self,d:&Deck)->bool{
        self.original.get(&d.page_id).is_some_and(|old|old.name==d.name&&old.background_color==d.background_color&&old.background_path==d.background_path&&old.buttons==d.buttons)
    }
    pub fn profile(&self)->Result<Profile>{
        let mut bindings=Vec::new();
        for d in &self.pages{
            for ((p,id),binding) in &self.bindings{
                if *p!=d.page_id{continue}
                if let Some(bs)=&d.buttons{
                    let b=bs.iter().find(|b|b.id==*id).ok_or("Stale binding")?;
                    let mut binding=binding.clone();binding.label=caption(d,b);bindings.push(binding);
                }else{bindings.push(binding.clone())}
            }
        }
        let profile=Profile{version:1,serial:self.bundle.serial.clone(),emoji:self.emoji,bindings,cache_disabled_pages:self.pages.iter().filter(|p|!p.sound_cache()).map(|p|p.page_id).collect()};profile.validate()?;Ok(profile)
    }
    pub fn validate(&self)->Result<()>{
        if self.pages.is_empty()||self.pages.len()>32||!self.pages.iter().any(|p|p.visibility=="show"){return Err("Keep at least one Show deck; maximum 32 pages".into())}
        let mut ids=BTreeSet::new();
        for d in &self.pages{d.validate()?;if !ids.insert(d.page_id){return Err("Duplicate page ID".into())}}
        self.profile()?;Ok(())
    }
    pub fn replace_button(&mut self,pi:usize,bi:usize,b:Button)->Result<()>{
        self.update_button(pi,bi,b,false,false)
    }
    // Explicit Apply may repair a skipped legacy binding even if its fields
    // are unchanged. Dragging artwork never activates an unbound action.
    pub fn apply_button(&mut self,pi:usize,bi:usize,b:Button)->Result<()>{
        self.apply_button_target(pi,bi,b,false)
    }
    pub fn apply_button_target(&mut self,pi:usize,bi:usize,b:Button,v4:bool)->Result<()>{
        self.update_button(pi,bi,b,true,v4)
    }
    // Recompile only source-bearing, explicitly long-policy, pre-v4 macros.
    // Stage all replacements before touching the draft, leaving other bytes
    // exactly as imported. No publication or device I/O occurs here.
    pub fn upgrade_prompts(&mut self)->Result<usize>{
        let mut changed=Vec::new();
        for d in &self.pages{
            for b in d.buttons.as_deref().unwrap_or(&[]){
                let key=(d.page_id,b.id);
                if b.action!="macro"||!macro_compiler::explicit_long_prompt(&b.macro_xml){continue}
                let old=self.macros.get(&key).ok_or("Device macro bytes missing")?;
                if old.get(4)==Some(&4){continue}
                let (blob,_)=macro_compiler::compile_target(&b.macro_xml,true).map_err(|e|format!("{} / {}: {e}",d.name,b.label))?;
                if blob.get(4)!=Some(&4){return Err("Expected EMAC v4 for long-policy macro".into())}
                changed.push((key,blob));
            }
        }
        let count=changed.len();
        for (key,blob) in changed{self.macro_dirty.insert(key.0);self.macros.insert(key,blob);}
        if count>0{self.dirty=true;}
        Ok(count)
    }
    fn update_button(&mut self,pi:usize,bi:usize,b:Button,explicit:bool,v4:bool)->Result<()>{
        b.validate()?;
        let d=&mut self.pages[pi];let page=d.page_id;
        let old=d.materialise().get(bi).ok_or("Button not found")?.clone();
        if old.id!=b.id{return Err("Button ID cannot be changed".into())}
        fn overlap(a:&Button,b:&Button)->bool{a.x<b.x+b.width&&a.x+a.width>b.x&&a.y<b.y+b.height&&a.y+a.height>b.y}
        if (old.x,old.y,old.width,old.height)!=(b.x,b.y,b.width,b.height)&&d.materialise().iter().any(|v|v.id!=b.id&&overlap(&b,v)&&!overlap(&old,v)){return Err("Button would overlap another hit target".into())}
        let key=(page,b.id);
        let upgrade=explicit&&v4&&b.action=="macro"&&macro_compiler::explicit_long_prompt(&b.macro_xml)&&self.macros.get(&key).is_some_and(|m|m.get(4)!=Some(&4));
        if upgrade||old.action_fields()!=b.action_fields()||(b.action=="sound"&&old.sound_volume()!=b.sound_volume()){
            if b.action=="macro"{
                // Preserve exact imported bytecode unless the source actually changes.
                let blob=if !upgrade&&old.action=="macro"&&old.macro_xml==b.macro_xml{
                    self.macros.get(&key).cloned().ok_or("Device macro bytes missing")?
                }else if v4||self.macros.get(&key).is_some_and(|m|m.get(4)==Some(&4)){
                    macro_compiler::compile_target(&b.macro_xml,true)?.0
                }else{macro_compiler::compile(&b.macro_xml)?};
                self.macro_dirty.insert(page);self.bindings.remove(&key);self.macros.insert(key,blob);
            }else{
                let a=action(&b)?;
                self.macros.remove(&key);self.bindings.remove(&key);
                if let Some(a)=a{self.bindings.insert(key,Binding{page,id:b.id,label:caption(d,&b),action:a});}
            }
        }else if explicit&&!self.bindings.contains_key(&key)&&matches!(b.action.as_str(),"text"|"hotkey"|"launch"|"url"|"notepad"|"media"|"plugin"|"sound"|"sound_stop")&&(b.action!="plugin"||b.plugin_id=="obs"){
            if let Some(a)=action(&b)?{self.bindings.insert(key,Binding{page,id:b.id,label:caption(d,&b),action:a});}
        }
        d.materialise()[bi]=b;self.dirty=true;Ok(())
    }
    fn alloc_page(&mut self)->Result<u8>{let p=(1..=255).find(|p|!self.allocated.contains(p)).ok_or("No unused page ID in this session")?;self.allocated.insert(p);Ok(p)}
    // Import only new pages into a caller-owned trial draft. Allocate IDs
    // through the existing library allocator; the normal publication gate
    // handles sync and action approval after the user reviews the draft.
    pub fn append_imported_pages(&mut self,pages:Vec<Deck>)->Result<usize>{
        if pages.is_empty()||self.pages.len()+pages.len()>32{return Err("Import would exceed 32 saved pages".into())}
        let first=self.pages.len();
        let mut trial=self.clone();
        for mut d in pages{
            let id=trial.alloc_page()?;d.page_id=id;d.id=format!("rust-page-{id}");d.validate()?;
            for b in d.buttons.as_deref().unwrap_or(&[]){
                if let Some(action)=action(b)?{trial.bindings.insert((id,b.id),Binding{page:id,id:b.id,label:caption(&d,b),action});}
            }
            trial.pages.push(d);
        }
        trial.dirty=true;trial.validate()?;*self=trial;Ok(first)
    }
    pub fn add_page(&mut self)->Result<usize>{if self.pages.len()>=32{return Err("Maximum 32 pages".into())}let id=self.alloc_page()?;self.pages.push(Deck::blank(id));self.dirty=true;Ok(self.pages.len()-1)}
    // Explicit draft-only starter. Do not replace any existing OBS page or
    // quietly enable streaming; normal Apply/Publish and consent still apply.
    pub fn add_obs_page(&mut self)->Result<usize>{
        if self.pages.iter().any(|d|d.name.eq_ignore_ascii_case("OBS Studio")||d.buttons.as_ref().is_some_and(|bs|bs.iter().any(|b|b.action=="plugin"&&b.plugin_id=="obs"))){
            return Err("An OBS deck already exists; edit it rather than replacing it.".into())
        }
        if self.pages.len()>=32{return Err("Maximum 32 pages".into())}
        let id=self.alloc_page()?;
        let mut d=Deck::blank(id);d.name="OBS Studio".into();d.rows=3;d.visibility="auto".into();d.auto_executable="obs64.exe".into();d.background_color="#182738".into();
        let mut buttons=Vec::new();
        let mut bindings=Vec::new();
        let entries=[("Scene 1","scene.select","@scene:1"),("Scene 2","scene.select","@scene:2"),("Scene 3","scene.select","@scene:3"),
                     ("Scene 4","scene.select","@scene:4"),("Scene 5","scene.select","@scene:5"),("Start Stream","stream.start",""),
                     ("Stop Stream","stream.stop",""),("Start Rec","record.start",""),("Stop Rec","record.stop","")];
        for (i,(label,command,target)) in entries.into_iter().enumerate(){
            let i=i as i32;let mut b=Button::new((i+1) as u16,8+i%3*160,4+i/3*76,144,68);
            b.label=label.into();b.action="plugin".into();b.plugin_id="obs".into();b.plugin_action=command.into();b.plugin_target=target.into();
            actions::obs_ok(command,target)?;
            if let Some(action)=action(&b)?{bindings.push(Binding{page:id,id:b.id,label:caption(&d,&b),action});}
            buttons.push(b);
        }
        d.buttons=Some(buttons);d.validate()?;
        for b in bindings{self.bindings.insert((id,b.id),b);}
        self.pages.push(d);self.dirty=true;Ok(self.pages.len()-1)
    }
    pub fn duplicate_page(&mut self,pi:usize)->Result<usize>{
        if self.pages.len()>=32{return Err("Maximum 32 pages".into())}
        let mut d=self.pages[pi].clone();let old=d.page_id;let id=self.alloc_page()?;d.page_id=id;
        d.id=format!("rust-page-{id}");d.name=format!("{} copy",d.name.chars().take(19).collect::<String>());d.materialise();
        if let Some(p)=self.source_page.get(&old).copied(){self.source_page.insert(id,p);}
        for ((_,button),v) in self.macros.clone().into_iter().filter(|((p,_),_)|*p==old){self.macros.insert((id,button),v);}
        for ((_,button),mut v) in self.bindings.clone().into_iter().filter(|((p,_),_)|*p==old){v.page=id;self.bindings.insert((id,button),v);}
        self.pages.insert(pi+1,d);self.dirty=true;Ok(pi+1)
    }
    pub fn delete_page(&mut self,pi:usize)->Result<usize>{
        if self.pages.len()<=1{return Err("Cannot delete last deck".into())}
        let id=self.pages[pi].page_id;self.pages.remove(pi);self.macros.retain(|(p,_),_|*p!=id);self.bindings.retain(|(p,_),_|*p!=id);self.dirty=true;Ok(pi.min(self.pages.len()-1))
    }
    pub fn add_button(&mut self,pi:usize,copy:Option<usize>)->Result<usize>{
        let d=&mut self.pages[pi];let page=d.page_id;let bs=d.materialise();
        if bs.len()>=24{return Err("Maximum 24 buttons".into())}
        let id=(1..=65535).find(|id|bs.iter().all(|b|b.id!=*id)).ok_or("No unused button ID")?;
        let mut b=if let Some(i)=copy{bs.get(i).ok_or("Select a button")?.clone()}else{Button::new(id,8,8,100,92)};
        let old=b.id;b.id=id;
        // Place in the first free position; never create overlapping hit targets automatically.
        let position=(0..=232-b.height).step_by(4).find_map(|y|(0..=480-b.width).step_by(4).find(|&x|bs.iter().all(|v|x+b.width<=v.x||x>=v.x+v.width||y+b.height<=v.y||y>=v.y+v.height)).map(|x|(x,y)));
        let (x,y)=position.ok_or("No free space at this size; resize or delete another button")?;b.x=x;b.y=y;
        if copy.is_some(){if let Some(m)=self.macros.get(&(page,old)).cloned(){self.macros.insert((page,id),m);}if let Some(mut v)=self.bindings.get(&(page,old)).cloned(){v.id=id;self.bindings.insert((page,id),v);}}
        bs.push(b);self.dirty=true;Ok(bs.len()-1)
    }
    pub fn delete_button(&mut self,pi:usize,bi:usize)->Result<usize>{
        let d=&mut self.pages[pi];let p=d.page_id;let bs=d.materialise();if bi>=bs.len(){return Err("Select a button".into())}let id=bs.remove(bi).id;self.bindings.remove(&(p,id));self.macros.remove(&(p,id));self.dirty=true;Ok(bi.min(bs.len().saturating_sub(1)))
    }
    pub fn save_live_rules(&mut self)->Result<()>{
        let _publication=crate::live_publish::Lock::acquire()?;
        let rules=Rules{version:1,pages:self.pages.iter().map(|d|Rule{page:d.page_id,visibility:d.visibility.clone(),exe:d.auto_executable.clone()}).collect()};
        rules.validate(&self.bundle)?;
        if digest(&decks::read_limited(&self.root.join("bundle.json"),2*1024*1024)?)!=self.baseline_bundle||Rules::load(&self.root,&self.bundle)?!=self.baseline_rules{return Err("Deck files changed; reopen Studio".into())}
        let tmp=self.root.join(format!("visibility-{}.tmp",std::process::id()));
        let data=serde_json::to_vec_pretty(&rules).map_err(|e|e.to_string())?;
        write(&tmp,&data)?;
        if let Err(e)=atomic_replace(&tmp,&self.root.join("visibility.json")){let _=fs::remove_file(&tmp);return Err(e)}
        self.baseline_rules=rules;Ok(())
    }
    pub fn publish(&self,selected:u8)->Result<(PathBuf,bool)>{
        self.publish_inner(selected,false).map(|(backup,trusted,_,_)|(backup,trusted))
    }
    fn publish_inner(&self,selected:u8,rebind:bool)->Result<(PathBuf,bool,[u8;32],[u8;32])>{
        self.validate()?;let _lock=TrayLock::acquire()?;
        let _publication=if rebind{
            let mut lock=None;
            for _ in 0..10{lock=crate::live_publish::Lock::try_acquire()?;if lock.is_some(){break}std::thread::sleep(std::time::Duration::from_millis(50));}
            lock.ok_or("Deck publication busy; try again shortly")?
        }else{crate::live_publish::Lock::acquire()?};
        let current=Bundle::load(&self.root)?;
        if digest(&decks::read_limited(&self.root.join("bundle.json"),2*1024*1024)?)!=self.baseline_bundle||Rules::load(&self.root,&current)?!=self.baseline_rules{return Err("Deck files changed since opening Studio; reopen before publishing".into())}
        let pp=actions::profile_path().map_err(|e|e.to_string())?;
        let old=decks::read_limited(&pp,2*1024*1024)?;if digest(&old)!=current.actions_sha256.to_ascii_lowercase(){return Err("Action profile changed; reopen Studio".into())}
        let old_bundle=decks::read_limited(&self.root.join("bundle.json"),2*1024*1024)?;
        // Pairing must require a new explicit hardware approval. An offline
        // library is never a source of a remembered approval chain.
        let changed_serial=current.serial!=self.bundle.serial;
        if changed_serial!=rebind||changed_serial&&!valid_pair_serial(&self.bundle.serial){return Err("Invalid device pairing transition".into())}
        let base=if changed_serial||current.serial==UNPAIRED_SERIAL{None}else{crate::live_publish::approved_base(&self.root,&current.serial,crate::live_publish::hash(&old),crate::live_publish::hash(&old_bundle))};
        let tag=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e|e.to_string())?.as_millis();
        let parent=self.root.parent().ok_or("Missing parent")?;
        let stage=parent.join(format!("deck-v5-{tag}.tmp"));let backup=parent.join(format!("deck-v5-{tag}.bak"));
        fs::create_dir(&stage).map_err(|e|e.to_string())?;
        let result=(||{
            let profile=serde_json::to_vec_pretty(&self.profile()?).map_err(|e|e.to_string())?;
            if profile.len()>2*1024*1024{return Err("Action profile too large".into())}
            let mut pages=Vec::new();
            for d in &self.pages{
                let src=self.source_page.get(&d.page_id).map(|id|self.bundle.page(*id));
                let mut displayed=d.clone();if !self.art_unchanged(d){displayed.materialise();}
                let (img,man)=if self.art_unchanged(d){
                    let src=src.ok_or("Unchanged source missing")?;
                    fs::copy(self.root.join(format!("{}-preview.png",d.page_id)),stage.join(format!("{}-preview.png",d.page_id))).map_err(|e|e.to_string())?;
                    {
                        let img=read_asset(&self.root,d.page_id,"image",&src.image)?;
                        let man=if self.macro_dirty.contains(&d.page_id){
                            displayed.materialise();
                            let man=manifest(&displayed,&img,&self.macros)?;
                            macro_blobs(&man,d.page_id,crc32(&img))?;man
                        }else{read_asset(&self.root,d.page_id,"manifest",&src.manifest)?};
                        (img,man)
                    }
                }else{
                    let d=&displayed;let preview=render::render(d)?;
                    preview.save(stage.join(format!("{}-preview.png",d.page_id))).map_err(|e|e.to_string())?;
                    let img=render::rgb565(&preview);let man=manifest(d,&img,&self.macros)?;macro_blobs(&man,d.page_id,crc32(&img))?;(img,man)
                };
                write(&stage.join(format!("{}-image.bin",d.page_id)),&img)?;write(&stage.join(format!("{}-manifest.bin",d.page_id)),&man)?;
                let (nav_mode,nav)=crate::navigation::wire(d)?;
                pages.push(Page{page:d.page_id,name:d.name.clone(),visibility:d.visibility.clone(),exe:d.auto_executable.clone(),
                    nav_mode,nav,image:asset(&img),manifest:asset(&man),buttons:displayed.buttons.as_ref().map(|v|v.iter().map(desc).collect())});
            }
            let sel=self.pages.iter().find(|d|d.page_id==selected).unwrap_or(&self.pages[0]);
            let mut lib=Library{version:1,selected_deck_id:sel.id.clone(),decks:self.pages.clone()};
            for d in &mut lib.decks{if !self.art_unchanged(d){d.materialise();}}
            let bundle=Bundle{version:1,serial:self.bundle.serial.clone(),actions_sha256:digest(&profile),selected:sel.page_id,pages};
            write(&stage.join("legacy-library.json"),&serde_json::to_vec_pretty(&lib).map_err(|e|e.to_string())?)?;
            let bundle_bytes=serde_json::to_vec_pretty(&bundle).map_err(|e|e.to_string())?;
            write(&stage.join("bundle.json"),&bundle_bytes)?;
            if let Some(base)=base{
                let proof=crate::live_publish::protect_receipt(&bundle.serial,base,crate::live_publish::hash(&profile),crate::live_publish::hash(&bundle_bytes))?;
                write(&stage.join(crate::live_publish::RECEIPT),&proof)?;
            }
            Bundle::load(&stage)?;
            // Keep the old action profile alongside its old bundle. Guard is installed
            // first and never cleared automatically, even after an interrupted publish.
            write(&stage.join("new-actions.json"),&profile)?;
            write(&stage.join("previous-actions.json"),&old)?;
            let guard=decks::edit_guard()?;
            if !guard.exists(){write(&guard,b"Stage 5B: require verified deck sync\n")?;}
            if base.is_none()&&self.bundle.serial!=UNPAIRED_SERIAL{crate::trust::forget()?;}
            fs::rename(&self.root,&backup).map_err(|e|e.to_string())?;
            if let Err(e)=fs::rename(stage.join("previous-actions.json"),backup.join("previous-actions.json")){let _=fs::rename(&backup,&self.root);return Err(e.to_string())}
            if let Err(e)=fs::rename(&stage,&self.root){let _=fs::rename(&backup,&self.root);return Err(e.to_string())}
            // Do not delete the backup on failure. The guard blocks new host actions.
            if let Err(e)=atomic_replace(&self.root.join("new-actions.json"),&pp){
                let failed=parent.join(format!("deck-v5-{tag}.failed"));let _=fs::rename(&self.root,&failed);let _=fs::rename(&backup,&self.root);return Err(format!("Action profile publish failed: {e}; recover from {backup:?} if needed"));
            }
            Ok((backup.clone(),base.is_some(),crate::live_publish::hash(&profile),crate::live_publish::hash(&bundle_bytes)))
        })();
        if stage.exists(){let _=fs::remove_dir_all(&stage);}result
    }
}
fn write(p:&Path,b:&[u8])->Result<()>{
    let mut f=fs::OpenOptions::new().write(true).create_new(true).open(p).map_err(|e|e.to_string())?;
    f.write_all(b).and_then(|_|f.sync_all()).map_err(|e|e.to_string())
}
type H=*mut c_void;
#[repr(C)]struct Process{size:u32,usage:u32,pid:u32,heap:usize,module:u32,threads:u32,parent:u32,priority:i32,flags:u32,exe:[u16;260]}
#[link(name="kernel32")]extern "system"{
    fn MoveFileExW(a:*const u16,b:*const u16,flags:u32)->i32;
    fn CreateMutexW(attrs:H,owner:i32,name:*const u16)->H;
    fn CloseHandle(h:H)->i32;
    fn GetLastError()->u32;
    fn CreateToolhelp32Snapshot(flags:u32,pid:u32)->H;
    fn Process32FirstW(h:H,p:*mut Process)->i32;
    fn Process32NextW(h:H,p:*mut Process)->i32;
}
pub(crate) fn atomic_replace(a:&Path,b:&Path)->Result<()>{
    let wide=|p:&Path|p.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<_>>();
    if unsafe{MoveFileExW(wide(a).as_ptr(),wide(b).as_ptr(),1|8)}==0{Err(std::io::Error::last_os_error().to_string())}else{Ok(())}
}
pub(crate) struct TrayLock(H);
impl Drop for TrayLock{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
impl TrayLock{
    pub(crate) fn acquire()->Result<Self>{Self::acquire_mode(false)}
    pub(crate) fn offline()->Result<Self>{Self::acquire_mode(true)}
    fn acquire_mode(offline:bool)->Result<Self>{
        let name:Vec<_>=r"Local\EmojiPadRustTrayPreview_v01".encode_utf16().chain(Some(0)).collect();
        let h=unsafe{CreateMutexW(ptr::null_mut(),0,name.as_ptr())};let error=unsafe{GetLastError()};
        if h.is_null(){return Err("Cannot acquire tray exclusion lock".into())}let lock=Self(h);
        if offline&&error==183{return Err("Exit the Rust tray before restoring a deck backup. Leave the sensor service running.".into())}
        if error==183&&!crate::live_publish::supported(){return Err("Update EmojiPad Tray before live publishing".into())}
        let live_pid=if !offline&&error==183&&crate::live_publish::supported(){
            Some(crate::dialog_ipc::tray_window().ok_or("Tray window unavailable; retry publishing")?.1)
        }else{None};
        let h=unsafe{CreateToolhelp32Snapshot(2,0)};if h.is_null()||h as isize == -1{return Err("Cannot check old tray".into())}let _snapshot=Self(h);
        let mut p:Process=unsafe{std::mem::zeroed()};p.size=std::mem::size_of::<Process>() as u32;
        if unsafe{Process32FirstW(h,&mut p)}==0{return Err("Cannot check running apps".into())}
        loop{
            let end=p.exe.iter().position(|&x|x==0).unwrap_or(p.exe.len());
            let exe=String::from_utf16_lossy(&p.exe[..end]).to_ascii_lowercase();
            if matches!(exe.as_str(),"emojipadtray.exe"|"emojipadrusttraypreview.exe")&&live_pid!=Some(p.pid){return Err("Exit other EmojiPad tray instances before publishing".into())}
            if unsafe{Process32NextW(h,&mut p)}==0{if unsafe{GetLastError()}!=18{return Err("Cannot complete process check".into())}break}
        }Ok(lock)
    }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn crc_vector(){assert_eq!(crc32(b"123456789"),0xcbf43926);}
 #[test]fn manifest_and_macro_roundtrip(){
  let mut d=Deck::blank(7);let mut b=Button::new(1,4,8,100,90);b.action="macro".into();d.buttons=Some(vec![b]);
  let mut data=b"EMAC\x02\0\0\0\x18\0\0\0\0\0\0\0\x06\0\0\0\x64\0\0\0".to_vec();let crc=crc32(&data[16..]);data[12..16].copy_from_slice(&crc.to_le_bytes());let macros=BTreeMap::from([((7,1),data)]);let img=vec![0;480*232*2];
  let bytes=manifest(&d,&img,&macros).unwrap();assert_eq!(&bytes[..4],b"SDP4");assert_eq!(macro_blobs(&bytes,7,crc32(&img)).unwrap(),macros);assert_eq!(u32_at(&bytes,83),88);
 }
 #[test]fn legacy_multiline_label(){
    let mut d=Deck::blank(1);let mut b=Button::new(1,0,0,100,92);
    let label="Scene\r\nName\t✓";b.label=label.into();
    assert!(b.validate().is_ok());d.buttons=Some(vec![b]);assert!(d.validate().is_ok());
    let data=serde_json::to_vec(&d).unwrap();let restored:Deck=serde_json::from_slice(&data).unwrap();
    assert_eq!(restored.buttons.as_ref().unwrap()[0].label,label);
    assert!(!caption(&restored,&restored.buttons.as_ref().unwrap()[0]).chars().any(char::is_control));
 }
 #[test]fn assignment_is_local_and_replacing_clears_macro(){
    let mut d=Deck::blank(1);let mut b=Button::new(1,0,0,100,92);
    b.action="launch".into();b.action_value="notepad.exe".into();d.buttons=Some(vec![b.clone()]);
    let mut draft=Draft{root:PathBuf::new(),bundle:Bundle{version:1,serial:"123456789ABC".into(),actions_sha256:String::new(),selected:1,pages:vec![]},pages:vec![d],original:BTreeMap::new(),
        macros:BTreeMap::new(),bindings:BTreeMap::new(),emoji:true,dirty:false,macro_dirty:BTreeSet::new(),baseline_bundle:String::new(),baseline_rules:Rules{version:1,pages:vec![]},
        source_page:BTreeMap::new(),allocated:BTreeSet::from([1])};
    draft.replace_button(0,0,b.clone()).unwrap();assert!(draft.bindings.is_empty());
    draft.apply_button(0,0,b.clone()).unwrap();assert!(draft.bindings.contains_key(&(1,1)));
    b.action="macro".into();b.action_value.clear();b.macro_xml=r#"<macro><tap key="A"/></macro>"#.into();
    draft.apply_button(0,0,b.clone()).unwrap();assert!(draft.bindings.is_empty());let blob=draft.macros[&(1,1)].clone();
    b.label="Changed".into();draft.replace_button(0,0,b.clone()).unwrap();assert_eq!(draft.macros[&(1,1)],blob);
    let mut bad=b.clone();bad.macro_xml="<macro/>".into();assert!(draft.apply_button(0,0,bad).is_err());assert_eq!(draft.macros[&(1,1)],blob);
    let img=vec![0;480*232*2];let man=manifest(&draft.pages[0],&img,&draft.macros).unwrap();assert_eq!(macro_blobs(&man,1,crc32(&img)).unwrap(),draft.macros);
    b.action="none".into();b.macro_xml.clear();draft.apply_button(0,0,b).unwrap();assert!(draft.macros.is_empty());assert!(draft.bindings.is_empty());
 }
 #[test]fn upgrade_only_explicit_long_prompts(){
    let mut d=Deck::blank(1);
    let mut long=Button::new(1,0,0,100,92);long.action="macro".into();long.macro_xml=r#"<macro><prompt var="n" default="3" prompt="long"/></macro>"#.into();
    let mut always=Button::new(2,120,0,100,92);always.action="macro".into();always.macro_xml=r#"<macro><prompt var="n" default="3"/></macro>"#.into();
    d.buttons=Some(vec![long.clone(),always.clone()]);
    let old_long=macro_compiler::compile(&long.macro_xml).unwrap();
    let old_always=macro_compiler::compile(&always.macro_xml).unwrap();
    let mut draft=Draft{root:PathBuf::new(),bundle:Bundle{version:1,serial:"123456789ABC".into(),actions_sha256:String::new(),selected:1,pages:vec![]},pages:vec![d.clone()],original:BTreeMap::from([(1,d)]),
        macros:BTreeMap::from([((1,1),old_long.clone()),((1,2),old_always.clone())]),bindings:BTreeMap::new(),emoji:true,dirty:false,macro_dirty:BTreeSet::new(),baseline_bundle:String::new(),baseline_rules:Rules{version:1,pages:vec![]},source_page:BTreeMap::new(),allocated:BTreeSet::from([1])};
    assert_eq!(draft.upgrade_prompts().unwrap(),1);assert_eq!(draft.macros[&(1,1)][4],4);
    assert_eq!(draft.macros[&(1,2)],old_always);assert!(draft.dirty&&draft.macro_dirty.contains(&1));
    assert!(draft.art_unchanged(&draft.pages[0]));
    assert_eq!(draft.upgrade_prompts().unwrap(),0);
    let img=vec![0;480*232*2];let man=manifest(&draft.pages[0],&img,&draft.macros).unwrap();assert_eq!(macro_blobs(&man,1,crc32(&img)).unwrap(),draft.macros);
    // Editing an already upgraded macro while offline does not downgrade it.
    long.macro_xml=r#"<macro><prompt var="n" default="4" prompt="long"/></macro>"#.into();
    draft.apply_button(0,0,long).unwrap();assert_eq!(draft.macros[&(1,1)][4],4);
 }
 #[test]fn sound_cache_defaults_and_roundtrip(){
    let mut d=Deck::blank(1);assert!(d.sound_cache());d.set_sound_cache(false);
    let mut d:Deck=serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();assert!(!d.sound_cache());
    d.set_sound_cache(true);assert!(d.sound_cache());assert!(!d.extra.contains_key("SoundCache"));
 }
 #[test]fn validate_geometry(){let mut b=Button::new(1,0,0,100,100);assert!(b.validate().is_ok());b.x=i32::MAX;assert!(b.validate().is_err());}
}

#[cfg(test)]mod first_run_tests{
    use super::*;
    static TEST_LOCK:std::sync::Mutex<()>=std::sync::Mutex::new(());
    struct Temp(PathBuf);
    impl Temp{fn new()->Self{let stamp=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();let p=std::env::temp_dir().join(format!("emojipad-first-run-test-{}-{stamp}",std::process::id()));fs::create_dir(&p).unwrap();Self(p)}}
    impl Drop for Temp{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    #[test]fn obs_starter_is_draft_only(){
    let t=Temp::new();let root=t.0.join("deck-v5");let pp=t.0.join("actions-v3.json");let guard=t.0.join("native-edited.guard");
    assert!(initialise_native_locked(&root,&pp,&guard).unwrap());
    let before=fs::read(&pp).unwrap();let mut draft=Draft::open_with_profile(root,&pp).unwrap();
    let pi=draft.add_obs_page().unwrap();assert_eq!(draft.pages[pi].visibility,"auto");assert_eq!(draft.pages[pi].auto_executable,"obs64.exe");
    let page=draft.pages[pi].page_id;assert_eq!(draft.pages[pi].buttons.as_ref().unwrap().len(),9);
    assert_eq!(draft.bindings.keys().filter(|(p,_)|*p==page).count(),9);
    assert!(matches!(&draft.bindings[&(page,5)].action,Action::Obs{command,target} if command=="scene.select"&&target=="@scene:5"));
    assert!(draft.validate().is_ok());assert!(draft.add_obs_page().is_err());
    assert_eq!(fs::read(&pp).unwrap(),before);
 }
 #[test]fn initialises_and_opens_without_migration(){
        let _test_lock=TEST_LOCK.lock().unwrap();
        let t=Temp::new();let root=t.0.join("deck-v5");let pp=t.0.join("actions-v3.json");let guard=t.0.join("native-edited.guard");
        assert!(initialise_native_locked(&root,&pp,&guard).unwrap());
        let d=Draft::open_with_profile(root.clone(),&pp).unwrap();
        assert!(d.is_unpaired()&&guard.is_file());assert_eq!(d.pages[0].name,"Everyday");assert_eq!(d.pages[0].buttons.as_ref().unwrap().len(),6);assert_eq!(d.bindings.len(),5);assert_eq!(d.macros.len(),1);
        let before=fs::read(&pp).unwrap();assert!(!initialise_native_locked(&root,&pp,&guard).unwrap());assert_eq!(fs::read(&pp).unwrap(),before);
        assert!(!valid_pair_serial(UNPAIRED_SERIAL));assert!(!valid_pair_serial(&UNPAIRED_SERIAL.to_ascii_uppercase()));assert!(!valid_pair_serial("invalid"));assert!(valid_pair_serial("02A1B2C3D4E5"));
    }
    #[test]fn preserves_existing_partial_files(){
        let _test_lock=TEST_LOCK.lock().unwrap();
        let t=Temp::new();let root=t.0.join("deck-v5");let pp=t.0.join("actions-v3.json");let guard=t.0.join("native-edited.guard");
        fs::write(&pp,b"existing profile").unwrap();
        assert!(initialise_native_locked(&root,&pp,&guard).is_err());assert_eq!(fs::read(&pp).unwrap().as_slice(),b"existing profile");assert!(!root.exists());
        fs::remove_file(&pp).unwrap();fs::create_dir(&root).unwrap();fs::write(root.join("user-data"),b"keep").unwrap();
        assert!(initialise_native_locked(&root,&pp,&guard).is_err());assert_eq!(fs::read(root.join("user-data")).unwrap().as_slice(),b"keep");assert!(!pp.exists());
    }
    #[test]fn recovers_only_pending_starter(){
        let _test_lock=TEST_LOCK.lock().unwrap();
        let t=Temp::new();let root=t.0.join("deck-v5");let pp=t.0.join("actions-v3.json");let guard=t.0.join("native-edited.guard");
        fs::create_dir(&root).unwrap();first_run_stage(&root).unwrap();
        assert!(initialise_native_locked(&root,&pp,&guard).unwrap());assert!(!root.join(INIT_PENDING).exists());assert!(Draft::open_with_profile(root.clone(),&pp).unwrap().is_unpaired());
        fs::remove_file(&pp).unwrap();assert!(initialise_native_locked(&root,&pp,&guard).is_err());assert!(!pp.exists());
    }
}

#[test]fn sound_binding_uses_legacy_volume(){
    let mut b=Button::new(1,0,0,100,100);
    b.action="sound".into();b.action_value=r"C:\FX\test.wav".into();
    assert!(matches!(action(&b).unwrap(),Some(Action::Sound{volume:100,..})));
    b.extra.insert("SoundVolume".into(),serde_json::json!(35));
    assert!(matches!(action(&b).unwrap(),Some(Action::Sound{volume:35,..})));
    b.extra.insert("SoundVolume".into(),serde_json::json!(101));
    assert!(action(&b).is_err());
    b.action="sound_stop".into();assert!(matches!(action(&b).unwrap(),Some(Action::SoundStop)));
}
