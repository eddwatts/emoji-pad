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

// v1 read-only Mini IPMI response: -1 absent, -2 fault, else tenths C.
// A fault is never converted into a plausible number or hidden as absence.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum CableReading { Missing, Fault, Temp(u16) }
pub type CableReadings = [CableReading;2];
pub fn parse_cable_line(line:&str)->Option<CableReadings> {
    let rest=line.trim_end_matches('\r').strip_prefix("MINI_IPMI_CABLES|V:1|A:")?;
    let (a,b)=rest.split_once("|B:")?;
    fn reading(s:&str)->Option<CableReading> {
        if s=="-1" {return Some(CableReading::Missing);}
        if s=="-2" {return Some(CableReading::Fault);}
        if s.is_empty()||s.len()>4||!s.bytes().all(|x|x.is_ascii_digit()){return None;}
        s.parse::<u16>().ok().filter(|v|*v<=1500).map(CableReading::Temp)
    }
    Some([reading(a)?,reading(b)?])
}
// A verified serial device can send diagnostics as well as telemetry. A bounded
// line accumulator extracts only the exact cable-response grammar.
#[derive(Default)]
pub struct CableLines {pending:Vec<u8>,overflow:bool}
impl CableLines {
    pub fn push(&mut self, bytes:&[u8])->Option<CableReadings> {
        let mut result=None;
        for &ch in bytes {
            if ch==b'\n' {
                if !self.overflow {if let Ok(s)=std::str::from_utf8(&self.pending) {
                    if let Some(v)=parse_cable_line(s) {result=Some(v);}
                }}
                self.pending.clear();self.overflow=false;
            } else if self.pending.len()<110 && (ch==b'\r' || (32..=126).contains(&ch)) {
                // Keep CR until the line is complete: parse_cable_line already
                // accepts a trailing CR, and splitting CRLF across USB reads
                // must not discard a valid cable-temperature sample.
                if !self.overflow {self.pending.push(ch);}
            } else {self.overflow=true;}
        }
        result
    }
}
// Additional feature packets: original E3 numeric telemetry remains untouched.
pub fn extended_capability(p:&[u8])->bool{identity_capability(p)&&p[9]==b'X'&&p[10]==1}
pub fn hostname()->String {
    let name=std::env::var("COMPUTERNAME").unwrap_or_default();
    let clean:String=name.chars().filter(|c|c.is_ascii_alphanumeric()||matches!(c,'-'|'_')).take(36).collect();
    clean // empty hostname means the display keeps its PC STATUS fallback
}
pub fn host_packets(host:&str)->Vec<[u8;17]> {
    let name:Vec<u8>=host.bytes().filter(|c|c.is_ascii_alphanumeric()||matches!(*c,b'-'|b'_')).take(36).collect();
    if name.is_empty(){return Vec::new();}
    let mut out=Vec::new();
    for offset in (0..name.len()).step_by(12) {
        let mut p=[0u8;17];p[0]=0x21;p[1]=0xE5;p[2]=1;p[3]=offset as u8;p[4]=name.len() as u8;
        let n=(name.len()-offset).min(12);p[5..5+n].copy_from_slice(&name[offset..offset+n]);out.push(p);
    }out
}
pub fn utc_packet(epoch_ms:u64)->[u8;17]{
    let mut p=[0u8;17];p[0]=0x21;p[1]=0xE6;p[2]=1;
    p[3..11].copy_from_slice(&epoch_ms.to_le_bytes());p
}
pub fn cables_packet(cables:Option<CableReadings>,seq:u8)->[u8;17]{
    let mut p=[0u8;17];p[0]=0x21;p[1]=0xE7;p[2]=1;p[4]=seq;
    if let Some(data)=cables { for (i,v) in data.into_iter().enumerate(){
        match v {
            CableReading::Temp(t) if t<=1500 => {
                p[3]|=1<<i;p[5+i*2..7+i*2].copy_from_slice(&t.to_le_bytes());
            },
            CableReading::Fault => p[9]|=1<<i, // E7 payload byte 8: fault mask
            _ => {},
        }
    }}p
}
#[cfg(test)]mod extra_tests {
    use super::*;
    #[test]fn mini_cable_parse(){assert_eq!(parse_cable_line("MINI_IPMI_CABLES|V:1|A:371|B:-1"),Some([CableReading::Temp(371),CableReading::Missing]));
    assert_eq!(parse_cable_line("MINI_IPMI_CABLES|V:1|A:9999|B:412"),None);
    assert_eq!(parse_cable_line("THERMAL A:371"),None);}
    #[test]fn optional_hid_packets(){assert_eq!(host_packets("GAME-PC")[0][1],0xe5);
        assert_eq!(utc_packet(1760000000123)[1],0xe6);
        let p=cables_packet(Some([CableReading::Temp(371),CableReading::Missing]),5);assert_eq!(p[3],1);
        assert_eq!(u16::from_le_bytes([p[5],p[6]]),371);
    }
    #[test]fn fault_vs_missing(){
        use CableReading::*;
        assert_eq!(parse_cable_line("MINI_IPMI_CABLES|V:1|A:-2|B:-1"),Some([Fault,Missing]));
        let p=cables_packet(Some([Fault,Temp(530)]),7);
        assert_eq!(p[3],2);assert_eq!(p[9],1);
        assert_eq!(u16::from_le_bytes([p[7],p[8]]),530);
    }
    #[test]fn serial_fragments(){
        let mut l=CableLines::default();
        assert!(l.push(b"MINI_IPMI_CABLES|V:1|A:3").is_none());
        assert_eq!(l.push(b"75|B:422\r\n"),Some([CableReading::Temp(375),CableReading::Temp(422)]));
        // Windows-style CRLF can be split at *either* boundary.
        assert!(l.push(b"MINI_IPMI_CABLES|V:1|A:399|B:-1\r").is_none());
        assert_eq!(l.push(b"\n"),Some([CableReading::Temp(399),CableReading::Missing]));
        // LF-only messages remain supported, with multiple lines per read.
        assert_eq!(l.push(b"diagnostic line\nMINI_IPMI_CABLES|V:1|A:-1|B:410\n"),Some([CableReading::Missing,CableReading::Temp(410)]));
    }
    #[test]fn serial_fragment_bytewise(){
        let mut l=CableLines::default();
        let bytes=b"MINI_IPMI_CABLES|V:1|A:375|B:422\r\n";
        let mut result=None;
        for byte in bytes { if let Some(data)=l.push(std::slice::from_ref(byte)){result=Some(data);} }
        assert_eq!(result,Some([CableReading::Temp(375),CableReading::Temp(422)]));
    }
    #[test]fn serial_recovers_after_bad_lines(){
        let mut l=CableLines::default();
        assert_eq!(l.push(b"MINI_IPMI_CABLES|V:1|A:375|B:422\0\n"),None);
        assert_eq!(l.push(b"MINI_IPMI_CABLES|V:1|A:375\r|B:422\n"),None);
        assert_eq!(l.push(&[b'X';111]),None);
        assert_eq!(l.push(b"\nMINI_IPMI_CABLES|V:1|A:375|B:422\n"),Some([CableReading::Temp(375),CableReading::Temp(422)]));
    }
}
