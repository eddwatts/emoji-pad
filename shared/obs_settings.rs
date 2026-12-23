// OBS settings use the same current-user DPAPI format as Configure-OBS.ps1.
use std::{io::Read,path::PathBuf};
use base64::{engine::general_purpose::STANDARD,Engine as _};
use serde_json::{json,Value};
type R<T>=Result<T,String>;
pub const RELOAD:u32=0x8063;
pub struct Settings{pub port:u16,pub encrypted:String}
pub fn load()->R<Settings>{
    let new=crate::actions::profile_path().map_err(|_|"LOCALAPPDATA unavailable")?.with_file_name("obs-v4.json");
    let path=if new.try_exists().map_err(|_|"OBS configuration unavailable")?{new}else if let Some(old)=std::env::var_os("APPDATA"){PathBuf::from(old).join("EmojiPad").join("obs.json")}else{return Ok(Settings{port:4455,encrypted:String::new()})};
    if !path.try_exists().map_err(|_|"OBS configuration unavailable")?{return Ok(Settings{port:4455,encrypted:String::new()});}
    let mut data=Vec::new();std::fs::File::open(path).map_err(|_|"OBS configuration unavailable")?.take(65537).read_to_end(&mut data).map_err(|_|"OBS configuration unavailable")?;
    parse(&data)
}
fn parse(data:&[u8])->R<Settings>{
    if data.len()>65536{return Err("OBS configuration too large".into());}
    let v:Value=serde_json::from_slice(data.strip_prefix(&[0xef,0xbb,0xbf]).unwrap_or(data)).map_err(|_|"Invalid OBS configuration")?;
    if !v.is_object(){return Err("Invalid OBS configuration".into());}
    let port=match v.get("Port"){Some(x)=>x.as_u64().ok_or("Invalid OBS port")?,None=>4455};
    if !(1..=65535).contains(&port){return Err("Invalid OBS port".into());}
    let encrypted=match v.get("EncryptedPassword"){Some(x)=>x.as_str().ok_or("Invalid encrypted OBS password")?,None=>""};
    Ok(Settings{port:port as u16,encrypted:encrypted.to_owned()})
}
// Blank keeps previous credential; explicit clear disables the credential.
pub fn save(port:u16,password:&[u8],clear:bool)->R<()>{
    if port==0||password.len()>4096{return Err("Invalid OBS port or password length".into())}
    let encrypted=if clear{String::new()}else if password.is_empty(){load()?.encrypted}else{STANDARD.encode(crate::trust::protect(password)?)};
    let path=crate::actions::profile_path().map_err(|e|e.to_string())?.with_file_name("obs-v4.json");
    crate::device_options::atomic_write(&path,&serde_json::to_vec(&json!({"Port":port,"EncryptedPassword":encrypted})).map_err(|e|e.to_string())?)
}

#[cfg(test)]mod tests{
    use super::*;
    #[test]fn legacy_format_and_bounds(){
        let ok=parse(br#"{"Port":4455,"EncryptedPassword":"abc"}"#).unwrap();
        assert_eq!(ok.port,4455);assert_eq!(ok.encrypted,"abc");
        assert_eq!(parse(b"{}").unwrap().port,4455);
        for bad in [br#"{"Port":0}"#.as_slice(),br#"{"Port":65536}"#.as_slice(),br#"{"Port":"4455"}"#.as_slice(),br#"{"EncryptedPassword":12}"#.as_slice()]{assert!(parse(bad).is_err());}
        assert!(parse(&vec![0;65537]).is_err());
    }
    #[test]fn current_user_encryption(){
        use zeroize::Zeroize;
        let mut plain=b"test OBS password".to_vec();
        let encrypted=crate::trust::protect(&plain).unwrap();
        assert_ne!(encrypted,plain);
        let mut decrypted=crate::trust::unprotect(&encrypted).unwrap();
        assert_eq!(plain,decrypted);plain.zeroize();decrypted.zeroize();
    }
}
