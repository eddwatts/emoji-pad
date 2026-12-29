// One worker per verified device session. No COM handles while disabled or unchanged.
use crate::{cdc,live_publish,decks::{self,Bundle,Asset,Rules,Result},hid::Candidate,engine::Link};
use base64::{Engine as _,engine::general_purpose::STANDARD};
use sha2::{Digest,Sha256};
use std::{collections::BTreeSet,ffi::c_void,mem,path::Path, sync::{Arc,Mutex,atomic::{AtomicBool,AtomicU8,Ordering}},thread::{self,JoinHandle},time::{Duration,Instant,SystemTime}};
type H=*mut c_void;
#[repr(C)]struct Process{size:u32,usage:u32,pid:u32,heap:usize,module:u32,threads:u32,parent:u32,priority:i32,flags:u32,exe:[u16;260]}
#[link(name="kernel32")]extern "system"{
    fn CreateToolhelp32Snapshot(flags:u32,pid:u32)->H;
    fn Process32FirstW(h:H,p:*mut Process)->i32;
    fn Process32NextW(h:H,p:*mut Process)->i32;
    fn CloseHandle(h:H)->i32;
    fn GetLastError()->u32;
}
struct Handle(H);
impl Drop for Handle{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
pub(crate) fn running_processes()->Result<Vec<(u32,String)>>{
    let h=unsafe{CreateToolhelp32Snapshot(2,0)};
    if h.is_null()||h as isize == -1{return Err("Process snapshot unavailable".into())}
    let h=Handle(h);let mut p:Process=unsafe{mem::zeroed()};p.size=mem::size_of::<Process>() as u32;
    if unsafe{Process32FirstW(h.0,&mut p)}==0{return Err("Cannot enumerate applications".into())}
    let mut result=Vec::new();
    loop {
        let end=p.exe.iter().position(|&x|x==0).unwrap_or(p.exe.len());
        result.push((p.pid,String::from_utf16_lossy(&p.exe[..end]).to_ascii_lowercase()));
        if unsafe{Process32NextW(h.0,&mut p)}==0{if unsafe{GetLastError()}!=18{return Err("Incomplete process snapshot".into())}break}
    }Ok(result)
}
pub(crate) fn running()->Result<BTreeSet<String>>{
    Ok(running_processes()?.into_iter().map(|(_,n)|n).collect())
}
pub(crate) fn rom_safe_service(pid:u32)->bool{
    #[link(name="kernel32")]extern "system"{
        fn OpenProcess(access:u32,inherit:i32,pid:u32)->H;
        fn GetProcessTimes(h:H,created:*mut u64,exit:*mut u64,kernel:*mut u64,user:*mut u64)->i32;
    }
    let h=unsafe{OpenProcess(0x1000,0,pid)};
    if h.is_null(){return false}
    let h=Handle(h);
    let (mut created,mut exit,mut kernel,mut user)=(0u64,0u64,0u64,0u64);
    if unsafe{GetProcessTimes(h.0,&mut created,&mut exit,&mut kernel,&mut user)}==0{return false}
    let expected=format!("{pid}:{created}");
    crate::hid::registry_string(r"SOFTWARE\EmojiPadSensorService\Runtime","NoUnknownComProbe").ok().flatten().as_deref()==Some(expected.as_str())
}
fn index(b:&Bundle,visible:&[u8],selected:u8)->Result<Vec<u8>>{
    if visible.is_empty()||visible.len()>16||!visible.contains(&selected){return Err("Invalid SDIX plan".into())}
    let mut data=b"SDIX".to_vec();data.extend_from_slice(&[2,visible.len() as u8,selected,0]);
    for &id in visible{let p=b.page(id);let nav=STANDARD.decode(&p.nav).map_err(|_|"Invalid navigation icon")?;if nav.len()!=1152{return Err("Invalid icon dimensions".into())}data.extend_from_slice(&[id,p.nav_mode]);data.extend_from_slice(&nav);}
    Ok(data)
}
fn hex(b:&[u8])->String{b.iter().map(|x|format!("{x:02x}")).collect::<Vec<_>>().join("")}
fn asset(root:&Path,page:u8,kind:&str,a:&Asset)->Result<Vec<u8>>{
    let bytes=decks::read_limited(&root.join(format!("{page}-{kind}.bin")),a.length as usize)?;
    if bytes.len()!=a.length as usize||cdc::crc32(&bytes)!=a.crc||hex(&Sha256::digest(&bytes))!=a.sha256.to_ascii_lowercase(){return Err(format!("Exported page {page} {kind} checksum mismatch; re-export"))}
    Ok(bytes)
}
fn validate_manifest(data:&[u8],page:u8,image_crc:u32)->Result<bool>{
    let u32_at=|i:usize|u32::from_le_bytes(data[i..i+4].try_into().unwrap());
    if data.len()<48||(&data[..4]!=b"SDP3" && &data[..4]!=b"SDP4")||data[4]!=(if &data[..4]==b"SDP4"{4}else{3})||data[5]>24||data.len()<48+40*data[5] as usize||data[44]!=page||
       u32_at(8)!=(0x70000000|page as u32)||u32_at(12)!=image_crc{return Err("Invalid exported page manifest".into())}
    let mut copy=data.to_vec();copy[40..44].fill(0);if cdc::crc32(&copy)!=u32_at(40){return Err("Incorrect manifest internal CRC".into())}
    let base=48+40*data[5] as usize;let mut offsets=vec![];
    for off in (48..base).step_by(40){
        if data[off+34]&4!=0 {
            let start=u32_at(off+35) as usize;
            if data[4]!=4||start<base||start>=data.len(){return Err("Invalid macro offset".into())}
            offsets.push(start);
        }
    }
    offsets.sort_unstable();
    if offsets.first().copied().unwrap_or(data.len())!=base{return Err("Unexpected macro data".into())}
    let mut v4=false;
    for (i,&start) in offsets.iter().enumerate(){
        let end=offsets.get(i+1).copied().unwrap_or(data.len());
        if end<=start||end-start<24||end-start>16384||(end-start-16)%8!=0||&data[start..start+4]!=b"EMAC"||
           !(1..=4).contains(&data[start+4])||u32_at(start+8) as usize!=end-start||
           cdc::crc32(&data[start+16..end])!=u32_at(start+12){return Err("Invalid embedded EMAC program".into())}
        let version=data[start+4];
        if version<4 && data[start+16..end].chunks_exact(8).any(|step|step[0]==23){return Err("EMAC v4 prompt requires a v4 header".into())}
        v4|=version==4;
    }
    Ok(v4)
}
fn transfer(root:&Path,b:&Bundle,candidate:&Candidate,resident:&[u8],visible:&[u8],selected:u8,active:&impl Fn()->bool)->Result<String>{
    let check=||if active(){Ok(())}else{Err("Deck sync cancelled".to_string())};
    // Preflight all expected files, one at a time, before any writes. Never
    // synthesize or modify a macro manifest from incomplete metadata.
    let idx=index(b,visible,selected)?;let mut requires_v4=false;
    for &id in resident{
        check()?;let p=b.page(id);asset(root,id,"image",&p.image)?;
        requires_v4 |= validate_manifest(&asset(root,id,"manifest",&p.manifest)?,id,p.image.crc)?;
    }
    check()?;let mut c=cdc::Session::open(candidate)?;c.hello(requires_v4)?;
    let mut uploaded=0;let mut skipped=0;let mut bytes=0usize;
    for &id in resident {
        let p=b.page(id);
        for (kind,base,a) in [("image",0x70000000u32,&p.image),("manifest",0x71000000u32,&p.manifest)]{
            check()?;let asset_id=base|id as u32;
            if c.matches(asset_id,a.length,a.crc)?{skipped+=1;continue}
            let data=asset(root,id,kind,a)?;
            c.upload(asset_id,&data,active)?;uploaded+=1;bytes+=data.len();
        }
    }
    check()?;
    if c.matches(0x72000000,idx.len() as u32,cdc::crc32(&idx))?{skipped+=1;}else{c.upload(0x72000000,&idx,active)?;uploaded+=1;bytes+=idx.len();}
    c.release()?;
    Ok(format!("{} visible / {} cached; {uploaded} uploaded, {skipped} unchanged, {bytes} bytes",visible.len(),resident.len()))
}
// Cheap metadata backstop for a lost directory notification. File
// timestamps are NOT used to approve a revision; full reads/hashes are
// always required before a transfer and on the periodic recovery check.
type Stamp=[Option<(u64,SystemTime)>;2];
fn stamp(root:&Path)->Result<Stamp>{
    let mut result=[None;2];
    for (i,name) in ["bundle.json","visibility.json"].iter().enumerate(){
        match std::fs::metadata(root.join(name)){
            Ok(m)=>{result[i]=Some((m.len(),m.modified().map_err(|e|e.to_string())?));}
            Err(e) if i==1&&e.kind()==std::io::ErrorKind::NotFound=>{},
            Err(e)=>return Err(format!("Deck metadata {name}: {e}")),
        }
    }
    Ok(result)
}
pub struct Worker{alive:Arc<AtomicBool>,selected:Arc<AtomicU8>,status:Arc<Mutex<String>>,storage:Arc<Mutex<String>>,history:Arc<Mutex<cdc::HistoryState>>,thread:Option<JoinHandle<()>>}
impl Worker{
    pub fn new(candidate:Candidate,link:Link,enabled:Arc<AtomicBool>,sd_requested:Arc<AtomicBool>,history_requested:Arc<Mutex<Option<cdc::HistoryRequest>>>,maintenance:Arc<AtomicBool>,visible_reporting:bool)->std::io::Result<Self>{
        let alive=Arc::new(AtomicBool::new(true));let selected=Arc::new(AtomicU8::new(0));let status=Arc::new(Mutex::new(if enabled.load(Ordering::Acquire){"Automatic sync — checking approved deck"}else{"Paused — resume automatic sync in tray menu"}.into()));
        let storage=Arc::new(Mutex::new("Waiting for initial SD-card reading".to_string()));
        let history=Arc::new(Mutex::new(cdc::HistoryState::default()));
        let history_status=history.clone();
        // Requests are tied to a verified connection epoch.
        *history_requested.lock().unwrap()=None;
        sd_requested.store(true,Ordering::Release);
        let(a,s,t,sd)=(alive.clone(),selected.clone(),status.clone(),storage.clone());
        let thread=thread::Builder::new().name("EmojiPad CDC deck sync".into()).spawn(move||{
            let report=|v:String|*t.lock().unwrap()=v;
            let mut last:Option<(Vec<u8>,Vec<u8>)>=None;let mut bundle:Option<([u8;32],Bundle)>=None;let mut last_success=String::new();
            let mut next_sd=Instant::now();
            let mut rules_cache:Option<Rules>=None;let mut cached_stamp:Option<Stamp>=None;
            let mut dirty=true;
            let mut refresh_at=Instant::now();
            let mut watch_retry=Instant::now();
            let mut watch:Option<crate::deck_watch::Watch>=None;
            
            while a.load(Ordering::Acquire){
                if watch.is_none()&&Instant::now()>=watch_retry{
                    watch=decks::root().ok().and_then(|r|r.parent().and_then(|p|crate::deck_watch::Watch::new(p).ok()));
                    dirty=true;watch_retry=Instant::now()+Duration::from_secs(30);
                }
                // One automatic reading per verified session, then explicit
                // refresh only. No new thread, idle serial handle or periodic probe.
                // Coalesce repeated clicks, including IPC spam; defer to maintenance
                // and serialize all CDC use against deck publication/update.
                if sd_requested.load(Ordering::Acquire)&&Instant::now()>=next_sd&&!maintenance.load(Ordering::Acquire){
                    let can_read=||a.load(Ordering::Acquire)&&!maintenance.load(Ordering::Acquire)&&
                        crate::engine::interactive_desktop()&&link.approval().is_some_and(|(serial,_)|serial==candidate.serial);
                    if can_read(){
                        match live_publish::Lock::try_acquire(){
                            Ok(Some(_publication))=>{
                                if can_read()&&sd_requested.swap(false,Ordering::AcqRel){
                                    *sd.lock().unwrap()="Reading SD-card capacity…".into();
                                    let reading=cdc::read_storage(&candidate,&can_read);
                                    *sd.lock().unwrap()=match reading{Ok(value)=>value.label(),Err(e)=>format!("SD reading unavailable: {e}")};
                                    next_sd=Instant::now()+Duration::from_secs(5);
                                }
                            },
                            Ok(None)=>{}, // wait for the active publication/transfer
                            Err(e)=>{sd_requested.store(false,Ordering::Release);*sd.lock().unwrap()=format!("SD reading unavailable: {e}");next_sd=Instant::now()+Duration::from_secs(5);},
                        }
                    }
                }
                if !maintenance.load(Ordering::Acquire)&&history_requested.lock().unwrap().is_some(){
                    if let Ok(Some(_publication))=live_publish::Lock::try_acquire(){
                        let request=history_requested.lock().unwrap().clone();
                        if let Some(request)=request{
                            let active=||a.load(Ordering::Acquire)&&!maintenance.load(Ordering::Acquire)&&crate::engine::interactive_desktop()&&
                                link.approval()==Some((request.serial.clone(),request.epoch))&&request.serial==candidate.serial;
                            if active(){
                                let mut result=history_status.lock().unwrap().clone();
                                {let mut status=history_status.lock().unwrap();status.busy=true;status.notice="Reading recording history…".into();}
                                if let Err(e)=cdc::history(&candidate,&request,&mut result,&active,&|percent|{history_status.lock().unwrap().notice=format!("Downloading CSV: {percent}%");}){result.notice=format!("History: {e}");}
                                result.busy=false;*history_status.lock().unwrap()=result;
                            }
                            *history_requested.lock().unwrap()=None;
                        }
                    }
                }
                if maintenance.load(Ordering::Acquire){dirty=true;thread::sleep(Duration::from_millis(250));continue}
                if !enabled.load(Ordering::Acquire){
                    dirty=true;last=None;if !t.lock().unwrap().starts_with("Deck sync:"){report("Paused — resume automatic sync in tray menu".into());}thread::sleep(Duration::from_secs(1));continue
                }
                let result=(||->Result<()>{
                    // Serialize against Studio's staging/commit and visibility writes.
                    // Non-blocking: leave the existing on-device deck and heartbeat alone
                    // until publication has finished.
                    let Some(_publication)=live_publish::Lock::try_acquire()? else {
                        dirty=true;report("Studio publishing — waiting for committed deck".into());return Ok(())
                    };
                    let root=decks::root()?;
                    let observed=stamp(&root)?;
                    if dirty||watch.is_none()||Instant::now()>=refresh_at||bundle.is_none()||rules_cache.is_none()||cached_stamp.as_ref()!=Some(&observed){
                        let raw=decks::read_limited(&root.join("bundle.json"),2*1024*1024)?;
                        let revision=live_publish::hash(&raw);
                        let changed=bundle.as_ref().is_some_and(|(r,_)|*r!=revision);
                        if changed{link.pending_publication();}
                        if bundle.as_ref().is_none_or(|(r,_)|*r!=revision){
                            let b=Bundle::from_bytes(&raw)?;
                            if b.serial!=candidate.serial{
                                // If this worker previously held the matching deck, a
                                // reassociation invalidates its old in-memory binding.
                                // Never revoke another board's approval on first load.
                                if bundle.is_some(){link.invalidate_publication()?;bundle=None;last=None;}
                                return Err("Export serial does not match paired EmojiPad".into())
                            }
                            // On an unexpected live replacement, revoke prior approval once.
                            // A valid Studio receipt binds the exact new bundle AND actions.
                            if changed {
                                let (profile,hash)=crate::actions::load_hashed(&crate::actions::profile_path().map_err(|e|e.to_string())?)?;
                                if profile.serial!=b.serial||hex(&hash)!=b.actions_sha256.to_ascii_lowercase(){return Err("Action profile differs from bundle".into())}
                                let proof=live_publish::receipt_base(&root,&b.serial,hash,revision);
                                if !proof.is_some_and(|base|crate::trust::matches(&b.serial,base)||crate::trust::matches(&b.serial,hash)){
                                    link.invalidate_publication()?;
                                }
                            }
                            bundle=Some((revision,b));last=None;
                        }
                        rules_cache=Some(Rules::load(&root,&bundle.as_ref().unwrap().1)?);
                        cached_stamp=Some(observed);dirty=false;refresh_at=Instant::now()+Duration::from_secs(30);
                    }
                    let (revision,b)=bundle.as_ref().unwrap();let revision=*revision;
                    let rules=rules_cache.as_ref().unwrap();
                    let running=if rules.pages.iter().any(|r|r.visibility=="auto"){running()?}else{BTreeSet::new()};
                    let current=s.load(Ordering::Acquire);
                    let (resident,visible,chosen)=rules.plan(&running,if current==0{b.selected}else{current});
                    if link.approved_digest().is_some()&&link.deck_ready()&&last.as_ref().is_some_and(|v|v.0==resident&&v.1==visible){let needs_status=*t.lock().unwrap()!=last_success;if needs_status{report(last_success.clone())}return Ok(())}
                    if !enabled.load(Ordering::Acquire)||!a.load(Ordering::Acquire){return Ok(())}
                    // Notifications/cache are performance hints, not approval.
                    // Before any transfer or re-arm, re-read the committed bundle
                    // and visibility under the same publication mutex. A missed
                    // notification must never authorise stale assets or bindings.
                    let fresh=decks::read_limited(&root.join("bundle.json"),2*1024*1024)?;
                    if live_publish::hash(&fresh)!=revision||Rules::load(&root,b)?!=*rules{
                        dirty=true;link.pending_publication();
                        return Err("Deck changed while checking sync; validating current publication".into());
                    }
                    let (profile,disk_hash)=crate::actions::load_hashed(&crate::actions::profile_path().map_err(|e|e.to_string())?)?;
                    if profile.serial!=b.serial||hex(&disk_hash)!=b.actions_sha256.to_ascii_lowercase(){return Err("Action profile differs from bundle; review matching files".into())}
                    let epoch=if link.approved_digest()==Some(disk_hash)&&crate::trust::matches(&b.serial,disk_hash){
                        link.begin_sync(&candidate.serial,disk_hash)
                    }else{
                        let base=live_publish::approved_base(&root,&b.serial,disk_hash,revision).ok_or("Approve the exact imported or untrusted profile in tray first")?;
                        link.begin_published_sync(&candidate.serial,profile,disk_hash,base)
                    };
                    let Some(epoch)=epoch else{report("Waiting for host action to finish / ordinary unlocked session or approval".into());return Ok(())};
                    report("Synchronising verified page assets — please wait".into());
                    let active=||a.load(Ordering::Acquire)&&enabled.load(Ordering::Acquire)&&link.sync_active(epoch);
                    let r=transfer(&root,b,&candidate,&resident,&visible,chosen,&active);
                    let success=link.finish_sync(epoch,r.is_ok()&&active());
                    if !success{enabled.store(false,Ordering::Release);let _=live_publish::set_auto_sync(false);return Err(r.err().unwrap_or("Sync interrupted; review before re-enabling".into()))}
                    let msg=r.unwrap();
                    // The physical visible page is authoritative on 10.15B.
                    // A background index sync can choose a deck while the pad
                    // is in emoji/status mode. Do not warm that deck's audio.
                    if visible_reporting{let _=s.compare_exchange(current,chosen,Ordering::AcqRel,Ordering::Acquire);}
                    else{s.store(chosen,Ordering::Release);link.page(chosen);}last=Some((resident,visible));last_success=msg.clone();report(msg);Ok(())
                })();
                let ticks=if let Err(e)=result{report(format!("Deck sync: {e}"));last=None;dirty=true;5}else{0};
                // Keep the existing control tick for approval, SD refresh and
                // Auto application visibility. A publication wakes it early.
                // Wait in <=1s slices only during error backoff for shutdown.
                let wait_until=Instant::now()+Duration::from_secs(2+ticks);
                while a.load(Ordering::Acquire)&&Instant::now()<wait_until{
                    let remaining=wait_until.saturating_duration_since(Instant::now());
                    let delay=remaining.min(Duration::from_secs(if ticks==0{2}else{1}));
                    if let Some(w)=watch.as_mut(){
                        match w.wait(delay){
                            Ok(true)=>{dirty=true;break;}
                            Ok(false)=>{},
                            Err(_)=>{watch=None;dirty=true;watch_retry=Instant::now()+Duration::from_secs(30);break;}
                        }
                    }else{thread::sleep(delay);}
                }
            }
        })?;
        Ok(Self{alive,selected,status,storage,history,thread:Some(thread)})
    }
    pub fn page(&self,id:u8){self.selected.store(id,Ordering::Release)}
    pub fn status(&self)->String{self.status.lock().unwrap().clone()}
    pub fn history(&self)->cdc::HistoryState{self.history.lock().unwrap().clone()}
    pub fn storage(&self)->String{self.storage.lock().unwrap().clone()}
}
impl Drop for Worker{fn drop(&mut self){self.alive.store(false,Ordering::Release);if let Some(t)=self.thread.take(){let _=t.join();}}}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn sdix_v2_vector(){
        let a=Asset{length:480*232*2,crc:0,sha256:"0".repeat(64)};
        let p=|page|decks::Page{page,name:"Deck".into(),visibility:"show".into(),exe:"".into(),nav_mode:2,nav:STANDARD.encode([0x12;1152]),image:a.clone(),manifest:a.clone(),buttons:None};
        let b=Bundle{version:1,serial:"AAAAAAAAAAAA".into(),actions_sha256:"0".repeat(64),selected:1,pages:vec![p(1),p(7)]};
        let v=index(&b,&[1,7],7).unwrap();
        assert_eq!(v.len(),8+2*1154);
        assert_eq!(&v[..10],b"SDIX\x02\x02\x07\0\x01\x02");
        assert_eq!(&v[1162..1164],&[7,2]);
        assert!(index(&b,&[1],7).is_err());
    }
    #[test]fn manifest_crc(){
        let mut v=vec![0;48];v[..4].copy_from_slice(b"SDP3");v[4]=3;v[44]=7;
        v[8..12].copy_from_slice(&0x70000007u32.to_le_bytes());
        v[12..16].copy_from_slice(&123u32.to_le_bytes());
        let crc=cdc::crc32(&v);v[40..44].copy_from_slice(&crc.to_le_bytes());
        assert!(validate_manifest(&v,7,123).is_ok());
        assert!(validate_manifest(&v,1,123).is_err());
        v[20]=3;assert!(validate_manifest(&v,7,123).is_err());
    }
    #[test]fn manifest_v4_preflight(){
        let mut v=vec![0;112];v[..4].copy_from_slice(b"SDP4");v[4]=4;v[5]=1;v[44]=7;
        v[8..12].copy_from_slice(&0x70000007u32.to_le_bytes());v[12..16].copy_from_slice(&123u32.to_le_bytes());
        v[82]=4;v[83..87].copy_from_slice(&88u32.to_le_bytes());
        v[88..92].copy_from_slice(b"EMAC");v[92]=4;v[96..100].copy_from_slice(&24u32.to_le_bytes());v[104]=23;v[108]=1;
        let crc=cdc::crc32(&v[104..112]);v[100..104].copy_from_slice(&crc.to_le_bytes());
        let seal=|v:&mut Vec<u8>|{v[40..44].fill(0);let c=cdc::crc32(v);v[40..44].copy_from_slice(&c.to_le_bytes());};
        seal(&mut v);assert_eq!(validate_manifest(&v,7,123).unwrap(),true);
        v[92]=3;seal(&mut v);assert!(validate_manifest(&v,7,123).is_err());
        v[104]=21;let crc=cdc::crc32(&v[104..112]);v[100..104].copy_from_slice(&crc.to_le_bytes());seal(&mut v);assert_eq!(validate_manifest(&v,7,123).unwrap(),false);
        v[83]=87;seal(&mut v);assert!(validate_manifest(&v,7,123).is_err());
    }
    #[test]fn process_abi(){assert_eq!(mem::size_of::<Process>(),568);}
}
