// Audio resources follow the approved active sound page. No shell/player process,
// network fetching, system-wide volume changes or audio capture.
use crate::actions::{self,Result};
use rodio::{Decoder,OutputStream,OutputStreamBuilder,Sink,Source};
use std::{fs::File,io::{Read,Seek,SeekFrom,Cursor},path::Path,time::{Duration,Instant},sync::Arc,collections::{BTreeMap,VecDeque}};
#[link(name="kernel32")]
extern "system"{fn GetDriveTypeW(root:*const u16)->u32;}
const MAX_FILE:u64=128*1024*1024;
const MAX_DURATION:Duration=Duration::from_secs(10*60);
fn fixed(s:&str)->bool{
    let root:Vec<u16>=s[..3].encode_utf16().chain(Some(0)).collect();
    unsafe{GetDriveTypeW(root.as_ptr())==3}
}
fn looks_like_audio(header:&[u8],len:u64,wav:bool)->bool{
    if wav{
        header.len()>=12 && &header[..4]==b"RIFF" && &header[8..12]==b"WAVE"
    }else{
        len>=128&&(header.starts_with(b"ID3")||(header.len()>=2&&header[0]==0xff&&(header[1]&0xe0)==0xe0&&(header[1]&0x18)!=0x08&&(header[1]&0x06)!=0))
    }
}
fn open_local(value:&str,volume:u8)->Result<File>{
    actions::sound_ok(value,volume)?;
    if !fixed(value){return Err("Sound must be on a fixed local drive".into())}
    let real=Path::new(value).canonicalize().map_err(|_|"Sound file not found")?;
    let s=real.to_str().ok_or("Invalid sound path")?;
    let s=s.strip_prefix(r"\\?\").unwrap_or(s);
    actions::sound_ok(s,volume)?;
    if !fixed(s){return Err("Resolved sound file is not local".into())}
    let mut file=File::open(&real).map_err(|_|"Unable to open sound file")?;
    let meta=file.metadata().map_err(|_|"Unable to inspect sound file")?;
    if !meta.is_file()||meta.len()>MAX_FILE{return Err("Sound must be a regular file no larger than 128 MiB".into())}
    let mut h=[0u8;12];
    if file.read_exact(&mut h).is_err()||!looks_like_audio(&h,meta.len(),s.to_ascii_lowercase().ends_with(".wav")){
        return Err("Not a valid-looking WAV or MP3 file".into())
    }
    file.seek(SeekFrom::Start(0)).map_err(|_|"Unable to seek sound file")?;
    Ok(file)
}
// Capacity of retained audio buffers, not the total working set of Rodio/Windows.
pub const MIB:usize=1024*1024;
const GRACE:Duration=Duration::from_secs(5);
#[derive(Clone,Debug,Default)]
pub struct Stats{pub page:u8,pub bytes:usize,pub limit:usize,pub cached:usize,pub total:usize,pub warm:bool}
#[derive(Clone)]
struct Bytes(Arc<Vec<u8>>);
impl AsRef<[u8]> for Bytes{fn as_ref(&self)->&[u8]{self.0.as_slice()}}
#[derive(Clone)]
enum Clip{Pcm{samples:Arc<Vec<f32>>,channels:u16,rate:u32},Encoded(Bytes)}
impl Clip{fn bytes(&self)->usize{match self{Self::Pcm{samples,..}=>samples.capacity()*4,Self::Encoded(b)=>b.0.capacity()}}}
struct Pcm{samples:Arc<Vec<f32>>,pos:usize,channels:u16,rate:u32}
impl Iterator for Pcm{
    type Item=f32;
    fn next(&mut self)->Option<f32>{let v=*self.samples.get(self.pos)?;self.pos+=1;Some(v)}
    fn size_hint(&self)->(usize,Option<usize>){let n=self.samples.len()-self.pos;(n,Some(n))}
}
impl Source for Pcm{
    fn current_span_len(&self)->Option<usize>{Some(self.samples.len()-self.pos)}
    fn channels(&self)->u16{self.channels}
    fn sample_rate(&self)->u32{self.rate}
    fn total_duration(&self)->Option<Duration>{Some(Duration::from_secs_f64(self.samples.len() as f64/(f64::from(self.channels)*f64::from(self.rate))))}
}
enum Load{Ready(Clip),Skipped,Cancelled}
fn cache_clip(path:&str,budget:usize,keep_going:&impl Fn()->bool)->Load{
    if budget<4{return Load::Skipped}
    let Ok(file)=open_local(path,100)else{return Load::Skipped};
    let Ok(mut decoder)=Decoder::try_from(file)else{return Load::Skipped};
    let channels=decoder.channels();let rate=decoder.sample_rate();
    if channels==0||rate==0{return Load::Skipped}
    // Short clips use PCM for immediate playback. Longer clips favour encoded data.
    let max=(budget/4).min((channels as usize).saturating_mul(rate as usize).saturating_mul(12));
    let mut samples=Vec::<f32>::new();
    let mut complete=false;
    loop{
        if samples.len()%4096==0&&!keep_going(){return Load::Cancelled}
        if decoder.channels()!=channels||decoder.sample_rate()!=rate{break}
        let Some(v)=decoder.next()else{complete=true;break};
        if samples.len()==max{break}
        if samples.len()==samples.capacity(){
            let extra=(max-samples.len()).min(16384);
            if samples.try_reserve_exact(extra).is_err()||samples.capacity()>budget/4{break}
        }
        samples.push(v);
    }
    if complete&&!samples.is_empty(){return Load::Ready(Clip::Pcm{samples:Arc::new(samples),channels,rate})}
    drop(samples);drop(decoder);
    if !keep_going(){return Load::Cancelled}
    let Ok(mut f)=open_local(path,100)else{return Load::Skipped};
    let Ok(meta)=f.metadata()else{return Load::Skipped};
    let len=meta.len() as usize;
    if len==0||len>budget{return Load::Skipped}
    let mut bytes=Vec::new();
    if bytes.try_reserve_exact(len).is_err()||bytes.capacity()>budget{return Load::Skipped}
    // Bounded read even if the file changes during preload.
    let mut left=len;
    while left>0{
        if !keep_going(){return Load::Cancelled}
        let count=left.min(16384);let old=bytes.len();bytes.resize(old+count,0);
        if f.read_exact(&mut bytes[old..]).is_err(){return Load::Skipped}
        left-=count;
    }
    let mut tail=[0u8;1];if !matches!(f.read(&mut tail),Ok(0)){return Load::Skipped}
    Load::Ready(Clip::Encoded(Bytes(Arc::new(bytes))))
}
// Drop Sink before stream; both are owned by the existing host-action thread.
struct Playing{sink:Sink,key:String}
#[derive(Default)]
pub struct Player{
    playing:Option<Playing>,stream:Option<OutputStream>,epoch:Option<u64>,page:u8,limit:usize,
    desired:Vec<String>,pending:VecDeque<String>,cache:BTreeMap<String,Clip>,grace:Option<Instant>,enabled:bool,
}
impl Player{
    pub fn active(&self)->bool{self.playing.is_some()||self.grace.is_some()}
    pub fn pending(&self)->bool{!self.pending.is_empty()}
    pub fn stats(&self)->Stats{Stats{page:self.page,bytes:self.usage(),limit:self.limit,cached:self.cache.keys().filter(|k|self.desired.contains(k)).count(),total:self.desired.len(),warm:self.stream.is_some()}}
    fn usage(&self)->usize{self.cache.values().map(Clip::bytes).sum()}
    fn prune(&mut self){
        let playing=self.playing.as_ref().map(|p|p.key.as_str());
        let desired=&self.desired;let enabled=self.enabled;
        self.cache.retain(|key,_|playing==Some(key.as_str())||(enabled&&desired.contains(key)));
    }
    pub fn reset(&mut self){self.stop();self.stream=None;self.cache.clear();self.pending.clear();self.desired.clear();self.epoch=None;self.page=0;self.grace=None;self.enabled=false;}
    pub fn configure(&mut self,epoch:Option<u64>,page:u8,limit:usize,enabled:bool,paths:Vec<String>){
        if epoch!=self.epoch{self.reset();self.epoch=epoch;}
        let old_limit=self.limit;self.limit=limit;
        if epoch.is_none(){return}
        if self.page==page&&self.desired==paths&&self.enabled==enabled&&old_limit==limit{return}
        self.page=page;self.desired=paths;self.enabled=enabled;
        self.prune();
        if self.usage()>limit {self.stop();self.cache.clear();}
        self.pending.clear();
        if self.enabled{self.pending.extend(self.desired.iter().filter(|p|!self.cache.contains_key(*p)).cloned());}
        if self.desired.is_empty(){
            if self.playing.is_none()&&self.stream.is_some(){self.grace=Some(Instant::now()+GRACE)}
        }else{
            self.grace=None;
            let _=self.warm();
        }
    }
    pub fn preload_one(&mut self,valid:impl Fn()->bool){
        let Some(key)=self.pending.pop_front()else{return};
        match cache_clip(&key,self.limit.saturating_sub(self.usage()),&valid){
            Load::Ready(clip)=>{if valid(){self.cache.insert(key,clip);}else{self.pending.push_front(key);}},
            Load::Cancelled=>self.pending.push_front(key),
            Load::Skipped=>{},
        }
    }
    pub fn reap(&mut self){
        if self.playing.as_ref().is_some_and(|p|p.sink.empty()){self.stop();}
        if self.desired.is_empty()&&self.playing.is_none()&&self.stream.is_some(){
            let end=*self.grace.get_or_insert_with(||Instant::now()+GRACE);
            if Instant::now()>=end{self.stream=None;self.grace=None;self.cache.clear();}
        }
    }
    pub fn stop(&mut self){if let Some(p)=self.playing.take(){p.sink.stop();drop(p);}self.prune();}
    fn warm(&mut self)->Result<()>{
        if self.stream.is_none(){
            let mut stream=OutputStreamBuilder::open_default_stream().map_err(|e|format!("Audio output unavailable: {e}"))?;
            stream.log_on_drop(false);self.stream=Some(stream);
        }Ok(())
    }
    pub fn play(&mut self,value:&str,volume:u8,valid:impl Fn()->bool)->Result<()>{
        if !valid(){return Err("Sound cancelled".into())}
        actions::sound_ok(value,volume)?;
        self.stop();self.warm()?;
        let sink=Sink::connect_new(self.stream.as_ref().unwrap().mixer());sink.set_volume(f32::from(volume)/100.0);
        if !valid(){return Err("Sound cancelled".into())}
        match self.cache.get(value){
            Some(Clip::Pcm{samples,channels,rate})=>sink.append(Pcm{samples:samples.clone(),pos:0,channels:*channels,rate:*rate}),
            Some(Clip::Encoded(b))=>{
                let decoder=Decoder::new(Cursor::new(b.clone())).map_err(|e|format!("Cannot decode cached sound: {e}"))?;
                if !valid(){return Err("Sound cancelled".into())}
                sink.append(decoder.take_duration(MAX_DURATION));
            },
            None=>{
                let file=open_local(value,volume)?;
                let decoder=Decoder::try_from(file).map_err(|e|format!("Cannot decode sound: {e}"))?;
                if !valid(){return Err("Sound cancelled".into())}
                sink.append(decoder.take_duration(MAX_DURATION));
            }
        }
        self.grace=None;self.playing=Some(Playing{sink,key:value.into()});Ok(())
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn cache_budget_and_reuse(){
        let mut p=Player::default();
        p.epoch=Some(1);p.page=1;p.enabled=true;p.limit=10*MIB;
        p.desired=vec!["a".into(),"b".into()];
        p.cache.insert("a".into(),Clip::Encoded(Bytes(Arc::new(vec![0;100]))));
        p.cache.insert("b".into(),Clip::Pcm{samples:Arc::new(vec![0.0;50]),channels:1,rate:48000});
        assert_eq!(p.usage(),300);assert_eq!(p.stats().cached,2);
        p.desired=vec!["b".into(),"c".into()];p.prune();assert_eq!(p.usage(),200);
        assert_eq!(p.stats().cached,1);p.enabled=false;p.prune();assert_eq!(p.usage(),0);
        p.reset();assert!(!p.active()&&!p.pending());
    }
    #[test]fn pcm_source_uses_shared_samples(){
        let samples=Arc::new(vec![0.2,-0.2]);
        let mut source=Pcm{samples:samples.clone(),pos:0,channels:1,rate:48000};
        assert_eq!(source.next(),Some(0.2));assert_eq!(source.next(),Some(-0.2));assert_eq!(source.next(),None);
        assert_eq!(samples.len(),2);
    }
    #[test]fn header_checks(){
        assert!(looks_like_audio(b"RIFF\0\0\0\0WAVE",44,true));
        assert!(looks_like_audio(b"ID3\0\0\0\0\0\0\0\0\0",200,false));
        assert!(!looks_like_audio(b"<html>error!",200,false));
        assert!(!looks_like_audio(b"RIFF\0\0\0\0AVI ",44,true));
        assert!(!looks_like_audio(b"ID3\0",12,false));
    }
}
