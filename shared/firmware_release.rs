// Firmware versions and hardware identity are deliberately independent.
// Legacy suffixes are only interpreted for the old 10.x release family.
use std::{path::{Path,PathBuf},io::Read};
pub const BOARD_C:&str="JC4827W543C";
pub const BOARD_R:&str="JC4827W543R";
pub const OPEN_BUNDLED:u32=0x8059;
#[derive(Debug,Copy,Clone,PartialEq,Eq,PartialOrd,Ord)]
pub struct Version(pub u16,pub u16,pub u16,pub u16);
fn number(s:&str)->Option<u16>{
    if s.is_empty()||!s.bytes().all(|b|b.is_ascii_digit())||(s.len()>1&&s.starts_with('0')){return None}
    s.parse().ok()
}
pub fn numeric(s:&str)->Option<Version>{
    if s.len()>8{return None}
    let mut parts=s.split('.');
    let v=Version(number(parts.next()?)?,number(parts.next()?)?,number(parts.next()?)?,0);
    if parts.next().is_some()||v<Version(10,17,0,0){return None}Some(v)
}
fn legacy(s:&str)->Option<(Version,&'static str)>{
    if s.len()>8{return None}
    let (s,board)=s.strip_suffix("-R").map_or((s,BOARD_C),|v|(v,BOARD_R));
    let tail=s.strip_prefix("10.")?;
    let n=tail.bytes().take_while(u8::is_ascii_digit).count();
    let minor=number(&tail[..n])?;
    if !(13..=16).contains(&minor){return None}
    let suffix=&tail[n..];
    let (stage,patch)=if suffix.is_empty(){(0,0)}else{
        let letter=*suffix.as_bytes().first()?;
        if !letter.is_ascii_uppercase(){return None}
        (u16::from(letter-b'A'+1),if suffix.len()==1{0}else{number(&suffix[1..])?})
    };
    // R was first supported in 10.15C.
    let v=Version(10,minor,stage,patch);
    if board==BOARD_R&&v<Version(10,15,3,0){return None}Some((v,board))
}
pub fn parse(s:&str)->Option<Version>{numeric(s).or_else(||legacy(s).map(|(v,_)|v))}
pub fn legacy_board(s:&str)->Option<&'static str>{legacy(s).map(|(_,b)|b)}
pub fn known_board(s:&str)->bool{matches!(s,BOARD_C|BOARD_R)}
pub fn diagnostic_board(version:&str,code:u8)->Option<&'static str>{
    if numeric(version).is_some(){return match code{b'C'=>Some(BOARD_C),b'R'=>Some(BOARD_R),_=>None}}
    let b=legacy_board(version)?;
    if code==0||code==b.as_bytes()[10]{Some(b)}else{None}
}
pub fn valid_board(version:&str,board:&str)->bool{
    if numeric(version).is_some(){known_board(board)}else{legacy_board(version)==Some(board)}
}
pub fn prompt_v4(s:&str)->bool{parse(s).is_some_and(|v|v>=Version(10,15,2,0))}
pub fn newer(installed:&str,available:&str)->bool{
    matches!((parse(installed),numeric(available)),(Some(a),Some(b)) if b>a)
}
pub fn package_path(dir:&Path,board:&str)->Option<PathBuf>{
    known_board(board).then(||dir.join(format!("EmojiPad-{board}.epfw")))
}
// A tiny build-produced index is advisory only. Tray revalidates the entire
// package, exact board, running version and consent before any reset.
pub fn bundled_version(dir:&Path,installed:&str,board:&str)->Option<String>{
    if !valid_board(installed,board)||!package_path(dir,board)?.is_file(){return None}
    let mut s=String::new();
    std::fs::File::open(dir.join("version.txt")).ok()?.take(33).read_to_string(&mut s).ok()?;
    if s.len()>32{return None}
    let v=s.trim();
    newer(installed,v).then(||v.to_owned())
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn ordering(){assert!(newer("10.16B-R","10.17.0"));assert!(newer("10.17.9","10.17.10"));assert!(!newer("10.17.10","10.17.9"));assert!(!newer("10.17.0","10.17.0"));assert!(!newer("garbage","10.17.0"));assert!(!newer("10.17.0","10.17.1-R"));}
    #[test]fn identity(){assert_eq!(diagnostic_board("10.16B-R",0),Some(BOARD_R));assert_eq!(diagnostic_board("10.17.0",b'R'),Some(BOARD_R));assert_eq!(diagnostic_board("10.17.0",0),None);assert_eq!(diagnostic_board("10.16B",b'R'),None);assert_eq!(legacy_board("10.17.0"),None);}
    #[test]fn bundled_index(){
        let dir=std::env::temp_dir().join(format!("ep-release-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("version.txt"),"10.17.0\n").unwrap();
        std::fs::write(package_path(&dir,BOARD_C).unwrap(),b"advisory only").unwrap();
        assert_eq!(bundled_version(&dir,"10.16B",BOARD_C).as_deref(),Some("10.17.0"));
        assert_eq!(bundled_version(&dir,"10.16B-R",BOARD_R),None);
        assert_eq!(bundled_version(&dir,"10.17.0",BOARD_C),None);
        assert_eq!(bundled_version(&dir,"10.18.0",BOARD_C),None);
        assert_eq!(bundled_version(&dir,"10.16B-R",BOARD_C),None);
        std::fs::write(dir.join("version.txt"),format!("10.17.0{}bad"," ".repeat(32))).unwrap();
        assert_eq!(bundled_version(&dir,"10.16B",BOARD_C),None);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]fn thresholds(){assert!(!prompt_v4("10.15A"));assert!(prompt_v4("10.15B"));assert!(prompt_v4("10.17.0"));assert!(prompt_v4("11.0.0"));assert!(!prompt_v4("10.16what"));}
}
