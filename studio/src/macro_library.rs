// Saved device macro XML is separate from the published deck, the old .NET
// library and host action approvals. Loading/saving never runs a macro.
use crate::{decks::{self,Result},macro_compiler};
use std::{fs,io::Write,path::{Path,PathBuf},os::windows::ffi::OsStrExt,os::windows::fs::MetadataExt,time::{SystemTime,UNIX_EPOCH}};
const MAX_XML:usize=524288;
const MAX_FILES:usize=512;
// Original .NET starter XML, compiled into Studio. No disk writes or
// first-run seeding: these templates never shadow the user's own library.
const STARTER_MACROS:&[(&str,&str)]=&[
    ("Copy to previous window",include_str!("../../assets/starter-macros/Copy to previous window.xml")),
    ("Find",include_str!("../../assets/starter-macros/Find.xml")),
    ("Move down N rows",include_str!("../../assets/starter-macros/Move down N rows.xml")),
    ("Open File Explorer",include_str!("../../assets/starter-macros/Open File Explorer.xml")),
    ("Reopen browser tab",include_str!("../../assets/starter-macros/Reopen browser tab.xml")),
    ("Save",include_str!("../../assets/starter-macros/Save.xml")),
    ("Screenshot snipping tool",include_str!("../../assets/starter-macros/Screenshot snipping tool.xml")),
    ("Switch virtual desktop left",include_str!("../../assets/starter-macros/Switch virtual desktop left.xml")),
    ("Switch virtual desktop right",include_str!("../../assets/starter-macros/Switch virtual desktop right.xml")),
    ("Undo",include_str!("../../assets/starter-macros/Undo.xml")),
];
pub fn starter_names()->impl Iterator<Item=&'static str>{
    STARTER_MACROS.iter().map(|&(name,_)|name)
}
pub fn load_starter(index:i32)->Result<(&'static str,String)>{
    let &(name,xml)=usize::try_from(index).ok().and_then(|i|STARTER_MACROS.get(i)).ok_or("Choose a valid starter macro")?;
    Ok((name,normal_xml(xml)?.to_owned()))
}
pub fn root()->Result<PathBuf>{Ok(decks::root()?.with_file_name("macro-library-v1"))}
fn checked_name(name:&str)->Result<&str>{
    let n=name.trim();
    if n.is_empty()||n.len()>64||!n.bytes().all(|c|c.is_ascii_alphanumeric()||matches!(c,b' '|b'_'|b'-')){
        return Err("Use a name of 1–64 letters, numbers, spaces, hyphens or underscores".into())
    }
    let up=n.to_ascii_uppercase();
    if matches!(up.as_str(),"CON"|"PRN"|"AUX"|"NUL")||((up.starts_with("COM")||up.starts_with("LPT"))&&up.len()==4&&up.as_bytes()[3].is_ascii_digit()){
        return Err("Choose a different name (reserved by Windows)".into())
    }
    Ok(n)
}
fn path(root:&Path,name:&str)->Result<PathBuf>{Ok(root.join(format!("{}.xml",checked_name(name)?)))}
fn ensure_directory(root:&Path)->Result<()>{
    fs::create_dir_all(root).map_err(|e|e.to_string())?;
    let m=fs::symlink_metadata(root).map_err(|e|e.to_string())?;
    if !m.is_dir()||m.file_attributes()&0x400!=0{return Err("Macro library must be an ordinary directory".into())}
    Ok(())
}
fn ordinary_file(p:&Path)->Result<bool>{
    match fs::symlink_metadata(p){
        Ok(m) if m.is_file()&&m.file_attributes()&0x400==0=>Ok(true),
        Ok(_)=>Err("Macro entry is not an ordinary file".into()),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(false),
        Err(e)=>Err(e.to_string())
    }
}
pub fn names(root:&Path)->Result<Vec<String>>{
    ensure_directory(root)?;
    let mut names=Vec::new();
    for entry in fs::read_dir(root).map_err(|e|e.to_string())?{
        let p=entry.map_err(|e|e.to_string())?.path();
        if p.extension().and_then(|e|e.to_str()).is_none_or(|e|!e.eq_ignore_ascii_case("xml")){continue}
        let Some(n)=p.file_stem().and_then(|n|n.to_str()) else{continue};
        if checked_name(n).ok()!=Some(n)||ordinary_file(&p).ok()!=Some(true){continue}
        if names.len()>=MAX_FILES{return Err("Macro library exceeds 512 entries; move unused files out of the library".into())}
        names.push(n.to_owned());
    }
    names.sort_by_key(|n|n.to_ascii_lowercase());
    Ok(names)
}
pub fn exists(root:&Path,name:&str)->Result<bool>{ensure_directory(root)?;ordinary_file(&path(root,name)?)}
fn normal_xml(xml:&str)->Result<&str>{
    if xml.len()>MAX_XML{return Err("Macro XML is too large".into())}
    macro_compiler::compile(xml)?;
    // XML 1.0 defaults to UTF-8 without a declaration. Normalise legacy UTF-16
    // declarations before saving/exporting a decoded document as UTF-8.
    let xml=xml.strip_prefix('\u{feff}').unwrap_or(xml);
    if xml.starts_with("<?xml ")||xml.starts_with("<?xml\t")||xml.starts_with("<?xml\r")||xml.starts_with("<?xml\n"){
        if let Some(end)=xml.find("?>"){return Ok(&xml[end+2..])}
    }
    Ok(xml)
}
pub fn read_macro(p:&Path)->Result<String>{
    let b=decks::read_limited(p,MAX_XML)?;
    let xml=if b.starts_with(&[0xff,0xfe])||b.starts_with(&[0xfe,0xff]){
        if b.len()%2!=0{return Err("Invalid UTF-16 macro".into())}
        let le=b[0]==0xff;let v=b[2..].chunks_exact(2).map(|x|if le{u16::from_le_bytes([x[0],x[1]])}else{u16::from_be_bytes([x[0],x[1]])}).collect::<Vec<_>>();
        String::from_utf16(&v).map_err(|_|"Invalid UTF-16 macro")?
    }else{String::from_utf8(b.strip_prefix(&[0xef,0xbb,0xbf]).unwrap_or(&b).to_vec()).map_err(|_|"Macro must be UTF-8 or BOM UTF-16")?};
    Ok(normal_xml(&xml)?.to_owned())
}
pub fn load(root:&Path,name:&str)->Result<String>{
    ensure_directory(root)?;let p=path(root,name)?;if !ordinary_file(&p)?{return Err("Saved macro not found".into())}read_macro(&p)
}
#[link(name="kernel32")]
extern "system"{fn MoveFileExW(a:*const u16,b:*const u16,flags:u32)->i32;}
fn write_xml(dest:&Path,xml:&str,replace:bool)->Result<()>{
    let xml=normal_xml(xml)?;
    if ordinary_file(dest)?&&!replace{return Err("Macro already exists; choose another name or confirm replacement".into())}
    // Stage and flush a separate file before publishing the name.
    let timestamp=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
    let temp=dest.with_file_name(format!(".emoji-macro-{}-{timestamp}.tmp",std::process::id()));
    let mut f=fs::OpenOptions::new().write(true).create_new(true).open(&temp).map_err(|e|e.to_string())?;
    let result=(||{
        f.write_all(xml.as_bytes()).and_then(|_|f.sync_all()).map_err(|e|e.to_string())?;drop(f);
        let wide=|p:&Path|p.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<_>>();
        // No replacement unless explicitly requested; a competing creation fails.
        if unsafe{MoveFileExW(wide(&temp).as_ptr(),wide(dest).as_ptr(),8|if replace{1}else{0})}==0{Err(std::io::Error::last_os_error().to_string())}else{Ok(())}
    })();
    if result.is_err(){let _=fs::remove_file(&temp);}result
}
pub fn save(root:&Path,name:&str,xml:&str,replace:bool)->Result<()>{
    ensure_directory(root)?;let p=path(root,name)?;
    if !ordinary_file(&p)?&&names(root)?.len()>=MAX_FILES{return Err("Macro library is full".into())}
    write_xml(&p,xml,replace)
}
pub fn export(p:&Path,xml:&str)->Result<()>{
    if p.extension().and_then(|e|e.to_str()).is_none_or(|e|!e.eq_ignore_ascii_case("xml")){return Err("Choose an .xml destination".into())}
    write_xml(p,xml,true)
}
pub fn delete(root:&Path,name:&str)->Result<()>{
    ensure_directory(root)?;let p=path(root,name)?;if !ordinary_file(&p)?{return Err("Saved macro not found".into())}
    fs::remove_file(p).map_err(|e|e.to_string())
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn all_original_starters_compile(){
        assert_eq!(starter_names().count(),10);
        assert!(load_starter(-1).is_err());
        assert!(load_starter(10).is_err());
        for (i,expected) in starter_names().enumerate(){
            let (name,xml)=load_starter(i as i32).unwrap_or_else(|e|panic!("{expected}: {e}"));
            assert_eq!(name,expected);
            let code=macro_compiler::compile(&xml).unwrap_or_else(|e|panic!("{name}: {e}"));
            assert_eq!(&code[..4],b"EMAC");
            assert!(code.len()>16&&code.len()<=16384);
            let mut copy=xml.clone();copy.push_str("<!-- edited copy -->");
            assert_ne!(copy,load_starter(i as i32).unwrap().1);
        }
    }
    #[test]fn name_checks(){
        assert!(checked_name("My macro_1").is_ok());
        for n in ["","../outside","test.xml","\\outside","CON","COM1","LPT9","AUX","a:b","a/b"]{assert!(checked_name(n).is_err(),"{n}")}
    }
    #[test]fn saved_library_roundtrip(){
        let d=std::env::temp_dir().join(format!("EmojiPad-macro-library-test-{}-{}",std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        let x=r#"<macro><text layout="UK" value="Hello!" /></macro>"#;
        save(&d,"My macro",x,false).unwrap();
        assert_eq!(names(&d).unwrap(),vec!["My macro".to_string()]);
        assert_eq!(load(&d,"My macro").unwrap(),x);
        assert!(save(&d,"My macro",x,false).is_err());
        assert!(save(&d,"My macro","not XML",true).is_err());
        assert_eq!(load(&d,"My macro").unwrap(),x);
        save(&d,"My macro",x,true).unwrap();
        delete(&d,"My macro").unwrap();assert!(names(&d).unwrap().is_empty());
        fs::remove_dir(&d).unwrap();
    }
    #[test]fn utf8_export_normalisation(){
        let x="<?xml version=\"1.0\" encoding=\"UTF-16\"?><macro><text layout=\"UK\" value=\"Hi\" /></macro>";
        assert!(normal_xml(x).unwrap().starts_with("<macro>"));
    }
}
