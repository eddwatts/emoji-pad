use serde::Deserialize;
use std::{fs::OpenOptions,io::{self,Read,Write},os::windows::io::AsRawHandle,thread,time::{Duration,Instant},ffi::c_void,sync::atomic::{AtomicBool,Ordering}};
const PIPE:&str=r"\\.\pipe\EmojiPad.Sensors.v1";
#[link(name="kernel32")]
extern "system" { fn PeekNamedPipe(h:*mut c_void,buffer:*mut c_void,size:u32,read:*mut u32,available:*mut u32,left:*mut u32)->i32; }
#[derive(Deserialize)] struct Envelope {sensors:Vec<Reading>}
#[derive(Deserialize)] struct Reading {
    #[serde(rename="type")] kind:String, name:String, hw:String, value:f64,
    #[serde(rename="hwName",default)] hw_name:Option<String>,
}
#[derive(Default)] pub struct Monitor {pub values:[Option<f64>;6],pub cpu:String,pub gpu:String}
fn valid(x:f64,max:f64)->Option<f64>{(x.is_finite()&&x>=0.0&&x<=max).then_some(x)}
fn pct(u:Option<f64>,t:Option<f64>)->Option<f64>{let (u,t)=(u?,t?);if t>0.0&&u<=t{valid(u*100.0/t,100.0)}else{None}}
fn parse(bytes:&[u8])->io::Result<Monitor>{
    let e:Envelope=serde_json::from_slice(bytes).map_err(io::Error::other)?;
    let mut m=Monitor::default();
    let (mut ram_u,mut ram_t,mut ram_a,mut gpu_u,mut gpu_t)=(None,None,None,None,None);
    for r in e.sensors {
        let hw=r.hw.to_ascii_lowercase();
        let name=r.name.to_ascii_lowercase();
        let kind=r.kind.to_ascii_lowercase();
        if hw=="/cpu/0" {
            if let Some(s)=r.hw_name.filter(|s|!s.is_empty()){m.cpu=s;}
            match (kind.as_str(),name.as_str()){
                ("temperature","cpu package")=>m.values[0]=valid(r.value,200.0),
                ("load","cpu total")=>m.values[1]=valid(r.value,100.0),
                _=>{}
            }
        } else if hw=="/gpu/0" {
            if let Some(s)=r.hw_name.filter(|s|!s.is_empty()){m.gpu=s;}
            match (kind.as_str(),name.as_str()){
                ("temperature","gpu core")=>m.values[2]=valid(r.value,200.0),
                ("load","gpu core")=>m.values[3]=valid(r.value,100.0),
                ("data","gpu memory used")=>gpu_u=valid(r.value,65536.0),
                ("data","gpu memory total")=>gpu_t=valid(r.value,65536.0),
                _=>{}
            }
        } else if hw=="/ram" && kind=="data" {
            match name.as_str() {"memory used"=>ram_u=valid(r.value,65536.0),"memory total"=>ram_t=valid(r.value,65536.0),"memory available"=>ram_a=valid(r.value,65536.0),_=>{}}
        }
    }
    let ram_t=ram_t.or_else(||Some(ram_u?+ram_a?));
    m.values[4]=pct(ram_u,ram_t); m.values[5]=pct(gpu_u,gpu_t);
    Ok(m)
}
fn check_stop(stop:&AtomicBool)->io::Result<()>{
    if stop.load(Ordering::Acquire){Err(io::Error::new(io::ErrorKind::Interrupted,"Studio closing"))}else{Ok(())}
}
pub fn read(stop:&AtomicBool)->io::Result<Monitor>{
    check_stop(stop)?;
    let mut f=OpenOptions::new().read(true).write(true).open(PIPE)?;
    check_stop(stop)?;
    f.write_all(b"GET\n")?;
    let deadline=Instant::now()+Duration::from_secs(4);
    let mut data=Vec::new();let mut buf=[0u8;4096];
    loop {
        check_stop(stop)?;
        if Instant::now()>=deadline{return Err(io::Error::new(io::ErrorKind::TimedOut,"Service response timed out"))}
        let mut n=0u32;
        if unsafe{PeekNamedPipe(f.as_raw_handle(),std::ptr::null_mut(),0,std::ptr::null_mut(),&mut n,std::ptr::null_mut())}==0{
            return Err(io::Error::last_os_error());
        }
        if n==0 {thread::sleep(Duration::from_millis(30));continue;}
        check_stop(stop)?;
        let len=(n as usize).min(buf.len()); let n=f.read(&mut buf[..len])?;
        if n==0{return Err(io::Error::new(io::ErrorKind::UnexpectedEof,"Service disconnected"))}
        data.extend_from_slice(&buf[..n]);
        if data.len()>65536{return Err(io::Error::other("Service response too large"))}
        if let Some(end)=data.iter().position(|&c|c==b'\n'){ return parse(&data[..end]); }
    }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test]fn already_closing_never_opens_pipe(){
        let stop=AtomicBool::new(true);
        assert!(matches!(read(&stop),Err(e) if e.kind()==io::ErrorKind::Interrupted));
    }
    #[test]fn snapshot(){
        let m=parse(br#"{"sensors":[{"type":"temperature","name":"cpu package","hw":"/cpu/0","value":54.5,"hwName":"Ryzen"},{"type":"load","name":"gpu core","hw":"/gpu/0","value":45.0},{"type":"data","name":"memory used","hw":"/ram","value":8.0},{"type":"data","name":"memory total","hw":"/ram","value":32.0}]}"#).unwrap();
        assert_eq!(m.values,[Some(54.5),None,None,Some(45.),Some(25.),None]);assert_eq!(m.cpu,"Ryzen");
    }
    #[test]fn missing(){assert_eq!(parse(br#"{"sensors":[]}"#).unwrap().values,[None;6]);assert!(parse(b"bad").is_err());assert_eq!(pct(Some(12.),Some(8.)),None);}
}
