// Pure codecs for Stage 10.15 firmware and legacy Mini IPMI telemetry.
#[derive(Clone,Debug,Default)]
pub struct Snapshot {
    pub cpu_name:String,pub gpu_name:String,
    pub cpu_vendor:Vendor,
    pub cpu_load:Option<f64>,pub cpu_temp:Option<f64>,
    pub gpu_load:Option<f64>,pub gpu_temp:Option<f64>,
    pub ram:Option<(f64,f64)>,pub vram:Option<(f64,f64)>, // GiB
    pub net_type:String,pub net_speed:String,
    pub down:Option<f64>,pub up:Option<f64>, // MiB/s, NOT Mbps
}
pub fn valid(v:Option<f64>,max:f64)->Option<f64>{v.filter(|x|x.is_finite() && *x>=0.0 && *x<=max)}
fn pair(p:Option<(f64,f64)>)->Option<(f64,f64)> {
    p.filter(|(u,t)|u.is_finite()&&t.is_finite()&&*u>=0.0&&*t>0.0&&*u<=*t&&*t<=65536.0)
}
fn percent(p:Option<(f64,f64)>)->Option<f64>{pair(p).map(|(u,t)|u*100.0/t)}
pub fn hid_packet(s:&Snapshot,seq:u8)->[u8;17]{
    let mut p=[0;17]; p[0]=0x21;p[1]=0xe3;p[2]=1;p[4]=seq;
    let values=[valid(s.cpu_temp,200.0),valid(s.cpu_load,100.0),valid(s.gpu_temp,200.0),valid(s.gpu_load,100.0),percent(s.ram),percent(s.vram)];
    for (i,v) in values.into_iter().enumerate(){
        if let Some(x)=v {p[3]|=1<<i;p[5+i*2..7+i*2].copy_from_slice(&((x*10.0).round_ties_even() as u16).to_le_bytes());}
    }
    p
}
pub fn capability(p:&[u8])->bool{p.len()==17&&p.starts_with(&[0x21,0xe3,1,b'E',b'P',b'T',b'M'])}
// Optional E4 identity messages over the unchanged feature report (17 bytes
// including report ID). Old firmware only advertises EPTM, never N/1.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
#[repr(u8)]
pub enum Vendor{#[default] Unknown=0,Intel=1,Amd=2,Nvidia=3}
pub fn cpu_vendor(cpuid:&str)->Vendor{
    match cpuid{"GenuineIntel"=>Vendor::Intel,"AuthenticAMD"=>Vendor::Amd,_=>Vendor::Unknown}
}
// WDDM already returns the selected adapter's driver description. Classify
// recognisable vendor/brand words; an unrecognised description stays neutral.
pub fn gpu_vendor(name:&str)->Vendor{
    let has=|word:&str|name.split(|c:char|!c.is_ascii_alphanumeric()).any(|w|w.eq_ignore_ascii_case(word));
    if has("nvidia")||has("geforce")||has("quadro"){Vendor::Nvidia}
    else if has("amd")||has("radeon")||has("ati"){Vendor::Amd}
    else if has("intel"){Vendor::Intel}
    else{Vendor::Unknown}
}
pub fn identity_capability(p:&[u8])->bool{capability(p)&&p[7]==b'N'&&p[8]==1}
const NAME_MAX:usize=80;
const NAME_CHUNK:usize=10;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Identity{vendor:Vendor,len:u8,name:[u8;NAME_MAX]}
impl Identity{
    pub fn new(vendor:Vendor,name:&str)->Self{
        let mut out=Self{vendor,len:0,name:[0;NAME_MAX]};
        // Printable ASCII only. Skip trademark symbols, collapse whitespace.
        let mut gap=false;
        for c in name.chars(){
            if c.is_whitespace(){gap=out.len>0;continue;}
            if !c.is_ascii()||c.is_ascii_control(){continue;}
            let mut i=usize::from(out.len);
            if i>=NAME_MAX{break;}
            if gap{
                if i+1>=NAME_MAX{break;}
                out.name[i]=b' ';i+=1;gap=false;
            }
            out.name[i]=c as u8;out.len=(i+1) as u8;
        }
        out
    }
    pub fn packets(self,slot:u8)->impl Iterator<Item=[u8;17]>{
        let len=usize::from(self.len);
        (0..len.max(1)).step_by(NAME_CHUNK).map(move |offset|{
            let mut p=[0u8;17];
            p[..7].copy_from_slice(&[0x21,0xe4,1,slot,self.vendor as u8,offset as u8,self.len]);
            let n=(len-offset).min(NAME_CHUNK);
            p[7..7+n].copy_from_slice(&self.name[offset..offset+n]);p
        })
    }
}
pub fn identities(s:&Snapshot)->[Identity;2]{
    [Identity::new(s.cpu_vendor,&s.cpu_name),Identity::new(gpu_vendor(&s.gpu_name),&s.gpu_name)]
}
pub fn hardware_reading(s:&Snapshot)->bool{valid(s.cpu_load,100.0).is_some()||valid(s.cpu_temp,200.0).is_some()||valid(s.gpu_load,100.0).is_some()||valid(s.gpu_temp,200.0).is_some()}
pub fn safe_name(s:&str)->String{s.chars().filter(|c|c.is_ascii()&&(' '..='~').contains(c)&&*c!=',').take(90).collect()}
fn f(v:Option<f64>,max:f64)->String{valid(v,max).map(|x|format!("{x:.3}")).unwrap_or_else(||"-1".into())}
fn memory(p:Option<(f64,f64)>)->String{pair(p).map(|(u,t)|format!("{u:.3}/{t:.3}")).unwrap_or_else(||"-1/-1".into())}
pub fn scarab(s:&Snapshot)->String{
    format!("CPU:{},CPUT:{},GPU:{},GPUT:{},VRAM:{},RAM:{},NET:{},SPEED:{},DOWN:{},UP:{}\n",f(s.cpu_load,100.0),f(s.cpu_temp,200.0),f(s.gpu_load,100.0),f(s.gpu_temp,200.0),memory(s.vram),memory(s.ram),if s.net_type.is_empty(){"N/A"}else{&s.net_type},if s.net_speed.is_empty(){"N/A"}else{&s.net_speed},f(s.down,1e6),f(s.up,1e6))
}
pub fn normalize_serial(s:&str)->Option<String>{
    let b=s.as_bytes();
    if b.len()==12 && b.iter().all(u8::is_ascii_hexdigit){return Some(s.to_ascii_uppercase());}
    if b.len()==17 && matches!(b[2],b':'|b'-') && b.iter().enumerate().all(|(i,c)|if i%3==2{*c==b[2]}else{c.is_ascii_hexdigit()}){
        return Some(s.replace(':',"").replace('-',"").to_ascii_uppercase());
    }
    None
}
pub fn physical_serial(id:&str)->Option<String>{
    let mut parts=id.split('\\');
    if !parts.next()?.eq_ignore_ascii_case("USB"){return None;}
    let hw=parts.next()?.to_ascii_uppercase();
    if hw!="VID_303A&PID_1001" && !hw.strip_prefix("VID_303A&PID_1001&REV_").is_some_and(|r|r.len()==4&&r.bytes().all(|b|b.is_ascii_hexdigit())){return None;}
    let serial=normalize_serial(parts.next()?)?;
    if parts.next().is_some(){return None;}
    Some(serial)
}
pub fn hello(line:&[u8])->bool{
    let Ok(s)=std::str::from_utf8(line) else{return false;};
    let Some(rest)=s.trim_end_matches('\r').strip_prefix("MINI_IPMI_HELLO|PROTO:1|ID:") else{return false;};
    let Some((id,rest))=rest.split_once("|V:") else{return false;};
    let Some((version,name))=rest.split_once("|N:") else{return false;};
    id.len()==12 && id.bytes().all(|b|b.is_ascii_hexdigit()) && !version.is_empty() && !name.is_empty() &&
        version.bytes().chain(name.bytes()).all(|b|(32..=126).contains(&b))
}
#[derive(Default)]
pub struct Lines {pending:Vec<u8>,discard:bool}
impl Lines{
    pub fn push(&mut self,data:&[u8])->bool{
        let mut found=false;
        for &b in data {
            if b==b'\n'{if !self.discard&&hello(&self.pending){found=true;}self.pending.clear();self.discard=false;}
            else if !self.discard {
                if self.pending.len()>=400 || !(b==b'\r'||(32..=126).contains(&b)){self.pending.clear();self.discard=true;}
                else{self.pending.push(b);}
            }
        }
        found
    }
}
fn js(s:&str)->String{
    let mut out=String::from("\"");
    for c in s.chars(){match c{'"'=>out.push_str("\\\""),'\\'=>out.push_str("\\\\"),c if c<' '=>out.push_str(&format!("\\u{:04x}",c as u32)),_=>out.push(c)}}
    out.push('"');out
}
pub fn json(s:&Snapshot)->String{
    let mut rows=Vec::new();
    let mut add=|id:&str,kind:&str,name:&str,hw:&str,hw_name:&str,v:Option<f64>| {
        if let Some(v)=v.filter(|x|x.is_finite()&&*x>=0.0) {
            rows.push(format!("{{\"id\":{},\"type\":{},\"name\":{},\"hw\":{},\"value\":{v:.3},\"hwName\":{}}}",js(id),js(kind),js(name),js(hw),js(hw_name)));
        }
    };
    add("/cpu/0/load/0","load","cpu total","/cpu/0",&s.cpu_name,s.cpu_load);
    add("/cpu/0/temperature/0","temperature","cpu package","/cpu/0",&s.cpu_name,s.cpu_temp);
    add("/gpu/0/load/0","load","gpu core","/gpu/0",&s.gpu_name,s.gpu_load);
    add("/gpu/0/temperature/0","temperature","gpu core","/gpu/0",&s.gpu_name,s.gpu_temp);
    if let Some((u,t))=pair(s.ram){add("/ram/data/0","data","memory used","/ram","Memory",Some(u));add("/ram/data/1","data","memory available","/ram","Memory",Some(t-u));add("/ram/data/2","data","memory total","/ram","Memory",Some(t));}
    if let Some((u,t))=pair(s.vram){add("/gpu/0/data/0","data","gpu memory used","/gpu/0",&s.gpu_name,Some(u));add("/gpu/0/data/1","data","gpu memory total","/gpu/0",&s.gpu_name,Some(t));}
    format!("{{\"sensors\":[{}]}}\n",rows.join(","))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn hid(){let s=Snapshot{cpu_temp:Some(42.5),cpu_load:Some(10.0),gpu_temp:None,gpu_load:Some(100.0),ram:Some((8.0,16.0)),vram:Some((2.0,8.0)),..Default::default()};
        assert_eq!(hid_packet(&s,255),[33,227,1,59,255,169,1,100,0,0,0,232,3,244,1,250,0]);assert_eq!(hid_packet(&Snapshot::default(),0)[3],0);
        assert!(capability(&[33,227,1,69,80,84,77,0,0,0,0,0,0,0,0,0,0]));}
    #[test]fn identity_wire(){
        let old=[33,227,1,69,80,84,77,0,0,0,0,0,0,0,0,0,0];
        let mut new=old;new[7]=b'N';new[8]=1;
        assert!(capability(&old)&&capability(&new));
        assert!(!identity_capability(&old)&&identity_capability(&new));
        new[8]=2;assert!(!identity_capability(&new));
        let v:Vec<_>=Identity::new(Vendor::Amd," AMD  Ryzen® 5900X ").packets(0).collect();
        assert_eq!(v,vec![
            [33,228,1,0,2,0,15,65,77,68,32,82,121,122,101,110,32],
            [33,228,1,0,2,10,15,53,57,48,48,88,0,0,0,0,0]]);
        let empty:Vec<_>=Identity::new(Vendor::Unknown,"").packets(1).collect();
        assert_eq!(empty,vec![[33,228,1,1,0,0,0,0,0,0,0,0,0,0,0,0,0]]);
        let long:Vec<_>=Identity::new(Vendor::Intel,&"a".repeat(100)).packets(1).collect();
        assert_eq!(long.len(),8);assert_eq!(long[7][5],70);assert_eq!(long[7][6],80);
        assert_eq!(cpu_vendor("GenuineIntel"),Vendor::Intel);
        assert_eq!(cpu_vendor("AuthenticAMD"),Vendor::Amd);
        assert_eq!(gpu_vendor("NVIDIA GeForce RTX 3080"),Vendor::Nvidia);
        assert_eq!(gpu_vendor("Intel(R) Arc(TM) A770"),Vendor::Intel);
        assert_eq!(gpu_vendor("AMD Radeon RX 7900 XTX"),Vendor::Amd);
        assert_eq!(gpu_vendor("Adapter 123"),Vendor::Unknown);
    }
    #[test]fn invalid(){let s=Snapshot{cpu_temp:Some(f64::NAN),cpu_load:Some(100.1),gpu_temp:Some(-1.0),gpu_load:Some(0.0),ram:Some((9.0,8.0)),vram:Some((1.0,0.0)),..Default::default()};assert_eq!(hid_packet(&s,0)[3],8);assert!(scarab(&s).contains("VRAM:-1/-1,RAM:-1/-1"));}
    #[test]fn serial(){assert_eq!(physical_serial("USB\\VID_303A&PID_1001\\02:11:22:33:44:55").as_deref(),Some("021122334455"));assert!(physical_serial("USB\\VID_303A&PID_1001&MI_00\\021122334455").is_none());assert!(normalize_serial("02:11-22:33:44:55").is_none());}
    #[test]fn frames(){let mut l=Lines::default();assert!(!l.push(b"MINI_IPMI_HELLO|PROTO:1|ID:0211"));assert!(l.push(b"22334455|V:1|N:Mini\r\n"));assert!(!l.push(b"MINI_IPMI_HELLO|PROTO:1|ID:021122334455|V:|N:Mini\n"));let mut bad=vec![b'x';401];bad.extend(b"MINI_IPMI_HELLO|PROTO:1|ID:021122334455|V:1|N:Mini\n");assert!(!l.push(&bad));}
    #[test]fn line(){let s=Snapshot{cpu_load:Some(4.0),ram:Some((4.,8.)),down:Some(1.),..Default::default()};assert_eq!(scarab(&s),"CPU:4.000,CPUT:-1,GPU:-1,GPUT:-1,VRAM:-1/-1,RAM:4.000/8.000,NET:N/A,SPEED:N/A,DOWN:1.000,UP:-1\n");assert!(json(&s).contains("\"name\":\"cpu total\""));}
}
