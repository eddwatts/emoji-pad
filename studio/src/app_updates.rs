// On-demand GitHub stable release lookup. No background polling, downloads,
// credentials, child processes, or installer execution. A trusted repository
// is supplied by the builder, not taken from a remote response.
use serde::Deserialize;
use std::{ffi::c_void,ptr,time::{Duration,Instant}};
const MAX_REPLY:usize=512*1024;
pub const VERSION:&str=env!("CARGO_PKG_VERSION");
pub fn repository()->Option<&'static str>{
    option_env!("EMOJIPAD_RELEASE_REPO").map(str::trim).filter(|r|valid_repo(r))
}
fn valid_repo(r:&str)->bool{
    let Some((owner,name))=r.split_once('/')else{return false};
    let valid=|v:&str|!v.is_empty()&&v.len()<=100&&v!="."&&v!=".."&&v.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'-'|b'_'|b'.'));
    valid(owner)&&valid(name)
}
fn version(v:&str)->Option<[u16;3]>{
    let mut parts=v.strip_prefix('v').unwrap_or(v).split('.');
    let mut n=[0;3];for x in &mut n{
        let s=parts.next()?;if s.is_empty()||s.len()>3||!s.bytes().all(|b|b.is_ascii_digit())||(s.len()>1&&s.starts_with('0')){return None}
        *x=s.parse().ok()?;
    }
    if parts.next().is_some(){return None}Some(n)
}
#[derive(Deserialize)]struct Asset{name:String,#[serde(default)]digest:Option<String>}
#[derive(Deserialize)]struct Release{tag_name:String,draft:bool,prerelease:bool,assets:Vec<Asset>}
pub struct Report{pub text:String,pub open:bool}
fn evaluate(bytes:&[u8],local:&str)->Result<Report,String>{
    if bytes.len()>MAX_REPLY{return Err("Release response too large".into())}
    let release:Release=serde_json::from_slice(bytes).map_err(|_|"Invalid release response".to_string())?;
    if release.draft||release.prerelease{return Err("No stable release published".into())}
    let remote=version(&release.tag_name).ok_or("Release tag is not a supported stable version")?;
    let current=version(local).ok_or("Invalid local version")?;
    let number=format!("{}.{}.{}",remote[0],remote[1],remote[2]);
    if remote<=current{
        return Ok(Report{text:if remote==current{format!("You are up to date ({local}).")}else{format!("Installed {local} is newer than published {number}.")},open:false});
    }
    let expected=format!("EmojiPad-Rust-Setup-{number}-win-x64.exe");
    let mut matching=release.assets.iter().filter(|a|a.name==expected);
    let Some(asset)=matching.next()else{return Ok(Report{text:format!("Release {number} exists, but no matching Windows installer is published yet."),open:false})};
    if matching.next().is_some(){return Err("Ambiguous Windows installer assets".into())}
    let digest=asset.digest.as_deref().and_then(|s|s.strip_prefix("sha256:")).filter(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit()));
    let text=match digest{
        Some(d)=>format!("Update {number} available. Download {expected} from the release page. SHA-256: {d}"),
        None=>format!("Update {number} available. Download {expected} from the release page; no SHA-256 digest supplied by GitHub. Verify the publisher before running it."),
    };
    Ok(Report{text,open:true})
}
type H=*mut c_void;
#[link(name="winhttp")]extern "system"{
    fn WinHttpOpen(agent:*const u16,access:u32,proxy:*const u16,bypass:*const u16,flags:u32)->H;
    fn WinHttpConnect(session:H,host:*const u16,port:u16,reserved:u32)->H;
    fn WinHttpOpenRequest(conn:H,verb:*const u16,path:*const u16,version:*const u16,referer:*const u16,accept:*const *const u16,flags:u32)->H;
    fn WinHttpSetTimeouts(h:H,resolve:i32,connect:i32,send:i32,receive:i32)->i32;
    fn WinHttpSetOption(h:H,option:u32,value:*const c_void,len:u32)->i32;
    fn WinHttpSendRequest(h:H,headers:*const u16,len:u32,data:*mut c_void,data_len:u32,total:u32,context:usize)->i32;
    fn WinHttpReceiveResponse(h:H,reserved:*mut c_void)->i32;
    fn WinHttpQueryHeaders(h:H,level:u32,name:*const u16,buffer:*mut c_void,len:*mut u32,index:*mut u32)->i32;
    fn WinHttpReadData(h:H,buffer:*mut c_void,size:u32,read:*mut u32)->i32;
    fn WinHttpCloseHandle(h:H)->i32;
}
struct Handle(H);
impl Handle{fn new(h:H)->Result<Self,String>{if h.is_null(){Err(network_error())}else{Ok(Self(h))}}}
impl Drop for Handle{fn drop(&mut self){unsafe{WinHttpCloseHandle(self.0);}}}
fn network_error()->String{format!("Update check network error: {}",std::io::Error::last_os_error())}
fn ok(r:i32)->Result<(),String>{if r==0{Err(network_error())}else{Ok(())}}
fn fetch(repo:&str)->Result<Vec<u8>,String>{
    if !valid_repo(repo){return Err("Invalid release repository".into())}
    let path=crate::wide(&format!("/repos/{repo}/releases/latest"));
    let agent=crate::wide(&format!("EmojiPadStudio/{VERSION}"));
    let host=crate::wide("api.github.com");let get=crate::wide("GET");
    let headers=crate::wide("Accept: application/vnd.github+json\r\n");
    unsafe{
        let session=Handle::new(WinHttpOpen(agent.as_ptr(),4,ptr::null(),ptr::null(),0))?;
        ok(WinHttpSetTimeouts(session.0,5000,5000,5000,5000))?;
        let conn=Handle::new(WinHttpConnect(session.0,host.as_ptr(),443,0))?;
        let request=Handle::new(WinHttpOpenRequest(conn.0,get.as_ptr(),path.as_ptr(),ptr::null(),ptr::null(),ptr::null(),0x00800000))?;
        // WINHTTP_OPTION_REDIRECT_POLICY = 88; NEVER = 0. Reject redirects;
        // keep the connection on the explicitly selected HTTPS origin.
        let never=0u32;ok(WinHttpSetOption(request.0,88,(&never as *const u32).cast(),4))?;
        ok(WinHttpSendRequest(request.0,headers.as_ptr(),u32::MAX,ptr::null_mut(),0,0,0))?;
        ok(WinHttpReceiveResponse(request.0,ptr::null_mut()))?;
        let mut status=0u32;let mut len=4u32;
        ok(WinHttpQueryHeaders(request.0,19|0x20000000,ptr::null(),(&mut status as *mut u32).cast(),&mut len,ptr::null_mut()))?;
        if status!=200{return Err(match status{404=>"No public stable release found (or repository not published).".into(),403|429=>"GitHub rate limit or access restriction; try later.".into(),_=>format!("GitHub returned HTTP {status}")})}
        let deadline=Instant::now()+Duration::from_secs(12);
        let mut reply=Vec::new();let mut buf=[0u8;8192];
        loop{
            if Instant::now()>deadline{return Err("Update response timed out".into())}
            let mut n=0;
            ok(WinHttpReadData(request.0,buf.as_mut_ptr().cast(),buf.len() as u32,&mut n))?;
            if n==0{break}
            if n as usize>buf.len()||reply.len()+n as usize>MAX_REPLY{return Err("Release response too large".into())}
            reply.extend_from_slice(&buf[..n as usize]);
        }
        Ok(reply)
    }
}
pub fn check()->Result<Report,String>{
    let repo=repository().ok_or("No trusted GitHub release repository configured for this build.")?;
    evaluate(&fetch(repo)?,VERSION)
}
pub fn open_releases()->Result<(),String>{
    let repo=repository().ok_or("No trusted release repository configured.")?;
    // Construct a fixed HTTPS browser destination, never use a supplied asset URL.
    let url=crate::wide(&format!("https://github.com/{repo}/releases/latest"));
    let verb=crate::wide("open");
    #[link(name="shell32")]extern "system"{fn ShellExecuteW(h:H,verb:*const u16,file:*const u16,params:*const u16,dir:*const u16,show:i32)->isize;}
    if unsafe{ShellExecuteW(crate::studio_hwnd(),verb.as_ptr(),url.as_ptr(),ptr::null(),ptr::null(),1)}<=32{return Err("Could not open the release page".into())}Ok(())
}
#[cfg(test)]mod tests{
    use super::*;
    fn release(tag:&str,asset:&str)->Vec<u8>{
        serde_json::json!({"tag_name":tag,"draft":false,"prerelease":false,"assets":[{"name":asset}]}).to_string().into_bytes()
    }
    #[test]fn versions_and_repo(){
        assert!(valid_repo("example-owner/EmojiPad"));assert!(!valid_repo("foo/../bar"));assert!(!valid_repo("https://github.com/a/b"));assert!(!valid_repo("foo/bar?x"));
        assert!(version("v0.11.10")>version("0.11.9"));assert_eq!(version("0.11.4-beta"),None);assert_eq!(version("01.11.4"),None);
    }
    #[test]fn stable_release_only(){
        assert!(evaluate(&release("v0.11.10","EmojiPad-Rust-Setup-0.11.10-win-x64.exe"),"0.11.5").unwrap().open);
        for (tag,asset) in [("v0.11.5","EmojiPad-Rust-Setup-0.11.5-win-x64.exe"),("v0.11.4","EmojiPad-Rust-Setup-0.11.4-win-x64.exe"),("v0.11.6","wrong.exe")]{
            assert!(!evaluate(&release(tag,asset),"0.11.5").unwrap().open);
        }
        assert!(evaluate(b"{\"tag_name\":\"v0.12.0\",\"draft\":false,\"prerelease\":true,\"assets\":[]}","0.11.5").is_err());
        assert!(evaluate(&vec![0;MAX_REPLY+1],"0.11.5").is_err());
    }
}
