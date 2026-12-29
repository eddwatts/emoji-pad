#![cfg_attr(not(test), windows_subsystem="windows")]
#[path="../../shared/stats_history.rs"] mod stats_history;
mod model;
#[path="../../shared/decks.rs"] mod decks;
mod deck_view;
mod profile_import;
#[path="../../tray/src/actions.rs"] mod actions;
mod editor;
#[path="../../tray/src/trust.rs"] mod trust;
#[path="../../shared/live_publish.rs"] mod live_publish;
mod macro_compiler;
mod macro_library;
mod macro_blocks;
mod recorder;
mod simulation;
mod render;
mod navigation;
mod telemetry;
mod device_status;
#[path="../../shared/firmware_release.rs"] mod firmware_release;
mod maintenance;
mod maintenance_receipt;
mod app_updates;
mod dialog;
#[path="../../shared/dialog_ipc.rs"] mod dialog_ipc;
#[path="../../shared/display_settings.rs"] mod display_settings;
#[path="../../shared/device_options.rs"] mod device_options;
#[path="../../shared/obs_settings.rs"] mod obs_settings;
#[path="../../shared/audio_settings.rs"] mod audio_settings;
#[path="../../shared/onboarding.rs"] mod onboarding;
use model::{Profile,TileData,BlockData};
use slint::{ComponentHandle,Model,ModelRc,VecModel,Color,Timer,TimerMode};
use std::{cell::RefCell,rc::Rc,sync::{Arc,atomic::{AtomicBool,Ordering},mpsc::{self,SyncSender}},time::{Duration,Instant},ptr,ffi::c_void,os::windows::io::AsRawHandle};
slint::include_modules!();

const SYMBOLS:[&str;6]=["Aa","Ctrl","App","Prt","▶","♫"];
const COLORS:[(u8,u8,u8);6]=[(129,216,201),(145,187,235),(230,188,123),(184,163,233),(226,164,178),(127,201,224)];
fn tile(i:usize,t:&TileData)->Tile {
    let (r,g,b)=COLORS[i];
    Tile{label:t.label.as_str().into(),action:t.action.as_str().into(),symbol:SYMBOLS[i].into(),tint:Color::from_rgb_u8(r,g,b)}
}
fn block(b:&BlockData)->MacroBlock {MacroBlock{kind:b.kind.as_str().into(),detail:b.detail.as_str().into()}}
fn select(ui:&Studio,p:&Profile,i:usize){
    ui.set_selected_tile(i as i32);
    ui.set_selected_label(p.tiles[i].label.as_str().into());
    ui.set_selected_action(p.tiles[i].action.as_str().into());
}
fn dirty(ui:&Studio){ui.set_dirty(true);ui.set_status("Preview changed — save to keep changes.".into());}
fn gauges(m:&telemetry::Monitor)->Vec<Gauge>{
    ["CPU temperature","CPU load","GPU temperature","GPU load","RAM used","VRAM used"].into_iter().enumerate().map(|(i,label)|{
        let temp=i==0||i==2;
        Gauge{label:label.into(), value_text:m.values[i].map(|v|if temp{format!("{v:.1} °C")}else{format!("{v:.1} %")}).unwrap_or_else(||"N/A".into()).into(),fraction:m.values[i].map(|v|(v/100.0).clamp(0.,1.) as f32).unwrap_or(0.),available:m.values[i].is_some()}
    }).collect()
}
fn apply_monitor(ui:&Studio,m:telemetry::Monitor,online:bool,status:&str){
    ui.set_gauges(ModelRc::new(VecModel::from(gauges(&m))));
    ui.set_cpu_name(if m.cpu.is_empty(){"CPU unavailable".into()}else{format!("CPU: {}",m.cpu).into()});
    ui.set_gpu_name(if m.gpu.is_empty(){"GPU unavailable".into()}else{format!("GPU: {}",m.gpu).into()});
    ui.set_sensor_online(online);
    ui.set_monitor_status(status.into());
}
fn request(ui:&Studio,tx:&SyncSender<()>){
    if ui.get_page()!=2||ui.get_monitor_busy(){return;}
    if tx.try_send(()).is_ok(){ui.set_monitor_busy(true);}
}

