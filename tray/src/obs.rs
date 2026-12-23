// Native OBS WebSocket v5. No Node, async runtime, shell or plugin code.
// Only fixed localhost, explicit allowed RPCs, and approved button bindings.
use crate::{actions::{Action,Profile},trust};
use base64::{engine::general_purpose::STANDARD,Engine as _};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},io::ErrorKind,net::{TcpStream,SocketAddr,Ipv4Addr},sync::{Arc,Mutex,Condvar},thread,time::{Duration,Instant}};
use tungstenite::{client::client_with_config,protocol::WebSocketConfig,Message,WebSocket};
use zeroize::Zeroize;
type R<T>=Result<T,String>;
// The installed firmware supports a 14-byte ASCII badge, not arbitrary
// dynamic artwork. Keep it stack-sized and Copy to avoid per-badge heap use.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Tag{bytes:[u8;14],len:u8}
impl Tag{
    fn new(text:&str)->Self{
        let mut tag=Self{bytes:[0;14],len:0};
        for c in text.chars().filter(|c|!c.is_control()).take(14){
            tag.bytes[tag.len as usize]=if c.is_ascii(){c as u8}else{b'?'};
            tag.len+=1;
        }tag
    }
    pub fn as_str(&self)->&str{std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")}
    fn scene(name:&str)->Self{
        let tag=Self::new(name);
        // Firmware uses these exact words for red recording/mute badges.
        if matches!(tag.as_str(),"REC"|"LIVE"|"MUTED"){Self::new(&format!("Scene {name}"))}else{tag}
    }
}
pub type Feedback=BTreeMap<(u8,u16),(u8,Tag)>;
// Bounded local display-only catalogue. Exact long names can still be
// entered manually. Do not split/truncate an executable target string.
#[derive(Default)]
struct Catalogue{current:Option<String>,scenes:Vec<String>,inputs:Vec<String>}
const PICKER_LIMIT:usize=16;
fn picker_name(n:&str)->bool{!n.trim().is_empty()&&n.len()<=128&&!n.chars().any(char::is_control)}
fn picker_names(names:&[String])->Vec<String>{
    names.iter().filter(|n|picker_name(n)).take(PICKER_LIMIT).cloned().collect()
}
impl Catalogue{
    fn lines(&self)->String{
        let mut text=String::new();
        if let Some(n)=&self.current{ text.push_str("obs_current=");text.push_str(n);text.push('\n'); }
        for (key,items) in [("obs_scene",&self.scenes),("obs_input",&self.inputs)]{
            for n in items{ text.push_str(key);text.push('=');text.push_str(n);text.push('\n'); }
        }text
    }
}
#[derive(Clone,Debug)]
struct Binding{page:u8,id:u16,command:String,target:String}
#[derive(Default)]
struct State{generation:u64,bindings:Vec<Binding>,status:&'static str,online:bool,job:Option<(Binding,Instant)>,busy:bool,feedback:Arc<Feedback>,catalogue:Arc<str>,stop:bool}
#[derive(Clone)]
pub struct Link{shared:Arc<(Mutex<State>,Condvar)>}
pub struct Controller{pub link:Link,worker:Option<thread::JoinHandle<()>>}
impl Controller{
    pub fn new()->std::io::Result<Self>{
        let link=Link{shared:Arc::new((Mutex::new(State{status:"Not requested",..Default::default()}),Condvar::new()))};
        let l=link.clone();
        let worker=thread::Builder::new().name("EmojiPad native OBS".into()).spawn(move||run(l))?;
        Ok(Self{link,worker:Some(worker)})
    }
}
impl Drop for Controller{
    fn drop(&mut self){
        let (m,c)=&*self.link.shared;{let mut s=m.lock().unwrap();s.stop=true;s.generation=s.generation.wrapping_add(1);s.job=None;c.notify_all();}
        if let Some(w)=self.worker.take(){let _=w.join();}
    }
}
impl Link{
    pub fn demand(&self,p:Option<&Profile>){
        let (m,c)=&*self.shared;let mut s=m.lock().unwrap();
        s.generation=s.generation.wrapping_add(1);s.bindings.clear();s.job=None;s.busy=false;s.online=false;s.catalogue=Arc::default();
        if let Some(p)=p{for b in &p.bindings{if let Action::Obs{command,target}=&b.action{s.bindings.push(Binding{page:b.page,id:b.id,command:command.clone(),target:target.clone()});}}}
        s.status=if s.bindings.is_empty(){"Not requested"}else{"Waiting for OBS"};
        s.feedback=Arc::new(offline(&s.bindings));c.notify_all();
    }
    // Invalidate an existing socket and queued RPC without changing approved bindings.
    pub fn reload(&self){
        let (m,c)=&*self.shared;let mut s=m.lock().unwrap();
        s.generation=s.generation.wrapping_add(1);s.job=None;s.busy=false;s.online=false;
        s.catalogue=Arc::default();s.feedback=Arc::new(offline(&s.bindings));
        s.status=if s.bindings.is_empty(){"Not requested"}else{"Waiting for OBS"};c.notify_all();
    }
    pub fn submit(&self,command:String,target:String)->bool{
        let (m,c)=&*self.shared;let mut s=m.lock().unwrap();
        if !s.online||s.busy||s.stop{return false;}
        // Only a binding in this exact approved demand can be sent.
        let Some(b)=s.bindings.iter().find(|b|b.command==command&&b.target==target).cloned()else{return false;};
        s.job=Some((b,Instant::now()));s.busy=true;c.notify_all();true
    }
    pub fn status(&self)->&'static str{self.shared.0.lock().unwrap().status}
    pub fn feedback(&self)->Arc<Feedback>{self.shared.0.lock().unwrap().feedback.clone()}
    pub fn catalogue_lines(&self)->Arc<str>{self.shared.0.lock().unwrap().catalogue.clone()}
    fn current(&self,g:u64)->bool{let s=self.shared.0.lock().unwrap();!s.stop&&s.generation==g}
    fn publish(&self,g:u64,status:&'static str,online:bool,feedback:Feedback,catalogue:Catalogue){
        let feedback=Arc::new(feedback);let catalogue:Arc<str>=if online{Arc::from(catalogue.lines())}else{Arc::default()};
        let mut s=self.shared.0.lock().unwrap();
        if s.generation==g&&!s.stop{s.status=status;s.online=online;s.feedback=feedback;s.catalogue=catalogue;if !online{s.job=None;s.busy=false;}}
    }
    fn take(&self,g:u64)->Option<Binding>{let mut s=self.shared.0.lock().unwrap();if s.generation==g{match s.job.take(){Some((b,t)) if t.elapsed()<Duration::from_secs(1)=>Some(b),Some(_)=>{s.busy=false;s.status="Connected — stale command dropped";None},None=>None}}else{None}}
    fn done(&self,g:u64){let mut s=self.shared.0.lock().unwrap();if s.generation==g{s.busy=false;}}
}
fn offline(b:&[Binding])->Feedback{b.iter().map(|b|((b.page,b.id),(3,Tag::new("OFFLINE")))).collect()}
fn auth(password:&[u8],salt:&str,challenge:&str)->String{
    let mut h=Sha256::new();h.update(password);h.update(salt.as_bytes());let mut secret=STANDARD.encode(h.finalize());
    let mut h=Sha256::new();h.update(secret.as_bytes());h.update(challenge.as_bytes());secret.zeroize();STANDARD.encode(h.finalize())
}
#[derive(Default)]
struct Actual{scene:Option<String>,scenes:Vec<String>,inputs:Vec<String>,record:Option<bool>,stream:Option<bool>,mutes:BTreeMap<String,bool>,dirty:bool}
impl Actual{
    fn event(&mut self,v:&Value){
        let d=&v["eventData"];
        match v["eventType"].as_str().unwrap_or(""){
            "CurrentProgramSceneChanged"=>self.scene=d["sceneName"].as_str().map(str::to_owned),
            "SceneListChanged"|"SceneCreated"|"SceneRemoved"|"CurrentSceneCollectionChanged"|"SceneNameChanged"|"InputNameChanged"|"InputRemoved"|"InputCreated"=>{self.dirty=true;},
            "RecordStateChanged"=>self.record=d["outputActive"].as_bool(),
            "StreamStateChanged"=>self.stream=d["outputActive"].as_bool(),
            "InputMuteStateChanged"=>{if let (Some(n),Some(m))=(d["inputName"].as_str(),d["inputMuted"].as_bool()){if let Some(v)=self.mutes.get_mut(n){*v=m;}}},
            _=>{}
        }
    }
    fn target<'a>(&'a self,t:&'a str)->Option<&'a str>{
        if let Some(n)=t.strip_prefix("@scene:"){let i=n.parse::<usize>().ok()?.checked_sub(1)?;return if i<5{self.scenes.get(i).map(String::as_str)}else{None};}
        self.scenes.iter().find(|n|n.as_str()==t).map(String::as_str)
    }
    fn catalogue(&self)->Catalogue{
        Catalogue{current:self.scene.as_ref().filter(|n|picker_name(n)).cloned(),scenes:picker_names(&self.scenes),inputs:picker_names(&self.inputs)}
    }
    fn feedback(&self,b:&[Binding])->Feedback{
        b.iter().map(|b|{
            let (state,tag)=match b.command.as_str(){
                "scene.select"=>match self.target(&b.target){
                    Some(t) if self.scene.is_some()=>{
                        let active=self.scene.as_deref()==Some(t);
                        let tag=if b.target.starts_with("@scene:"){Tag::scene(t)}else{Tag::new(if active{"ON AIR"}else{""})};
                        (if active{1}else{2},tag)
                    },
                    Some(_)=>(3,Tag::new("WAIT")),None=>(3,Tag::new("NO SCENE"))
                },
                c if c.starts_with("record.")=>indicator(self.record,"REC"),
                c if c.starts_with("stream.")=>indicator(self.stream,"LIVE"),
                c if c.starts_with("mic.")=>indicator(self.mutes.get(&b.target).copied(),"MUTED"),
                _=>(3,Tag::new("SETUP"))
            };((b.page,b.id),(state,tag))
        }).collect()
    }
    fn command(&self,b:&Binding)->Option<(&'static str,Value)>{
        Some(match b.command.as_str(){
            "scene.select"=>("SetCurrentProgramScene",json!({"sceneName":self.target(&b.target)?})),
            "record.toggle"=>("ToggleRecord",json!({})), "record.start"=>("StartRecord",json!({})), "record.stop"=>("StopRecord",json!({})),
            "stream.toggle"=>("ToggleStream",json!({})), "stream.start"=>("StartStream",json!({})), "stream.stop"=>("StopStream",json!({})),
            "mic.toggle"=>("ToggleInputMute",json!({"inputName":b.target})),
            "mic.mute"=>("SetInputMute",json!({"inputName":b.target,"inputMuted":true})),
            "mic.unmute"=>("SetInputMute",json!({"inputName":b.target,"inputMuted":false})),
            _=>return None
        })
    }
}
fn indicator(state:Option<bool>,tag:&str)->(u8,Tag){match state{Some(true)=>(1,Tag::new(tag)),Some(false)=>(2,Tag::new("")),None=>(3,Tag::new("WAIT"))}}
struct Rpc{ws:WebSocket<TcpStream>,id:u64,actual:Actual}
impl Rpc{
    fn read(&mut self)->R<Option<Value>>{
        match self.ws.read(){
            Ok(Message::Text(t))=>serde_json::from_str(t.as_str()).map(Some).map_err(|_|"Invalid OBS message".into()),
            Ok(Message::Close(_))=>Err("OBS closed".into()),
            Ok(Message::Ping(_))=>{self.ws.flush().map_err(|_|"OBS socket closed")?;Ok(None)},
            Ok(Message::Pong(_))=>Ok(None),
            Ok(_)=>Err("Unexpected OBS message format".into()),
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(),ErrorKind::TimedOut|ErrorKind::WouldBlock)=>Ok(None),
            Err(_)=>Err("OBS socket closed".into())
        }
    }
    fn send(&mut self,v:Value)->R<()>{self.ws.send(Message::Text(v.to_string().into())).map_err(|_|"OBS send failed".into())}
    fn wait_op(&mut self,l:&Link,g:u64,op:u64,id:Option<&str>)->R<Value>{
        let until=Instant::now()+Duration::from_secs(3);
        while l.current(g)&&Instant::now()<until{
            if let Some(v)=self.read()?{
                if v["op"].as_u64()==Some(5){self.actual.event(&v["d"]);continue;}
                if v["op"].as_u64()==Some(op)&&id.is_none_or(|id|v["d"]["requestId"].as_str()==Some(id)){return Ok(v["d"].clone());}
            }
        }Err("OBS response timeout or cancelled".into())
    }
    fn request(&mut self,l:&Link,g:u64,method:&str,data:Value)->R<Option<Value>>{
        if !l.current(g){return Err("OBS request cancelled".into());}
        self.id=self.id.wrapping_add(1);let id=self.id.to_string();
        self.send(json!({"op":6,"d":{"requestType":method,"requestId":id,"requestData":data}}))?;
        let d=self.wait_op(l,g,7,Some(&id))?;
        if d["requestType"].as_str()!=Some(method){return Err("OBS response type mismatch".into());}
        Ok((d["requestStatus"]["result"].as_bool()==Some(true)).then(||d["responseData"].clone()))
    }
    fn refresh(&mut self,l:&Link,g:u64,b:&[Binding])->R<()>{
        self.actual.dirty=false;
        if let Some(v)=self.request(l,g,"GetSceneList",json!({}))?{
            self.actual.scenes=v["scenes"].as_array().map(|a|a.iter().filter_map(|s|s["sceneName"].as_str().map(str::to_owned)).collect()).unwrap_or_default();
            self.actual.scene=v["currentProgramSceneName"].as_str().map(str::to_owned);
        }else{self.actual.scene=None;self.actual.scenes.clear();}
        self.actual.record=self.request(l,g,"GetRecordStatus",json!({}))?.and_then(|v|v["outputActive"].as_bool());
        self.actual.stream=self.request(l,g,"GetStreamStatus",json!({}))?.and_then(|v|v["outputActive"].as_bool());
        self.actual.inputs=self.request(l,g,"GetInputList",json!({}))?.and_then(|v|v["inputs"].as_array().map(|a|a.iter().filter_map(|v|v["inputName"].as_str()).filter(|n|picker_name(n)).take(PICKER_LIMIT).map(str::to_owned).collect())).unwrap_or_default();
        // Query only the microphone targets actually in the approved profile.
        let inputs:BTreeSet<_>=b.iter().filter(|b|b.command.starts_with("mic.")).map(|b|b.target.as_str()).collect();
        for input in inputs.into_iter().take(32){
            if let Some(m)=self.request(l,g,"GetInputMute",json!({"inputName":input}))?.and_then(|v|v["inputMuted"].as_bool()){self.actual.mutes.insert(input.to_owned(),m);}else{self.actual.mutes.remove(input);}
        }Ok(())
    }
}
fn connect(l:&Link,g:u64)->R<Rpc>{
    let settings=crate::obs_settings::load()?;
    let addr=SocketAddr::from((Ipv4Addr::LOCALHOST,settings.port));
    let tcp=TcpStream::connect_timeout(&addr,Duration::from_millis(500)).map_err(|_|"OBS not running or WebSocket disabled")?;
    tcp.set_read_timeout(Some(Duration::from_millis(250))).map_err(|_|"OBS socket setup failed")?;
    tcp.set_write_timeout(Some(Duration::from_millis(500))).map_err(|_|"OBS socket setup failed")?;
    let config=WebSocketConfig::default().read_buffer_size(8192).write_buffer_size(0).max_write_buffer_size(262144).max_message_size(Some(262144)).max_frame_size(Some(262144));
    let (ws,_)=client_with_config(format!("ws://127.0.0.1:{}/",settings.port).as_str(),tcp,Some(config)).map_err(|_|"OBS WebSocket handshake failed")?;
    let mut rpc=Rpc{ws,id:0,actual:Actual::default()};
    let hello=rpc.wait_op(l,g,0,None)?;
    if hello["rpcVersion"].as_u64().unwrap_or(0)<1{return Err("Unsupported OBS RPC version".into());}
    let mut identify=json!({"rpcVersion":1,"eventSubscriptions":79});
    if let Some(a)=hello.get("authentication"){
        let salt=a["salt"].as_str().ok_or("Invalid OBS authentication salt")?;
        let challenge=a["challenge"].as_str().ok_or("Invalid OBS authentication challenge")?;
        if settings.encrypted.is_empty(){return Err("OBS password required".into());}
        let ciphertext=STANDARD.decode(&settings.encrypted).map_err(|_|"Invalid encrypted OBS password")?;
        let mut password=trust::unprotect(&ciphertext)?;
        if password.is_empty(){return Err("OBS password required".into());}
        identify["authentication"]=json!(auth(&password,salt,challenge));
        password.zeroize();
    }else if !settings.encrypted.is_empty(){return Err("OBS server did not request configured authentication".into());}
    if !l.current(g){return Err("OBS connection cancelled".into());}
    rpc.send(json!({"op":1,"d":identify}))?;
    if rpc.wait_op(l,g,2,None)?["negotiatedRpcVersion"].as_u64()!=Some(1){return Err("OBS identification failed".into());}
    Ok(rpc)
}
fn session(l:&Link,g:u64,b:&[Binding])->R<()>{
    let mut rpc=connect(l,g)?;
    rpc.refresh(l,g,b)?;
    l.publish(g,"Connected",true,rpc.actual.feedback(b),rpc.actual.catalogue());
    let mut next=Instant::now()+Duration::from_secs(15);
    let mut result="Connected";
    let mut changed=false;
    while l.current(g){
        if let Some(job)=l.take(g){
            if !crate::engine::interactive_desktop(){l.done(g);continue;}
            if rpc.actual.dirty&&job.command=="scene.select"{
                // Avoid acting on a known-stale positional scene list. The
                // next refresh provides the names; a fresh press is required.
                result="Connected — scene list changing; press again";
            }else if let Some((method,data))=rpc.actual.command(&job){
                // No replay. A request already sent to OBS cannot be undone.
                let answer=rpc.request(l,g,method,data)?;
                result=if answer.is_some(){"Connected — command accepted"}else{"Connected — command rejected"};
                next=Instant::now(); // refresh authoritative state after command
            }else{result="Connected — target unavailable";}
            l.done(g);changed=true;
        }
        if rpc.actual.dirty||Instant::now()>=next{
            rpc.refresh(l,g,b)?;next=Instant::now()+Duration::from_secs(15);changed=true;
        }
        if changed{l.publish(g,result,true,rpc.actual.feedback(b),rpc.actual.catalogue());changed=false;}
        if let Some(v)=rpc.read()?{if v["op"].as_u64()==Some(5){rpc.actual.event(&v["d"]);changed=true;}}
    }Ok(())
}
fn run(l:Link){
    loop{
        let (g,b)={
            let (m,c)=&*l.shared;
            let s=c.wait_while(m.lock().unwrap(),|s|!s.stop&&s.bindings.is_empty()).unwrap();
            if s.stop{return;}(s.generation,s.bindings.clone())
        };
        if let Err(e)=session(&l,g,&b){
            let status=match e.as_str(){"OBS password required"=>"OBS password required","OBS not running or WebSocket disabled"=>"Waiting for OBS",_=>"OBS unavailable — check password / server"};
            l.publish(g,status,false,offline(&b),Catalogue::default());
        }
        let (m,c)=&*l.shared;let s=m.lock().unwrap();
        let _guard=c.wait_timeout_while(s,Duration::from_secs(4),|s|!s.stop&&s.generation==g).unwrap();
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn live_scene_badges_and_catalogue(){
        let mut a=Actual::default();a.scenes=vec!["Main".into(),"LIVE".into(),"A very long scene name".into(),"Café".into(),"bad\nobs_input=forged".into(),"x".repeat(129)];a.scene=Some("LIVE".into());
        a.inputs=vec!["Mic=1".into()];
        let b=|id:u16|Binding{page:1,id,command:"scene.select".into(),target:format!("@scene:{id}")};
        let f=a.feedback(&[b(1),b(2),b(3),b(4),b(5)]);
        assert_eq!(f[&(1,1)],(2,Tag::new("Main")));assert_eq!(f[&(1,2)],(1,Tag::new("Scene LIVE")));
        assert_eq!(f[&(1,3)].1.as_str(),"A very long sc");assert_eq!(f[&(1,4)].1.as_str(),"Caf?");
        let c=a.catalogue().lines();assert!(c.contains("obs_input=Mic=1\n"));assert!(!c.contains("forged"));assert!(!c.contains(&"x".repeat(129)));
        assert_eq!(offline(&[b(1)])[&(1,1)].1.as_str(),"OFFLINE");
        a.scenes[0]="Renamed".into();assert_eq!(a.feedback(&[b(1)])[&(1,1)].1.as_str(),"Renamed");
        a.scenes.clear();assert_eq!(a.feedback(&[b(1)])[&(1,1)].1.as_str(),"NO SCENE");
    }
    #[test]fn auth_vector(){assert_eq!(auth(b"supersecretpassword","lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=","+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY="),"1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4=");}
    #[test]fn snapshots_share_until_publish(){
        let l=Link{shared:Arc::new((Mutex::new(State::default()),Condvar::new()))};
        let a=l.feedback();assert!(Arc::ptr_eq(&a,&l.feedback()));
        let c=l.catalogue_lines();assert!(Arc::ptr_eq(&c,&l.catalogue_lines()));
        l.publish(0,"Connected",true,Feedback::new(),Catalogue::default());
        assert!(!Arc::ptr_eq(&a,&l.feedback()));assert!(a.is_empty());
        l.reload();assert!(l.catalogue_lines().is_empty());
    }
    #[test]fn feedback_and_mapping(){let mut a=Actual::default();a.scenes=vec!["Main".into()];a.scene=Some("Main".into());let b=Binding{page:1,id:15,command:"scene.select".into(),target:"@scene:1".into()};assert_eq!(a.feedback(&[b.clone()])[&(1,15)],(1,Tag::new("Main")));assert_eq!(a.command(&b).unwrap().1["sceneName"],"Main");a.event(&json!({"eventType":"CurrentProgramSceneChanged","eventData":{"sceneName":"Other"}}));assert_eq!(a.feedback(&[b])[&(1,15)],(2,Tag::new("Main")));assert!(a.target("@scene:2").is_none());}
}
