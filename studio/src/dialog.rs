// One modal at a time. UI continuations run after the overlay closes, not
// through a nested Slint loop or while another callback holds a RefCell borrow.
use crate::{Studio,dialog_ipc,maintenance_receipt};
use slint::ComponentHandle;
use std::cell::RefCell;
type Answer=Box<dyn FnOnce(&Studio,usize)>;
struct Pending{answer:Answer,remote:Option<dialog_ipc::Reviewed>,count:usize}
thread_local!{
    static PENDING:RefCell<Option<Pending>>=const{RefCell::new(None)};
    static LAST_RESULT:RefCell<String>=const{RefCell::new(String::new())};
}
pub fn busy()->bool{PENDING.with(|x|x.borrow().is_some())}
fn show_inner(ui:&Studio,title:&str,body:&str,buttons:&[&str],danger:bool,remote:Option<dialog_ipc::Reviewed>,answer:Answer)->bool{
    if busy()||buttons.is_empty()||buttons.len()>3{return false}
    ui.set_dialog_title(title.into());ui.set_dialog_body(body.into());ui.set_dialog_danger(danger);
    ui.set_dialog_first(buttons[0].into());ui.set_dialog_second(buttons.get(1).copied().unwrap_or("").into());
    ui.set_dialog_third(buttons.get(2).copied().unwrap_or("").into());ui.set_dialog_index(0);
    PENDING.with(|x|*x.borrow_mut()=Some(Pending{answer,remote,count:buttons.len()}));
    ui.set_dialog_open(true);ui.invoke_focus_dialog();true
}
pub fn show(ui:&Studio,title:&str,body:&str,buttons:&[&str],danger:bool,answer:impl FnOnce(&Studio,usize)+'static)->bool{
    show_inner(ui,title,body,buttons,danger,None,Box::new(answer))
}
pub fn confirm(ui:&Studio,title:&str,body:&str,action:&str,danger:bool,answer:impl FnOnce(&Studio)+'static)->bool{
    show(ui,title,body,&["Cancel",action],danger,move|u,n|{if n==1{answer(u)}})
}
pub fn answer(ui:&Studio,n:usize){
    let pending=PENDING.with(|x|{
        let mut x=x.borrow_mut();if x.as_ref().is_none_or(|p|n>=p.count){return None}x.take()
    });
    let Some(p)=pending else{return};ui.set_dialog_open(false);
    (p.answer)(ui,n);
}
pub fn install(ui:&Studio){
    if let Some(key)=maintenance_receipt::load(){ui.set_update_dismissed(key.into());}
    let w=ui.as_weak();ui.on_dismiss_update(move||{if let Some(u)=w.upgrade(){
        if let Some(key)=maintenance_receipt::key(u.get_update_id().as_str(),u.get_update_state().as_str()){
            dismiss_result(&u,&key);
        }
    }});
    let w=ui.as_weak();ui.on_dialog_answer(move|n|{if let Some(u)=w.upgrade(){if n>=0{answer(&u,n as usize);}}});
}
// Reuse Studio's existing one-second snapshot timer. No second GUI or
// resident IPC thread. The tray retains the original reviewed bytes in RAM.
pub fn poll(ui:&Studio){
    let fresh=dialog_ipc::read();
    let stale=PENDING.with(|x|x.borrow().as_ref().and_then(|p|p.remote.as_ref()).is_some_and(|old|
        fresh.as_ref().is_none_or(|new|new.hash!=old.hash)));
    if stale{
        PENDING.with(|x|{x.borrow_mut().take();});ui.set_dialog_open(false);
        ui.set_maintenance_notice("Previous request expired or was cancelled. No approval sent.".into());
    }
    if busy()||ui.get_record_active()||ui.get_profile_import_busy(){return}
    let Some(r)=fresh else{return};let p=r.prompt.clone();let buttons=p.buttons.iter().map(String::as_str).collect::<Vec<_>>();
    let reply=r.clone();
    show_inner(ui,&p.title,&p.body,&buttons,p.danger,Some(r),Box::new(move|u,n|{
        if !reply.reply(n){u.set_maintenance_notice("The tray no longer accepts that request. Check the status before retrying.".into());}
    }));
}
fn dismiss_result(ui:&Studio,key:&str){
    ui.set_update_dismissed(key.into());
    if let Err(e)=maintenance_receipt::save(key){
        ui.set_maintenance_notice(format!("Result dismissed for this session: {e}").into());
    }
}
pub fn result(ui:&Studio){
    if busy()||ui.get_record_active()||ui.get_profile_import_busy(){return}
    let state=ui.get_update_state();if !matches!(state.as_str(),"success"|"failed"|"cancelled"|"unknown"){return}
    let Some(key)=maintenance_receipt::key(ui.get_update_id().as_str(),state.as_str())else{return};
    if ui.get_update_dismissed().as_str()==key.as_str(){return}
    if LAST_RESULT.with(|x|x.borrow().as_str()==key.as_str()){return}
    let title=match state.as_str(){"success"=>"Firmware maintenance complete","cancelled"=>"Firmware maintenance cancelled",_=>"Firmware maintenance stopped"};
    let detail=ui.get_update_detail().to_string();let failed=state.as_str()!="success"&&state.as_str()!="cancelled";
    let reviewed=key.clone();
    if show(ui,title,&detail,&["Close","View log folder"],failed,move|u,n|{
        // Acknowledge the exact reviewed outcome, not a newer result that
        // may have arrived while the dialog was open.
        dismiss_result(u,&reviewed);if n==1{u.invoke_open_maintenance_folder(true);}
    }){LAST_RESULT.with(|x|*x.borrow_mut()=key);}
}
