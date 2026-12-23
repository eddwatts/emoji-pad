// Bounded local UI request; the display file is not an executable command or
// persisted approval. Tray checks the exact bytes and consumes a reply once.
use serde::{Serialize,Deserialize};
use sha2::{Sha256,Digest};
use std::{ffi::c_void,path::PathBuf,ptr,time::{SystemTime,UNIX_EPOCH}};
type H=*mut c_void;
pub const SHOW:u32=0x8060;
const TAG:usize=0x45504431;
pub const MAX:usize=32768;
pub const TTL:u64=300;
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Prompt{
    pub tray_pid:u32,pub id:u64,pub expires:u64,pub title:String,pub body:String,
    // Index zero always cancels/dismisses. Positive indices are specific
    // choices, never generic Yes/No codes.
    pub buttons:Vec<String>,pub danger:bool,
}
impl Prompt{
    pub fn accepts(&self,hash:[u8;32],r:&Reply)->bool{
        self.valid()&&r.pid==self.tray_pid&&r.id==self.id&&r.hash==hash&&r.choice<self.buttons.len()
    }
    pub fn valid(&self)->bool{
        self.tray_pid!=0&&self.id!=0&&self.expires>=now()&&self.expires<=now()+TTL&&
        !self.title.is_empty()&&self.title.len()<=160&&self.body.len()<=24000&&
        (1..=3).contains(&self.buttons.len())&&self.buttons.iter().all(|b|!b.is_empty()&&b.len()<=100)
    }
}
pub fn now()->u64{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()}
pub fn digest(bytes:&[u8])->[u8;32]{Sha256::digest(bytes).into()}
pub fn path()->Result<PathBuf,String>{
    Ok(crate::decks::root()?.parent().ok_or("Missing data folder")?.join("studio-dialog-v1.json"))
}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
#[repr(C)]struct CopyData{tag:usize,size:u32,data:*const u8}
#[link(name="user32")]extern "system"{
    fn FindWindowW(class:*const u16,title:*const u16)->H;
    fn GetWindowThreadProcessId(hwnd:H,pid:*mut u32)->u32;
    fn SendMessageTimeoutW(hwnd:H,msg:u32,w:usize,l:isize,flags:u32,timeout:u32,result:*mut usize)->isize;
}
pub fn tray_window()->Option<(H,u32)>{
    let h=unsafe{FindWindowW(wide(crate::onboarding::CLASS).as_ptr(),ptr::null())};let mut pid=0;
    (!h.is_null()&&unsafe{GetWindowThreadProcessId(h,&mut pid)}!=0&&pid!=0).then_some((h,pid))
}
#[derive(Clone)]
pub struct Reviewed{pub prompt:Prompt,pub hash:[u8;32]}
pub fn read()->Option<Reviewed>{
    let (_,pid)=tray_window()?;
    let bytes=crate::decks::read_limited(&path().ok()?,MAX).ok()?;
    let p:Prompt=serde_json::from_slice(&bytes).ok()?;
    if p.tray_pid!=pid||!p.valid(){return None}
    Some(Reviewed{prompt:p,hash:digest(&bytes)})
}
impl Reviewed{
    pub fn reply(&self,choice:usize)->bool{
        if choice>=self.prompt.buttons.len()||!self.prompt.valid(){return false}
        let Some((h,pid))=tray_window()else{return false};if pid!=self.prompt.tray_pid{return false}
        let sender=unsafe{FindWindowW(ptr::null(),wide(crate::onboarding::STUDIO_TITLE).as_ptr())};let mut spid=0;
        if sender.is_null()||unsafe{GetWindowThreadProcessId(sender,&mut spid)}==0||spid!=std::process::id(){return false}
        let mut b=[0u8;45];b[..4].copy_from_slice(&pid.to_le_bytes());b[4..12].copy_from_slice(&self.prompt.id.to_le_bytes());b[12..44].copy_from_slice(&self.hash);b[44]=choice as u8;
        let packet=CopyData{tag:TAG,size:b.len() as u32,data:b.as_ptr()};let mut result=0;
        unsafe{SendMessageTimeoutW(h,0x4a,sender as usize,&packet as *const CopyData as isize,0x23,1500,&mut result)!=0&&result==1}
    }
}
pub struct Reply{pub pid:u32,pub id:u64,pub hash:[u8;32],pub choice:usize}
pub unsafe fn receive(w:usize,l:isize)->Option<Reply>{
    if l==0||w==0||FindWindowW(ptr::null(),wide(crate::onboarding::STUDIO_TITLE).as_ptr())!=w as H{return None}
    let p=&*(l as *const CopyData);
    if p.tag!=TAG||p.size!=45||p.data.is_null(){return None}
    let b=std::slice::from_raw_parts(p.data,45);
    Some(Reply{pid:u32::from_le_bytes(b[..4].try_into().ok()?),id:u64::from_le_bytes(b[4..12].try_into().ok()?),hash:b[12..44].try_into().ok()?,choice:b[44] as usize})
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_review_and_cancel(){
        let mut p=Prompt{tray_pid:123,id:7,expires:now()+60,title:"Review".into(),body:"Test".into(),buttons:vec!["Cancel".into(),"Verify".into(),"Install".into()],danger:true};
        let hash=digest(&serde_json::to_vec(&p).unwrap());
        let mut r=Reply{pid:123,id:7,hash,choice:0};
        assert!(p.accepts(hash,&r));
        r.choice=2;assert!(p.accepts(hash,&r));
        r.choice=3;assert!(!p.accepts(hash,&r));
        r.choice=1;r.id=8;assert!(!p.accepts(hash,&r));
        r.id=7;r.pid=124;assert!(!p.accepts(hash,&r));
        r.pid=123;r.hash=[0;32];assert!(!p.accepts(hash,&r));
        r.hash=hash;p.expires=now().saturating_sub(1);assert!(!p.accepts(hash,&r));
    }
}
