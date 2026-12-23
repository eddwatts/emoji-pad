// Studio owns edits and rendering; tray only receives a published, verified bundle.
use crate::{Studio,DeckZone,decks::{self,Result},editor::{Draft,Button},render,macro_compiler,macro_library,dialog,navigation};
use slint::{ComponentHandle,Image,ModelRc,SharedString,VecModel,SharedPixelBuffer,Rgba8Pixel,Timer,TimerMode};
use std::{cell::RefCell,rc::Rc,ffi::c_void,ptr,sync::{Arc,atomic::{AtomicBool,Ordering},mpsc},time::Duration};
struct View{draft:Draft,pi:usize,bi:usize}
fn strings(v:Vec<SharedString>)->ModelRc<SharedString>{ModelRc::new(VecModel::from(v))}
fn pixels(img:image::RgbaImage)->Image{
    let (w,h)=img.dimensions();Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(img.as_raw(),w,h))
}
fn preview(v:&View)->Result<Image>{
    let d=&v.draft.pages[v.pi];
    if v.draft.art_unchanged(d){
        let bytes=decks::read_limited(&v.draft.root.join(format!("{}-preview.png",d.page_id)),4*1024*1024)?;
        let im=image::load_from_memory_with_format(&bytes,image::ImageFormat::Png).map_err(|e|e.to_string())?.to_rgba8();
        if im.dimensions()!=(480,232){return Err("Invalid preview size".into())}
        Ok(pixels(im))
    }else{
        let mut d=d.clone();d.materialise();Ok(pixels(render::render(&d)?))
    }
}
fn set_fields(ui:&Studio,b:Option<&Button>){
    ui.set_button_selected(b.is_some());
    let b=b.cloned().unwrap_or_else(||Button::new(1,0,0,100,92));
    ui.set_button_label(b.label.as_str().into());ui.set_button_image(b.image_path.as_str().into());ui.set_button_style(b.style.as_str().into());
    let (kind,value)=if b.action=="notepad"{("launch","notepad.exe")}else{(b.action.as_str(),b.action_value.as_str())};
    let mut types:Vec<SharedString>=["none","text","hotkey","launch","url","media","sound","sound_stop","plugin","macro"].into_iter().map(Into::into).collect();
    if !types.iter().any(|x|x.as_str()==kind){types.push(kind.into())}
    ui.set_button_actions(strings(types));ui.set_button_action(kind.into());ui.set_button_value(value.into());ui.set_button_sound_volume(b.sound_volume().map(|n|n.to_string()).unwrap_or_default().into());
    ui.set_macro_baseline_xml(b.macro_xml.as_str().into());ui.set_button_macro_xml(b.macro_xml.as_str().into());ui.set_macro_notice("".into());crate::macro_blocks::refresh(ui);
    ui.set_button_plugin(b.plugin_id.as_str().into());ui.set_button_command(b.plugin_action.as_str().into());ui.set_button_target(b.plugin_target.as_str().into());
    ui.set_button_x(b.x.to_string().into());ui.set_button_y(b.y.to_string().into());ui.set_button_w(b.width.to_string().into());ui.set_button_h(b.height.to_string().into());
}
fn show(ui:&Studio,v:&View){
    let d=&v.draft.pages[v.pi];let mut layout=d.clone();let buttons=layout.materialise();
    ui.set_deck_names(strings(v.draft.pages.iter().map(|p|format!("{} · {}",p.name,p.visibility).into()).collect()));
    ui.set_deck_index(v.pi as i32);ui.set_deck_id(format!("Page ID {} · {} button(s)",d.page_id,buttons.len()).into());
    ui.set_deck_name(d.name.as_str().into());ui.set_deck_color(d.background_color.as_str().into());ui.set_deck_background(d.background_path.as_str().into());
    ui.set_deck_nav_mode(navigation::label(d).into());ui.set_deck_nav_data(navigation::data(d).into());
    let nav=if navigation::data(d).is_empty(){navigation::default_icon(d)}else{Ok(navigation::data(d).to_string())};
    ui.set_deck_nav_preview(nav.and_then(|s|navigation::preview(&s)).map(pixels).unwrap_or_default());
    ui.set_deck_cache_enabled(d.sound_cache());ui.set_deck_page_number(i32::from(d.page_id));ui.set_deck_cache_status("Waiting for live cache status…".into());
    ui.set_deck_policy(d.visibility.as_str().into());ui.set_deck_exe(d.auto_executable.as_str().into());
    ui.set_deck_buttons(strings(buttons.iter().map(|b|format!("{}  {} · {}",b.id,b.label.chars().map(|c|if c.is_control(){' '}else{c}).collect::<String>(),if b.action=="notepad"{"launch"}else{b.action.as_str()}).into()).collect()));
    ui.set_deck_zones(ModelRc::new(VecModel::from(buttons.iter().map(|b|DeckZone{left:b.x,top:b.y,w:b.width,h:b.height}).collect::<Vec<_>>())));
    ui.set_button_index(v.bi as i32);set_fields(ui,buttons.get(v.bi));
    ui.set_macro_target(buttons.get(v.bi).map(|b|format!("{} / {} (button {})",d.name,b.label.chars().map(|c|if c.is_control(){' '}else{c}).collect::<String>(),b.id)).unwrap_or_default().into());
    ui.set_button_binding_state(match buttons.get(v.bi){
        None=>"",
        Some(b) if b.action=="macro"=>"Device-local macro (runs on EmojiPad)",
        Some(b) if v.draft.bindings.contains_key(&(d.page_id,b.id))=>"Native host binding",
        Some(b) if b.action=="none"&&b.extra.contains_key("StreamDeckActionUuid")=>"Imported action inactive — review and assign manually",
        Some(b) if b.action=="none"=>"No host action",
        Some(_)=>"Imported action has no native binding yet",
    }.into());
    ui.set_imported_uuid(buttons.get(v.bi).and_then(|b|b.extra.get("StreamDeckActionUuid")).and_then(serde_json::Value::as_str).unwrap_or("").into());
    ui.set_deck_dirty(v.draft.dirty);
    ui.set_deck_unpaired(v.draft.is_unpaired());
    ui.set_library_serial(if v.draft.is_unpaired(){"Not paired — offline editing".into()}else{v.draft.bundle.serial.as_str().into()});
    ui.set_status(if v.draft.is_unpaired(){"Native deck library — saved locally, no board paired".into()}else{"Native deck library — device-linked".into()});
    match preview(v){Ok(im)=>ui.set_deck_preview(im),Err(e)=>{ui.set_deck_preview(Image::default());ui.set_deck_notice(format!("Preview unavailable: {e}").into());}}
}
fn number(s:SharedString)->Result<i32>{s.trim().parse::<i32>().map_err(|_|"Geometry needs whole numbers".into())}
fn button_from(ui:&Studio,old:&Button)->Result<Button>{
    let mut b=old.clone();b.label=ui.get_button_label().to_string();b.image_path=ui.get_button_image().to_string();b.style=ui.get_button_style().to_string();
    b.x=number(ui.get_button_x())?;b.y=number(ui.get_button_y())?;b.width=number(ui.get_button_w())?;b.height=number(ui.get_button_h())?;
    let kind=ui.get_button_action().to_string();b.action=kind.clone();
    if old.action!=kind{b.macro_xml.clear();b.action_value.clear();b.plugin_id.clear();b.plugin_action.clear();b.plugin_target.clear();}
    if matches!(kind.as_str(),"text"|"hotkey"|"launch"|"url"|"media"|"sound"){b.action_value=ui.get_button_value().to_string();}
    if kind=="sound"{
        let volume=ui.get_button_sound_volume().trim().parse::<u8>().map_err(|_|"Sound volume must be 0–100")?;
        crate::actions::sound_ok(&b.action_value,volume)?;
        if old.sound_volume().ok()!=Some(volume) || old.extra.contains_key("SoundVolume"){
            b.extra.insert("SoundVolume".into(),serde_json::json!(volume));
        }
    }
    if kind=="macro"{b.macro_xml=ui.get_button_macro_xml().to_string();}
    if kind=="plugin"{b.plugin_id=ui.get_button_plugin().to_string();b.plugin_action=ui.get_button_command().to_string();b.plugin_target=ui.get_button_target().to_string();}
    b.validate()?;Ok(b)
}
fn error(ui:&Studio,e:String){ui.set_deck_notice(format!("Not applied: {e}").into());}
fn edit(ui:&Studio,v:&mut View,op:impl FnOnce(&mut View)->Result<()>,message:&str){
    // Validate on a copy. Rendering failures must not leave an invalid draft.
    let mut next=View{draft:v.draft.clone(),pi:v.pi,bi:v.bi};
    let result=op(&mut next).and_then(|_|next.draft.validate()).and_then(|_|preview(&next).map(|_|()));
    match result{Ok(())=>{*v=next;show(ui,v);ui.set_deck_notice(message.into());},Err(e)=>error(ui,e)}
}
type H=*mut c_void;
#[repr(C)]struct OpenFileName{
    size:u32,owner:H,instance:H,filter:*const u16,custom:*mut u16,max_custom:u32,index:u32,file:*mut u16,max_file:u32,title_file:*mut u16,max_title_file:u32,
    initial:*const u16,title:*const u16,flags:u32,file_offset:u16,extension:u16,default_ext:*const u16,data:isize,hook:H,template:*const u16,reserved:H,reserved2:u32,flags_ex:u32,
}
#[link(name="comdlg32")]extern "system"{fn GetOpenFileNameW(p:*mut OpenFileName)->i32;fn GetSaveFileNameW(p:*mut OpenFileName)->i32;}
pub(crate) fn browse(kind:&str)->Option<String>{
    let mut buf=[0u16;32768];
    let filter=crate::wide(match kind{"backup"=>"EmojiPad deck backup (bundle.json)\0bundle.json\0","diagnostic-export"=>"Diagnostic report (*.txt)\0*.txt\0","profile"=>"Stream Deck profiles (*.streamDeckProfile; *.zip)\0*.streamDeckProfile;*.zip\0","sound"=>"Sound files (*.wav; *.mp3)\0*.wav;*.mp3\0","launch"=>"Applications (*.exe)\0*.exe\0","macro"|"macro-export"=>"EmojiPad macro (*.xml)\0*.xml\0",_=>"Image files\0*.png;*.jpg;*.jpeg;*.bmp;*.ico;*.webp\0All files\0*.*\0"});
    let initial=if matches!(kind,"backup"|"diagnostic-export"){crate::maintenance::data_dir().ok().filter(|p|p.is_dir()).map(|p|crate::wide(&p.to_string_lossy()))}else if kind=="sound"{std::env::var_os("APPDATA").map(|p|std::path::PathBuf::from(p).join("EmojiPad").join("sounds")).filter(|p|p.is_dir()).map(|p|crate::wide(&p.to_string_lossy()))}else if kind=="macro"{std::env::var_os("APPDATA").map(|p|std::path::PathBuf::from(p).join("EmojiPad").join("macros")).filter(|p|p.is_dir()).map(|p|crate::wide(&p.to_string_lossy()))}else{None};
    let mut p:OpenFileName=unsafe{std::mem::zeroed()};p.size=std::mem::size_of::<OpenFileName>() as u32;p.file=buf.as_mut_ptr();p.max_file=buf.len() as u32;p.filter=filter.as_ptr();p.index=1;
    p.owner=unsafe{crate::FindWindowW(ptr::null(),crate::wide("EmojiPad Studio").as_ptr())};
    if let Some(dir)=&initial{p.initial=dir.as_ptr();}
    p.flags=0x00001000|0x00000800|0x00000008|0x00080000; // FILEMUSTEXIST, PATHMUSTEXIST, NOCHANGEDIR, EXPLORER
    let ext=crate::wide(if kind=="diagnostic-export"{"txt"}else{"xml"});
    if matches!(kind,"macro-export"|"diagnostic-export"){p.default_ext=ext.as_ptr();p.flags=0x00000800|0x00000008|0x00080000|0x00000002;}
    if unsafe{if matches!(kind,"macro-export"|"diagnostic-export"){GetSaveFileNameW(&mut p)}else{GetOpenFileNameW(&mut p)}}==0{return None}
    Some(String::from_utf16_lossy(&buf[..buf.iter().position(|&x|x==0).unwrap_or(buf.len())]))
}
fn refresh_macros(ui:&Studio,root:&std::path::Path)->Result<()>{
    ui.set_macro_library_names(strings(macro_library::names(root)?.into_iter().map(Into::into).collect()));
    Ok(())
}
fn replace_macro_text(ui:&Studio,xml:String,done:impl FnOnce(&Studio)+'static){
    let old=ui.get_button_macro_xml();
    let needs_review=!old.is_empty()&&old.as_str()!=xml.as_str();
    let apply=move|u:&Studio|{u.set_button_macro_xml(xml.into());crate::macro_blocks::refresh(u);done(u);};
    if needs_review{
        dialog::confirm(ui,"Replace macro text?","Replace the XML currently in the editor? Assigned deck macros are not changed until you apply and publish.","Replace text",true,apply);
    }else{apply(ui);}
}
fn prompt_target(serial:&str)->bool{
    crate::device_status::read().is_ok_and(|s|s.supports_prompt_v4(serial))
}
fn clean_for_pairing(ui:&Studio,v:&View)->bool{
    if v.draft.dirty||ui.get_profile_import_busy()||ui.get_record_active()||!ui.get_record_preview().is_empty()||ui.get_button_macro_xml()!=ui.get_macro_baseline_xml(){return false}
    let d=&v.draft.pages[v.pi];
    if ui.get_deck_nav_mode().as_str()!=navigation::label(d)||ui.get_deck_nav_data().as_str()!=navigation::data(d)||ui.get_deck_cache_enabled()!=d.sound_cache()||ui.get_deck_name().as_str()!=d.name.as_str()||ui.get_deck_color().as_str()!=d.background_color.as_str()||ui.get_deck_background().as_str()!=d.background_path.as_str()||ui.get_deck_policy().as_str()!=d.visibility.as_str()||ui.get_deck_exe().as_str()!=d.auto_executable.as_str(){return false}
    let mut layout=d.clone();
    if let Some(b)=layout.materialise().get(v.bi){
        // Legacy notepad alias is displayed as a launch action. Compare to
        // the displayed canonical form without modifying the original.
        let mut displayed=b.clone();
        if displayed.action=="notepad"{displayed.action="launch".into();displayed.action_value="notepad.exe".into();}
        if !button_from(ui,&displayed).is_ok_and(|candidate|candidate==displayed){return false}
    }
    true
}
fn pair_review(ui:&Studio,state:&Rc<RefCell<View>>,ticket:crate::onboarding::Ticket)->Result<()>{
    let v=state.borrow();
    if v.draft.bundle.serial==ticket.serial{return Err("This library already belongs to the connected board".into())}
    if !clean_for_pairing(ui,&v){return Err("Apply or discard unsaved edits and save the deck before linking".into())}
    let profile=v.draft.profile()?;
    let old=if v.draft.is_unpaired(){String::new()}else{format!("\nThis library is currently linked to {}. Linking the new board will replace that association (a local backup is kept).\n",v.draft.bundle.serial)};
    let prompt=format!("New EmojiPad detected\n\nConnect your EmojiPad to this computer?\nUSB serial: {}\n\nThis will link {} deck(s), approve {} host button action(s), {} emoji typing, and enable automatic sync. The device's current deck layout may be replaced. Only approve a deck library you trust. Select Not now if you want to review it first.{}",ticket.serial,v.draft.pages.len(),profile.bindings.len(),if profile.emoji{"enable"}else{"leave disabled"},old);
    let state=state.clone();
    dialog::show(ui,"Link new EmojiPad?",&prompt,&["Not now","Link and enable"],false,move|u,n|{
        if n==0{u.set_pair_notice("Not now — link your board later from Device link.".into());return}
        let mut v=state.borrow_mut();
        if let Err(e)=pair_apply(u,&mut v,ticket){u.set_pair_notice(format!("Setup: {e}").into());u.invoke_navigate(4);}
    });
    Ok(())
}
fn pair_apply(ui:&Studio,v:&mut View,ticket:crate::onboarding::Ticket)->Result<()>{
    if v.draft.bundle.serial==ticket.serial||!clean_for_pairing(ui,v){return Err("The library or outstanding edits changed; review again".into())}
    if crate::device_status::read().map_err(|e|e.to_string())?.ticket().as_ref()!=Some(&ticket){return Err("Device or session changed during review; try linking again".into())}
    let selected=v.draft.pages[v.pi].page_id;
    let commit=v.draft.pair(&ticket.serial,selected)?;
    // Publish released its mutex before IPC. The tray independently checks
    // this exact commit and the original live session under the same lock.
    let consent=crate::onboarding::Consent{ticket,actions:commit.actions,bundle:commit.bundle};
    let approval=crate::onboarding::approve(&consent);
    let next=Draft::open(v.draft.root.clone()).map_err(|e|format!("Linked on disk; reopen Studio: {e}"))?;
    v.pi=next.pages.iter().position(|d|d.page_id==selected).unwrap_or(0);
    v.bi=v.bi.min(next.pages[v.pi].clone().materialise().len().saturating_sub(1));v.draft=next;
    show(ui,v);ui.invoke_navigate(4);
    let notice:String=match approval{
        Ok(true)=>"Device linked and profile approved. Automatic sync is enabled; wait for verified deck sync.".into(),
        Ok(false)=>"Device linked and approved, but automatic sync could not be resumed. Resume sync from the tray.".into(),
        Err(e)=>format!("Device linked locally, but approval was not confirmed. {e}"),
    };
    ui.set_deck_notice(format!("{notice} Backup: {}",commit.backup.display()).into());
    ui.set_pair_notice(notice.into());
    Ok(())
}
pub fn install(ui:&Studio){
    let (draft,created)=match decks::root().and_then(Draft::open_or_initialise){Ok(v)=>v,Err(e)=>{ui.set_deck_notice(format!("Deck editor unavailable: {e}. Existing files were not replaced. Recover matching files if this is not a clean install.").into());return}};
    let pi=draft.pages.iter().position(|p|p.page_id==draft.bundle.selected).unwrap_or(0);
    let state=Rc::new(RefCell::new(View{draft,pi,bi:0}));ui.set_deck_loaded(true);show(ui,&state.borrow());ui.set_deck_notice(if created{"Starter deck created. Edit offline or connect your EmojiPad to set it up."}else if state.borrow().draft.is_unpaired(){"Edit and save decks offline. Connect your EmojiPad to set it up."}else{"Select a button, apply edits, then Publish deck. The running tray syncs approved Studio updates."}.into());
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_has_unsaved_deck(move||w.upgrade().is_some_and(|u|!clean_for_pairing(&u,&v.borrow())));}
    // Scan user-selected archives off the UI thread, only during an import.
    // A temporary timer drains its single result; no resident importer worker.
    let import_timer=Rc::new(Timer::default());
    let cancel=Rc::new(RefCell::new(None::<Arc<AtomicBool>>));
    {let (w,cancel)=(ui.as_weak(),cancel.clone());ui.on_cancel_profile_import(move||{
        if let Some(flag)=cancel.borrow().as_ref(){flag.store(true,Ordering::Release);}
        if let Some(u)=w.upgrade(){u.set_deck_notice("Cancelling profile import…".into());}
    });}
    {let (w,v,timer,cancel)=(ui.as_weak(),state.clone(),import_timer.clone(),cancel.clone());ui.on_import_profile(move||{
        let Some(u)=w.upgrade()else{return};
        if dialog::busy(){return}
        if u.get_profile_import_busy(){return}
        // File selection is native; the validated import receives a single themed review.
        let Some(path)=browse("profile")else{return};
        let (root,remaining)={let v=v.borrow();(v.draft.root.clone(),32usize.saturating_sub(v.draft.pages.len()))};
        if remaining==0{error(&u,"Maximum 32 saved pages; delete a page before importing".into());return}
        let stop=Arc::new(AtomicBool::new(false));*cancel.borrow_mut()=Some(stop.clone());
        let (tx,rx)=mpsc::sync_channel(1);let worker_stop=stop.clone();
        if let Err(e)=std::thread::Builder::new().name("profile-import".into()).spawn(move||{
            let result=crate::profile_import::import(std::path::Path::new(&path),&root,remaining,&worker_stop);
            let _=tx.send(result);
        }){*cancel.borrow_mut()=None;error(&u,format!("Cannot start importer: {e}"));return}
        u.set_profile_import_busy(true);u.set_deck_notice("Reading profile and validating embedded assets…".into());
        let (w,v,t,c)=(w.clone(),v.clone(),Rc::downgrade(&timer),cancel.clone());
        timer.start(TimerMode::Repeated,Duration::from_millis(100),move||{
            let result=match rx.try_recv(){Ok(r)=>r,Err(mpsc::TryRecvError::Empty)=>return,Err(mpsc::TryRecvError::Disconnected)=>Err("Importer stopped unexpectedly".into())};
            if let Some(t)=t.upgrade(){t.stop();}
            let cancelled=stop.load(Ordering::Acquire);*c.borrow_mut()=None;
            let Some(u)=w.upgrade()else{return};
            u.set_profile_import_busy(false);
            if cancelled{u.set_deck_notice("Import cancelled — existing decks unchanged.".into());return}
            match result{
                Err(e)=>error(&u,e),
                Ok(mut imported)=>{
                    let review=imported.report.review();let v=v.clone();
                    dialog::show(&u,"Review imported profile",&review,&["Cancel","Import pages"],false,move|u,n|{
                        if n==0{u.set_deck_notice("Import cancelled — existing decks unchanged.".into());return}
                    let mut original=v.borrow_mut();
                    let mut next=View{draft:original.draft.clone(),pi:original.pi,bi:0};
                    // Render all imported pages before accepting. An invalid
                    // asset or profile never changes existing draft or approval.
                    let pages=std::mem::take(&mut imported.decks);
                    let result=next.draft.append_imported_pages(pages).and_then(|first|{
                        next.pi=first;
                        for d in &next.draft.pages[first..]{render::render(d)?;}
                        Ok(())
                    });
                    match result{
                        Ok(())=>{imported.retain_assets();*original=next;show(&u,&original);u.set_deck_notice(format!("{} — draft only. Review inactive buttons, then save or publish.",imported.report.summary().replace('\n'," · ")).into());},
                        Err(e)=>error(&u,e),
                    }
                    });
                }
            }
        });
    });}
    // Starter templates are available even when the personal library is empty
    // or its directory cannot be read. Loading only replaces editor text.
    ui.set_macro_starter_names(strings(macro_library::starter_names().map(Into::into).collect()));
    ui.set_macro_starter_index(0);
    {let w=ui.as_weak();ui.on_load_starter(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        match macro_library::load_starter(u.get_macro_starter_index()){
            Ok((name,xml))=>{
                replace_macro_text(&u,xml,move|u|{
                    u.set_macro_library_name("".into());
                    u.set_macro_notice(format!("Loaded starter: {name}. Edit a copy, save under your own name, or use for button.").into());
                });
            },
            Err(e)=>u.set_macro_notice(format!("Starter macro: {e}").into())
        }
    }});}
    if let Err(e)=macro_library::root().and_then(|p|refresh_macros(ui,&p)){ui.set_macro_notice(format!("Macro library: {e}").into());}
    {let w=ui.as_weak();ui.on_macro_library_op(move|op|{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let result=(||->Result<()>{
            let root=macro_library::root()?;
            let name=u.get_macro_library_name().to_string();
            match op.as_str(){
                "load"=>{let xml=macro_library::load(&root,&name)?;replace_macro_text(&u,xml,|u|u.set_macro_notice("Loaded saved macro into editor. Use for button to assign.".into()));},
                "save"=>{
                    let replace=macro_library::exists(&root,&name)?;
                    let xml=u.get_button_macro_xml().to_string();
                    let save=move|u:&Studio|{
                        let result=macro_library::save(&root,&name,&xml,replace).and_then(|_|refresh_macros(u,&root));
                        match result{Ok(())=>{u.set_macro_library_name(name.trim().into());u.set_macro_notice("Saved to macro library. Deck assignments unchanged.".into());},Err(e)=>u.set_macro_notice(format!("Macro library: {e}").into())}
                    };
                    if replace{dialog::confirm(&u,"Replace saved macro?","Existing button assignments remain unchanged.","Replace macro",true,save);}else{save(&u);}
                },
                "delete"=>{
                    dialog::confirm(&u,"Delete saved macro?","Assigned macros on decks are kept.","Delete macro",true,move|u|{
                        match macro_library::delete(&root,&name).and_then(|_|refresh_macros(u,&root)){
                            Ok(())=>{u.set_macro_library_name("".into());u.set_macro_notice("Saved macro deleted. Deck assignments unchanged.".into());},
                            Err(e)=>u.set_macro_notice(format!("Macro library: {e}").into())
                        }
                    });
                },
                "export"=>{
                    // Validate before opening the Save As dialog; its overwrite prompt is native.
                    let xml=u.get_button_macro_xml();macro_compiler::compile(xml.as_str())?;
                    if let Some(p)=browse("macro-export"){macro_library::export(std::path::Path::new(&p),xml.as_str())?;u.set_macro_notice("Exported macro XML.".into());}
                },
                "refresh"=>refresh_macros(&u,&root)?,
                _=>return Err("Unknown macro library operation".into())
            }
            Ok(())
        })();
        if let Err(e)=result{u.set_macro_notice(format!("Macro library: {e}").into());}
    }});}
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_choose_deck(move|i|{if let Some(u)=w.upgrade(){if dialog::busy(){return}if let Ok(mut v)=v.try_borrow_mut(){if i>=0&&(i as usize)<v.draft.pages.len()&&v.pi!=i as usize{v.pi=i as usize;v.bi=0;show(&u,&v);}}}});}
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_choose_button(move|i|{if let Some(u)=w.upgrade(){if dialog::busy(){return}if let Ok(mut v)=v.try_borrow_mut(){if i>=0&&(i as usize)<v.draft.pages[v.pi].clone().materialise().len()&&v.bi!=i as usize{v.bi=i as usize;show(&u,&v);}}}});}
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_apply_button(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}let mut v=v.borrow_mut();edit(&u,&mut v,|n|{
        let old=n.draft.pages[n.pi].clone().materialise().get(n.bi).cloned().ok_or("Select a button")?;
        let new=button_from(&u,&old)?;let v4=prompt_target(&n.draft.bundle.serial);n.draft.apply_button_target(n.pi,n.bi,new,v4)
    },"Button updated in draft — save or publish deck.");}});}
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_drag_zone(move|i,dx,dy|{if let Some(u)=w.upgrade(){if dialog::busy(){return}if i<0{return}let mut v=v.borrow_mut();
        let i=i as usize;if i>=v.draft.pages[v.pi].clone().materialise().len(){return}
        if dx==0&&dy==0{v.bi=i;show(&u,&v);return}
        edit(&u,&mut v,|n|{let mut b=n.draft.pages[n.pi].clone().materialise()[i].clone();b.x=(b.x+dx).clamp(0,480-b.width);b.y=(b.y+dy).clamp(0,232-b.height);n.bi=i;n.draft.replace_button(n.pi,i,b)},"Button moved in draft.");}});}
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_button_op(move|op|{if let Some(u)=w.upgrade(){
        if dialog::busy(){return}
        let review=op.as_str()=="delete";let v=v.clone();
        let apply=move|u:&Studio|{let mut v=v.borrow_mut();
            edit(u,&mut v,|n|{n.bi=match op.as_str(){"add"=>n.draft.add_button(n.pi,None)?,"duplicate"=>n.draft.add_button(n.pi,Some(n.bi))?,"delete"=>n.draft.delete_button(n.pi,n.bi)?,_=>return Err("Unknown operation".into())};Ok(())},"Button list updated in draft.");
        };
        if review{dialog::confirm(&u,"Delete button?","Remove this button from the draft? Publish the deck when ready.","Delete button",true,apply);}else{apply(&u);}
    }});}
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_page_op(move|op|{if let Some(u)=w.upgrade(){
        if dialog::busy(){return}
        let review=op.as_str()=="delete";let v=v.clone();
        let apply=move|u:&Studio|{let mut v=v.borrow_mut();
            edit(u,&mut v,|n|{n.pi=match op.as_str(){"add"=>n.draft.add_page()?,"obs"=>n.draft.add_obs_page()?,"duplicate"=>n.draft.duplicate_page(n.pi)?,"delete"=>n.draft.delete_page(n.pi)?,_=>return Err("Unknown operation".into())};n.bi=0;Ok(())},"Page list updated in draft.");
        };
        if review{dialog::confirm(&u,"Delete page?","Remove the entire selected page from the draft?","Delete page",true,apply);}else{apply(&u);}
    }});}
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_save_deck_rule(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}let mut v=v.borrow_mut();
        let mut next=View{draft:v.draft.clone(),pi:v.pi,bi:v.bi};let d=&mut next.draft.pages[next.pi];
        let name=u.get_deck_name().to_string();let color=u.get_deck_color().to_string();let bg=u.get_deck_background().to_string();
        let mode=u.get_deck_nav_mode();let icon=u.get_deck_nav_data();
        let nav_changed=mode.as_str()!=navigation::label(d)||icon.as_str()!=navigation::data(d);
        let art=nav_changed||d.name!=name||d.background_color!=color||d.background_path!=bg||d.sound_cache()!=u.get_deck_cache_enabled();
        d.set_sound_cache(u.get_deck_cache_enabled());
        d.name=name;d.background_color=color;d.background_path=bg;d.visibility=u.get_deck_policy().to_string();d.auto_executable=u.get_deck_exe().to_string();
        if nav_changed{if let Err(e)=navigation::set(d,mode.as_str(),icon.as_str()){error(&u,e);return}}
        let live=!art&&!next.draft.dirty;let result=next.draft.validate().and_then(|_|if live{next.draft.save_live_rules()}else{preview(&next).map(|_|())});
        match result{Ok(())=>{if !live{next.draft.dirty=true;}*v=next;show(&u,&v);u.set_deck_notice(if live{"Visibility saved locally. Paired and approved trays apply it automatically."}else{"Page changed in draft — save or publish deck."}.into());},Err(e)=>error(&u,e)}
    }});}
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_move_deck(move|delta|{if let Some(u)=w.upgrade(){if dialog::busy(){return}let mut v=v.borrow_mut();let to=v.pi as i32+delta;if to<0||to as usize>=v.draft.pages.len(){return}
        let mut next=View{draft:v.draft.clone(),pi:to as usize,bi:v.bi};next.draft.pages.swap(v.pi,to as usize);
        let result=if next.draft.dirty{Ok(())}else{next.draft.save_live_rules()};
        match result{Ok(())=>{*v=next;show(&u,&v);u.set_deck_notice("Page order updated.".into());},Err(e)=>error(&u,e)}
    }});}
    {let w=ui.as_weak();ui.on_browse_art(move|which|{if let Some(u)=w.upgrade(){if dialog::busy(){return}if let Some(p)=browse(which.as_str()){match which.as_str(){
        "navigation"=>match navigation::custom(&p).and_then(|data|Ok((navigation::preview(&data)?,data))){Ok((im,data))=>{u.set_deck_nav_data(data.into());u.set_deck_nav_preview(pixels(im));},Err(e)=>error(&u,e)},
        "background"=>u.set_deck_background(p.into()),"launch"|"sound"=>u.set_button_value(p.into()),
        "macro"=>{match macro_library::read_macro(std::path::Path::new(&p)){Ok(x)=>{replace_macro_text(&u,x,|u|u.set_macro_notice("Macro imported. Save to library, or use for button.".into()));},Err(e)=>u.set_macro_notice(e.into())}},
        _=>u.set_button_image(p.into()),
    }}}});}
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_reset_navigation_icon(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}let v=v.borrow();let d=&v.draft.pages[v.pi];
        match navigation::default_icon(d).and_then(|data|Ok((navigation::preview(&data)?,data))){Ok((im,data))=>{u.set_deck_nav_data(data.into());u.set_deck_nav_preview(pixels(im));},Err(e)=>error(&u,e)}
    }});}
    {let w=ui.as_weak();ui.on_validate_macro(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let v4=prompt_target(u.get_library_serial().as_str());
        match macro_compiler::compile_target(u.get_button_macro_xml().as_str(),v4){
            Ok((blob,long))=>{u.set_macro_notice(format!("Valid EMAC v{} — {} instructions / {} bytes{}",blob[4],(blob.len()-16)/8,blob.len(),if long&&v4{" — Tap uses default; long press asks."}else if long{" — Long press saved; upgrade on a verified 10.15B or newer board."}else{""}).into());},
            Err(e)=>u.set_macro_notice(format!("Invalid macro: {e}").into())
        }
    }});}
    {let w=ui.as_weak();ui.on_use_macro(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        if !u.get_button_selected(){return}
        let v4=prompt_target(u.get_library_serial().as_str());
        match macro_compiler::compile_target(u.get_button_macro_xml().as_str(),v4){
            Ok((_,long))=>{u.set_button_action("macro".into());u.set_deck_notice(if long&&v4{"Long-press prompt ready — Apply button changes and Publish deck."}else if long{"Long press saved; connect upgraded firmware to enable it. Apply and publish."}else{"Macro ready — Apply button changes, then save or publish deck."}.into());u.invoke_navigate(0);},
            Err(e)=>u.set_macro_notice(format!("Invalid macro: {e}").into())
        }
    }});}
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_publish_deck(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}let mut v=v.borrow_mut();if !v.draft.dirty{return}
        let selected=v.draft.pages[v.pi].page_id;let root=v.draft.root.clone();let offline=v.draft.is_unpaired();
        match v.draft.publish(selected){Ok((backup,trusted))=>{match Draft::open(root){Ok(draft)=>{v.pi=draft.pages.iter().position(|d|d.page_id==selected).unwrap_or(0);v.bi=0;v.draft=draft;show(&u,&v);u.set_deck_notice(format!("{}. Backup: {}",if offline{"Saved offline — pair your board in Device link when ready"}else if trusted{"Published — automatic sync when enabled; check Device link"}else{"Published — approve this profile once in the tray"},backup.display()).into());},Err(e)=>error(&u,format!("Published, reopen Studio: {e}"))}},Err(e)=>error(&u,e)}
    }});}
    // Explicit migration of saved source; no silent change to macro behaviour
    // after a flash. Draft publication still creates its normal backup.
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_upgrade_prompts(move||{if let Some(u)=w.upgrade(){
        if dialog::busy(){return}
        let state=v.clone();let v=v.borrow();
        let result=(||->Result<()>{
            if !prompt_target(&v.draft.bundle.serial){return Err("Connect the linked EmojiPad running firmware 10.15B or newer with EMAC v4.".into())}
            if !clean_for_pairing(&u,&v){return Err("Apply/save or discard outstanding edits before upgrading saved macros.".into())}
            let mut next=v.draft.clone();let count=next.upgrade_prompts()?;
            if count==0{u.set_prompt_upgrade_notice("No saved long-press macros need upgrading.".into());return Ok(())}
            dialog::confirm(&u,"Upgrade saved macros?",&format!("Upgrade {count} saved long-press macro(s)? Tap will use the default; hold and release will ask. Always-prompt and other macros remain unchanged. This prepares a draft; Publish deck to sync."),"Upgrade macros",false,move|u|{
                let mut v=state.borrow_mut();
                if !prompt_target(&v.draft.bundle.serial)||!clean_for_pairing(u,&v){u.set_prompt_upgrade_notice("Linked board or edits changed; retry.".into());return}
                if let Err(e)=next.validate(){u.set_prompt_upgrade_notice(e.into());return}
                v.draft=next;show(u,&v);
                u.set_prompt_upgrade_notice(format!("{count} macro(s) upgraded in draft. Publish deck to sync.").into());
                u.set_deck_notice(format!("{count} saved long-press macro(s) upgraded — Publish deck to sync.").into());
                u.invoke_navigate(0);
            });Ok(())
        })();
        if let Err(e)=result{u.set_prompt_upgrade_notice(e.into());}
    }});}
    // Manual linking is always available after the automatic offer was declined.
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_pair_deck(move||{if let Some(u)=w.upgrade(){
        if dialog::busy(){return}
        let result=(||->Result<()>{
            let ticket=crate::device_status::read().map_err(|e|e.to_string())?.ticket().ok_or("Connect a verified board using the current EmojiPad Tray")?;
            pair_review(&u,&v,ticket)
        })();
        if let Err(e)=result{u.set_pair_notice(format!("Setup: {e}").into());}
    }});}
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_check_onboarding(move||{if let Some(u)=w.upgrade(){
        if dialog::busy(){return}
        let Ok(view)=v.try_borrow() else{return};
        // Check the cheap snapshot first; never clone macro drafts on normal
        // reconnects. Do not interrupt unsaved edits or recording.
        let Some(ticket)=crate::device_status::read().ok().and_then(|s|s.ticket()) else{return};
        if view.draft.bundle.serial==ticket.serial||!clean_for_pairing(&u,&view)||!crate::onboarding::claim(&ticket){return}
        drop(view);
        // Only now restore/raise the window: Studio may have been minimised.
        let hwnd=crate::studio_hwnd();if !hwnd.is_null(){unsafe{if crate::IsIconic(hwnd)!=0{crate::ShowWindow(hwnd,9);}crate::SetForegroundWindow(hwnd);}}
        if let Err(e)=pair_review(&u,&v,ticket){u.set_pair_notice(format!("Setup: {e}").into());u.invoke_navigate(4);}
    }});}
    {let (w,v)=(ui.as_weak(),state.clone());ui.on_discard_deck(move||{if let Some(u)=w.upgrade(){if dialog::busy(){return}
        let v=v.clone();dialog::confirm(&u,"Discard draft?","Discard applied draft edits and reload the published deck?","Discard draft",true,move|u|{
            let mut v=v.borrow_mut();
            match Draft::open(v.draft.root.clone()){Ok(draft)=>{v.draft=draft;v.pi=0;v.bi=0;show(u,&v);u.set_deck_notice("Reloaded published library.".into());},Err(e)=>error(u,e)}
        });
    }});}

}
#[cfg(test)]mod tests{use super::*;#[test]fn dialog_abi(){assert_eq!(std::mem::size_of::<OpenFileName>(),152);}}