fn same_choices(model:ModelRc<slint::SharedString>,values:&[String])->bool{
    model.row_count()==values.len()&&model.iter().zip(values).all(|(a,b)|a.as_str()==b.as_str())
}
fn apply_obs_catalogue(ui:&Studio,s:&device_status::Snapshot){
    let mut scenes=(1..=5).map(|i|format!("@scene:{i}")).collect::<Vec<_>>();
    // The reserved positional selectors remain unambiguous. Literal names
    // beginning with @scene: are not usable as literal bindings.
    for name in &s.obs_scenes{if !name.starts_with("@scene:")&&!scenes.contains(name){scenes.push(name.clone());}}
    if !same_choices(ui.get_obs_scenes(),&scenes){ui.set_obs_scenes(ModelRc::new(VecModel::from(scenes.iter().map(|n|slint::SharedString::from(n.as_str())).collect::<Vec<_>>())));}
    if !same_choices(ui.get_obs_inputs(),&s.obs_inputs){ui.set_obs_inputs(ModelRc::new(VecModel::from(s.obs_inputs.iter().map(|n|slint::SharedString::from(n.as_str())).collect::<Vec<_>>())));}
    ui.set_obs_current(if s.obs_current.is_empty(){"—".into()}else{s.obs_current.as_str().into()});
    ui.set_obs_state(if s.obs.is_empty(){"Not connected".into()}else{s.obs.as_str().into()});
}
fn load_connection_settings(ui:&Studio){
    let options=device_options::load();
    ui.set_clicker_enabled(options.clicker);ui.set_standby_enabled(options.standby);
    ui.set_options_notice("".into());
    ui.set_obs_password("".into());ui.set_obs_clear(false);
    match obs_settings::load(){
        Ok(c)=>{ui.set_obs_port(c.port.to_string().into());ui.set_obs_notice(if c.encrypted.is_empty(){"No password saved".into()}else{"Encrypted password saved. Leave blank to keep it.".into()});}
        Err(e)=>{ui.set_obs_port("4455".into());ui.set_obs_notice(format!("{e}. Enter a new password or explicitly clear the old one to replace it.").into());}
    }
}
fn notify_tray(msg:u32)->bool{
    let h=unsafe{FindWindowW(wide(onboarding::CLASS).as_ptr(),ptr::null())};
    !h.is_null()&&unsafe{PostMessageW(h,msg,0,0)}!=0
}
fn update_refresh(ui:&Studio,result:&std::io::Result<device_status::Snapshot>){
    let Ok(s)=result else{
        if ui.get_update_state().as_str()=="active"{
            ui.set_update_detail("Live status temporarily unavailable — do not unplug. Waiting for tray status.".into());
            ui.set_update_percent(-1);
            ui.set_update_label("Waiting for live status".into());
        }
        return;
    };
    if s.update_id==0{
        // A new tray may not know the result of an interrupted maintenance
        // session. Never turn that into a success or silently hide it.
        if ui.get_update_state().as_str()=="active"{
            ui.set_update_state("unknown".into());
            ui.set_update_detail("Tray no longer reports this maintenance session. Check the running firmware and maintenance log before retrying.".into());
            ui.set_update_percent(-1);
        }
        return;
    }
    let id=format!("{}:{}:{}",s.pid,s.process_started,s.update_id);
    ui.set_update_id(id.into());
    ui.set_update_state(s.update_state.as_str().into());
    ui.set_update_step(i32::from(s.update_step));
    ui.set_update_percent(s.update_percent.map_or(-1,i32::from));
    ui.set_update_detail(s.maintenance.as_str().into());
    ui.set_update_label(if let Some(n)=s.update_percent{
        format!("Step 4 of 5 · application write {n}% (verification still required)")
    }else{
        let phase=match s.update_step{
            1=>"Package validation and confirmation",
            2=>"Bootloader detection",
            3=>"Target compatibility checks",
            4=>"Application write and verification",
            _=>"Reset and running firmware verification",
        };
        format!("Step {} of 5 · {phase}",s.update_step)
    }.into());
}
fn bundled_upgrade(s:&device_status::Snapshot)->Option<String>{
    if s.ticket().is_none()||s.update_state=="active"{return None}
    let dir=std::env::current_exe().ok()?.parent()?.join("Firmware");
    firmware_release::bundled_version(&dir,&s.firmware,&s.board)
}
fn offer_firmware(ui:&Studio,s:&device_status::Snapshot)->bool{
    if dialog::busy()||ui.get_record_active()||ui.get_profile_import_busy(){return false}
    let Some(ticket)=s.ticket()else{return false};
    let Some(version)=bundled_upgrade(s)else{return false};
    let (installed,board)=(s.firmware.clone(),s.board.clone());
    let library_note=if ui.get_library_serial().as_str()!=ticket.serial.as_str(){
        "\n\nThis is the physically connected board, not the linked deck library. Firmware maintenance does not link a deck or approve host actions."
    }else{""};
    dialog::show(ui,"Firmware update available",&format!("Your {board} EmojiPad ({}) is running firmware {installed}.

The installer includes firmware {version} for your board. Review the upgrade now or continue using the current firmware. Nothing is written until you confirm the maintenance operation.{library_note}",ticket.serial),&["Later","Review update"],false,move|u,n|{
        if n!=1{return}
        let fresh=device_status::read().ok();
        if !fresh.as_ref().is_some_and(|f|f.ticket().as_ref()==Some(&ticket)&&f.firmware==installed&&f.board==board&&bundled_upgrade(f).as_deref()==Some(version.as_str())){
            u.set_maintenance_notice("Device or bundled release changed; review again from Device link.".into());return
        }
        let h=unsafe{FindWindowW(wide(onboarding::CLASS).as_ptr(),ptr::null())};
        if h.is_null()||unsafe{PostMessageW(h,firmware_release::OPEN_BUNDLED,ticket.epoch as usize,ticket.tray_pid as isize)}==0{
            u.set_maintenance_notice("Could not request bundled update; start the matching tray.".into());
        }
    })
}
fn history_session(t:&onboarding::Ticket)->String{format!("{}:{}:{}",t.serial,t.epoch,t.tray_pid)}
fn history_refresh(ui:&Studio,s:&device_status::Snapshot){
    let session=s.ticket().map_or_else(String::new,|t|history_session(&t));
    let changed=ui.get_history_session().as_str()!=session.as_str();
    ui.set_history_session(session.as_str().into());
    ui.set_history_ready(!session.is_empty()&&s.update_state!="active");
    ui.set_history_busy(s.history_busy);
    let dates:Vec<String>=s.history_days.iter().map(|&d|stats_history::date(d)).collect();
    if changed||!same_choices(ui.get_history_dates(),&dates){
        ui.set_history_dates(ModelRc::new(VecModel::from(dates.iter().map(|s|slint::SharedString::from(s.as_str())).collect::<Vec<_>>())));
        ui.set_history_index(if dates.is_empty(){-1}else{0});
    }
    let retention=if stats_history::valid_retention(s.history_retention){format!("{} day(s)",s.history_retention)}else{"Unknown".into()};
    let retention_changed=ui.get_history_retention().as_str()!=retention.as_str();
    ui.set_history_retention(retention.into());
    if (changed||retention_changed)&&stats_history::valid_retention(s.history_retention){ui.set_retention_index(match s.history_retention{1=>0,30=>2,_=>1});}
    ui.set_history_notice(if session.is_empty(){"Connect a verified EmojiPad.".into()}else if s.history_notice.is_empty(){"Refresh to list daily recordings.".into()}else{s.history_notice.as_str().into()});
}
fn send_history(ui:&Studio,ticket:&onboarding::Ticket,kind:u32,value:u32){
    if device_status::read().ok().and_then(|s|s.ticket()).as_ref()!=Some(ticket){ui.set_history_notice("Device changed; refresh first.".into());return}
    let Some(message)=stats_history::encode(kind,value)else{return};
    let h=unsafe{FindWindowW(wide(onboarding::CLASS).as_ptr(),ptr::null())};
    if h.is_null()||unsafe{PostMessageW(h,stats_history::MESSAGE,ticket.epoch as usize,message as isize)}==0{
        ui.set_history_notice("Could not contact the verified tray.".into());
    }else{ui.set_history_notice("Request queued…".into());}
}
fn history_snapshot(ui:&Studio)->Option<(device_status::Snapshot,onboarding::Ticket)>{
    let s=device_status::read().ok()?;let ticket=s.ticket()?;
    if s.history_busy||s.update_state=="active"||history_session(&ticket)!=ui.get_history_session().as_str(){return None}
    Some((s,ticket))
}
fn device_refresh(ui:&Studio,s:&device_status::Snapshot){
    if ui.get_page()!=4{return;}
    fn display(value:&str)->slint::SharedString{if value.is_empty(){"—".into()}else{value.into()}}
    ui.set_device_pair_ready(s.ticket().is_some_and(|t|t.serial!=ui.get_library_serial().as_str()));
    ui.set_device_state(display(&s.state));
    ui.set_device_serial(display(&s.serial));
    ui.set_device_firmware(if s.board.is_empty(){display(&s.firmware)}else{format!("{} · {}",s.firmware,s.board).into()});
    ui.set_firmware_ready(s.ticket().is_some()&&s.update_state!="active");
    let available=bundled_upgrade(s);
    ui.set_bundled_firmware_ready(available.is_some());
    ui.set_bundled_firmware_label(available.map_or_else(||"No newer bundled firmware".into(),|v|format!("Bundled update: {v}").into()));
    ui.set_prompt_v4_ready(s.supports_prompt_v4(ui.get_library_serial().as_str()));
    ui.set_sd_ready(s.ticket().is_some()&&!s.storage.is_empty());
    ui.set_sd_storage(if s.ticket().is_none(){"Not connected".into()}else if s.storage.is_empty(){"Waiting for storage diagnostics".into()}else{s.storage.as_str().into()});
    ui.set_firmware_maintenance(if s.maintenance.is_empty(){"No firmware maintenance this session".into()}else{s.maintenance.as_str().into()});
    ui.set_device_build(display(&s.build));
    ui.set_device_boot_count(display(&s.boot_count));
    ui.set_device_emoji(display(&s.emoji));
    ui.set_device_buttons(display(&s.buttons));
    ui.set_device_pages(display(&s.pages));
    ui.set_device_invalid(display(&s.invalid));
    ui.set_device_connections(display(&s.connections));
    ui.set_device_last(display(&s.last));
    ui.set_action_state(display(&s.actions));
    apply_obs_catalogue(ui,s);
    ui.set_deck_sync(display(&s.deck_sync));
    ui.set_display_state(display(&s.display));
    ui.set_action_result(format!("Completed: {}   Stopped: {}   Dropped: {}  •  {}",display(&s.action_completed),display(&s.action_failed),display(&s.action_dropped),display(&s.action_last)).into());
}

