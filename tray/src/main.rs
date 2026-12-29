#![cfg_attr(all(windows,not(test)), windows_subsystem = "windows")]
#[path="../../shared/stats_history.rs"] mod stats_history;
#[cfg(not(windows))]
fn main() { eprintln!("EmojiPad Tray targets Windows."); }

mod protocol;
#[path="../../shared/firmware_release.rs"] mod firmware_release;
#[path="../../shared/decks.rs"] mod decks;
#[cfg(windows)] mod cdc;
#[cfg(windows)] mod deck_sync;
#[cfg(windows)] mod deck_watch;
mod actions;
#[cfg(windows)] mod trust;
#[cfg(windows)] #[path="../../shared/live_publish.rs"] mod live_publish;
#[cfg(windows)] mod obs;
#[cfg(windows)] mod engine;
#[cfg(windows)] mod sound;
#[cfg(windows)] #[path="../../shared/audio_settings.rs"] mod audio_settings;
#[cfg(windows)] #[path="../../shared/display_settings.rs"] mod display_settings;
#[cfg(windows)] #[path="../../shared/device_options.rs"] mod device_options;
#[cfg(windows)] #[path="../../shared/obs_settings.rs"] mod obs_settings;
#[cfg(windows)] mod hid;
#[cfg(windows)] mod device;
#[cfg(windows)] mod updater;
#[cfg(windows)] mod dialog;
#[cfg(windows)] #[path="../../shared/dialog_ipc.rs"] mod dialog_ipc;
#[cfg(windows)] #[path="../../shared/onboarding.rs"] mod onboarding;
#[cfg(windows)]
mod windows {
    use std::{cell::RefCell, ffi::c_void, io, mem, os::windows::ffi::OsStrExt, process::Command, ptr, sync::atomic::{AtomicU32,Ordering},time::{Instant,Duration}};
    type H = *mut c_void;
    type W = usize;
    type L = isize;
    const TRAY_CALLBACK:u32=0x8001; // WM_APP + 1
    const OPEN:usize=100;
    const EXIT:usize=101;
    const DEVICE:usize=102;
    const ARM:usize=103;
    const EMOJI_ONLY:usize=104;
    const CANCEL:usize=105;
    const SYNC:usize=106;
    const DISPLAY_FOLLOW:usize=107;
    const DISPLAY_ALWAYS:usize=108;
    const DISPLAY_ON:usize=109;
    const DISPLAY_OFF:usize=110;
    const FIRMWARE:usize=111;
    const RECOVER:usize=112;
    const PROVISION:usize=113;
    use crate::display_settings::Mode;
    const WINDOW_CLASS:&str="EmojiPadRustPreviewTray_v05";
    const STUDIO_TITLE:&str="EmojiPad Studio";
    const MUTEX:&str=r"Local\EmojiPadRustTrayPreview_v01";
    static TASKBAR_CREATED:AtomicU32=AtomicU32::new(0);
    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
        static PICKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    #[repr(C)]
    #[derive(Clone,Copy,Default)]
    struct Point{x:i32,y:i32}
    #[repr(C)]
    struct Msg{hwnd:H,message:u32,wparam:W,lparam:L,time:u32,pt:Point,private:u32}
    #[repr(C)]
    struct WndClass{style:u32,proc:Option<unsafe extern "system" fn(H,u32,W,L)->L>,cls_extra:i32,wnd_extra:i32,instance:H,icon:H,cursor:H,background:H,menu:*const u16,name:*const u16}
    #[repr(C)]
    #[derive(Clone,Copy,PartialEq,Eq)]
    struct Guid{a:u32,b:u16,c:u16,d:[u8;8]}
    // Per-session monitor state; dim counts as on.
    const SESSION_DISPLAY:Guid=Guid{a:0x2b84c20e,b:0xad23,c:0x4ddf,d:[0x93,0xdb,0x05,0xff,0xbd,0x7e,0xfc,0xa5]};
    #[repr(C)]
    struct NotifyIcon{size:u32,window:H,id:u32,flags:u32,callback:u32,icon:H,tip:[u16;128],state:u32,state_mask:u32,info:[u16;256],timeout_or_version:u32,info_title:[u16;64],info_flags:u32,guid:Guid,balloon_icon:H}
    #[link(name="kernel32")]
    extern "system" {
        fn GetModuleHandleW(name:*const u16)->H;
        fn CreateMutexW(attrs:*const c_void,owner:i32,name:*const u16)->H;
        fn GetLastError()->u32;
        fn CloseHandle(handle:H)->i32;
    }
    #[link(name="user32")]
    extern "system" {
        fn RegisterClassW(class:*const WndClass)->u16;
        fn CreateWindowExW(exstyle:u32,class:*const u16,name:*const u16,style:u32,x:i32,y:i32,w:i32,h:i32,parent:H,menu:H,instance:H,param:H)->H;
        fn DefWindowProcW(hwnd:H,msg:u32,w:W,l:L)->L;
        fn DestroyWindow(hwnd:H)->i32;
        fn PeekMessageW(msg:*mut Msg,window:H,min:u32,max:u32,remove:u32)->i32;
        fn MsgWaitForMultipleObjects(count:u32,handles:*const H,all:i32,ms:u32,wake:u32)->u32;
        fn GetMessageW(msg:*mut Msg,window:H,min:u32,max:u32)->i32;
        fn TranslateMessage(msg:*const Msg)->i32;
        fn DispatchMessageW(msg:*const Msg)->L;
        fn PostQuitMessage(code:i32);
        fn RegisterWindowMessageW(text:*const u16)->u32;
        fn RegisterPowerSettingNotification(recipient:H,guid:*const Guid,flags:u32)->H;
        fn UnregisterPowerSettingNotification(registration:H)->i32;
        fn LoadImageW(instance:H,name:*const u16,kind:u32,cx:i32,cy:i32,flags:u32)->H;
        fn LoadIconW(instance:H,name:*const u16)->H;
        fn DestroyIcon(icon:H)->i32;
        fn CreatePopupMenu()->H;
        fn AppendMenuW(menu:H,flags:u32,id:usize,text:*const u16)->i32;
        fn DestroyMenu(menu:H)->i32;
        fn TrackPopupMenu(menu:H,flags:u32,x:i32,y:i32,reserved:i32,hwnd:H,rect:H)->u32;
        fn GetCursorPos(point:*mut Point)->i32;
        fn SetForegroundWindow(hwnd:H)->i32;
        fn PostMessageW(hwnd:H,msg:u32,w:W,l:L)->i32;
        fn FindWindowW(class:*const u16,title:*const u16)->H;
        fn ShowWindow(hwnd:H,cmd:i32)->i32;
        fn IsIconic(hwnd:H)->i32;
        fn MessageBoxW(hwnd:H,text:*const u16,title:*const u16,flags:u32)->i32;
    }
    #[link(name="wtsapi32")]
    extern "system"{fn WTSRegisterSessionNotification(hwnd:H,flags:u32)->i32;fn WTSUnRegisterSessionNotification(hwnd:H)->i32;}
    #[link(name="shell32")]
    extern "system" {fn Shell_NotifyIconW(message:u32,data:*mut NotifyIcon)->i32;}
    fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
    // The tray has no GUI runtime. While awaiting a Studio choice, process
    // Win32 session/power/device messages (as the old native modal did).
    // No state borrow or publication lock may be held across a choice.
    fn ask_main(hwnd:H,title:&str,body:&str,buttons:&[&str],danger:bool)->usize{
        let old=PICKING.with(|p|p.replace(true));
        struct Restore(bool);impl Drop for Restore{fn drop(&mut self){PICKING.with(|p|p.set(self.0));}}
        let _guard=Restore(old);
        let Ok(ticket)=crate::dialog::begin(title,body,buttons,danger)else{return 0};
        if open_studio().is_err(){return 0}
        let mut msg:Msg=unsafe{mem::zeroed()};
        while Instant::now()<ticket.deadline{
            match ticket.rx.try_recv(){Ok(n)=>return n,Err(std::sync::mpsc::TryRecvError::Disconnected)=>return 0,Err(std::sync::mpsc::TryRecvError::Empty)=>{}}
            if !crate::engine::interactive_desktop(){return 0}
            unsafe{
                // UI-only on-demand wait; no additional resident timer.
                MsgWaitForMultipleObjects(0,ptr::null(),0,250,0x04ff);
                while PeekMessageW(&mut msg,ptr::null_mut(),0,0,1)!=0{
                    if msg.message==0x12{PostQuitMessage(msg.wparam as i32);return 0}
                    TranslateMessage(&msg);DispatchMessageW(&msg);
                }
            }
            if hwnd.is_null(){return 0}
        }0
    }
    fn alert(hwnd:H,s:&str){
        // Startup failure is the only native error fallback: no usable Studio
        // or tray IPC exists yet. Do not elevate or launch a second UI runtime.
        if hwnd.is_null(){unsafe{MessageBoxW(hwnd,wide(s).as_ptr(),wide("EmojiPad startup").as_ptr(),0x10);}return}
        if crate::dialog::busy(){return}
        if open_studio().is_err(){unsafe{MessageBoxW(hwnd,wide(s).as_ptr(),wide("EmojiPad Studio unavailable").as_ptr(),0x10);}return}
        let _=ask_main(hwnd,"EmojiPad",s,&["Close"],true);
    }
    struct Owned(H);
    impl Drop for Owned{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
    struct State{icons:[H;3],owns:[bool;3],last_launch:Option<Instant>,offer:Option<crate::onboarding::Ticket>,device:crate::device::Controller,actions:crate::engine::Engine,session_notifications:bool,session_paused:bool,sleeping:bool,display_mode:Mode,windows_display:Option<bool>,power_registration:H,_notify:Option<crate::hid::Notification>}
    impl Drop for State{fn drop(&mut self){if !self.power_registration.is_null(){unsafe{UnregisterPowerSettingNotification(self.power_registration);}}for i in 0..3{if self.owns[i]{unsafe{DestroyIcon(self.icons[i]);}}}}}
    impl State{
        fn icon(&self)->H{self.icons[if self.device.updating(){1}else{self.device.phase().min(2) as usize}]}
        fn tip(&self)->&str{if self.device.updating(){return "EmojiPad — firmware maintenance"}match self.device.phase(){0=>"EmojiPad — disconnected",1=>"EmojiPad — verifying USB",_=>"EmojiPad — connected"}}
    }
    fn icon_data(hwnd:H,icon:H,tip_text:&str)->NotifyIcon{
        let mut data:NotifyIcon=unsafe{mem::zeroed()};
        data.size=mem::size_of::<NotifyIcon>() as u32;data.window=hwnd;data.id=1;
        data.flags=1|2|4;data.callback=TRAY_CALLBACK;data.icon=icon;
        let tip=wide(tip_text);
        data.tip[..tip.len()].copy_from_slice(&tip);
        data
    }
    fn attach_icon(hwnd:H)->bool{
        STATE.with(|s|{
            let s=s.borrow();
            let Some(state)=s.as_ref() else{return false;};
            let mut data=icon_data(hwnd,state.icon(),state.tip());
            // Legacy callback layout deliberately retained; keyboard context menu
            // is handled via WM_CONTEXTMENU alongside mouse notifications.
            unsafe{Shell_NotifyIconW(0,&mut data)!=0}
        })
    }
    fn refresh_icon(hwnd:H){
        STATE.with(|s|if let Some(state)=s.borrow().as_ref(){
            let mut data=icon_data(hwnd,state.icon(),state.tip());
            unsafe{Shell_NotifyIconW(1,&mut data);}
        });
    }
    fn maintenance_notice(hwnd:H,code:usize){
        let (title,message,kind)=match code{
            1=>("EmojiPad maintenance complete","Running firmware verified. Open Studio for details.",1),
            2=>("EmojiPad maintenance stopped","Open Studio for the result and log before retrying.",2),
            3=>("EmojiPad maintenance cancelled","Open Studio for details.",1),
            _=>return
        };
        STATE.with(|s|if let Some(state)=s.borrow().as_ref(){
            let mut data=icon_data(hwnd,state.icon(),state.tip());
            data.flags=0x10; // NIF_INFO, once per completed request
            let t=wide(title);let m=wide(message);
            data.info_title[..t.len()].copy_from_slice(&t);
            data.info[..m.len()].copy_from_slice(&m);
            data.info_flags=kind|0x10; // NIIF_NOSOUND
            unsafe{Shell_NotifyIconW(1,&mut data);}
        });
    }
    fn remove_icon(hwnd:H){
        STATE.with(|s|if let Some(state)=s.borrow().as_ref(){
            unsafe{Shell_NotifyIconW(2,&mut icon_data(hwnd,state.icon(),state.tip()));}
        });
    }
    fn open_studio()->Result<(),String>{
        // If already open, bring the existing editor forward; never respawn it.
        let existing=unsafe{FindWindowW(ptr::null(),wide(STUDIO_TITLE).as_ptr())};
        if !existing.is_null(){
            unsafe{if IsIconic(existing)!=0{ShowWindow(existing,9);}SetForegroundWindow(existing);}
            return Ok(());
        }
        STATE.with(|s| -> Result<(),String>{
            let mut s=s.borrow_mut();let state=s.as_mut().ok_or("Tray has not initialised")?;
            if state.last_launch.is_some_and(|t|t.elapsed()<Duration::from_secs(1)){return Ok(());}
            let exe=std::env::current_exe().map_err(|e|e.to_string())?;
            let path=exe.parent().ok_or("Cannot locate executable folder")?.join("EmojiPadStudio.exe");
            if !path.is_file(){return Err("EmojiPadStudio.exe is missing. Run Build.ps1 (without -TrayOnly).".into());}
            // Absolute sibling path; no shell, command interpreter, elevation or PATH search.
            // Studio has its own singleton mutex. Drop the process handle immediately.
            drop(Command::new(&path).current_dir(path.parent().unwrap()).spawn().map_err(|e|e.to_string())?);
            state.last_launch=Some(Instant::now());
            Ok(())
        })
    }
    fn show_studio(hwnd:H){if let Err(e)=open_studio(){alert(hwnd,&e);}}
    fn current_ticket(v:&State)->Option<crate::onboarding::Ticket>{
        if v.device.updating()||v.device.phase()!=2||!v.session_notifications||v.session_paused||v.sleeping||!crate::engine::ordinary_user()||!crate::engine::interactive_desktop(){return None}
        let (serial,epoch)=v.actions.link.approval()?;
        crate::onboarding::Ticket::new(&serial,epoch,std::process::id())
    }
    fn offer_onboarding(hwnd:H){
        if PICKING.with(|p|p.get())||crate::dialog::busy(){return}
        let result=(||->Result<(),String>{
            let Some(ticket)=STATE.with(|s|s.borrow().as_ref().and_then(current_ticket)) else{return Ok(())};
            let root=crate::decks::root()?;
            let profile=crate::actions::profile_path().map_err(|e|e.to_string())?;
            // Invitation is diagnostic only, not a publication or approval.
            // Missing bundle + existing profile is treated as incomplete data.
            if !crate::onboarding::needs_offer(&root,&profile,&ticket.serial){return Ok(())}
            // Refresh an unclaimed invitation after a USB reconnect, without
            // reopening a window or recreating the persistent offer marker.
            let pending=STATE.with(|s|{let mut s=s.borrow_mut();let Some(v)=s.as_mut() else{return false};
                if v.offer.as_ref().is_some_and(|t|t.serial==ticket.serial){v.offer=Some(ticket.clone());true}else{false}
            });
            if pending{return Ok(())}
            let Some(marker)=crate::onboarding::reserve(&ticket.serial)? else{return Ok(())};
            STATE.with(|s|if let Some(v)=s.borrow_mut().as_mut(){v.offer=Some(ticket);});
            // A running Studio will claim the offer when its editor is safe
            // to interrupt; don't steal focus during recording or editing.
            let existing=unsafe{FindWindowW(ptr::null(),wide(STUDIO_TITLE).as_ptr())};
            if !existing.is_null(){return Ok(())}
            if let Err(e)=open_studio(){
                STATE.with(|s|if let Some(v)=s.borrow_mut().as_mut(){v.offer=None;});
                let _=std::fs::remove_file(marker);return Err(e)
            }
            Ok(())
        })();
        if let Err(e)=result{alert(hwnd,&format!("Could not open new-device setup: {e}"));}
    }
    fn claim_onboarding(epoch:u64,pid:u32)->isize{
        if PICKING.with(|p|p.get())||crate::dialog::busy(){return 0}
        STATE.with(|s|{
            let mut s=s.borrow_mut();let Some(v)=s.as_mut() else{return 0};
            let Some(ticket)=current_ticket(v) else{return 0};
            if ticket.epoch!=epoch||ticket.tray_pid!=pid||v.offer.as_ref()!=Some(&ticket){return 0}
            v.offer=None;1
        })
    }
    fn approve_onboarding(c:crate::onboarding::Consent)->isize{
        if PICKING.with(|p|p.get())||crate::dialog::busy(){return 0}
        let _publication=match crate::live_publish::Lock::try_acquire(){Ok(Some(lock))=>lock,Ok(None)=>return 3,Err(_)=>return 0};
        let result=(||->Result<bool,String>{
            let root=crate::decks::root()?;
            let raw=crate::decks::read_limited(&root.join("bundle.json"),2*1024*1024)?;
            let bundle=crate::decks::Bundle::from_bytes(&raw)?;
            let (profile,hash)=crate::actions::load_hashed(&crate::actions::profile_path().map_err(|e|e.to_string())?)?;
            if bundle.serial!=c.ticket.serial||profile.serial!=c.ticket.serial||bundle.actions_sha256.to_ascii_lowercase()!=crate::live_publish::hex(hash)||!crate::decks::requires_sync(){return Err("Not a matched native deck/profile".into())}
            crate::decks::Rules::load(&root,&bundle)?;
            STATE.with(|s|{
                let s=s.borrow();let v=s.as_ref().ok_or("Tray closed")?;
                let ticket=current_ticket(v).ok_or("Verified device no longer connected")?;
                if !c.matches(&ticket,hash,crate::live_publish::hash(&raw)){return Err("Device or reviewed files changed".into())}
                v.actions.link.arm(profile,ticket.epoch,Some(hash))?;
                // Consent explicitly includes automatic sync. Host deck buttons
                // remain gated by the native-edited guard until transfer verifies.
                if crate::live_publish::set_auto_sync(true).is_err(){return Ok(false)}
                v.device.set_sync(true);Ok(true)
            })
        })();
        match result{Ok(true)=>1,Ok(false)=>2,Err(_)=>0}
    }
    fn toggle_device(hwnd:H){
        let enabled=STATE.with(|s|s.borrow().as_ref().is_some_and(|v|v.device.enabled()));
        STATE.with(|s|if let Some(v)=s.borrow().as_ref(){v.device.set_enabled(!enabled);});
        refresh_icon(hwnd);
    }
    fn arm_actions(hwnd:H,emoji_only:bool){
        let result=(||->Result<(),String>{
            if !crate::engine::ordinary_user(){return Err("Close the elevated tray and launch it from a normal PowerShell window or Explorer. Host actions require a non-elevated process.".into());}
            let (serial,epoch)=STATE.with(|s|{
                let s=s.borrow();let v=s.as_ref()?;
                if v.device.updating()||v.device.phase()!=2||!v.session_notifications{return None;}
                v.actions.link.approval()
            }).ok_or("Connect the verified EmojiPad first. Windows session notifications must also be available.")?;
            let (p,hash)=if emoji_only{
                (crate::actions::Profile{version:1,serial:serial.clone(),emoji:true,bindings:Vec::new(),cache_disabled_pages:Vec::new()},None)
            }else{
                let path=crate::actions::profile_path().map_err(|e|e.to_string())?;
                { let (p,h)=crate::actions::load_hashed(&path).map_err(|e|format!("{e}\n\nOpen Studio, link your device and review or publish its deck before approving host actions."))?; (p,Some(h)) }
            };
            if !p.serial.eq_ignore_ascii_case(&serial){return Err("The action profile belongs to a different USB serial".into());}
            let prompt=if emoji_only{
                format!("Enable Unicode emoji typing for pad {serial}?\n\nDeck button actions stay disabled. Focus a normal app such as Notepad before pressing an emoji. Disconnecting or cancelling disarms input.")
            }else{
                let path=crate::actions::profile_path().map_err(|e|e.to_string())?;
                format!("Approve {} host button bindings for pad {serial}? Emoji typing: {}.\n\n{}\n\nReview this local profile. Native-edited decks require verified sync before host buttons are enabled. Confirm that the profile belongs to the linked device. Only use trusted configurations. The host executes only verified in-memory bindings. Firmware-local macros are NOT replayed.\n\nApproval is remembered for this USB serial and exact profile. Automatic sync is on by default. Validated Studio publications inherit this approval after verified sync. External edits/imports need review. Advanced > Stop actions / forget approval revokes it.",p.bindings.len(),if p.emoji{"on"}else{"off"},path.display())
            };
            let yes=ask_main(hwnd,"Approve EmojiPad input",&prompt,&["Cancel","Approve input"],false);
            if yes!=1{return Ok(());}
            let _publication=crate::live_publish::Lock::acquire()?;
            if let Some(expected)=hash{
                let (_,actual)=crate::actions::load_hashed(&crate::actions::profile_path().map_err(|e|e.to_string())?)?;
                if expected!=actual{return Err("Profile changed during review; approve again".into())}
            }
            STATE.with(|s|{
                let s=s.borrow();let v=s.as_ref().ok_or("Tray unavailable")?;
                if current_ticket(v).is_none_or(|t|t.serial!=serial||t.epoch!=epoch){return Err("Connection changed; reconnect first".into());}
                v.actions.link.arm(p,epoch,hash)
            })
        })();
        if let Err(e)=result{alert(hwnd,&e);}
    }
    fn cancel_actions(hwnd:H){
        let result=STATE.with(|s|s.borrow().as_ref().map(|v|{v.device.set_sync(false);let approval=v.actions.link.forget();let setting=crate::live_publish::set_auto_sync(false);approval.and(setting)}));
        if let Some(Err(e))=result{alert(hwnd,&e);}
    }
    fn pause_session(hwnd:H,session:Option<bool>,sleep:Option<bool>){
        if session==Some(true)||sleep==Some(true){crate::dialog::cancel();}
        STATE.with(|s|if let Some(v)=s.borrow_mut().as_mut(){
            if let Some(x)=session{v.session_paused=x;}
            if let Some(x)=sleep{v.sleeping=x;}
            v.device.pause(v.sleeping||v.session_paused);
        });
        refresh_icon(hwnd);
    }
    fn stop_actions(){STATE.with(|s|if let Some(v)=s.borrow().as_ref(){v.actions.link.disarm();});}
    fn toggle_sync(hwnd:H){
        let (enabled,syncing)=STATE.with(|s|s.borrow().as_ref().map_or((false,false),|v|(v.device.sync_enabled(),v.actions.link.snapshot().syncing)));
        if syncing{alert(hwnd,"A deck transfer is in progress. Wait for it to finish, or use Stop actions / forget approval to cancel safely.");return;}
        // Hold the same lock as the CDC worker so a pause cannot race the
        // start of a transfer. Never wait for USB I/O on the tray UI thread.
        let _publication=match crate::live_publish::Lock::acquire(){Ok(v)=>v,Err(e)=>{alert(hwnd,&e);return;}};
        if let Err(e)=crate::live_publish::set_auto_sync(!enabled){drop(_publication);alert(hwnd,&e);return;}
        STATE.with(|s|if let Some(v)=s.borrow().as_ref(){v.device.set_sync(!enabled);});
    }
    fn reload_display(){
        let mode=crate::display_settings::load();
        STATE.with(|s|if let Some(v)=s.borrow_mut().as_mut(){
            v.display_mode=mode;v.device.set_display(mode.desired(v.windows_display));
        });
    }
    fn choose_display(hwnd:H,mode:Mode){
        match crate::display_settings::save(mode){Ok(())=>reload_display(),Err(e)=>alert(hwnd,&format!("Could not save display setting: {e}"))}
    }
    fn screen_notification(l:L){
        if l==0{return}
        // POWERBROADCAST_SETTING: GUID at 0, DWORD length at 16, data at 20.
        let p=l as *const u8;
        unsafe{
            if ptr::read_unaligned(p.cast::<Guid>())!=SESSION_DISPLAY||ptr::read_unaligned(p.add(16).cast::<u32>())!=4{return}
            let state=ptr::read_unaligned(p.add(20).cast::<u32>());
            if state>2{return}
            STATE.with(|s|if let Some(v)=s.borrow_mut().as_mut(){
                v.windows_display=Some(state!=0);v.device.set_display(v.display_mode.desired(v.windows_display));
            });
        }
    }
    fn updating()->bool{STATE.with(|s|s.borrow().as_ref().is_some_and(|v|v.device.updating()))}
    #[repr(C)]struct FirmwarePicker{
        size:u32,owner:H,instance:H,filter:*const u16,custom:*mut u16,max_custom:u32,index:u32,file:*mut u16,max_file:u32,title_file:*mut u16,max_title_file:u32,initial:*const u16,title:*const u16,flags:u32,file_offset:u16,extension:u16,default_ext:*const u16,data:isize,hook:H,template:*const u16,reserved:H,reserved2:u32,flags_ex:u32,
    }
    #[link(name="comdlg32")]extern "system"{fn GetOpenFileNameW(p:*mut FirmwarePicker)->i32;}
    fn firmware_picker(hwnd:H)->Option<std::path::PathBuf>{
        use std::os::windows::ffi::OsStringExt;
        let filter=wide("EmojiPad firmware package (*.epfw)\0*.epfw\0");
        let title=wide("Select a trusted locally built JC4827W543C or JC4827W543R firmware package");
        let mut file=vec![0u16;32768];
        let mut p:FirmwarePicker=unsafe{mem::zeroed()};
        let studio=unsafe{FindWindowW(ptr::null(),wide(STUDIO_TITLE).as_ptr())};
        p.size=mem::size_of::<FirmwarePicker>() as u32;p.owner=if studio.is_null(){hwnd}else{studio};p.filter=filter.as_ptr();p.index=1;p.file=file.as_mut_ptr();p.max_file=file.len() as u32;p.title=title.as_ptr();p.flags=0x1000|0x800|8|0x80000;
        if unsafe{GetOpenFileNameW(&mut p)}==0{return None}
        let len=file.iter().position(|&v|v==0).unwrap_or(file.len());
        Some(std::path::PathBuf::from(std::ffi::OsString::from_wide(&file[..len])))
    }
    fn firmware_update(hwnd:H){
        if updating()||PICKING.with(|p|p.replace(true)){return}
        struct PickerGuard;impl Drop for PickerGuard{fn drop(&mut self){PICKING.with(|p|p.set(false));}}
        let _guard=PickerGuard;
        let Some(ticket)=STATE.with(|s|s.borrow().as_ref().and_then(current_ticket))else{alert(hwnd,"Connect one verified EmojiPad in an unlocked ordinary Windows session first.");return};
        let Some(path)=firmware_picker(hwnd)else{return};
        // WM_APP can open this picker, but cannot pass a package, target, flash
        // mode or consent. User selection and fresh themed confirmation are required.
        let result=STATE.with(|s|{
            let s=s.borrow();let v=s.as_ref().ok_or("Tray closed")?;
            if current_ticket(v).as_ref()!=Some(&ticket){return Err("Verified session changed; select package again".into())}
            v.device.request_update(crate::updater::Request{serial:ticket.serial,epoch:ticket.epoch,path,factory_board:None,bundled:false,replace_existing:false})
        });
        match result{Ok(())=>{refresh_icon(hwnd);show_studio(hwnd);},Err(e)=>alert(hwnd,&e)}
    }
    fn bundled_update(hwnd:H,epoch:u64,pid:u32){
        // No caller-supplied path or consent. The worker selects and validates
        // the matching bundled package, then presents its existing review dialog.
        if updating()||crate::dialog::busy()||PICKING.with(|p|p.get()){return}
        let result=STATE.with(|s|{
            let s=s.borrow();let v=s.as_ref().ok_or("Tray closed")?;
            let ticket=current_ticket(v).ok_or("Connect a verified EmojiPad first")?;
            if ticket.epoch!=epoch||ticket.tray_pid!=pid{return Err("Verified session changed; reopen Studio".into())}
            v.device.request_update(crate::updater::Request{serial:ticket.serial,epoch:ticket.epoch,path:std::path::PathBuf::new(),factory_board:None,bundled:true,replace_existing:false})
        });
        match result{Ok(())=>{refresh_icon(hwnd);show_studio(hwnd);},Err(e)=>alert(hwnd,&e)}
    }
    fn firmware_recover(hwnd:H){
        if updating()||PICKING.with(|p|p.replace(true)){return}
        struct PickerGuard;impl Drop for PickerGuard{fn drop(&mut self){PICKING.with(|p|p.set(false));}}
        let _guard=PickerGuard;
        let available=STATE.with(|s|s.borrow().as_ref().is_some_and(|v|v.device.enabled()&&v.device.phase()==0&&v.session_notifications&&!v.session_paused&&!v.sleeping));
        if !available||!crate::engine::ordinary_user()||!crate::engine::interactive_desktop(){alert(hwnd,"Recovery requires the tray enabled, no verified connection and an unlocked ordinary session.");return}
        let serial=match crate::updater::recovery_serial(){Ok(s)=>s,Err(e)=>{alert(hwnd,&e);return}};
        // The user must enter ROM manually. No device reset or COM writes here.
        let instructions=format!("Recover linked EmojiPad {serial}?\n\nUse your board's BOOT + reset/power sequence to enter ROM mode, then connect USB. Disconnect extra EmojiPads. Leave the tray looking for devices.\n\nChoose a trusted local .epfw package. The device identity and flash layout will be checked before any write. Proceed to package selection?");
        if ask_main(hwnd,"Manual firmware recovery",&instructions,&["Cancel","Choose firmware"],false)!=1{return}
        let Some(path)=firmware_picker(hwnd)else{return};
        let result=STATE.with(|s|{
            let s=s.borrow();let v=s.as_ref().ok_or("Tray closed")?;
            if !v.session_notifications||v.session_paused||v.sleeping{return Err("Windows session changed".into())}
            v.device.request_recovery(crate::updater::Request{serial,epoch:0,path,factory_board:None,bundled:false,replace_existing:false})
        });
        match result{Ok(())=>{refresh_icon(hwnd);show_studio(hwnd);},Err(e)=>alert(hwnd,&e)}
    }
    fn provision_device(hwnd:H){
        if updating()||PICKING.with(|p|p.replace(true)){return}
        struct Guard;impl Drop for Guard{fn drop(&mut self){PICKING.with(|p|p.set(false));}}
        let _guard=Guard;
        let available=STATE.with(|s|s.borrow().as_ref().is_some_and(|v|v.device.enabled()&&v.device.phase()==0&&v.session_notifications&&!v.session_paused&&!v.sleeping));
        if !available||!crate::engine::ordinary_user()||!crate::engine::interactive_desktop(){alert(hwnd,"First-time setup needs the tray enabled, no connected EmojiPad, and an unlocked ordinary Windows session.");return}
        let board=match ask_main(hwnd,"Select your EmojiPad model","Check the model printed on the board.\n\nJC4827W543C — capacitive GT911\nJC4827W543R — resistive XPT2046\n\nROM mode cannot identify the touch controller.",&["Cancel","JC4827W543C","JC4827W543R"],false){1=>"JC4827W543C",2=>"JC4827W543R",_=>return};
        let path=match crate::updater::factory_path(board){Ok(p)=>p,Err(e)=>{alert(hwnd,&e);return}};
        if ask_main(hwnd,"Connect new device","Disconnect ALL other ESP32, EmojiPad and PC Control devices. Put only your new board in ROM mode: hold BOOT, connect USB (or press RESET), release BOOT. Use a data USB cable.\n\nContinue when the ROM COM port is present. Nothing has been written.",&["Cancel","Detect board"],false)!=1{return}
        let (serial,_port)=match crate::hid::unique_factory_rom(){Ok(v)=>v,Err(e)=>{alert(hwnd,&e);return}};
        let replace_existing=match ask_main(hwnd,"Existing firmware","Choose blank flash only for a never-programmed board. If this is a new board with vendor demo firmware, replacing it will erase the entire internal flash after final confirmation. The SD card is not written.",&["Cancel","Blank flash only","Replace demo"],true){1=>false,2=>true,_=>return};
        let result=STATE.with(|s|{
            let s=s.borrow();let v=s.as_ref().ok_or("Tray closed")?;
            if !v.session_notifications||v.session_paused||v.sleeping{return Err("Windows session changed".into())}
            v.device.request_recovery(crate::updater::Request{serial,epoch:0,path,factory_board:Some(board.into()),bundled:false,replace_existing})
        });
        match result{Ok(())=>{refresh_icon(hwnd);show_studio(hwnd);},Err(e)=>alert(hwnd,&e)}
    }
    fn dispatch_menu(hwnd:H,command:usize){
        if (updating()||PICKING.with(|p|p.get())||crate::dialog::busy())&&command!=OPEN{if command!=0{let _=open_studio();}return}
        match command{OPEN=>show_studio(hwnd),FIRMWARE=>firmware_update(hwnd),RECOVER=>firmware_recover(hwnd),PROVISION=>provision_device(hwnd),DEVICE=>toggle_device(hwnd),ARM=>arm_actions(hwnd,false),EMOJI_ONLY=>arm_actions(hwnd,true),CANCEL=>cancel_actions(hwnd),SYNC=>toggle_sync(hwnd),DISPLAY_FOLLOW=>choose_display(hwnd,Mode::FollowWindows),DISPLAY_ALWAYS=>choose_display(hwnd,Mode::AlwaysOn),DISPLAY_ON=>choose_display(hwnd,Mode::ManualOn),DISPLAY_OFF=>choose_display(hwnd,Mode::ManualOff),EXIT=>{unsafe{DestroyWindow(hwnd);}},_=>{}}
    }
    // Keep the everyday menu small. Explicit recovery remains available offline.
    fn menu(hwnd:H){
        unsafe{
            let menu=CreatePopupMenu();if menu.is_null(){return;}
            let (enabled,phase,armed,busy,syncing,approved,sync,ready)=STATE.with(|s|{
                let s=s.borrow();
                s.as_ref().map_or((false,0,false,false,false,false,false,false),|v|{
                    let a=v.actions.link.snapshot();
                    (v.device.enabled(),v.device.phase(),a.armed,a.busy,a.syncing,v.actions.link.approved_digest().is_some(),v.device.sync_enabled(),v.actions.link.deck_ready())
                })
            });
            let connected=phase==2;
            let status=if updating(){"Firmware maintenance — please wait"}else if !enabled{"Connection disabled"}else if phase==0{"Waiting for EmojiPad"}else if phase==1{"Verifying EmojiPad"}else if syncing{"Connected — synchronising"}else if !approved&&armed{"Connected — emoji only"}else if !approved{"Connected — approval required"}else if !sync{"Connected — sync paused"}else if !ready{"Connected — waiting for sync"}else{"Connected — automatic sync on"};
            AppendMenuW(menu,0x1,0,wide(status).as_ptr());
            AppendMenuW(menu,0x800,0,ptr::null());
            AppendMenuW(menu,0,OPEN,wide("Open EmojiPad Studio").as_ptr());
            if enabled{
                AppendMenuW(menu,0,DEVICE,wide(if connected{"Disconnect EmojiPad"}else{"Stop looking for EmojiPad"}).as_ptr());
            }else{AppendMenuW(menu,0,DEVICE,wide("Connect EmojiPad").as_ptr());}
            if connected&&!approved&&!syncing{
                AppendMenuW(menu,if busy{1}else{0},ARM,wide("Approve host actions…").as_ptr());
            }
            if !sync{
                AppendMenuW(menu,if syncing{1}else{0},SYNC,wide("Resume automatic sync").as_ptr());
            }
            let display=CreatePopupMenu();
            if !display.is_null(){
                let mode=STATE.with(|s|s.borrow().as_ref().map_or(Mode::AlwaysOn,|v|v.display_mode));
                for (id,m) in [(DISPLAY_FOLLOW,Mode::FollowWindows),(DISPLAY_ALWAYS,Mode::AlwaysOn),(DISPLAY_ON,Mode::ManualOn),(DISPLAY_OFF,Mode::ManualOff)]{
                    AppendMenuW(display,if m==mode{8}else{0},id,wide(m.label()).as_ptr());
                }
                if AppendMenuW(menu,0x10,display as usize,wide("Display power").as_ptr())==0{DestroyMenu(display);}
            }
            AppendMenuW(menu,0x800,0,ptr::null());
            let advanced=CreatePopupMenu();
            // If submenu creation/attachment fails, retain the recovery items
            // directly in the main menu instead of losing the controls.
            let target=if advanced.is_null(){menu}else if AppendMenuW(menu,0x10,advanced as usize,wide("Advanced").as_ptr())!=0{advanced}else{DestroyMenu(advanced);menu};
            if sync{AppendMenuW(target,if syncing{1}else{0},SYNC,wide("Pause automatic sync").as_ptr());}
            AppendMenuW(target,if connected&&!armed&&!busy&&!syncing{0}else{1},EMOJI_ONLY,wide("Enable emoji typing only…").as_ptr());
            AppendMenuW(target,0,CANCEL,wide("Stop actions / forget approval").as_ptr());
            AppendMenuW(target,if enabled&&phase==0&&!busy&&!syncing&&!updating(){0}else{1},PROVISION,wide("Set up new device…").as_ptr());
            AppendMenuW(target,if connected&&!busy&&!syncing&&!updating(){0}else{1},FIRMWARE,wide("Firmware update / verify…").as_ptr());
            AppendMenuW(target,if enabled&&phase==0&&!busy&&!syncing&&!updating(){0}else{1},RECOVER,wide("Recover linked firmware from ROM…").as_ptr());
            AppendMenuW(menu,0x800,0,ptr::null());
            AppendMenuW(menu,0,EXIT,wide("Exit EmojiPad").as_ptr());
            let mut point=Point::default();GetCursorPos(&mut point);
            SetForegroundWindow(hwnd);
            let command=TrackPopupMenu(menu,0x100|0x80|0x2,point.x,point.y,0,hwnd,ptr::null_mut());
            DestroyMenu(menu);
            PostMessageW(hwnd,0,0,0);
            dispatch_menu(hwnd,command as usize);
        }
    }
    unsafe extern "system" fn wnd_proc(hwnd:H,msg:u32,w:W,l:L)->L{
        if msg==TASKBAR_CREATED.load(Ordering::Relaxed)&&msg!=0{
            attach_icon(hwnd);return 0;
        }
        match msg{
            crate::device::ICON_CHANGED=>{refresh_icon(hwnd);0}
            crate::firmware_release::OPEN_BUNDLED=>{bundled_update(hwnd,w as u64,l as u32);0}
            crate::updater::OPEN=>{if !updating()&&!crate::dialog::busy(){firmware_update(hwnd);}0}
            crate::updater::RECOVERY=>{if !updating()&&!crate::dialog::busy(){firmware_recover(hwnd);}0}
            crate::updater::PROVISION=>{if !updating()&&!crate::dialog::busy(){provision_device(hwnd);}0}
            crate::updater::CHANGED=>{refresh_icon(hwnd);maintenance_notice(hwnd,w);0}
            crate::stats_history::MESSAGE=>{STATE.with(|s|if let Some(v)=s.borrow().as_ref(){if current_ticket(v).is_some_and(|t|t.epoch==w as u64)&&l>=0&&l<=u32::MAX as isize{v.device.request_history(w as u64,l as u32);}});0}
            crate::device::REFRESH_SD=>{STATE.with(|s|if let Some(v)=s.borrow().as_ref(){if current_ticket(v).is_some(){v.device.refresh_sd();}});0}
            crate::onboarding::VERIFIED=>{offer_onboarding(hwnd);0}
            crate::onboarding::CLAIM=>claim_onboarding(w as u64,l as u32),
            crate::dialog_ipc::SHOW=>{if open_studio().is_err(){crate::dialog::cancel();}0}
            crate::onboarding::COPYDATA=>{
                if let Some(r)=crate::dialog_ipc::receive(w,l){return if crate::dialog::accept(r){1}else{0}}
                crate::onboarding::receive(w,l).map_or(0,approve_onboarding)
            }
            TRAY_CALLBACK=>{match l as u32{
                0x0202=>show_studio(hwnd), // left mouse up
                0x0205|0x007b=>{if !PICKING.with(|p|p.get()){menu(hwnd);}}, // right mouse up or keyboard context
                _=>{}
            }0}
            0x007b=>{if !PICKING.with(|p|p.get()){menu(hwnd);}0}
            0x0111=>{dispatch_menu(hwnd,w&0xffff);0}
            0x0219=>{ // WM_DEVICECHANGE: no device access on the window thread
                if matches!(w,0x8000|0x8004|7){STATE.with(|s|if let Some(v)=s.borrow().as_ref(){v.device.wake();});}1
            }
            crate::display_settings::RELOAD=>{reload_display();0}
            crate::device_options::RELOAD=>{STATE.with(|s|if let Some(v)=s.borrow().as_ref(){v.device.reload_options();});0}
            crate::obs_settings::RELOAD=>{STATE.with(|s|if let Some(v)=s.borrow().as_ref(){v.actions.link.obs.reload();});0}
            crate::audio_settings::RELOAD=>{STATE.with(|s|{if let Some(v)=s.borrow().as_ref(){v.actions.link.cache_limit(crate::audio_settings::load());}});0}
            0x0218=>{ // WM_POWERBROADCAST
                if w==0x8013{screen_notification(l);}
                if matches!(w,4|7|18){pause_session(hwnd,None,Some(w==4));}1
            }
            0x02b1=>{if matches!(w,2|4|6|7){pause_session(hwnd,Some(true),None);}else if matches!(w,1|3|5|8){pause_session(hwnd,Some(false),None);}0}
            0x0011=>{if updating()||crate::dialog::busy()||PICKING.with(|p|p.get()){0}else{stop_actions();1}}
            // Installer asks the running tray to close without a force kill.
            // Ignore the request during transfer, actions, maintenance or dialogue.
            0x8058=>{
                let busy=STATE.with(|s|s.borrow().as_ref().is_some_and(|v|{
                    let a=v.actions.link.snapshot();a.busy||a.syncing
                }));
                if !busy&&!updating()&&!crate::dialog::busy()&&!PICKING.with(|p|p.get()){unsafe{DestroyWindow(hwnd);}}0
            }
            0x0010=>{if !updating()&&!crate::dialog::busy()&&!PICKING.with(|p|p.get()){unsafe{DestroyWindow(hwnd);}}0}
            0x0002=>{crate::dialog::cancel();stop_actions();remove_icon(hwnd);unsafe{WTSUnRegisterSessionNotification(hwnd);PostQuitMessage(0);}0}
            _=>unsafe{DefWindowProcW(hwnd,msg,w,l)}
        }
    }
    pub fn run()->Result<(),String>{
        let h=unsafe{CreateMutexW(ptr::null(),0,wide(MUTEX).as_ptr())};
        let error=unsafe{GetLastError()};
        if h.is_null(){return Err(io::Error::from_raw_os_error(error as i32).to_string());}
        let _guard=Owned(h);
        if error==183{return Ok(());}
        let _live=crate::live_publish::advertise()?;
        // Win64 NOTIFYICONDATAW (including GUID and balloon handle).
        if mem::size_of::<NotifyIcon>()!=976||mem::size_of::<Msg>()!=48||mem::size_of::<WndClass>()!=72{return Err("Unexpected Win32 ABI layout".into());}
        let hinst=unsafe{GetModuleHandleW(ptr::null())};
        let class_name=wide(WINDOW_CLASS);
        let class=WndClass{style:0,proc:Some(wnd_proc),cls_extra:0,wnd_extra:0,instance:hinst,icon:unsafe{LoadIconW(hinst,101usize as *const u16)},cursor:ptr::null_mut(),background:ptr::null_mut(),menu:ptr::null(),name:class_name.as_ptr()};
        if unsafe{RegisterClassW(&class)}==0{return Err(io::Error::last_os_error().to_string());}
        let restart=unsafe{RegisterWindowMessageW(wide("TaskbarCreated").as_ptr())};
        TASKBAR_CREATED.store(restart,Ordering::Relaxed);
        // Hidden top-level window, rather than HWND_MESSAGE, so the shell's
        // TaskbarCreated broadcast restores the tray icon after Explorer restart.
        let hwnd=unsafe{CreateWindowExW(0,class_name.as_ptr(),class_name.as_ptr(),0,0,0,0,0,ptr::null_mut(),ptr::null_mut(),hinst,ptr::null_mut())};
        if hwnd.is_null(){return Err(io::Error::last_os_error().to_string());}
        let session_notifications=unsafe{WTSRegisterSessionNotification(hwnd,0)}!=0;
        let actions=crate::engine::Engine::new(session_notifications).map_err(|e|format!("Action worker: {e}"))?;
        let device=crate::device::Controller::new(hwnd as usize,actions.link.clone()).map_err(|e|format!("Device status initialization: {e}"))?;
        let mut icons=[ptr::null_mut();3];let mut owns=[false;3];
        let base=std::env::current_exe().map_err(|e|e.to_string())?;
        let base=base.parent().ok_or("Cannot locate tray directory")?;
        for (i,file) in ["EmojiPadGray.ico","EmojiPadAmber.ico","EmojiPad.ico"].iter().enumerate(){
            // Prefer the embedded state icon (shared handle, not owned).
            let resource=[103usize,102,101][i] as *const u16;
            icons[i]=unsafe{LoadImageW(hinst,resource,1,0,0,0x8000|0x40)};
            if !icons[i].is_null(){continue}
            // Legacy sidecar files remain a fallback, not a requirement.
            let ico=base.join(file);let name:Vec<u16>=ico.as_os_str().encode_wide().chain(Some(0)).collect();
            icons[i]=unsafe{LoadImageW(ptr::null_mut(),name.as_ptr(),1,0,0,0x10|0x40)};
            owns[i]=!icons[i].is_null();
            if icons[i].is_null(){icons[i]=unsafe{LoadIconW(ptr::null_mut(),32512usize as *const u16)};}
        }
        let notification=crate::hid::notify(hwnd);
        let session_paused=session_notifications&&!crate::engine::interactive_desktop();
        if session_paused{device.pause(true);}
        STATE.with(|s|*s.borrow_mut()=Some(State{icons,owns,last_launch:None,offer:None,device,actions,session_notifications,session_paused,sleeping:false,display_mode:crate::display_settings::load(),windows_display:None,power_registration:ptr::null_mut(),_notify:notification}));
        reload_display();
        let registration=unsafe{RegisterPowerSettingNotification(hwnd,&SESSION_DISPLAY,0)};
        STATE.with(|s|if let Some(v)=s.borrow_mut().as_mut(){v.power_registration=registration;});
        if !attach_icon(hwnd){unsafe{DestroyWindow(hwnd);}return Err("Could not add tray icon. Is Explorer running?".into());}
        STATE.with(|s|if let Some(v)=s.borrow().as_ref(){v.device.set_enabled(true);});
        let mut msg:Msg=unsafe{mem::zeroed()};
        // No GUI timer or UI runtime. The optional device worker owns all hardware access.
        loop{
            let n=unsafe{GetMessageW(&mut msg,ptr::null_mut(),0,0)};
            if n==0{break;}
            if n==-1{let e=io::Error::last_os_error().to_string();unsafe{DestroyWindow(hwnd);}STATE.with(|s|*s.borrow_mut()=None);return Err(e);}
            unsafe{TranslateMessage(&msg);DispatchMessageW(&msg);}
        }
        STATE.with(|s|*s.borrow_mut()=None);
        Ok(())
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test] fn win64_abi(){
            assert_eq!(mem::size_of::<NotifyIcon>(),976);
            assert_eq!(mem::size_of::<Msg>(),48);
            assert_eq!(mem::size_of::<WndClass>(),72);
        }
    }
    pub fn main(){if let Err(e)=run(){alert(ptr::null_mut(),&e);std::process::exit(1);}}
}
#[cfg(windows)]
fn main(){windows::main();}
