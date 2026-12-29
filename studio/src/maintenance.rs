// Native Studio-only maintenance. No persistent worker, new dependency, or
// collection of user input. Backups contain the committed deck and profile;
// source media references are deliberately left as references.
use crate::{decks::{self,Bundle,Result},editor::{self,Draft,TrayLock},actions,live_publish,trust};
use std::{fs,io::Write,path::{Path,PathBuf},os::windows::fs::MetadataExt,time::{SystemTime,UNIX_EPOCH}};
const BACKUP_PROFILE:&str="previous-actions.json";
fn tag()->Result<String>{Ok(SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos().to_string())}
pub fn data_dir()->Result<PathBuf>{Ok(decks::root()?.parent().ok_or("Data directory unavailable")?.to_path_buf())}
fn ordinary_dir(p:&Path)->Result<()>{
    let m=fs::symlink_metadata(p).map_err(|e|format!("{}: {e}",p.display()))?;
    if !m.is_dir()||m.file_attributes()&0x400!=0{return Err("Expected an ordinary, non-reparse directory".into())}Ok(())
}
fn exists(p:&Path)->Result<bool>{match fs::symlink_metadata(p){Ok(_)=>Ok(true),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(false),Err(e)=>Err(e.to_string())}}
fn read(p:&Path,max:usize)->Result<Vec<u8>>{
    let m=fs::symlink_metadata(p).map_err(|e|format!("{}: {e}",p.display()))?;
    if !m.is_file()||m.file_attributes()&0x400!=0||m.len()>max as u64{return Err(format!("Not a bounded regular file: {}",p.display()))}
    decks::read_limited(p,max)
}
fn write(p:&Path,bytes:&[u8])->Result<()>{
    let mut f=fs::OpenOptions::new().write(true).create_new(true).open(p).map_err(|e|format!("{}: {e}",p.display()))?;
    f.write_all(bytes).and_then(|_|f.sync_all()).map_err(|e|e.to_string())
}
fn copy(src:&Path,dst:&Path,max:usize)->Result<()>{write(dst,&read(src,max)?)}
fn preview_ok(b:&[u8])->bool{
    b.len()>=33&&&b[..8]==b"\x89PNG\r\n\x1a\n"&&&b[12..16]==b"IHDR"&&b[16..20]==480u32.to_be_bytes()&&b[20..24]==232u32.to_be_bytes()
}
// The stage is a new directory we own. Copy only the protocol's canonical
// filenames, not arbitrary paths, scripts, receipts or remembered approval.
fn copy_snapshot(source:&Path,profile:&Path,stage:&Path)->Result<Draft>{
    ordinary_dir(source)?;ordinary_dir(stage)?;
    let bundle_bytes=read(&source.join("bundle.json"),2*1024*1024)?;
    let bundle=Bundle::from_bytes(&bundle_bytes)?;
    write(&stage.join("bundle.json"),&bundle_bytes)?;
    copy(&source.join("legacy-library.json"),&stage.join("legacy-library.json"),16*1024*1024)?;
    let visibility=source.join("visibility.json");
    if exists(&visibility)?{copy(&visibility,&stage.join("visibility.json"),65536)?}
    for page in &bundle.pages{
        let id=page.page;
        for (kind,max) in [("image",page.image.length as usize),("manifest",page.manifest.length as usize)]{
            let name=format!("{id}-{kind}.bin");copy(&source.join(&name),&stage.join(&name),max)?;
        }
        let name=format!("{id}-preview.png");let png=read(&source.join(&name),4*1024*1024)?;
        if !preview_ok(&png){return Err(format!("Page {id} preview has invalid PNG header/size"))}
        let decoded=image::load_from_memory_with_format(&png,image::ImageFormat::Png).map_err(|e|format!("Page {id} preview: {e}"))?;
        if decoded.width()!=480||decoded.height()!=232{return Err("Preview geometry mismatch".into())}
        write(&stage.join(name),&png)?;
    }
    copy(profile,&stage.join(BACKUP_PROFILE),2*1024*1024)?;
    let draft=Draft::open_with_profile(stage.to_path_buf(),&stage.join(BACKUP_PROFILE))?;
    draft.validate()?;Ok(draft)
}
pub fn create_backup()->Result<PathBuf>{
    let _tray=TrayLock::acquire()?;
    let _lock=live_publish::Lock::acquire()?;
    let root=decks::root()?;let parent=data_dir()?;ordinary_dir(&parent)?;
    let nonce=tag()?;
    let stage=parent.join(format!("deck-v5-backup-{nonce}.tmp"));
    let dest=parent.join(format!("deck-v5-{nonce}.bak"));
    fs::create_dir(&stage).map_err(|e|e.to_string())?;
    let result=(||{
        copy_snapshot(&root,&actions::profile_path().map_err(|e|e.to_string())?,&stage)?;
        editor::move_new(&stage,&dest)?;Ok(dest)
    })();
    if result.is_err(){let _=fs::remove_dir_all(&stage);}
    result
}
// Validate a backup entirely in an isolated stage before changing settings or
// the live library. The startup mutex excludes the Rust tray during restore,
// and the normal publication mutex excludes a concurrent publisher.
pub struct RestoreReview{
    pub message:String,
    // Keep the originally validated stage and both exclusion locks through
    // review; cancel drops the stage without modifying live data.
    root:PathBuf,profile:PathBuf,stage:PathBuf,backup:PathBuf,failed:PathBuf,
    nonce:String,had_root:bool,had_profile:bool,old_profile:Option<Vec<u8>>,
    _lock:live_publish::Lock,_tray:TrayLock,
}
impl Drop for RestoreReview{fn drop(&mut self){if self.stage.exists(){let _=fs::remove_dir_all(&self.stage);}}}
pub fn prepare_restore(bundle_path:&Path)->Result<RestoreReview>{
    let _tray=TrayLock::offline()?;
    let _lock=live_publish::Lock::acquire()?;
    if bundle_path.file_name().and_then(|n|n.to_str())!=Some("bundle.json"){return Err("Select bundle.json inside a deck backup folder".into())}
    let source=bundle_path.parent().ok_or("Backup folder unavailable")?;
    let root=decks::root()?;let parent=data_dir()?;fs::create_dir_all(&parent).map_err(|e|e.to_string())?;ordinary_dir(&parent)?;
    let source=fs::canonicalize(source).map_err(|e|e.to_string())?;
    if exists(&root)?{
        ordinary_dir(&root)?;
        if fs::canonicalize(&root).map_err(|e|e.to_string())?==source{return Err("Choose a backup, not the active deck library".into())}
    }
    let profile=actions::profile_path().map_err(|e|e.to_string())?;
    let nonce=tag()?;
    let stage=parent.join(format!("deck-v5-restore-{nonce}.tmp"));
    let backup=parent.join(format!("deck-v5-{nonce}.bak"));
    let failed=parent.join(format!("deck-v5-{nonce}.failed"));
    let had_root=exists(&root)?;let had_profile=exists(&profile)?;
    let old_profile=if had_profile{Some(read(&profile,2*1024*1024)?)}else{None};
    fs::create_dir(&stage).map_err(|e|e.to_string())?;
    let draft=match copy_snapshot(&source,&source.join(BACKUP_PROFILE),&stage){Ok(d)=>d,Err(e)=>{let _=fs::remove_dir_all(&stage);return Err(e)}};
    let message=format!("Restore {} saved deck(s), {} host binding(s), linked serial {}?\n\nUnsaved edits and drafts will be discarded. Current committed files will be preserved in a local backup. Automatic sync will be paused and remembered host-action approval cleared. Source media remain at their original paths. Studio will close after restore; restart it first, then the tray.",draft.pages.len(),draft.bindings.len(),draft.bundle.serial);
    Ok(RestoreReview{message,root,profile,stage,backup,failed,nonce,had_root,had_profile,old_profile,_lock,_tray})
}
impl RestoreReview{
    pub fn commit(self)->Result<PathBuf>{
        let Self{root,profile,stage,backup,failed,nonce,had_root,had_profile,old_profile,..}=&self;
        let (had_root,had_profile)=(*had_root,*had_profile);
        // Revalidate the staged library immediately before any live change.
        // Both locks are held by this same Studio UI thread.
        Draft::open_with_profile(stage.to_path_buf(),&stage.join(BACKUP_PROFILE))?.validate()?;
        // The marker exists before changing either live file. If power is lost,
        // startup must not recreate an incomplete existing library or sync it.
        editor::ensure_guard(&decks::edit_guard()?)?;
        live_publish::set_auto_sync(false)?;
        trust::forget()?;
        // Preserve even incomplete current data. Retain any existing
        // previous-actions.json instead of overwriting it.
        if had_root{editor::move_new(&root,&backup)?;}else{fs::create_dir(&backup).map_err(|e|e.to_string())?;}
        if let Some(old)=old_profile{
            let mut target=backup.join(BACKUP_PROFILE);
            if !matches!(fs::symlink_metadata(&target),Err(e) if e.kind()==std::io::ErrorKind::NotFound){target=backup.join(format!("current-actions-{nonce}.json"));}
            if let Err(e)=write(&target,old){
                if had_root{let _=editor::move_new(&backup,&root);}
                return Err(format!("Could not preserve previous actions: {e}; preserved directory: {}",backup.display()))
            }
        }
        if let Err(e)=editor::move_new(&stage,&root){
            if had_root{let _=editor::move_new(&backup,&root);}
            return Err(format!("Could not install deck: {e}. Original backup: {}",backup.display()))
        }
        // Profile is replaced last. It is atomically renamed on the same
        // volume; old profile remains untouched on failure.
        let fresh=root.join(BACKUP_PROFILE);
        let install=if had_profile{editor::atomic_replace(&fresh,&profile)}else{editor::move_new(&fresh,&profile)};
        if let Err(e)=install{
            if editor::move_new(&root,&failed).is_ok()&&had_root{let _=editor::move_new(&backup,&root);}
            return Err(format!("Profile install failed: {e}. Retained original: {}; staged: {}. Keep tray closed and retry restore.",backup.display(),failed.display()))
        }
        Ok(backup.to_path_buf())
    }
}

