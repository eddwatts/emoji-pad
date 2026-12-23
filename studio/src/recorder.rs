// Explicit Studio-only recording. Hooks run ONLY during an opted-in session,
// and accept physical events only for the one selected foreground window.
// No file, clipboard, network or device access. Review before appending.
use crate::{Studio,decks::Result};
use slint::ComponentHandle;
use std::{cell::RefCell,collections::BTreeSet,ffi::c_void,ptr,time::{Duration,Instant}};
type H= *mut c_void;
type HookProc=unsafe extern "system" fn(i32,usize,isize)->isize;
#[repr(C)]#[derive(Clone,Copy)]struct Point{x:i32,y:i32}
#[repr(C)]struct Keyboard{vk:u32,scan:u32,flags:u32,time:u32,extra:usize}
#[repr(C)]struct Mouse{pt:Point,data:u32,flags:u32,time:u32,extra:usize}
#[link(name="user32")]extern "system"{
    fn SetWindowsHookExW(id:i32,proc:Option<HookProc>,module:H,thread:u32)->H;
    fn UnhookWindowsHookEx(h:H)->i32;
    fn CallNextHookEx(h:H,code:i32,w:usize,l:isize)->isize;
    fn GetForegroundWindow()->H;
    fn GetWindowThreadProcessId(h:H,pid:*mut u32)->u32;
    fn WindowFromPoint(pt:Point)->H;
    fn GetAncestor(h:H,flags:u32)->H;
    fn GetCursorPos(pt:*mut Point)->i32;
}
#[link(name="kernel32")]extern "system"{fn GetModuleHandleW(name:*const u16)->H;}
const MAX_EVENTS:usize=400;
const MAX_DURATION:Duration=Duration::from_secs(120);
#[derive(Clone,Copy)]struct Options{keyboard:bool,mouse:bool,movement:bool}
struct Hooks{key:H,mouse:H}
impl Drop for Hooks{fn drop(&mut self){unsafe{if !self.key.is_null(){UnhookWindowsHookEx(self.key);}if !self.mouse.is_null(){UnhookWindowsHookEx(self.mouse);}}}}
struct Capture{
    target:H,options:Options,start:Instant,last:Option<Instant>,last_move:Instant,point:Option<Point>,wheel:i32,
    events:usize,xml:String,keys:BTreeSet<u8>,buttons:BTreeSet<&'static str>,stop:Option<&'static str>,
}
impl Capture{
    fn new(target:H,options:Options)->Self{let now=Instant::now();let mut p=Point{x:0,y:0};let point=if unsafe{GetCursorPos(&mut p)}!=0{Some(p)}else{None};Self{target,options,start:now,last:None,last_move:now,point,wheel:0,events:0,xml:String::new(),keys:BTreeSet::new(),buttons:BTreeSet::new(),stop:None}}
    fn emit(&mut self,now:Instant,line:&str)->bool{
        if self.events>=MAX_EVENTS||self.stop.is_some(){self.stop.get_or_insert("Recording limit reached");return false}
        if let Some(last)=self.last{let ms=now.saturating_duration_since(last).as_millis().saturating_sub(8);if ms>=1{self.xml.push_str(&format!("  <delay ms=\"{}\"/>\n",ms.min(600000)));}}
        self.last=Some(now);self.events+=1;self.xml.push_str("  ");self.xml.push_str(line);self.xml.push('\n');true
    }
    fn key(&mut self,now:Instant,k:u8,down:bool){
        if down==self.keys.contains(&k){return}
        if self.emit(now,&format!("<{} key=\"0x{k:02X}\"/>",if down{"down"}else{"up"})){
            if down{self.keys.insert(k);}else{self.keys.remove(&k);}
        }
    }
    fn button(&mut self,now:Instant,b:&'static str,down:bool){
        if down==self.buttons.contains(b){return}
        if self.emit(now,&format!("<{} button=\"{b}\"/>",if down{"mouseDown"}else{"mouseUp"})){
            if down{self.buttons.insert(b);}else{self.buttons.remove(b);}
        }
    }
    fn movement(&mut self,now:Instant,p:Point,force:bool){
        if !self.options.movement{return}
        if !force&&now.duration_since(self.last_move)<Duration::from_millis(40){return}
        let prev=self.point.replace(p);self.last_move=now;
        if let Some(prev)=prev{
            let mut x=p.x.saturating_sub(prev.x);let mut y=p.y.saturating_sub(prev.y);
            while x!=0||y!=0{
                let dx=x.clamp(-127,127);let dy=y.clamp(-127,127);
                if !self.emit(now,&format!("<move x=\"{dx}\" y=\"{dy}\"/>")){break}
                x-=dx;y-=dy;
            }
        }
    }
    fn finish(mut self)->String{
        if self.events==0{return String::new()}
        // Ensure recorded macros cannot leave a key/button held if stopped mid-gesture.
        for k in &self.keys{self.xml.push_str(&format!("  <up key=\"0x{k:02X}\"/>\n"));}
        for b in &self.buttons{self.xml.push_str(&format!("  <mouseUp button=\"{b}\"/>\n"));}
        format!("<macro>\n{}</macro>\n",self.xml)
    }
}
enum State{Idle,Armed(Instant,Options),Running(Capture,Hooks)}
thread_local!{static STATE:RefCell<State>=const{RefCell::new(State::Idle)};}
fn foreground()->H{unsafe{GetForegroundWindow()}}
fn in_target(s:&mut Capture)->bool{
    if s.stop.is_some(){return false}
    if s.start.elapsed()>=MAX_DURATION{s.stop=Some("Two-minute recording limit reached");return false}
    if foreground()!=s.target{s.stop=Some("Target window lost focus");return false}
    true
}
// Physical scan-code set 1 -> USB HID. Unsupported keys ignored; no Unicode
// translation, no keyboard layout guessing. UK ISO key (#/backslash) included.
fn scan_key(scan:u32,extended:bool)->Option<u8>{
    if extended{return Some(match scan{0x1c=>88,0x1d=>228,0x35=>84,0x37=>70,0x38=>230,0x47=>74,0x48=>82,0x49=>75,0x4b=>80,0x4d=>79,0x4f=>77,0x50=>81,0x51=>78,0x52=>73,0x53=>76,0x5b=>227,0x5c=>231,0x5d=>101,_=>return None})}
    Some(match scan{
        0x01=>41,0x02..=0x0a=>30+(scan-2) as u8,0x0b=>39,0x0c=>45,0x0d=>46,0x0e=>42,0x0f=>43,
        0x10..=0x19=>[20,26,8,21,23,28,24,12,18,19][(scan-0x10) as usize],0x1a=>47,0x1b=>48,0x1c=>40,0x1d=>224,
        0x1e..=0x26=>[4,22,7,9,10,11,13,14,15][(scan-0x1e) as usize],0x27=>51,0x28=>52,0x29=>53,0x2a=>225,0x2b=>49,
        0x2c..=0x32=>[29,27,6,25,5,17,16][(scan-0x2c) as usize],0x33=>54,0x34=>55,0x35=>56,0x36=>229,0x37=>85,0x38=>226,0x39=>44,0x3a=>57,
        0x3b..=0x44=>58+(scan-0x3b) as u8,0x45=>83,0x46=>71,0x47=>95,0x48=>96,0x49=>97,0x4a=>86,0x4b=>92,0x4c=>93,0x4d=>94,0x4e=>87,0x4f=>89,0x50=>90,0x51=>91,0x52=>98,0x53=>99,0x56=>100,0x57=>68,0x58=>69,
        _=>return None,
    })
}
unsafe extern "system" fn keyboard_hook(code:i32,w:usize,l:isize)->isize{
    if code==0&&l!=0 {
        let k=&*(l as *const Keyboard);
        if k.flags&0x10==0 {
            STATE.with(|cell|{if let Ok(mut state)=cell.try_borrow_mut(){if let State::Running(s,_)=&mut *state{
                if !in_target(s){return}
                let down=w==0x100||w==0x104;let up=w==0x101||w==0x105;
                if k.vk==0x7b{if down{s.stop=Some("Stopped with F12");}return}
                if s.options.keyboard&&(down||up){if let Some(hid)=scan_key(k.scan,k.flags&1!=0){s.key(Instant::now(),hid,down);}}
            }}});
        }
    }
    CallNextHookEx(ptr::null_mut(),code,w,l)
}
unsafe extern "system" fn mouse_hook(code:i32,w:usize,l:isize)->isize{
    if code==0&&l!=0{
        let m=&*(l as *const Mouse);
        if m.flags&1==0{
            STATE.with(|cell|{if let Ok(mut state)=cell.try_borrow_mut(){if let State::Running(s,_)=&mut *state{
                if !in_target(s){return}
                // Restrict pointer events to the selected root window, too.
                if unsafe{GetAncestor(WindowFromPoint(m.pt),2)}!=s.target{s.point=None;return}
                let now=Instant::now();s.movement(now,m.pt,w!=0x200);
                if !s.options.mouse{return}
                match w{
                    0x201|0x202=>s.button(now,"left",w==0x201),
                    0x204|0x205=>s.button(now,"right",w==0x204),
                    0x207|0x208=>s.button(now,"middle",w==0x207),
                    0x20a=>{s.wheel+=(m.data>>16) as i16 as i32;let ticks=(s.wheel/120).clamp(-127,127);s.wheel-=ticks*120;if ticks!=0{s.emit(now,&format!("<scroll ticks=\"{ticks}\"/>"));}},
                    _=>{}
                }
            }}});
        }
    }
    CallNextHookEx(ptr::null_mut(),code,w,l)
}
fn arm(options:Options)->Result<()> {
    if !options.keyboard&&!options.mouse&&!options.movement{return Err("Select at least one input type".into())}
    STATE.with(|c|{*c.borrow_mut()=State::Armed(Instant::now(),options);});Ok(())
}
fn activate(target:H,options:Options)->Result<(Capture,Hooks)>{
    let mut pid=0;unsafe{GetWindowThreadProcessId(target,&mut pid);}
    if target.is_null()||pid==0||pid==std::process::id(){return Err("Select a different application before the countdown ends".into())}
    let module=unsafe{GetModuleHandleW(ptr::null())};
    let mut hooks=Hooks{key:ptr::null_mut(),mouse:ptr::null_mut()};
    // Keyboard hook includes the F12 stop key even in mouse-only mode.
    hooks.key=unsafe{SetWindowsHookExW(13,Some(keyboard_hook),module,0)};
    if hooks.key.is_null(){return Err("Could not start keyboard/stop-key hook".into())}
    if options.mouse||options.movement{
        hooks.mouse=unsafe{SetWindowsHookExW(14,Some(mouse_hook),module,0)};
        if hooks.mouse.is_null(){return Err("Could not start mouse hook".into())}
    }
    Ok((Capture::new(target,options),hooks))
}
fn finish(ui:&Studio,reason:&str){
    let state=STATE.with(|c|std::mem::replace(&mut *c.borrow_mut(),State::Idle));
    let xml=if let State::Running(s,hooks)=state{drop(hooks);s.finish()}else{String::new()};
    ui.set_record_active(false);
    if !xml.is_empty(){ui.set_record_preview_lines(xml.lines().count() as i32);ui.set_record_preview(xml.into());ui.set_record_status(format!("{reason}. Review before appending.").into());}
    else{ui.set_record_status(format!("{reason}. No events captured.").into());}
}
pub fn cancel(ui:&Studio){
    // Discard reviewed data as well on page/tool change and close.
    STATE.with(|c|{*c.borrow_mut()=State::Idle;});
    ui.set_record_active(false);
    ui.set_record_preview_lines(0);
    ui.set_record_preview("".into());
    ui.set_record_status("Ready — no input capture active.".into());
}
pub fn shutdown(){STATE.with(|c|{*c.borrow_mut()=State::Idle;});}
fn tick(ui:&Studio){
    enum Update{None,Start(H,Options),Status(String),Stop(&'static str)}
    let update=STATE.with(|c|{let mut state=c.borrow_mut();match &mut *state{
        State::Idle=>Update::None,
        State::Armed(start,options)=>{let e=start.elapsed();if e>=Duration::from_secs(4){Update::Start(foreground(),*options)}else{Update::Status(format!("Switch to the target window now — {} s",4-e.as_secs()))}},
        State::Running(s,_)=>{in_target(s);if s.events>=MAX_EVENTS{s.stop.get_or_insert("Recording event limit reached");}if let Some(reason)=s.stop{Update::Stop(reason)}else{Update::Status(format!("RECORDING · {} s · {} events · F12 to stop",s.start.elapsed().as_secs(),s.events))}}
    }});
    match update{
        Update::None=>{},
        Update::Start(target,options)=>match activate(target,options){
            Ok((s,hooks))=>{STATE.with(|c|*c.borrow_mut()=State::Running(s,hooks));ui.set_record_status("RECORDING — F12 to stop".into());},
            Err(e)=>finish(ui,&e)
        },
        Update::Status(s)=>ui.set_record_status(s.into()),
        Update::Stop(reason)=>finish(ui,reason),
    }
}
pub fn install(ui:&Studio){
    let w=ui.as_weak();ui.on_record_start(move||{if let Some(u)=w.upgrade(){
        if u.get_record_active()||!u.get_record_preview().is_empty(){return}
        match arm(Options{keyboard:u.get_record_keyboard(),mouse:u.get_record_mouse(),movement:u.get_record_movement()}){
            Ok(())=>{u.set_record_active(true);u.set_record_status("Switch to the target window now — 4 s".into());},
            Err(e)=>u.set_record_status(e.into()),
        }
    }});
    let w=ui.as_weak();ui.on_record_tick(move||{if let Some(u)=w.upgrade(){tick(&u);}});
    let w=ui.as_weak();ui.on_record_stop(move||{if let Some(u)=w.upgrade(){if u.get_record_active(){finish(&u,"Stopped");}}});
    let w=ui.as_weak();ui.on_record_cancel(move||{if let Some(u)=w.upgrade(){cancel(&u);}});
    let w=ui.as_weak();ui.on_record_append(move||{if let Some(u)=w.upgrade(){if u.get_record_active(){return}
        match crate::macro_blocks::append_recording(&u,u.get_record_preview().as_str()){
            Ok(())=>{cancel(&u);u.set_macro_tool(0);u.set_visual_mode(true);},
            Err(e)=>u.set_record_status(format!("Cannot append: {e}").into()),
        }
    }});
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn mapping(){assert_eq!(scan_key(0x1e,false),Some(4));assert_eq!(scan_key(0x1d,true),Some(228));assert_eq!(scan_key(0x56,false),Some(100));assert_eq!(scan_key(0x4b,true),Some(80));assert_eq!(scan_key(0xff,false),None);}
    #[test]fn recording_balances_and_compiles(){let now=Instant::now();let mut s=Capture{target:ptr::null_mut(),options:Options{keyboard:true,mouse:true,movement:true},start:now,last:None,last_move:now,point:Some(Point{x:0,y:0}),wheel:0,events:0,xml:String::new(),keys:BTreeSet::new(),buttons:BTreeSet::new(),stop:None};
        s.key(now,4,true);s.key(now,4,true);s.button(now+Duration::from_millis(20),"left",true);s.movement(now+Duration::from_millis(100),Point{x:300,y:-200},true);let xml=s.finish();assert!(xml.contains("<up key=\"0x04\"/>")&&xml.contains("<mouseUp button=\"left\"/>"));assert!(xml.contains("ms=\"12\""));assert_eq!(xml.matches("<down ").count(),1);assert!(crate::macro_compiler::compile(&xml).is_ok());}
}
