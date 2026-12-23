// Bounded, platform-neutral action schema and macro interpreter.
// Old firmware macros are device-local. These explicitly mapped HOST macros are separate.
use serde::{Deserialize,Serialize};
use std::{collections::{HashMap,HashSet},io::{self,Read},path::{Path,PathBuf},time::{Duration,Instant}};
pub type Result<T> = std::result::Result<T,String>;
pub const MAX_FILE:u64=2*1024*1024;
pub const MAX_STEPS:usize=1000;
pub const MAX_TIME:Duration=Duration::from_secs(60);
#[derive(Clone,Debug,Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {pub version:u32,pub serial:String,pub emoji:bool,pub bindings:Vec<Binding>,#[serde(default,skip_serializing_if="Vec::is_empty")] pub cache_disabled_pages:Vec<u8>}
#[derive(Clone,Debug,Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {pub page:u8,pub id:u16,pub label:String,pub action:Action}
#[derive(Clone,Debug,Deserialize,Serialize)]
#[serde(tag="type",rename_all="snake_case",deny_unknown_fields)]
pub enum Action {
    Text{value:String}, Hotkey{value:String}, Media{value:String},
    Sound{value:String,#[serde(default="full_volume")] volume:u8}, SoundStop,
    Launch{value:String}, Url{value:String}, Obs{command:String, #[serde(default)] target:String}, HostMacro{steps:Vec<Step>},
}
#[derive(Clone,Debug,Deserialize,Serialize)]
#[serde(untagged)]
pub enum Operand {Number(i32),Variable(String)}
#[derive(Clone,Copy,Debug,Deserialize,Serialize)]
#[serde(rename_all="snake_case")]
pub enum Compare {Eq,Ne,Lt,Le,Gt,Ge}
#[derive(Clone,Debug,Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {pub var:String,pub op:Compare,pub value:Operand}
#[derive(Clone,Copy,Debug,Deserialize,Serialize)]
#[serde(rename_all="snake_case")]
pub enum Math {Set,Add,Sub,Mul,Div}
#[derive(Clone,Debug,Deserialize,Serialize)]
#[serde(tag="type",rename_all="snake_case",deny_unknown_fields)]
pub enum Step {
    Text{value:String}, Hotkey{value:String}, Down{key:String}, Up{key:String},
    Delay{ms:Operand}, Repeat{count:Operand,steps:Vec<Step>},
    If{condition:Condition,#[serde(rename="then")] yes:Vec<Step>,#[serde(default,rename="else")] no:Vec<Step>},
    Until{condition:Condition,steps:Vec<Step>}, Break,
    Var{var:String,op:Math,value:Operand},
}
pub fn profile_path()->io::Result<PathBuf>{
    Ok(PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(||io::Error::other("LOCALAPPDATA unavailable"))?).join("EmojiPadRustPreview").join("actions-v3.json"))
}
pub fn load(path:&Path)->Result<Profile>{
    Ok(load_hashed(path)?.0)
}
pub fn load_hashed(path:&Path)->Result<(Profile,[u8;32])>{
    use sha2::{Digest,Sha256};
    let mut bytes=Vec::new();
    std::fs::File::open(path).map_err(|e|format!("Open action profile: {e}"))?.take(MAX_FILE+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len() as u64>MAX_FILE{return Err("Action profile exceeds 2 MiB".into());}
    let p:Profile=serde_json::from_slice(bytes.strip_prefix(&[0xef,0xbb,0xbf]).unwrap_or(&bytes)).map_err(|e|format!("Invalid action profile: {e}"))?;
    p.validate()?;Ok((p,Sha256::digest(&bytes).into()))
}
fn check(b:bool,reason:&str)->Result<()>{if b{Ok(())}else{Err(reason.into())}}
fn text_ok(s:&str)->Result<()>{check(!s.is_empty()&&s.encode_utf16().count()<=512&&s.chars().all(|c|!c.is_control()||matches!(c,'\r'|'\n'|'\t')),"Text must contain 1–512 UTF-16 units and no other control characters")}
fn variable(s:&str)->Result<()>{
    let mut b=s.bytes();check(s.len()<=32&&b.next().is_some_and(|x|x.is_ascii_alphabetic()||x==b'_')&&b.all(|x|x.is_ascii_alphanumeric()||x==b'_'),"Invalid variable name")
}
fn operand(o:&Operand,names:&mut HashSet<String>)->Result<()>{if let Operand::Variable(s)=o{let v=s.strip_prefix('$').ok_or("Variable operands start with $")?;variable(v)?;names.insert(v.to_ascii_lowercase());}Ok(())}
fn cond(c:&Condition,names:&mut HashSet<String>)->Result<()>{variable(&c.var)?;names.insert(c.var.to_ascii_lowercase());operand(&c.value,names)}
pub fn key(s:&str)->Result<u16>{
    let k=s.trim().to_ascii_uppercase();
    if k.len()==1&&k.as_bytes()[0].is_ascii_alphanumeric(){return Ok(k.as_bytes()[0] as u16);}
    if let Some(n)=k.strip_prefix('F').and_then(|n|n.parse::<u16>().ok()).filter(|n|(1..=24).contains(n)){return Ok(0x70+n-1);}
    if let Some(n)=k.strip_prefix("NUMPAD").and_then(|n|n.parse::<u16>().ok()).filter(|n|*n<=9){return Ok(0x60+n);}
    Ok(match k.as_str(){
        "CTRL"|"CONTROL"|"LCTRL"=>0xa2,"RCTRL"=>0xa3,"SHIFT"|"LSHIFT"=>0xa0,"RSHIFT"=>0xa1,
        "ALT"|"LALT"=>0xa4,"RALT"=>0xa5,"WIN"|"WINDOWS"|"LWIN"=>0x5b,"RWIN"=>0x5c,
        "ESC"|"ESCAPE"=>0x1b,"ENTER"=>0x0d,"TAB"=>9,"SPACE"=>0x20,"BACKSPACE"=>8,
        "PGUP"|"PAGEUP"=>0x21,"PGDN"|"PAGEDOWN"=>0x22,"END"=>0x23,"HOME"=>0x24,
        "LEFT"=>0x25,"UP"=>0x26,"RIGHT"=>0x27,"DOWN"=>0x28,"INSERT"|"INS"=>0x2d,
        "DELETE"|"DEL"=>0x2e,"PRINTSCREEN"=>0x2c,"CAPSLOCK"=>0x14,"PAUSE"=>0x13,
        "PLAY_PAUSE"=>0xb3,"NEXT_TRACK"=>0xb0,"PREV_TRACK"=>0xb1,"STOP"=>0xb2,"MUTE"=>0xad,"VOLUME_DOWN"=>0xae,"VOLUME_UP"=>0xaf,
        _=>return Err("Unsupported key name".into())
    })
}
pub fn is_modifier(k:u16)->bool{matches!(k,0xa0..=0xa5|0x5b|0x5c)}
pub fn hotkey(s:&str)->Result<Vec<u16>>{
    let keys=s.split('+').map(key).collect::<Result<Vec<_>>>()?;
    check((1..=5).contains(&keys.len()),"Shortcut needs 1–5 keys")?;
    let (last,mods)=keys.split_last().unwrap();
    check(!is_modifier(*last)&&mods.iter().all(|k|is_modifier(*k))&&keys.iter().copied().collect::<HashSet<_>>().len()==keys.len(),"Shortcut needs unique modifiers then one key")?;
    Ok(keys)
}
pub fn media(s:&str)->Result<u16>{let k=key(s)?;check((0xad..=0xb3).contains(&k),"Unsupported media key")?;Ok(k)}
pub fn website(s:&str)->Result<String>{
    check(s.len()<=2048&&!s.chars().any(|c|c.is_control()||c.is_whitespace()),"Invalid website")?;
    let u=url::Url::parse(s).map_err(|_|"Invalid URL")?;
    check(matches!(u.scheme(),"http"|"https")&&u.host_str().is_some()&&u.username().is_empty()&&u.password().is_none(),"Only HTTP/HTTPS URLs without embedded credentials are accepted")?;
    Ok(u.to_string())
}
pub fn launch_ok(s:&str)->Result<()>{
    let lower=s.to_ascii_lowercase();
    if matches!(lower.as_str(),"notepad.exe"|"calc.exe"|"mspaint.exe"){return Ok(());}
    let b=s.as_bytes();
    check(s.len()<=1024&&b.len()>3&&b[0].is_ascii_alphabetic()&&b[1]==b':'&&b[2]==b'\\'&&lower.ends_with(".exe")
      &&!s[2..].contains(':')&&!s.chars().any(|c|c.is_control()||matches!(c,'"'|'<'|'>'|'|'|'?'|'*'|'/'))
      &&s[3..].split('\\').all(|p|!p.is_empty()&&!p.ends_with('.')&&!p.ends_with(' ')),"Launch requires an absolute local EXE path, or notepad.exe/calc.exe/mspaint.exe")
}
fn full_volume()->u8{100}
pub fn sound_ok(s:&str,volume:u8)->Result<()>{
    let b=s.as_bytes();let lower=s.to_ascii_lowercase();
    check(volume<=100&&s.len()<=1024&&b.len()>3&&b[0].is_ascii_alphabetic()&&b[1]==b':'&&b[2]==b'\\'
      &&(lower.ends_with(".wav")||lower.ends_with(".mp3"))
      &&!s[2..].contains(':')&&!s.chars().any(|c|c.is_control()||matches!(c,'"'|'<'|'>'|'|'|'?'|'*'|'/'))
      &&s[3..].split('\\').all(|p|!p.is_empty()&&!p.ends_with('.')&&!p.ends_with(' ')),
      "Sound requires a local absolute .wav/.mp3 path and volume 0–100")
}
pub fn obs_ok(command:&str,target:&str)->Result<()>{
    check(target.len()<=1024&&!target.chars().any(char::is_control),"Invalid OBS target")?;
    if command=="scene.select"&&target.starts_with("@scene:"){
        check(target.strip_prefix("@scene:").and_then(|n|n.parse::<u8>().ok()).is_some_and(|n|(1..=5).contains(&n)),"OBS scene slots must be 1–5")?;
    }
    match command{
        "scene.select"|"mic.toggle"|"mic.mute"|"mic.unmute" => check(!target.trim().is_empty(),"OBS scene/input target required"),
        "record.toggle"|"record.start"|"record.stop"|"stream.toggle"|"stream.start"|"stream.stop" => check(target.is_empty(),"OBS output commands take no target"),
        _=>Err("Unsupported native OBS command".into()),
    }
}
impl Profile{
    pub fn validate(&self)->Result<()>{
        check(self.version==1&&self.serial.len()==12&&self.serial.bytes().all(|b|b.is_ascii_hexdigit()),"Expected version 1 and a 12-hex USB serial")?;
        check(self.bindings.len()<=768,"Too many bindings")?;
        check(self.cache_disabled_pages.len()<=32&&self.cache_disabled_pages.iter().all(|p|*p!=0)&&self.cache_disabled_pages.iter().collect::<HashSet<_>>().len()==self.cache_disabled_pages.len(),"Invalid cache page list")?;
        let mut seen=HashSet::new();
        for b in &self.bindings{
            check(b.page!=0&&b.id!=0&&seen.insert((b.page,b.id))&&b.label.chars().count()<=100&&!b.label.chars().any(char::is_control),"Invalid or duplicate page/button binding")?;
            let result=(||->Result<()>{match &b.action{
                Action::Text{value}=>text_ok(value)?,
                Action::Hotkey{value}=>{hotkey(value)?;},
                Action::Media{value}=>{media(value)?;},
                Action::Sound{value,volume}=>sound_ok(value,*volume)?,
                Action::SoundStop=>{},
                Action::Url{value}=>{website(value)?;},
                Action::Launch{value}=>launch_ok(value)?,
                Action::HostMacro{steps}=>validate_macro(steps)?,
                Action::Obs{command,target}=>obs_ok(command,target)?,
            }Ok(())})();
            result.map_err(|e|format!("Page {} button {}: {e}",b.page,b.id))?;
        }
        let mics=self.bindings.iter().filter_map(|b|match &b.action{Action::Obs{command,target} if command.starts_with("mic.")=>Some(target),_=>None}).collect::<HashSet<_>>();
        check(mics.len()<=32,"Maximum 32 OBS microphone targets")?;
        Ok(())
    }
}
fn validate_macro(steps:&[Step])->Result<()>{
    fn walk(steps:&[Step],depth:usize,loops:usize,total:&mut usize,names:&mut HashSet<String>)->Result<()>{
        check(depth<=4,"Maximum four nested control blocks")?;
        for step in steps{
            *total+=1;check(*total<=256,"Maximum 256 source blocks per macro")?;
            match step {
                Step::Text{value}=>text_ok(value)?,
                Step::Hotkey{value}=>{hotkey(value)?;},
                Step::Down{key:k}|Step::Up{key:k}=>{key(k)?;},
                Step::Delay{ms}=>operand(ms,names)?,
                Step::Repeat{count,steps}=>{operand(count,names)?;check(!steps.is_empty(),"Repeat needs a body")?;walk(steps,depth+1,loops+1,total,names)?;},
                Step::Until{condition,steps}=>{cond(condition,names)?;check(!steps.is_empty(),"Until needs a body")?;walk(steps,depth+1,loops+1,total,names)?;},
                Step::If{condition,yes,no}=>{cond(condition,names)?;walk(yes,depth+1,loops,total,names)?;walk(no,depth+1,loops,total,names)?;},
                Step::Var{var,value,..}=>{variable(var)?;names.insert(var.to_ascii_lowercase());operand(value,names)?;},
                Step::Break=>check(loops>0,"Break must be inside a loop")?,
            }
        }
        check(names.len()<=16,"Maximum 16 variables")
    }
    let mut total=0;check(!steps.is_empty(),"Macro needs at least one block")?;walk(steps,0,0,&mut total,&mut HashSet::new())
}
// Backend checks cancellation/focus for each input and uses RAII to release held keys.
pub trait Backend {
    fn check(&self)->Result<()>;
    fn text(&mut self,s:&str)->Result<()>;
    fn down(&mut self,k:u16)->Result<()>;
    fn up(&mut self,k:u16)->Result<()>;
    fn wait(&mut self,ms:u32)->Result<()>;
    fn launch(&mut self,s:&str)->Result<()>;
    fn url(&mut self,s:&str)->Result<()>;
}
fn chord(b:&mut impl Backend,keys:&[u16])->Result<()>{
    for &k in keys {b.down(k)?;}
    b.wait(30)?;
    for &k in keys.iter().rev(){b.up(k)?;}
    Ok(())
}
pub fn execute(action:&Action,b:&mut impl Backend)->Result<()>{
    b.check()?;
    match action{
        Action::Text{value}=>b.text(value),Action::Hotkey{value}=>chord(b,&hotkey(value)?),
        Action::Media{value}=>chord(b,&[media(value)?]),Action::Launch{value}=>b.launch(value),Action::Url{value}=>b.url(value),
        Action::Obs{..}=>Err("OBS requires the native OBS worker".into()),
        Action::Sound{..}|Action::SoundStop=>Err("Sound requires the native sound player".into()),
        Action::HostMacro{steps}=>{
            let mut vm=Vm{vars:HashMap::new(),ops:0,start:Instant::now(),b};
            vm.walk(steps,0)?;Ok(())
        }
    }
}
struct Vm<'a,B>{vars:HashMap<String,i32>,ops:usize,start:Instant,b:&'a mut B}
impl<B:Backend> Vm<'_,B>{
    fn tick(&mut self)->Result<()>{self.b.check()?;self.ops+=1;check(self.ops<=MAX_STEPS&&self.start.elapsed()<MAX_TIME,"Macro operation/time limit reached")}
    fn val(&self,v:&Operand)->i32{match v{Operand::Number(n)=>*n,Operand::Variable(s)=>*self.vars.get(&s[1..].to_ascii_lowercase()).unwrap_or(&0)}}
    fn condition(&self,c:&Condition)->bool{let a=*self.vars.get(&c.var.to_ascii_lowercase()).unwrap_or(&0);let b=self.val(&c.value);match c.op{Compare::Eq=>a==b,Compare::Ne=>a!=b,Compare::Lt=>a<b,Compare::Le=>a<=b,Compare::Gt=>a>b,Compare::Ge=>a>=b}}
    fn walk(&mut self,steps:&[Step],depth:usize)->Result<bool>{
        check(depth<=4,"Macro nesting limit")?;
        for s in steps{
            self.tick()?;
            match s{
                Step::Text{value}=>self.b.text(value)?,
                Step::Hotkey{value}=>chord(self.b,&hotkey(value)?)?,
                Step::Down{key:k}=>self.b.down(key(k)?)?,
                Step::Up{key:k}=>self.b.up(key(k)?)?,
                Step::Delay{ms}=>{let n=self.val(ms);check((0..=30000).contains(&n),"Delay outside 0–30000 ms")?;
                    check(self.start.elapsed()+Duration::from_millis(n as u64)<=MAX_TIME,"Macro time limit")?;self.b.wait(n as u32)?;},
                Step::Repeat{count,steps}=>{let n=self.val(count);check((0..=100).contains(&n),"Repeat count outside 0–100")?;for _ in 0..n{self.tick()?;if self.walk(steps,depth+1)?{break;}}},
                Step::Until{condition,steps}=>{let mut done=false;for _ in 0..100{self.tick()?;if self.condition(condition)||self.walk(steps,depth+1)?{done=true;break;}}if self.condition(condition){done=true;}check(done,"Until iteration limit")?;},
                Step::If{condition,yes,no}=>{let branch=if self.condition(condition){yes}else{no};if self.walk(branch,depth+1)?{return Ok(true);}},
                Step::Break=>return Ok(true),
                Step::Var{var,op,value}=>{let k=var.to_ascii_lowercase();let a=*self.vars.get(&k).unwrap_or(&0);let v=self.val(value);
                    let n=match op{Math::Set=>Some(v),Math::Add=>a.checked_add(v),Math::Sub=>a.checked_sub(v),Math::Mul=>a.checked_mul(v),Math::Div=>a.checked_div(v)}.ok_or("Variable arithmetic overflow or division by zero")?;
                    self.vars.insert(k,n);},
            }
        }
        Ok(false)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[derive(Default)]struct Mock{out:Vec<String>,cancel:bool}
    impl Backend for Mock{
        fn check(&self)->Result<()>{check(!self.cancel,"cancel")}
        fn text(&mut self,s:&str)->Result<()>{self.out.push(s.into());Ok(())}
        fn down(&mut self,k:u16)->Result<()>{self.out.push(format!("down {k}"));Ok(())}
        fn up(&mut self,k:u16)->Result<()>{self.out.push(format!("up {k}"));Ok(())}
        fn wait(&mut self,_:u32)->Result<()>{self.check()}
        fn launch(&mut self,_:&str)->Result<()>{Ok(())}fn url(&mut self,_:&str)->Result<()>{Ok(())}
    }
    #[test]fn macro_flow(){
        let a:Action=serde_json::from_str(r#"{"type":"host_macro","steps":[{"type":"var","var":"n","op":"set","value":0},{"type":"repeat","count":3,"steps":[{"type":"var","var":"n","op":"add","value":1},{"type":"if","condition":{"var":"n","op":"ge","value":2},"then":[{"type":"text","value":"Hello"}],"else":[]}]}]}"#).unwrap();
        if let Action::HostMacro{steps}=&a{validate_macro(steps).unwrap();}
        let mut b=Mock::default();execute(&a,&mut b).unwrap();assert_eq!(b.out,vec![String::from("Hello"),String::from("Hello")]);
        b.cancel=true;assert!(execute(&a,&mut b).is_err());
    }
    #[test]fn profile_example(){
        let p:Profile=serde_json::from_str(include_str!("../../examples/host-macro.json")).unwrap();
        p.validate().unwrap();let mut b=Mock::default();execute(&p.bindings[0].action,&mut b).unwrap();
        assert_eq!(b.out.len(),3);assert!(b.out.iter().all(|v|v=="Hello! "));
        let mut q=p.clone();q.bindings.push(q.bindings[0].clone());assert!(q.validate().is_err());
        q=p;q.serial="bad".into();assert!(q.validate().is_err());
    }
    #[test]fn until_and_break(){
        let a:Action=serde_json::from_str(r#"{"type":"host_macro","steps":[{"type":"until","condition":{"var":"n","op":"ge","value":2},"steps":[{"type":"var","var":"n","op":"add","value":1},{"type":"text","value":"x"}]},{"type":"repeat","count":10,"steps":[{"type":"if","condition":{"var":"n","op":"eq","value":2},"then":[{"type":"break"}]},{"type":"text","value":"bad"}]}]}"#).unwrap();
        if let Action::HostMacro{steps}=&a{validate_macro(steps).unwrap();}
        let mut b=Mock::default();execute(&a,&mut b).unwrap();assert_eq!(b.out,vec![String::from("x"),String::from("x")]);
    }
    #[test]fn reject_risky(){assert!(website("file:///C:/Windows").is_err());assert!(website("https://user:pw@example.org").is_err());assert!(launch_ok("cmd.exe /c whoami").is_err());assert!(launch_ok(r"\\server\a.exe").is_err());assert!(hotkey("CTRL+CTRL+A").is_err());assert!(validate_macro(&[Step::Break]).is_err());}
    #[test]fn bounds_and_arithmetic(){
        for json in [r#"{"type":"host_macro","steps":[{"type":"repeat","count":101,"steps":[{"type":"text","value":"x"}]}]}"#,r#"{"type":"host_macro","steps":[{"type":"var","var":"a","op":"div","value":0}]}"#]{
            let a:Action=serde_json::from_str(json).unwrap();assert!(execute(&a,&mut Mock::default()).is_err());}
    }
}

#[test]fn sound_paths_and_volume(){
    assert!(sound_ok(r"C:\Users\Test\sound.wav",100).is_ok());
    assert!(sound_ok(r"D:\music\test.MP3",0).is_ok());
    for v in [r"\\server\share\sound.wav",r"C:\test.wav:stream",r"C:\..\test.wav","sound.wav","https://example.com/a.mp3",r"C:\test.exe",r"C:\test.wav "]{assert!(sound_ok(v,50).is_err(),"{v}");}
    assert!(sound_ok(r"C:\test.wav",101).is_err());
    assert!(matches!(serde_json::from_str::<Action>(r#"{"type":"sound","value":"C:\\a.wav"}"#).unwrap(),Action::Sound{volume:100,..}));
    assert!(matches!(serde_json::from_str::<Action>(r#"{"type":"sound_stop"}"#).unwrap(),Action::SoundStop));
}