pub fn report()->String{
    use std::fmt::Write as _;
    let mut out=format!("EmojiPad maintenance report\nStudio {}\n",env!("CARGO_PKG_VERSION"));
    let folder=std::env::current_exe().ok().and_then(|p|p.parent().map(Path::to_path_buf));
    for name in ["EmojiPadStudio.exe","EmojiPadTray.exe","Updater/EmojiPadVerifiedFlash.exe"]{
        let size=folder.as_ref().and_then(|p|fs::metadata(p.join(name)).ok()).map(|m|format!("{} bytes",m.len())).unwrap_or("not found".into());
        let _=writeln!(out,"{name}: {size}");
    }
    let _=writeln!(out,"Auto sync: {}\nDisplay preference: {}\nAudio limit: {} MiB",if live_publish::auto_sync(){"enabled"}else{"paused"},crate::display_settings::load().label(),crate::audio_settings::load());
    match crate::device_status::read(){
        Ok(s)=>{
            // Never export raw event strings, paths, scene names, profile
            // values, sensor data, full USB serial, or raw maintenance logs.
            let _=writeln!(out,"Tray: running\nVerified device: {}\nFirmware: {}\nBoot count: {}\nUptime ms: {}\nConnections: {}\nEmoji events: {}\nButton events: {}\nPage events: {}\nInvalid reports: {}\nHost actions completed: {}\nHost actions failed: {}\nHost actions dropped: {}\nAudio cache: {} bytes / {} bytes\nMaintenance: {} (step {})",
                s.ticket().is_some(),safe_version(&s.firmware),number(&s.boot_count),number(&s.uptime_ms),number(&s.connections),number(&s.emoji),number(&s.buttons),number(&s.pages),number(&s.invalid),number(&s.action_completed),number(&s.action_failed),number(&s.action_dropped),s.audio_bytes,s.audio_limit,if s.update_state.is_empty(){"none"}else{s.update_state.as_str()},s.update_step);
        },
        Err(_)=>{let _=writeln!(out,"Tray status: unavailable");}
    }
    // Read-consistent library/profile under the publication mutex; no assets
    // or settings are altered and no hardware I/O is performed.
    let library=(||->Result<(usize,usize)>{
        let _lock=live_publish::Lock::acquire()?;
        let root=decks::root()?;let b=Bundle::load(&root)?;
        let (p,hash)=actions::load_hashed(&actions::profile_path().map_err(|e|e.to_string())?)?;
        if p.serial!=b.serial||live_publish::hex(hash)!=b.actions_sha256.to_ascii_lowercase(){return Err("Mismatch".into())}
        decks::Rules::load(&root,&b)?;Ok((b.pages.len(),p.bindings.len()))
    })();
    match library{Ok((pages,bindings))=>{let _=writeln!(out,"Committed metadata: matching\nDecks: {pages}\nBindings: {bindings}");},Err(_)=>{let _=writeln!(out,"Committed metadata: unavailable, mismatch or busy");}}
    out.push_str("No input text, macro contents, serial, credentials, paths or OBS names collected.\n");
    out
}
fn number(s:&str)->String{s.parse::<u64>().map(|n|n.to_string()).unwrap_or("unavailable".into())}
fn safe_version(s:&str)->&str{if !s.is_empty()&&s.len()<=8&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'.'||b==b'-'){s}else{"unavailable"}}
pub fn save_report(path:&Path,reviewed:&str)->Result<()>{
    if !reviewed.starts_with("EmojiPad maintenance report\n")||reviewed.len()>65536{return Err("Collect a diagnostic snapshot first".into())}
    write(path,reviewed.as_bytes())
}
pub fn open_folder(logs:bool)->Result<()>{open_named_folder(if logs{Some("firmware-logs")}else{None})}
pub fn open_history_folder()->Result<()>{open_named_folder(Some("stats-history"))}
fn open_named_folder(name:Option<&str>)->Result<()>{
    use std::{os::windows::ffi::OsStrExt,ffi::c_void};
    #[link(name="shell32")]extern "system"{fn ShellExecuteW(h:*mut c_void,verb:*const u16,file:*const u16,params:*const u16,dir:*const u16,show:i32)->isize;}
    let mut p=data_dir()?;if let Some(name)=name{p=p.join(name);}
    fs::create_dir_all(&p).map_err(|e|e.to_string())?;
    ordinary_dir(&p)?;
    let w:Vec<u16>=p.as_os_str().encode_wide().chain(Some(0)).collect();let verb=crate::wide("open");
    if unsafe{ShellExecuteW(crate::studio_hwnd(),verb.as_ptr(),w.as_ptr(),std::ptr::null(),std::ptr::null(),1)}<=32{return Err("Could not open folder".into())}Ok(())
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn report_filters(){assert_eq!(safe_version("10.15B"),"10.15B");assert_eq!(safe_version("C:\\foo"),"unavailable");assert_eq!(number("secret"),"unavailable");}
    #[test]fn snapshot_copies_only_validated_native_files(){
        let tmp=std::env::temp_dir().join(format!("emojipad-maintenance-test-{}-{}",std::process::id(),tag().unwrap()));
        let source=tmp.join("source");let stage=tmp.join("stage");let corrupt=tmp.join("corrupt");
        fs::create_dir_all(&source).unwrap();fs::create_dir(&stage).unwrap();fs::create_dir(&corrupt).unwrap();
        editor::first_run_stage(&source).unwrap();
        let profile=source.join("first-run-actions.pending.json");
        fs::write(source.join(live_publish::RECEIPT),b"do not copy").unwrap();
        fs::write(source.join("arbitrary.exe"),b"do not copy").unwrap();
        let snapshot=copy_snapshot(&source,&profile,&stage).unwrap();
        assert_eq!(snapshot.pages.len(),1);
        assert!(!stage.join(live_publish::RECEIPT).exists());assert!(!stage.join("arbitrary.exe").exists());
        assert!(stage.join(BACKUP_PROFILE).is_file());
        let mut bad=fs::read(source.join("1-image.bin")).unwrap();bad[0]^=1;fs::write(source.join("1-image.bin"),bad).unwrap();
        assert!(copy_snapshot(&source,&profile,&corrupt).is_err());
        fs::remove_dir_all(&tmp).unwrap();
    }
    #[test]fn preview_bounds(){let mut p=vec![0u8;33];p[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");p[12..16].copy_from_slice(b"IHDR");p[16..20].copy_from_slice(&480u32.to_be_bytes());p[20..24].copy_from_slice(&232u32.to_be_bytes());assert!(preview_ok(&p));p[16]=1;assert!(!preview_ok(&p));assert!(!preview_ok(&p[..20]));}
}
