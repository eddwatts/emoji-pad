// Data-only Stream Deck profile importer. Never extract arbitrary ZIP paths,
// launch an executable, install a plugin, download a URL or publish a deck.
use crate::{actions,editor::{Button,Deck},decks::Result};
use serde_json::{Value,json};
use std::{collections::{BTreeMap,BTreeSet},fs::{self,File},io::{Cursor,Read,Seek,SeekFrom,Write},path::{Path,PathBuf},sync::atomic::{AtomicBool,Ordering},time::{SystemTime,UNIX_EPOCH},os::windows::fs::MetadataExt};
use zip::ZipArchive;
const MIB:u64=1024*1024;
const MAX_ZIP:u64=350*MIB;
const MAX_ENTRIES:usize=4000;
const MAX_JSON:u64=8*MIB;
const MAX_AUDIO:u64=25*MIB;
const MAX_IMAGE:u64=12*MIB;
const CANCELLED:&str="Import cancelled";
fn check_stop(stop:&AtomicBool)->Result<()>{if stop.load(Ordering::Acquire){Err(CANCELLED.into())}else{Ok(())}}
fn safe_relative(value:&str)->Option<String>{
    if value.len()>1024||value.chars().any(|c|c.is_control()||matches!(c,':'|'<'|'>'|'"'|'|'|'?'|'*')){return None}
    let s=value.replace('\\',"/");
    if s.split('/').any(|p|p.is_empty()||p=="."||p==".."||p.len()>200||p.ends_with('.')||p.ends_with(' ')){return None}
    Some(s)
}
fn guid(s:&str)->bool{
    s.len()==36&&s.bytes().enumerate().all(|(i,b)|if matches!(i,8|13|18|23){b==b'-'}else{b.is_ascii_hexdigit()})
}
fn string<'a>(v:&'a Value,k:&str)->&'a str{v.get(k).and_then(Value::as_str).unwrap_or("")}
fn clean_label(s:&str)->String{
    let mut out=String::new();let mut units=0;
    for c in s.chars().map(|c|if c.is_control()&&!matches!(c,'\n'|'\r'){ ' ' }else{c}){
        if units+c.len_utf16()>50{break}units+=c.len_utf16();out.push(c)
    }out
}
fn clean_name(s:&str,suffix:&str)->String{
    let mut name:String=s.chars().filter(|c|c.is_ascii()&&!c.is_control()).take(24usize.saturating_sub(suffix.len())).collect();
    name=name.trim().to_owned();if name.is_empty(){name="Imported".into();}name.push_str(suffix);name
}
#[derive(Default)]
pub struct Report{pub pages:usize,pub buttons:usize,pub active:usize,pub inactive:usize,pub icons:usize,pub sounds:usize,pub warnings:Vec<String>,pub warning_count:usize}
impl Report{
    fn warn(&mut self,msg:impl Into<String>){self.warning_count+=1;if self.warnings.len()<24{self.warnings.push(msg.into().chars().filter(|c|!c.is_control()).take(200).collect());}}
    pub fn summary(&self)->String{
        format!("{} page(s), {} buttons\n{} supported actions, {} inactive buttons\n{} unique images, {} embedded sounds\n{} warning(s)",self.pages,self.buttons,self.active,self.inactive,self.icons,self.sounds,self.warning_count)
    }
    pub fn review(&self)->String{
        let mut s=format!("{}\n\nImported actions are data only. Supported actions will be enabled only after you review and publish the imported draft. Unknown plugins and launches stay inactive. Original profile and existing saved decks are unchanged.",self.summary());
        if !self.warnings.is_empty(){s.push_str("\n\nWarnings:\n");s.push_str(&self.warnings.join("\n"));if self.warning_count>self.warnings.len(){s.push_str("\n(additional warnings omitted)");}}
        s.push_str("\n\nAdd these pages to the draft?");s
    }
}
// Only regular single-disk ZIPs are needed for exported Stream Deck profiles.
// Bound the central directory before the zip crate allocates entry metadata.
fn checked_zip<R:Read+Seek>(mut reader:R)->Result<ZipArchive<R>>{
    let len=reader.seek(SeekFrom::End(0)).map_err(|e|e.to_string())?;
    if !(22..=MAX_ZIP).contains(&len){return Err("Profile archive exceeds size limits".into())}
    let count=len.min(65557) as usize;
    reader.seek(SeekFrom::End(-(count as i64))).map_err(|e|e.to_string())?;
    let mut tail=vec![0;count];reader.read_exact(&mut tail).map_err(|e|e.to_string())?;
    let eocd=(0..=tail.len()-22).rev().find(|&i|&tail[i..i+4]==b"PK\x05\x06"&&i+22+u16::from_le_bytes([tail[i+20],tail[i+21]]) as usize==tail.len()).ok_or("Not a supported ZIP profile")?;
    let data=&tail[eocd..];
    let word=|i:usize|u16::from_le_bytes([data[i],data[i+1]]);
    let dword=|i:usize|u32::from_le_bytes(data[i..i+4].try_into().unwrap()) as u64;
    let entries=word(10) as usize;let size=dword(12);let offset=dword(16);
    if word(4)!=0||word(6)!=0||word(8)!=word(10)||entries==0||entries>MAX_ENTRIES||size>16*MIB||offset.checked_add(size).is_none_or(|n|n>len-count as u64+eocd as u64){return Err("Unsupported ZIP structure or oversized directory".into())}
    reader.seek(SeekFrom::Start(0)).map_err(|e|e.to_string())?;
    let zip=ZipArchive::new(reader).map_err(|e|format!("Invalid ZIP profile: {e}"))?;
    if zip.len()!=entries{return Err("Ambiguous or duplicate ZIP directory entries".into())}
    Ok(zip)
}
struct Archive<R:Read+Seek>{zip:ZipArchive<R>,names:BTreeMap<String,usize>,remaining_read:u64}
impl<R:Read+Seek> Archive<R>{
    fn new(zip:ZipArchive<R>)->Result<Self>{
        let mut this=Self{zip,names:BTreeMap::new(),remaining_read:MAX_ZIP};let mut total=0u64;
        for i in 0..this.zip.len(){
            let f=this.zip.by_index(i).map_err(|e|format!("Cannot inspect ZIP entry: {e}"))?;
            let name=f.name().map_err(|e| e.to_string())?.replace('\\',"/");
            let directory=f.is_dir()||name.ends_with('/');
            let relative=if directory{name.trim_end_matches('/')}else{&name};
            let safe=safe_relative(relative).ok_or("Unsafe archive entry name")?;
            if f.unix_mode().is_some_and(|m|m&0o170000==0o120000){return Err("ZIP contains a symbolic link".into())}
            total=total.checked_add(f.size()).ok_or("ZIP size overflow")?;
            if total>MAX_ZIP{return Err("Profile expanded size exceeds 350 MiB".into())}
            if !directory&&this.names.insert(safe.to_ascii_lowercase(),i).is_some(){return Err("Ambiguous case-insensitive archive entry".into())}
        }Ok(this)
    }
    fn has(&self,path:&str)->bool{self.names.contains_key(&path.to_ascii_lowercase())}
    fn read(&mut self,path:&str,max:u64,stop:&AtomicBool)->Result<Vec<u8>>{
        check_stop(stop)?;
        let i=*self.names.get(&path.to_ascii_lowercase()).ok_or("Embedded file missing")?;
        let mut f=self.zip.by_index(i).map_err(|e|e.to_string())?;
        let len=f.size();if len>max||len>self.remaining_read{return Err("Embedded file or total processing exceeds size limit".into())} self.remaining_read-=len;
        let mut out=Vec::new();out.try_reserve_exact(len as usize).map_err(|_|"Insufficient memory for profile asset")?;
        let mut buf=[0;65536];
        loop{check_stop(stop)?;let n=f.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break}if out.len() as u64+n as u64>max||out.len() as u64+n as u64>len{return Err("Expanded asset exceeds declared size".into())}out.extend_from_slice(&buf[..n]);}
        if out.len() as u64!=len{return Err("Truncated asset".into())}
        Ok(out)
    }
    fn json(&mut self,path:&str,stop:&AtomicBool)->Result<Value>{
        let raw=self.read(path,MAX_JSON,stop)?;
        serde_json::from_slice(raw.strip_prefix(&[0xef,0xbb,0xbf]).unwrap_or(&raw)).map_err(|e|format!("Invalid profile JSON: {e}"))
    }
}
fn fixed_directory(p:&Path)->Result<()>{
    let real=p.canonicalize().map_err(|e|e.to_string())?;
    let s=real.to_str().ok_or("Invalid local storage path")?.strip_prefix(r"\\?\").unwrap_or(real.to_str().unwrap());
    let b=s.as_bytes();
    if b.len()<3||!b[0].is_ascii_alphabetic()||b[1]!=b':'||b[2]!=b'\\'{return Err("Import storage must be a local drive".into())}
    #[link(name="kernel32")]extern "system"{fn GetDriveTypeW(root:*const u16)->u32;}
    let root:Vec<u16>=s[..3].encode_utf16().chain(Some(0)).collect();
    if unsafe{GetDriveTypeW(root.as_ptr())}!=3{return Err("Import storage must be on a fixed drive".into())}
    Ok(())
}
struct Assets{dir:PathBuf,keep:bool}
impl Assets{
    fn new(root:&Path)->Result<Self>{
        let parent=root.parent().ok_or("No import storage folder")?.join("imported-profiles");
        fs::create_dir_all(&parent).map_err(|e|e.to_string())?;
        if fs::symlink_metadata(&parent).map_err(|e|e.to_string())?.file_attributes()&0x400!=0{return Err("Import storage is a reparse point".into())}
        fixed_directory(&parent)?;
        let nonce=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let dir=parent.join(format!("profile-{}-{nonce}",std::process::id()));
        fs::create_dir(&dir).map_err(|e|e.to_string())?;
        Ok(Self{dir,keep:false})
    }
    fn put(&self,name:&str,data:&[u8])->Result<String>{
        // Names are generated solely by EmojiPad, never by ZIP entries.
        let path=self.dir.join(name);let s=path.to_str().ok_or("Invalid import storage name")?.to_owned();
        let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e|e.to_string())?;
        if let Err(e)=file.write_all(data).and_then(|_|file.sync_all()){drop(file);let _=fs::remove_file(path);return Err(e.to_string())}
        Ok(s)
    }
}
impl Drop for Assets{fn drop(&mut self){if !self.keep{let _=fs::remove_dir_all(&self.dir);}}}
pub struct Imported{pub decks:Vec<Deck>,pub report:Report,assets:Assets}
impl Imported{pub fn retain_assets(&mut self){self.assets.keep=true;}}
fn key(v:&Value)->Option<String>{
    let vk=v.get("VKeyCode")?.as_i64()?;
    let name=match vk{
        0x30..=0x39|0x41..=0x5a=>(vk as u8 as char).to_string(),
        0x70..=0x87=>format!("F{}",vk-0x70+1),0x60..=0x69=>format!("NUMPAD{}",vk-0x60),
        0x08=>"BACKSPACE".into(),0x09=>"TAB".into(),0x0d=>"ENTER".into(),0x1b=>"ESC".into(),
        0x20=>"SPACE".into(),0x21=>"PGUP".into(),0x22=>"PGDN".into(),0x23=>"END".into(),0x24=>"HOME".into(),
        0x25=>"LEFT".into(),0x26=>"UP".into(),0x27=>"RIGHT".into(),0x28=>"DOWN".into(),
        0x2c=>"PRINTSCREEN".into(),0x2d=>"INSERT".into(),0x2e=>"DELETE".into(),_=>return None,
    };
    let mut keys=Vec::new();for (field,n) in [("KeyCtrl","CTRL"),("KeyShift","SHIFT"),("KeyOption","ALT"),("KeyCmd","WIN")]{if v.get(field).and_then(Value::as_bool)==Some(true){keys.push(n.to_string())}}
    keys.push(name);let out=keys.join("+");actions::hotkey(&out).ok()?;Some(out)
}
fn active_keys(v:&Value)->Vec<&Value>{
    v.get("Settings").and_then(|s|s.get("Hotkeys")).and_then(Value::as_array).map(|a|a.iter().filter(|v|v.get("VKeyCode").and_then(Value::as_i64).is_some_and(|k|k!=-1)).collect()).unwrap_or_default()
}
fn position(s:&str)->Option<(i32,i32)>{
    let (a,b)=s.split_once(',')?;let c=a.trim().parse().ok()?;let r=b.trim().parse().ok()?;
    if (0..10).contains(&c)&&(0..8).contains(&r){Some((c,r))}else{None}
}
fn clip_header(raw:&[u8],ext:&str)->bool{
    if ext=="wav"{raw.len()>=44&&raw.starts_with(b"RIFF")&&&raw[8..12]==b"WAVE"}
    else{raw.len()>=128&&(raw.starts_with(b"ID3")||(raw[0]==0xff&&raw[1]&0xe0==0xe0&&raw[1]&0x18!=0x08&&raw[1]&0x06!=0))}
}
fn icon_png(raw:&[u8])->Result<Vec<u8>>{
    let r=image::ImageReader::new(Cursor::new(raw)).with_guessed_format().map_err(|e|e.to_string())?;
    let (w,h)=r.into_dimensions().map_err(|e|e.to_string())?;
    if w==0||h==0||w>4096||h>4096||w as u64*h as u64>8_388_608{return Err("Icon dimensions exceed limit".into())}
    let im=image::load_from_memory(raw).map_err(|e|e.to_string())?.thumbnail(256,256);
    let mut out=Cursor::new(Vec::new());im.write_to(&mut out,image::ImageFormat::Png).map_err(|e|e.to_string())?;Ok(out.into_inner())
}
struct Builder<'a,R:Read+Seek>{
    a:&'a mut Archive<R>,stop:&'a AtomicBool,assets:Assets,resources:BTreeMap<String,String>,icons:BTreeMap<String,String>,sounds:BTreeMap<String,String>,report:Report,
}
impl<R:Read+Seek> Builder<'_,R>{
    fn icon(&mut self,prefix:&str,raw:&str)->Result<String>{
        if raw.is_empty(){return Ok(String::new())}
        let relative=safe_relative(raw).ok_or("Invalid icon reference")?;
        if !relative.to_ascii_lowercase().starts_with("images/"){return Err("Icon outside embedded Images folder".into())}
        let path=format!("{prefix}{relative}");let k=path.to_ascii_lowercase();
        if let Some(s)=self.icons.get(&k){return Ok(s.clone())}
        let raw=self.a.read(&path,MAX_IMAGE,self.stop)?;
        let png=icon_png(&raw)?;check_stop(self.stop)?;
        let name=format!("image-{:04}.png",self.icons.len());
        let out=self.assets.put(&name,&png)?;self.icons.insert(k,out.clone());Ok(out)
    }
    fn audio(&mut self,id:&str)->Result<String>{
        if !guid(id){return Err("Missing or invalid embedded audio ID".into())}
        let id=id.to_ascii_lowercase();
        if let Some(s)=self.sounds.get(&id){return Ok(s.clone())}
        let path=self.resources.get(&id).ok_or("Missing embedded audio in resource manifest")?.clone();
        let ext=path.rsplit_once('.').map(|(_,e)|e.to_ascii_lowercase()).unwrap_or_default();
        if !matches!(ext.as_str(),"mp3"|"wav"){return Err("Only embedded MP3/WAV supported".into())}
        let raw=self.a.read(&path,MAX_AUDIO,self.stop)?;
        if !clip_header(&raw,&ext){return Err("Invalid embedded audio header".into())}
        let name=format!("sound-{:04}.{}",self.sounds.len(),ext);
        let out=self.assets.put(&name,&raw)?;if let Err(e)=actions::sound_ok(&out,100){let _=fs::remove_file(&out);return Err(e)}
        self.sounds.insert(id,out.clone());Ok(out)
    }
    fn button(&mut self,prefix:&str,v:&Value,controller:&str,override_key:Option<(&str,&str)>)->Result<Button>{
        check_stop(self.stop)?;
        let uuid=string(v,"UUID");
        let state=v.get("States").and_then(Value::as_array).and_then(|a|a.first()).unwrap_or(&Value::Null);
        let mut b=Button::new(1,0,0,50,50);
        let label=if state.get("ShowTitle").and_then(Value::as_bool)==Some(false){""}else{string(state,"Title")};
        let name=string(v,"Name");
        let icon=if controller=="Encoder"{v.get("Encoder").map(|e|string(e,"Icon")).filter(|s|!s.is_empty()).unwrap_or(string(state,"Image"))}else{string(state,"Image")};
        b.label=clean_label(label);
        match self.icon(prefix,icon){Ok(p)=>{if !p.is_empty(){b.style="image".into();b.image_path=p;}},Err(e)=>{check_stop(self.stop)?;self.report.warn(format!("Icon for {}: {e}",if name.is_empty(){"button"}else{name}));}}
        let settings=v.get("Settings").unwrap_or(&Value::Null);
        let mut inactive=None;
        if let Some((shortcut,suffix))=override_key{
            b.action="hotkey".into();b.action_value=shortcut.into();
            let base=if label.is_empty(){if name.is_empty(){"Dial"}else{name}}else{label};
            b.label=clean_label(&format!("{} {suffix}",base.chars().take(30).collect::<String>()));
        }else{match uuid.to_ascii_lowercase().as_str(){
            "com.elgato.streamdeck.soundboard.playaudio"=>{
                let id=v.get("Resources").map(|r|string(r,"file")).unwrap_or("");
                match self.audio(id){
                    Ok(p)=>{b.action="sound".into();b.action_value=p;b.extra.insert("SoundVolume".into(),json!(settings.get("volume").and_then(Value::as_i64).unwrap_or(100).clamp(0,100)));},
                    Err(e)=>{check_stop(self.stop)?;inactive=Some(e);}
                }
            },
            "com.elgato.streamdeck.soundboard.stopaudio"=>b.action="sound_stop".into(),
            "com.elgato.streamdeck.system.hotkey"=>{
                let keys=active_keys(v);
                if let [one]=keys.as_slice(){if let Some(s)=key(one){b.action="hotkey".into();b.action_value=s;}else{inactive=Some("Unsupported hotkey".into());}}
                else{inactive=Some("Multiple or missing hotkeys".into());}
            },
            "com.elgato.streamdeck.system.website"=>{
                match actions::website(string(settings,"path")){Ok(s)=>{b.action="url".into();b.action_value=s;},Err(_)=>inactive=Some("Invalid or unsupported website".into())}
            },
            "com.elgato.streamdeck.system.text"=>{
                let t=string(settings,"text");
                // Keep native host-action limit, never truncate an executable text action.
                if !t.is_empty()&&t.encode_utf16().count()<=512&&t.chars().all(|c|!c.is_control()||matches!(c,'\r'|'\n'|'\t'))&&settings.get("isSendingEnter").and_then(Value::as_bool)!=Some(true){
                    b.action="text".into();b.action_value=t.into();
                }else{inactive=Some("Unsupported text action (length/control/Enter option)".into());}
            },
            "com.elgato.streamdeck.system.open"=>{
                let path=string(settings,"path");if path.len()<2048&&!path.chars().any(char::is_control){b.action_value=path.into();}
                inactive=Some("Launch disabled — review and assign manually".into());
            },
            _=>inactive=Some(format!("Unsupported action UUID: {}",if uuid.is_empty(){"(missing)"}else{uuid})),
        }}
        if b.label.is_empty()&&b.image_path.is_empty(){b.label=clean_label(if !name.is_empty(){name}else if b.action=="none"{"Unsupported"}else{&b.action})}
        if let Some(why)=inactive{b.action="none".into();self.report.warn(format!("{}: {why}",b.label));self.report.inactive+=1;}else{self.report.active+=1;}
        // Retain bounded foreign metadata for future manual conversion only.
        // It is never interpreted as a plugin, launch path or executable.
        b.extra.insert("StreamDeckActionUuid".into(),json!(uuid.chars().take(256).collect::<String>()));
        b.extra.insert("StreamDeckController".into(),json!(controller));
        self.report.buttons+=1;Ok(b)
    }
}
fn grid_button(mut b:Button,col:i32,row:i32,cols:i32,rows:i32)->Button{
    let left=col*480/cols;let right=(col+1)*480/cols;let top=row*232/rows;let bottom=(row+1)*232/rows;
    b.id=(row*cols+col+1) as u16;b.x=left+2;b.y=top+2;b.width=right-left-4;b.height=bottom-top-4;b
}
fn add_grid(pages:&mut Vec<Deck>,name:&str,cols:i32,rows:i32,buttons:Vec<((i32,i32),Button)>,remaining:usize)->Result<()>{
    if buttons.is_empty(){return Ok(())}
    if pages.len()>=remaining{return Err("Import would exceed the 32-deck saved limit".into())}
    let mut d=Deck::blank(1);d.name=clean_name(name,&format!(" {}",pages.len()+1));d.columns=cols;d.rows=rows;d.background_color="#17283C".into();
    d.buttons=Some(buttons.into_iter().map(|((c,r),b)|grid_button(b,c,r,cols,rows)).collect());d.validate()?;pages.push(d);Ok(())
}
fn parse<R:Read+Seek>(mut a:Archive<R>,root:&Path,remaining:usize,stop:&AtomicBool)->Result<Imported>{
    check_stop(stop)?;
    let manifests:Vec<_>=a.names.keys().filter(|n|n.ends_with(".sdprofile/manifest.json")).cloned().collect();
    if manifests.len()!=1{return Err("Expected one .sdProfile manifest; plugin ZIPs and multiple-profile archives are not supported".into())}
    let manifest=&manifests[0];let prefix=manifest.strip_suffix("manifest.json").unwrap().to_owned();
    let main=a.json(manifest,stop)?;
    let name=if string(&main,"Name").trim().is_empty(){"Imported"}else{string(&main,"Name")};
    let ids=main.get("Pages").and_then(|p|p.get("Pages")).and_then(Value::as_array).ok_or("Profile has no supported Pages index")?;
    if ids.is_empty()||ids.len()>32{return Err("Unsupported profile page count".into())}
    let mut resources=BTreeMap::new();
    let resource_manifest=if a.has("Resources/manifest.json"){Some("Resources/manifest.json".to_owned())}else{
        let p=format!("{prefix}Resources/manifest.json");a.has(&p).then_some(p)
    };
    if let Some(p)=resource_manifest{
        let data=a.json(&p,stop)?;let base=p.strip_suffix("manifest.json").unwrap();
        if let Some(map)=data.get("resources").and_then(Value::as_object){
            for (k,v) in map{if guid(k){if let Some(rel)=safe_relative(string(v,"file")){resources.insert(k.to_ascii_lowercase(),format!("{base}{rel}"));}}}
        }
    }
    let assets=Assets::new(root)?;
    let mut b=Builder{a:&mut a,assets,resources,icons:BTreeMap::new(),sounds:BTreeMap::new(),report:Report::default(),stop};
    let mut pages=Vec::new();let mut seen_ids=BTreeSet::new();
    for id in ids.iter().filter_map(Value::as_str){
        check_stop(stop)?;
        if !guid(id)||!seen_ids.insert(id.to_ascii_lowercase()){b.report.warn("Invalid or repeated source page ID");continue}
        let page_prefix=format!("{prefix}Profiles/{id}/");
        let page=match b.a.json(&format!("{page_prefix}manifest.json"),stop){Ok(v)=>v,Err(e)=>{check_stop(stop)?;b.report.warn(format!("Page manifest: {e}"));continue}};
        let Some(controllers)=page.get("Controllers").and_then(Value::as_array)else{b.report.warn("Missing page controllers");continue};
        if controllers.len()>16{return Err("Too many controllers".into())}
        let mut keypad=BTreeMap::new();let mut encoders=Vec::new();
        for controller in controllers{
            let ty=string(controller,"Type");
            let Some(list)=controller.get("Actions").and_then(Value::as_object)else{continue};
            if list.len()>80{return Err("Too many source buttons".into())}
            for (pos,v) in list{
                let Some(p)=position(pos)else{b.report.warn("Unsupported button position");continue};
                if ty.eq_ignore_ascii_case("Encoder"){
                    let k=active_keys(v);
                    if string(v,"UUID").eq_ignore_ascii_case("com.elgato.streamdeck.system.hotkey")&&k.len()==2{
                        if let (Some(left),Some(right))=(key(k[0]),key(k[1])){
                            encoders.push(b.button(&page_prefix,v,"Encoder",Some((&left,"Left")))?);
                            encoders.push(b.button(&page_prefix,v,"Encoder",Some((&right,"Right")))?);continue
                        }
                    }
                    b.report.warn("Unsupported encoder gesture skipped");continue
                }
                if !ty.is_empty()&&!ty.eq_ignore_ascii_case("Keypad"){b.report.warn("Unsupported controller skipped");continue}
                if keypad.contains_key(&p){b.report.warn("Duplicate keypad position skipped");continue}
                keypad.insert(p,b.button(&page_prefix,v,"Keypad",None)?);
            }
        }
        let cols=keypad.keys().map(|(c,_)|c+1).max().unwrap_or(3);
        let rows=keypad.keys().map(|(_,r)|r+1).max().unwrap_or(1);
        // Preserve keypad positions; split grids across 8x3 chunks rather than silently dropping XL pages.
        if cols>8||rows>3{b.report.warn("Large keypad layout split into compatible EmojiPad pages");}
        let mut remaining_encoders=encoders.into_iter();
        for y in (0..rows).step_by(3){for x in (0..cols).step_by(8){
            let w=(cols-x).min(8);let mut h=(rows-y).min(3);
            let mut placed=Vec::new();let mut occupied=BTreeSet::new();
            for (&(c,r),button) in &keypad{
                if (x..x+w).contains(&c)&&(y..y+h).contains(&r){let p=(c-x,r-y);occupied.insert(p);placed.push((p,button.clone()));}
            }
            // Converted dials fill empty cells or append a third row. Excess
            // encoder controls receive their own continuation grid below.
            if cols<=8&&rows<=3{
                'slots:for r in 0..3{for c in 0..w{
                    if !occupied.contains(&(c,r)){
                        let Some(button)=remaining_encoders.next()else{break 'slots};
                        h=h.max(r+1);placed.push(((c,r),button));
                    }
                }}
            }
            add_grid(&mut pages,name,w,h,placed,remaining)?;
        }}
        let rest:Vec<_>=remaining_encoders.collect();
        for chunk in rest.chunks(24){
            let cols=3.max(((chunk.len()+2)/3) as i32).min(8);let rows=((chunk.len() as i32+cols-1)/cols).max(1);
            add_grid(&mut pages,name,cols,rows,chunk.iter().enumerate().map(|(i,b)|(((i as i32)%cols,(i as i32)/cols),b.clone())).collect(),remaining)?;
        }
    }
    if pages.is_empty(){return Err("No compatible buttons found".into())}
    check_stop(stop)?;
    b.report.pages=pages.len();b.report.icons=b.icons.len();b.report.sounds=b.sounds.len();
    Ok(Imported{decks:pages,report:b.report,assets:b.assets})
}
pub fn import(path:&Path,root:&Path,remaining:usize,stop:&AtomicBool)->Result<Imported>{
    if remaining==0{return Err("Maximum 32 pages already reached".into())}
    let file=File::open(path).map_err(|e|e.to_string())?;
    let mut outer=Archive::new(checked_zip(file)?)?;
    if outer.names.keys().any(|n|n.ends_with(".sdprofile/manifest.json")){return parse(outer,root,remaining,stop)}
    let names:Vec<_>=outer.names.keys().filter(|n|n.ends_with(".streamdeckprofile")).cloned().collect();
    if let [one]=names.as_slice(){let bytes=outer.read(one,MAX_ZIP,stop)?;parse(Archive::new(checked_zip(Cursor::new(bytes))?)?,root,remaining,stop)}
    else{Err("Choose one exported .streamDeckProfile or a ZIP containing exactly one exported profile".into())}
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn rejects_zip_paths_and_guids(){
        for x in ["../bad","Images/../../bad","C:/x","/x","Images//x","Images/x."]{assert!(safe_relative(x).is_none(),"{x}");}
        assert_eq!(safe_relative("Images\\icon.png").as_deref(),Some("Images/icon.png"));
        assert!(guid("01234567-89ab-cdef-0123-456789abcdef"));assert!(!guid("../bad"));
    }
    #[test]fn mappings_and_grid(){
        assert_eq!(key(&json!({"VKeyCode":67,"KeyCtrl":true})).as_deref(),Some("CTRL+C"));
        assert!(key(&json!({"VKeyCode":-1})).is_none());
        assert_eq!(position("7,3"),Some((7,3)));assert!(position("99,0").is_none());
        for cols in 1..=8{for rows in 1..=3{for r in 0..rows{for c in 0..cols{grid_button(Button::new(1,0,0,20,20),c,r,cols,rows).validate().unwrap();}}}}
        assert!(clean_label(&"🙂".repeat(50)).encode_utf16().count()<=50);
    }
    #[test]fn rejects_non_zip(){assert!(checked_zip(Cursor::new(vec![0;32])).is_err());}
    #[test]fn audio_headers(){assert!(clip_header(&[b'R',b'I',b'F',b'F',0,0,0,0,b'W',b'A',b'V',b'E'].into_iter().chain([0;32]).collect::<Vec<_>>(),"wav"));assert!(!clip_header(b"not audio","mp3"));}
    // Test the exact exported-profile fixture shipped to the user. All paths
    // are under this test's own local folder; no device/host actions run.
    #[test]fn exported_profile_fixture(){
        let base=std::env::temp_dir().join(format!("ep-import-test-{}-{}",std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(&base).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
        let _clean=Cleanup(base.clone());
        let root=base.join("deck-v5");let path=base.join("fixture.streamDeckProfile");
        fs::write(&path,include_bytes!("../../examples/EmojiPad_Import_Test.streamDeckProfile")).unwrap();
        let stop=AtomicBool::new(false);
        let imported=import(&path,&root,32,&stop).unwrap();
        assert_eq!((imported.report.pages,imported.report.buttons,imported.report.active,imported.report.inactive,imported.report.sounds),(3,9,7,2,1));
        let buttons=imported.decks.iter().flat_map(|d|d.buttons.as_deref().unwrap()).collect::<Vec<_>>();
        let clips=buttons.iter().filter(|b|b.action=="sound").collect::<Vec<_>>();
        assert_eq!(clips.len(),2);assert_eq!(clips[0].action_value,clips[1].action_value);
        assert_eq!(clips[0].sound_volume().unwrap(),35);assert_eq!(clips[1].sound_volume().unwrap(),80);
        assert!(buttons.iter().any(|b|b.action=="none"&&b.action_value=="notepad.exe"));
        assert!(buttons.iter().all(|b|!b.extra.contains_key("StreamDeckActionJson")));
        assert!(buttons.iter().any(|b|b.action=="hotkey"&&b.action_value=="CTRL+C"));
        let dir=imported.assets.dir.clone();assert!(dir.is_dir());drop(imported);assert!(!dir.exists());
        assert!(import(&path,&root,2,&stop).is_err());
        stop.store(true,Ordering::Release);assert!(import(&path,&root,32,&stop).is_err());
    }

}