type H=*mut c_void;
#[link(name="kernel32")]
extern "system"{fn GetModuleHandleW(name:*const u16)->H;fn CreateMutexW(attrs:H,owner:i32,name:*const u16)->H;fn GetLastError()->u32;fn CloseHandle(h:H)->i32;fn CancelSynchronousIo(thread:H)->i32;}
#[link(name="user32")]
extern "system"{fn LoadImageW(instance:H,name:*const u16,kind:u32,cx:i32,cy:i32,flags:u32)->H;fn GetSystemMetrics(index:i32)->i32;fn SendMessageW(hwnd:H,msg:u32,w:usize,l:isize)->isize;fn PostMessageW(hwnd:H,msg:u32,w:usize,l:isize)->i32;fn FindWindowW(class:*const u16,title:*const u16)->H;fn IsIconic(h:H)->i32;fn IsZoomed(h:H)->i32;fn GetWindowRect(h:H,r:*mut Rect)->i32;fn MonitorFromWindow(h:H,flags:u32)->H;fn GetMonitorInfoW(m:H,i:*mut MonitorInfo)->i32;fn SetWindowPos(h:H,after:H,x:i32,y:i32,w:i32,height:i32,flags:u32)->i32;fn GetWindowThreadProcessId(h:H,pid:*mut u32)->u32;fn ShowWindow(h:H,cmd:i32)->i32;fn SetForegroundWindow(h:H)->i32;fn MessageBoxW(h:H,text:*const u16,title:*const u16,flags:u32)->i32;}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
fn studio_hwnd()->H{unsafe{FindWindowW(ptr::null(),wide("EmojiPad Studio").as_ptr())}}
#[repr(C)]#[derive(Clone,Copy,Default)]
struct Rect{left:i32,top:i32,right:i32,bottom:i32}
#[repr(C)]struct MonitorInfo{size:u32,monitor:Rect,work:Rect,flags:u32}
fn covers_work(r:Rect,w:Rect)->bool{
    // Win32 maximised borders extend a few pixels outside the work area.
    // Accept that, not a normal-sized window merely marked SW_MAXIMIZE.
    r.left<=w.left+16&&r.top<=w.top+16&&r.right>=w.right-16&&r.bottom>=w.bottom-16
}
fn window_work(hwnd:H)->Option<(Rect,Rect)>{
    unsafe{
        let m=MonitorFromWindow(hwnd,2);
        let mut i=MonitorInfo{size:std::mem::size_of::<MonitorInfo>() as u32,monitor:Rect::default(),work:Rect::default(),flags:0};
        let mut r=Rect::default();
        if m.is_null()||GetMonitorInfoW(m,&mut i)==0||GetWindowRect(hwnd,&mut r)==0{return None}
        Some((r,i.work))
    }
}
// The Winit backend can create/show its HWND after the component exists.
// Only maximise our own top-level window, never another Studio process.
fn maximize_startup(ui:&Studio){
    if ui.window().is_fullscreen(){return}
    let hwnd=studio_hwnd();
    if hwnd.is_null(){ui.window().set_maximized(true);return}
    let mut pid=0u32;
    unsafe{
        if GetWindowThreadProcessId(hwnd,&mut pid)==0||pid!=std::process::id(){return}
        // Explorer reads the PE icon; WM_SETICON supplies the actual Slint
        // HWND icon for the taskbar/title bar. LR_SHARED stays valid for the
        // process lifetime and must not be destroyed.
        let module=GetModuleHandleW(ptr::null());
        if !module.is_null(){
            for (kind,cx,cy) in [(1usize,11,12),(0usize,49,50)]{
                let icon=LoadImageW(module,101usize as *const u16,1,GetSystemMetrics(cx),GetSystemMetrics(cy),0x8000);
                if !icon.is_null(){SendMessageW(hwnd,0x0080,kind,icon as isize);}
            }
        }
        if IsIconic(hwnd)!=0{return}
    }
    if unsafe{IsZoomed(hwnd)}==0{ui.window().set_maximized(true);}
    unsafe{if IsZoomed(hwnd)==0{ShowWindow(hwnd,3);}}
}
// One late geometry check after Winit has processed its initial layout.
// Do not force a user-restored or minimised window back to maximised.
fn verify_startup_geometry(ui:&Studio){
    if ui.window().is_fullscreen(){return}
    let hwnd=studio_hwnd();let mut pid=0;
    if hwnd.is_null()||unsafe{GetWindowThreadProcessId(hwnd,&mut pid)}==0||pid!=std::process::id(){return}
    unsafe{
        if IsIconic(hwnd)!=0||IsZoomed(hwnd)==0{return}
        if let Some((actual,work))=window_work(hwnd){
            if !covers_work(actual,work){
                // Clear the stale maximised state and let Windows calculate
                // monitor/DPI-aware geometry once with the new layout limits.
                ShowWindow(hwnd,9);ShowWindow(hwnd,3);
                if let Some((after,area))=window_work(hwnd){
                    if !covers_work(after,area){
                        // Last resort: size to the measured work area, never
                        // the whole desktop or another monitor's rectangle.
                        SetWindowPos(hwnd,ptr::null_mut(),area.left,area.top,area.right-area.left,area.bottom-area.top,0x0004|0x0010);
                    }
                }
            }
        }
    }
}
#[cfg(test)]mod window_tests{
    use super::*;
    #[test]fn rejects_false_maximised_geometry(){
        let w=Rect{left:-1920,top:0,right:0,bottom:1040};
        assert!(!covers_work(Rect{left:-1920,top:0,right:-700,bottom:870},w));
        assert!(covers_work(Rect{left:-1928,top:-8,right:8,bottom:1048},w));
        assert_eq!(std::mem::size_of::<MonitorInfo>(),40);
    }
}
struct Mutex(H);
impl Drop for Mutex{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
fn stop_worker(worker:std::thread::JoinHandle<()>){
    // A synchronous named-pipe operation could otherwise outlive the window.
    // Cancel only this process's own read-only monitor thread. Do not stop
    // the sensor service, tray, other processes, or close a borrowed handle.
    let deadline=Instant::now()+Duration::from_millis(1200);
    while !worker.is_finished() && Instant::now()<deadline{
        unsafe{CancelSynchronousIo(worker.as_raw_handle());}
        std::thread::sleep(Duration::from_millis(20));
    }
    if worker.is_finished(){let _=worker.join();}
    // If the OS refuses cancellation, never join indefinitely. The handle is
    // dropped and process exit proceeds normally; no forced process kill.
}
fn run()->Result<(),Box<dyn std::error::Error>>{
    let h=unsafe{CreateMutexW(ptr::null_mut(),0,wide(r"Local\EmojiPadRustStudioPreview_v01").as_ptr())};
    let err=unsafe{GetLastError()};
    if h.is_null(){return Err(std::io::Error::from_raw_os_error(err as i32).into())}
    let _mutex=Mutex(h);
    if err==183{
        let w=studio_hwnd();
        if !w.is_null(){unsafe{ShowWindow(w,if IsIconic(w)!=0{9}else{5});SetForegroundWindow(w);}}
        else {return Err("Studio is starting or closing. Please retry shortly.".into())}
        return Ok(());
    }
    let ui=Studio::new()?;
    dialog::install(&ui);
    ui.set_app_version(app_updates::VERSION.into());
    ui.set_release_source(app_updates::repository().unwrap_or("Not configured").into());
    ui.set_app_update_notice(if app_updates::repository().is_some(){"Check for the latest stable desktop release."}else{"Set EMOJIPAD_RELEASE_REPO before building Studio to enable the release check."}.into());
    {let w=ui.as_weak();ui.on_check_app_updates(move||{if let Some(u)=w.upgrade(){
        if u.get_app_update_busy()||dialog::busy(){return}
        u.set_app_update_busy(true);u.set_app_update_available(false);
        u.set_app_update_notice("Checking for updates…".into());
        let target=w.clone();
        if std::thread::Builder::new().name("release-check".into()).spawn(move||{
            let result=app_updates::check();
            let _=target.upgrade_in_event_loop(move|u|{
                u.set_app_update_busy(false);
                match result{
                    Ok(r)=>{u.set_app_update_notice(r.text.into());u.set_app_update_available(r.open);}
                    Err(e)=>{u.set_app_update_notice(e.into());}
                }
            });
        }).is_err(){u.set_app_update_busy(false);u.set_app_update_notice("Could not start the update check.".into());}
    }});}
    {let w=ui.as_weak();ui.on_open_app_release(move||{if let Some(u)=w.upgrade(){
        if !u.get_app_update_available()||dialog::busy(){return}
        if let Err(e)=app_updates::open_releases(){u.set_app_update_notice(e.into());}
    }});}

    {let w=ui.as_weak();ui.on_refresh_sd(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        if !device_status::read().ok().is_some_and(|s|s.ticket().is_some()&&!s.storage.is_empty()){u.set_sd_storage("Connect one verified EmojiPad first.".into());return}
        let h=unsafe{FindWindowW(wide(onboarding::CLASS).as_ptr(),ptr::null())};
        if h.is_null()||unsafe{PostMessageW(h,0x8052,0,0)}==0{u.set_sd_storage("Could not request SD reading.".into());}
    }});}
    {let w=ui.as_weak();ui.on_history_refresh(move||{if let Some(u)=w.upgrade(){if !dialog::busy(){if let Some((_,t))=history_snapshot(&u){send_history(&u,&t,0,0);}}}});}
    {let w=ui.as_weak();ui.on_history_download(move|date|{if let Some(u)=w.upgrade(){if !dialog::busy(){if let Some((s,t))=history_snapshot(&u){
        if let Some(day)=s.history_days.iter().copied().find(|&d|stats_history::date(d)==date.as_str()){send_history(&u,&t,1,day);}
    }}}});}
    {let w=ui.as_weak();ui.on_history_apply(move|index|{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let Some((s,t))=history_snapshot(&u)else{return};
        let days=match index{0=>1,1=>7,2=>30,_=>return};
        if !stats_history::valid_retention(s.history_retention)||days==s.history_retention{return}
        if days<s.history_retention{
            dialog::confirm(&u,"Reduce SD history?","Older daily CSV files will be permanently removed after the next valid UTC time anchor. Download important recordings first.","Apply retention",true,move|u|send_history(u,&t,2,days));
        }else{send_history(&u,&t,2,days);}
    }});}
    {let w=ui.as_weak();ui.on_history_baseline(move|clear|{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let Some((_,t))=history_snapshot(&u)else{return};
        dialog::confirm(&u,if clear{"Clear cable baseline?"}else{"Calibrate cable baseline?"},if clear{"Restore the default 15 C difference threshold."}else{"Save the current A/B difference. Both cable sensors must be live and healthy."},"Confirm",false,move|u|send_history(u,&t,if clear{4}else{3},0));
    }});}
    {let w=ui.as_weak();ui.on_history_folder(move||{if let Some(u)=w.upgrade(){if let Err(e)=maintenance::open_history_folder(){u.set_history_notice(e.into());}}});}
    // First-time setup is intentionally separate from normal firmware update.
    {let w=ui.as_weak();ui.on_provision_device(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let h=unsafe{FindWindowW(wide(onboarding::CLASS).as_ptr(),ptr::null())};
        if h.is_null()||unsafe{PostMessageW(h,0x8054,0,0)}==0{u.set_maintenance_notice("Start the EmojiPad Tray first.".into());}
        else{u.set_maintenance_notice("Follow the setup instructions in Studio.".into());}
    }});}
    // Maintenance is available even when the deck editor could not load.
    {let w=ui.as_weak();ui.on_recover_firmware(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let h=unsafe{FindWindowW(wide(onboarding::CLASS).as_ptr(),ptr::null())};
        if h.is_null()||unsafe{PostMessageW(h,0x8053,0,0)}==0{u.set_maintenance_notice("Start the EmojiPad Tray and enter ROM mode manually first.".into());}
        else{u.set_maintenance_notice("Review the recovery instructions in Studio.".into());}
    }});}
    {let w=ui.as_weak();ui.on_backup_decks(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        if u.get_profile_import_busy()||u.get_record_active(){u.set_maintenance_notice("Finish import or recording first.".into());return}
        u.set_maintenance_notice(match maintenance::create_backup(){
            Ok(p)=>format!("Committed decks backed up: {}",p.display()),
            Err(e)=>format!("Backup unavailable: {e}"),
        }.into());
    }});}
    {let w=ui.as_weak();ui.on_restore_decks(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        if u.get_profile_import_busy()||u.get_record_active(){u.set_maintenance_notice("Finish import or recording first.".into());return}
        if unsafe{!FindWindowW(wide(onboarding::CLASS).as_ptr(),ptr::null()).is_null()}{u.set_maintenance_notice("Exit EmojiPad Tray first. Leave the sensor service running.".into());return}
        let Some(path)=deck_view::browse("backup")else{return};
        match maintenance::prepare_restore(std::path::Path::new(&path)){
            Ok(review)=>{
                let text=review.message.clone();
                dialog::show(&u,"Restore deck backup?",&text,&["Cancel","Restore backup"],true,move|u,n|{
                    if n!=1{u.set_maintenance_notice("Restore cancelled; no files changed.".into());return}
                    match review.commit(){
                        Ok(p)=>{
                            u.set_deck_loaded(false);
                            dialog::show(u,"Backup restored",&format!("Previous files: {}.\n\nStudio will close now. Start Studio first to review the restored deck, then start the tray; approve host actions and resume sync only after review.",p.display()),&["Close Studio"],false,|_,_|{let _=slint::quit_event_loop();});
                        },
                        Err(e)=>u.set_maintenance_notice(format!("Restore stopped: {e}").into()),
                    }
                });
            },
            Err(e)=>u.set_maintenance_notice(format!("Restore stopped: {e}").into()),
        }
    }});}
    {let w=ui.as_weak();ui.on_collect_diagnostics(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}u.set_diagnostic_text(maintenance::report().into());}});}
    {let w=ui.as_weak();ui.on_save_diagnostics(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let Some(path)=deck_view::browse("diagnostic-export")else{return};
        u.set_maintenance_notice(match maintenance::save_report(std::path::Path::new(&path),u.get_diagnostic_text().as_str()){Ok(())=>format!("Diagnostic report saved: {path}"),Err(e)=>format!("Report not saved: {e}")}.into());
    }});}
    {let w=ui.as_weak();ui.on_open_maintenance_folder(move|logs|{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        if let Err(e)=maintenance::open_folder(logs){u.set_maintenance_notice(e.into());}
    }});}
    ui.set_audio_limit(format!("{} MiB",audio_settings::load()).into());
    {let w=ui.as_weak();ui.on_open_bundled_firmware(move||{if let Some(u)=w.upgrade(){
        if let Ok(s)=device_status::read(){offer_firmware(&u,&s);}
    }});}
    {let w=ui.as_weak();ui.on_open_firmware(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        if !device_status::read().ok().is_some_and(|s|s.ticket().is_some()){u.set_firmware_maintenance("Connect a verified EmojiPad first.".into());return}
        let h=unsafe{FindWindowW(wide(onboarding::CLASS).as_ptr(),ptr::null())};
        if h.is_null()||unsafe{PostMessageW(h,0x8050,0,0)}==0{u.set_firmware_maintenance("Could not open tray maintenance. Start EmojiPad Tray.".into());}
    }});}
    {let w=ui.as_weak();ui.on_save_audio_limit(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let label=u.get_audio_limit();let Some(limit)=label.as_str().strip_suffix(" MiB").and_then(|v|v.parse::<usize>().ok())else{return};
        let message=match audio_settings::save(limit){
            Ok(())=>{let h=unsafe{FindWindowW(wide(onboarding::CLASS).as_ptr(),ptr::null())};if !h.is_null()&&unsafe{PostMessageW(h,audio_settings::RELOAD,0,0)}!=0{"Cache limit saved; tray notified.".into()}else{"Cache limit saved for next tray startup.".into()}},
            Err(e)=>format!("Unable to save cache limit: {e}"),
        };u.set_audio_notice(message.into());
    }});}

    load_connection_settings(&ui);
    {let w=ui.as_weak();ui.on_save_device_options(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let options=device_options::Options{clicker:u.get_clicker_enabled(),standby:u.get_standby_enabled()};
        let msg=match device_options::save(options){
            Ok(())=>if notify_tray(device_options::RELOAD){"Saved — tray notified; changes apply at the next heartbeat".into()}else{"Saved for next tray startup".into()},
            Err(e)=>format!("Could not save: {e}"),
        };u.set_options_notice(msg.into());
    }});}
    {let w=ui.as_weak();ui.on_save_obs(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let Ok(port)=u.get_obs_port().trim().parse::<u16>()else{u.set_obs_notice("Enter a port from 1 to 65535".into());return};
        let mut password=u.get_obs_password().as_bytes().to_vec();
        let clear=u.get_obs_clear();
        let result=if clear&&!password.is_empty(){Err("Clear password or enter a replacement, not both".into())}else{obs_settings::save(port,&password,clear)};
        use zeroize::Zeroize;password.zeroize();u.set_obs_password("".into());
        let msg=match result{
            Ok(())=>{u.set_obs_clear(false);if notify_tray(obs_settings::RELOAD){"Saved — native OBS connection will retry if an approved deck needs OBS".into()}else{"Saved for next tray startup".into()}},
            Err(e)=>format!("Could not save OBS settings: {e}"),
        };u.set_obs_notice(msg.into());
    }});}
    ui.set_display_mode(display_settings::load().label().into());
    {let w=ui.as_weak();ui.on_save_display(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let Some(mode)=display_settings::Mode::from_label(u.get_display_mode().as_str())else{return};
        let message=match display_settings::save(mode){
            Ok(())=>{
                let h=unsafe{FindWindowW(wide(onboarding::CLASS).as_ptr(),ptr::null())};
                if !h.is_null()&&unsafe{PostMessageW(h,display_settings::RELOAD,0,0)}!=0{
                    "Display preference saved; tray notified.".to_owned()
                }else{"Display preference saved for the next tray startup.".to_owned()}
            },
            Err(e)=>format!("Could not save display preference: {e}"),
        };
        u.set_display_notice(message.into());
    }});}
    {let w=ui.as_weak();ui.on_toggle_fullscreen(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let full=!u.window().is_fullscreen();u.window().set_fullscreen(full);u.set_fullscreen_active(full);
    }});}
    let path=model::path()?;
    let (initial,initial_status)=match model::load(&path){
        Ok(p)=>(p,"Saved preview loaded.".to_string()),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(Profile::default(),"Sample deck — no installed data is changed.".into()),
        Err(e)=>(Profile::default(),format!("Could not load preview: {e}. Sample loaded.")),
    };
    let p=Rc::new(RefCell::new(initial));
    let tiles=Rc::new(VecModel::from(p.borrow().tiles.iter().enumerate().map(|(i,t)|tile(i,t)).collect::<Vec<_>>()));
    let blocks=Rc::new(VecModel::from(p.borrow().blocks.iter().map(block).collect::<Vec<_>>()));
    ui.set_tiles(ModelRc::from(tiles.clone()));
    ui.set_blocks(ModelRc::from(blocks.clone()));
    select(&ui,&p.borrow(),0);
    ui.set_profile_name(p.borrow().name.as_str().into());
    ui.set_status(initial_status.into());
    apply_monitor(&ui,telemetry::Monitor::default(),false,"Open Monitor to request a reading");
    macro_blocks::install(&ui);
    recorder::install(&ui);
    simulation::install(&ui);
    deck_view::install(&ui);

    {let (w,p)=(ui.as_weak(),p.clone());ui.on_select_tile(move|i|{if let Some(u)=w.upgrade(){if dialog::busy(){return}let p=p.borrow();if i>=0&&(i as usize)<p.tiles.len(){select(&u,&p,i as usize);}}});}
    {let (w,p,t)=(ui.as_weak(),p.clone(),tiles.clone());ui.on_edit_label(move|v|{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let i=u.get_selected_tile() as usize;let value:String=v.chars().take(80).collect();let mut p=p.borrow_mut();
        if let Some(d)=p.tiles.get_mut(i){if value!=d.label{d.label=value.clone();t.set_row_data(i,tile(i,d));dirty(&u);}if v.as_str()!=value{u.set_selected_label(value.into());}}
    }});}
    {let (w,p,t)=(ui.as_weak(),p.clone(),tiles.clone());ui.on_edit_action(move|v|{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let i=u.get_selected_tile() as usize;let mut p=p.borrow_mut();if model::ACTIONS.contains(&v.as_str()){
            if let Some(d)=p.tiles.get_mut(i){if v.as_str()!=d.action{d.action=v.to_string();u.set_selected_action(v);t.set_row_data(i,tile(i,d));dirty(&u);}}
        }
    }});}
    {let (w,p)=(ui.as_weak(),p.clone());ui.on_edit_profile(move|v|{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let value:String=v.chars().take(80).collect();let mut p=p.borrow_mut();if p.name!=value{p.name=value.clone();dirty(&u);}if v.as_str()!=value{u.set_profile_name(value.into());}
    }});}
    {let (w,p,path)=(ui.as_weak(),p.clone(),path.clone());ui.on_save_profile(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        match model::save(&path,&p.borrow()){Ok(())=>{u.set_dirty(false);u.set_status(format!("Saved to {}",path.display()).into());},Err(e)=>u.set_status(format!("Save failed: {e}").into())}
    }});}
    {let (w,p,t,b)=(ui.as_weak(),p.clone(),tiles.clone(),blocks.clone());ui.on_reset_profile(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let mut p=p.borrow_mut();*p=Profile::default();t.set_vec(p.tiles.iter().enumerate().map(|(i,t)|tile(i,t)).collect::<Vec<_>>());b.set_vec(p.blocks.iter().map(block).collect::<Vec<_>>());select(&u,&p,0);u.set_profile_name(p.name.as_str().into());dirty(&u);
    }});}
    {let (w,p,b)=(ui.as_weak(),p.clone(),blocks.clone());ui.on_add_block(move|kind,detail|{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let mut p=p.borrow_mut();if p.blocks.len()<model::LIMIT&&model::KINDS.contains(&kind.as_str()){let d=BlockData{kind:kind.to_string(),detail:detail.chars().take(160).collect()};b.push(block(&d));p.blocks.push(d);dirty(&u);}
    }});}
    {let (w,p,b)=(ui.as_weak(),p.clone(),blocks.clone());ui.on_remove_block(move|i|{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let mut p=p.borrow_mut();if i>=0&&(i as usize)<p.blocks.len(){p.blocks.remove(i as usize);b.remove(i as usize);dirty(&u);}
    }});}
    {let (w,p,b)=(ui.as_weak(),p.clone(),blocks.clone());ui.on_move_block(move|i,j|{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let mut p=p.borrow_mut();if p.move_block(i,j){b.set_vec(p.blocks.iter().map(block).collect::<Vec<_>>());dirty(&u);}
    }});}
    {let (w,p,b)=(ui.as_weak(),p.clone(),blocks.clone());ui.on_update_block(move|i,v|{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let mut p=p.borrow_mut();if let Some(d)=p.blocks.get_mut(i as usize){let value:String=v.chars().take(160).collect();if d.detail!=value{d.detail=value;b.set_row_data(i as usize,block(d));dirty(&u);}}
    }});}

    // Sleeping worker, bounded to one outstanding request. It never accesses USB or the UI thread.
    let (tx,rx)=mpsc::sync_channel::<()>(1);
    let closing=Arc::new(AtomicBool::new(false));
    let (w,stop)=(ui.as_weak(),closing.clone());
    let worker=std::thread::Builder::new().name("read-only-monitor".into()).spawn(move||{
        while rx.recv().is_ok(){
            if stop.load(Ordering::Acquire){break}
            let result=telemetry::read(&stop);
            if stop.load(Ordering::Acquire){break}
            let stop_for_ui=stop.clone();
            if w.upgrade_in_event_loop(move|u|{
                if stop_for_ui.load(Ordering::Acquire){return}
                u.set_monitor_busy(false);
                if u.get_page()!=2{return;}
                match result {
                    Ok(m)=>{let status=if m.values.iter().any(Option::is_some){"Sensor service responding"}else{"Sensor service responding — no readings yet"};apply_monitor(&u,m,true,status);}
                    Err(e)=>apply_monitor(&u,telemetry::Monitor::default(),false,&format!("Read unavailable: {e}")),
                }
            }).is_err(){break;}
        }
    })?;
    let timer=Rc::new(Timer::default());
    {let (w,timer,tx)=(ui.as_weak(),timer.clone(),tx.clone());ui.on_navigate(move|page|{
        if let Some(u)=w.upgrade(){
            if u.get_profile_import_busy()||dialog::busy(){return}
            u.set_page(page.clamp(0,6)); timer.stop();
            if page==2{
                request(&u,&tx);let(w,tx)=(w.clone(),tx.clone());
                timer.start(TimerMode::Repeated,Duration::from_secs(2),move||{if let Some(u)=w.upgrade(){request(&u,&tx);}});
            }else if page==3{
                load_connection_settings(&u);
                u.set_display_mode(display_settings::load().label().into());u.set_display_notice("".into());u.set_audio_limit(format!("{} MiB",audio_settings::load()).into());u.set_audio_notice("".into());
            }else if page==6{
                let status=device_status::read().unwrap_or_default();history_refresh(&u,&status);
            }else if page==4{
                let result=device_status::read();
                update_refresh(&u,&result);
                let status=result.unwrap_or_else(|e|device_status::Snapshot{state:format!("Status unavailable: {e}"),..Default::default()});
                device_refresh(&u,&status);
            }
        }
    });}
    {let (w,tx)=(ui.as_weak(),tx.clone());ui.on_refresh_monitor(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}request(&u,&tx);}});}
    // While Studio is visible, reuse the existing snapshot timer for offers,
    // Device link and global maintenance feedback. No extra resident worker.
    update_refresh(&ui,&device_status::read());
    apply_obs_catalogue(&ui,&device_status::Snapshot::default());
    let offer_timer=Rc::new(Timer::default());
    {let w=ui.as_weak();let offered=RefCell::new(std::collections::HashSet::new());offer_timer.start(TimerMode::Repeated,Duration::from_secs(1),move||{
        if let Some(u)=w.upgrade(){
            let result=device_status::read();
            update_refresh(&u,&result);
            let status=result.unwrap_or_else(|e|device_status::Snapshot{state:format!("Status unavailable: {e}"),..Default::default()});
            if u.get_page()==4{device_refresh(&u,&status);}
            if u.get_page()==6{history_refresh(&u,&status);}
            if u.get_page()==3{apply_obs_catalogue(&u,&status);}
            dialog::poll(&u);dialog::result(&u);
            if u.get_deck_loaded()&&!dialog::busy(){u.invoke_check_onboarding();}
            // Firmware belongs to the verified physical board, not to the open deck library.
            // Offer even if no library is loaded or the library belongs to another board.
            if !dialog::busy()&&status.firmware_offer_ready(){
                if let Some(v)=bundled_upgrade(&status){
                    let key=(status.serial.clone(),v);
                    if !offered.borrow().contains(&key)&&offer_firmware(&u,&status){offered.borrow_mut().insert(key);}
                }
            }
            if u.get_deck_loaded(){
                if u.get_page()==0{
                    let usage=format!("{:.2} / {:.0} MiB",status.audio_bytes as f64/1048576.0,status.audio_limit as f64/1048576.0);
                    let line=if status.state!="Connected — verified heartbeat active"||status.audio_limit==0{"Audio cache: waiting for connected EmojiPad Tray".into()}
                    else if i32::from(status.audio_page)!=u.get_deck_page_number(){format!("Not active on pad · shared cache {usage}")}
                    else{format!("{} · {}/{} sounds cached · {usage}",if status.audio_warm{"Output ready"}else{"Output idle"},status.audio_cached,status.audio_total)};
                    u.set_deck_cache_status(line.into());
                    if u.get_button_action().as_str()=="plugin"&&u.get_button_plugin().as_str()=="obs"{apply_obs_catalogue(&u,&status);}
                }
            }
        }
    });}
    let (w,stop,close_timer,close_offer)=(ui.as_weak(),closing.clone(),timer.clone(),offer_timer.clone());
    ui.window().on_close_requested(move||{
        if let Some(u)=w.upgrade(){
            if dialog::busy(){dialog::answer(&u,0);return slint::CloseRequestResponse::KeepWindowShown;}
            if u.get_profile_import_busy(){u.invoke_cancel_profile_import();return slint::CloseRequestResponse::KeepWindowShown;}
            if u.get_record_active() { u.invoke_record_stop(); }
            let macro_dirty=u.get_button_macro_xml()!=u.get_macro_baseline_xml() || !u.get_record_preview().is_empty();
            if !u.get_deck_loaded()&&u.get_dirty(){
                dialog::show(&u,"Close Studio?","Save your sample edits before closing?",&["Cancel","Save and close","Discard and close"],true,|u,n|{
                    if n==1{u.invoke_save_profile();if u.get_dirty(){return}}
                    if n!=0{let _=slint::quit_event_loop();}
                });
                return slint::CloseRequestResponse::KeepWindowShown;
            }
            if u.get_deck_dirty()||u.get_dirty()||macro_dirty||u.invoke_has_unsaved_deck(){
                dialog::confirm(&u,"Close Studio?","Unsaved or unpublished changes will be discarded. Save or publish your edits before closing if you want to keep them.","Discard and close",true,|_|{let _=slint::quit_event_loop();});
                return slint::CloseRequestResponse::KeepWindowShown;
            }
        }
        // Only after the user accepts closing: stop polling and late UI callbacks.
        recorder::shutdown();
        close_timer.stop();close_offer.stop();
        stop.store(true,Ordering::Release);
        let _=slint::quit_event_loop();slint::CloseRequestResponse::HideWindow
    });
    // Show first: the earlier pre-show maximisation could be overwritten
    // when Winit created the actual native window. Check again once on the
    // event loop, preserving the normal Windows title bar and taskbar.
    let result=ui.show().and_then(|()|{
        maximize_startup(&ui);
        let w=ui.as_weak();
        Timer::single_shot(Duration::from_millis(50),move||{
            if let Some(u)=w.upgrade(){maximize_startup(&u);}
        });
        let w=ui.as_weak();
        Timer::single_shot(Duration::from_millis(350),move||{
            if let Some(u)=w.upgrade(){verify_startup_geometry(&u);}
        });
        slint::run_event_loop()
    });
    let hidden=ui.hide();
    recorder::shutdown();
    // Also run cleanup if the event loop returned an error. The worker only reads
    // telemetry, so no publishing, macro execution or service state is interrupted.
    timer.stop();offer_timer.stop();
    closing.store(true,Ordering::Release);
    // Wake the sleeping worker without waiting. If the channel is full,
    // its queued request will wake it and observe the closing flag instead.
    let _=tx.try_send(());
    drop(tx);
    stop_worker(worker);
    drop(ui);
    drop(timer);
    result?;
    hidden?;
    Ok(())
}
fn main(){if let Err(e)=run(){unsafe{MessageBoxW(ptr::null_mut(),wide(&format!("Could not open Studio: {e}")).as_ptr(),wide("EmojiPad Studio").as_ptr(),0x10);}std::process::exit(1);}}
