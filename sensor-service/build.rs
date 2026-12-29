// Embed a small VERSIONINFO resource on the supported Windows MSVC build.
// Emitting the standard .res format directly avoids a new build/runtime crate
// and does not depend on rc.exe being on PATH.
use std::{env,fs,path::PathBuf};
fn word(v:&mut Vec<u8>,n:u16){v.extend(n.to_le_bytes());}
fn dword(v:&mut Vec<u8>,n:u32){v.extend(n.to_le_bytes());}
fn align(v:&mut Vec<u8>){while v.len()%4!=0{v.push(0);}}
fn wide(v:&mut Vec<u8>,s:&str){for c in s.encode_utf16().chain(Some(0)){word(v,c);}}
fn block(key:&str,kind:u16,value_len:u16,value:&[u8],children:&[Vec<u8>])->Vec<u8>{
    let mut v=vec![0,0]; word(&mut v,value_len);word(&mut v,kind);wide(&mut v,key);
    align(&mut v);v.extend(value);
    for child in children{align(&mut v);v.extend(child);}
    let len=u16::try_from(v.len()).expect("Version resource too large");
    v[..2].copy_from_slice(&len.to_le_bytes());v
}
fn string(key:&str,s:&str)->Vec<u8>{
    let mut val=Vec::new();wide(&mut val,s);
    block(key,1,(val.len()/2) as u16,&val,&[])
}
fn res_entry(out:&mut Vec<u8>,kind:u16,name:u16,language:u16,data:&[u8]){
    align(out);dword(out,data.len() as u32);dword(out,32);
    word(out,0xffff);word(out,kind);word(out,0xffff);word(out,name);
    dword(out,0);word(out,if kind==0{0}else{0x30});word(out,language);
    dword(out,0);dword(out,0);out.extend(data);align(out);
}
fn resource(version:&str)->Vec<u8>{
    let n:Vec<u32>=version.split('.').map(|s|s.parse::<u16>().expect("Numeric service version") as u32).collect();
    assert_eq!(n.len(),3);
    let (ms,ls)=((n[0]<<16)|n[1],n[2]<<16);
    let mut fixed=Vec::new();
    for n in [0xfeef04bd,0x00010000,ms,ls,ms,ls,0x3f,0,0x40004,1,0,0,0]{dword(&mut fixed,n);}
    let table=block("040904B0",1,0,&[],&[
        string("FileDescription","PC Stats Sensor Service"),
        string("FileVersion",version),
        string("InternalName","PCStatsSensorService"),
        string("OriginalFilename","PCStatsSensorService.exe"),
        string("ProductName","PC Stats Display"),
        string("ProductVersion",version),
    ]);
    let strings=block("StringFileInfo",1,0,&[],&[table]);
    let translation=block("Translation",0,4,&[0x09,0x04,0xb0,0x04],&[]);
    let vars=block("VarFileInfo",1,0,&[],&[translation]);
    let data=block("VS_VERSION_INFO",0,fixed.len() as u16,&fixed,&[strings,vars]);
    let mut out=Vec::new();
    res_entry(&mut out,0,0,0,&[]);
    res_entry(&mut out,16,1,0x0409,&data);
    out
}
fn main(){
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").ok().as_deref()!=Some("windows") || env::var("CARGO_CFG_TARGET_ENV").ok().as_deref()!=Some("msvc"){return}
    let path=PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output folder")).join("service-version.res");
    fs::write(&path,resource(&env::var("CARGO_PKG_VERSION").expect("Cargo version"))).expect("Write service version resource");
    println!("cargo:rustc-link-arg={}",path.display());
}
