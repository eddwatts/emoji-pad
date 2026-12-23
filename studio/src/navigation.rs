// The firmware owns the layout. Store the exact 24x24 RGB565 raster in the
// draft so a published icon doesn't depend on its original source file.
use crate::{decks::{Page,Result},editor::Deck,render};
use base64::{Engine as _,engine::general_purpose::STANDARD};
use image::{Rgba,RgbaImage};
use serde_json::Value;
const MODE:&str="NavigationDisplay";
const ICON:&str="RustNavigationIcon565";
const BYTES:usize=24*24*2;
fn decode(data:&str)->Result<Vec<u8>>{
    if data.len()!=1536{return Err("Navigation icon must contain 24×24 RGB565 pixels".into())}
    let b=STANDARD.decode(data).map_err(|e|e.to_string())?;
    if b.len()!=BYTES{return Err("Invalid navigation icon length".into())}Ok(b)
}
pub fn label(d:&Deck)->&'static str{
    match d.extra.get(MODE).and_then(Value::as_str){Some("icon")=>"Icon",Some("both")=>"Both",_=>"Title"}
}
pub fn data(d:&Deck)->&str{d.extra.get(ICON).and_then(Value::as_str).unwrap_or("")}
pub fn load(d:&mut Deck,p:&Page)->Result<()>{
    let b=decode(&p.nav)?;
    d.extra.insert(MODE.into(),Value::String(match p.nav_mode{0=>"name",1=>"icon",2=>"both",_=>return Err("Invalid navigation display mode".into())}.into()));
    if p.nav_mode==0&&b.iter().all(|&v|v==0){d.extra.remove(ICON);}else{d.extra.insert(ICON.into(),Value::String(p.nav.clone()));}
    Ok(())
}
pub fn default_icon(d:&Deck)->Result<String>{
    let name=d.name.to_ascii_lowercase();
    use std::sync::OnceLock;
    static OBS:OnceLock<Result<String>>=OnceLock::new();
    static MONITOR:OnceLock<Result<String>>=OnceLock::new();
    static GAMING:OnceLock<Result<String>>=OnceLock::new();
    static APPS:OnceLock<Result<String>>=OnceLock::new();
    let (cache,bytes):(&OnceLock<Result<String>>,&[u8])=if name.contains("obs"){(&OBS,include_bytes!("../../assets/navigation/obs-navigation.png"))}else if name.contains("monitor")||name.contains("system"){(&MONITOR,include_bytes!("../../assets/navigation/system-monitor-nav.png"))}else if name.contains("gam"){(&GAMING,include_bytes!("../../assets/navigation/gaming-nav.png"))}else{(&APPS,include_bytes!("../../assets/navigation/apps-nav.png"))};
    cache.get_or_init(||render::navigation_icon(None,bytes).map(|b|STANDARD.encode(b))).clone()
}
pub fn custom(path:&str)->Result<String>{Ok(STANDARD.encode(render::navigation_icon(Some(path),&[])?))}
pub fn preview(data:&str)->Result<RgbaImage>{
    let b=decode(data)?;
    let mut im=RgbaImage::new(24,24);
    for (p,bytes) in im.pixels_mut().zip(b.chunks_exact(2)){
        let v=u16::from_le_bytes([bytes[0],bytes[1]]);
        let r=(v>>11) as u8;let g=((v>>5)&63) as u8;let b=(v&31) as u8;
        *p=Rgba([(r<<3)|(r>>2),(g<<2)|(g>>4),(b<<3)|(b>>2),255]);
    }Ok(im)
}
pub fn set(d:&mut Deck,mode:&str,icon:&str)->Result<()>{
    let m=match mode{"Title"=>"name","Icon"=>"icon","Both"=>"both",_=>return Err("Unknown page switcher mode".into())};
    if !icon.is_empty(){decode(icon)?;}
    // An explicit selection of Icon/Both for a previously title-only page
    // gets a usable bundled icon. Existing custom rasters are never re-read.
    let icon=if icon.is_empty()&&mode!="Title"{default_icon(d)?}else{icon.to_string()};
    d.extra.insert(MODE.into(),Value::String(m.into()));
    if icon.is_empty(){d.extra.remove(ICON);}else{d.extra.insert(ICON.into(),Value::String(icon));}
    Ok(())
}
pub fn wire(d:&Deck)->Result<(u8,String)>{
    let mode=match label(d){"Icon"=>1,"Both"=>2,_=>0};
    let icon=data(d);
    if !icon.is_empty(){decode(icon)?;}
    Ok((mode,if icon.is_empty(){"A".repeat(1536)}else{icon.to_string()}))
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn modes_preserve_raster(){
        let mut d=Deck::blank(1);let icon=default_icon(&d).unwrap();
        for (label,n) in [("Title",0),("Icon",1),("Both",2)]{
            set(&mut d,label,&icon).unwrap();assert_eq!(wire(&d).unwrap(),(n,icon.clone()));
            assert_eq!(preview(data(&d)).unwrap().dimensions(),(24,24));
        }
        assert_eq!(wire(&d.clone()).unwrap(),(2,icon));
    }
    #[test]fn fallback_and_validation(){
        let mut d=Deck::blank(1);assert_eq!(wire(&d).unwrap(),(0,"A".repeat(1536)));
        set(&mut d,"Both","").unwrap();assert_ne!(data(&d),"A".repeat(1536));
        assert!(set(&mut d,"Both","bad").is_err());assert!(set(&mut d,"Unknown","").is_err());
    }
    #[test]fn imported_wire_roundtrip(){
        use crate::decks::Asset;
        let a=Asset{length:0,crc:0,sha256:String::new()};
        let mut d=Deck::blank(1);
        let icon=STANDARD.encode([0x12u8;BYTES]);
        for nav_mode in 0..=2{
            let p=Page{page:1,name:d.name.clone(),visibility:"show".into(),exe:String::new(),nav_mode,nav:icon.clone(),image:a.clone(),manifest:a.clone(),buttons:None};
            load(&mut d,&p).unwrap();assert_eq!(wire(&d).unwrap(),(nav_mode,icon.clone()));
        }
    }
    #[test]fn rgb565_preview(){
        let icon=STANDARD.encode([0u8,248].repeat(576));
        assert_eq!(preview(&icon).unwrap().get_pixel(0,0).0,[255,0,0,255]);
    }
}
