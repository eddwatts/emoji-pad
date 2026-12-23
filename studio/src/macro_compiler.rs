// Native port of the Stage 10.15 XML -> EMAC compiler.
// No host execution, network, or USB access; input is bounded XML.
use crate::{decks::Result,editor::crc32};
use roxmltree::{Document,Node};
use std::collections::BTreeMap;
type Element<'a,'i> = Node<'a,'i>;

fn required<'a,'i>(e:Element<'a,'i>,name:&str)->Result<&'a str>{
    e.attribute(name).ok_or_else(||format!("{}: missing {name}",e.tag_name().name()))
}
fn number(e:Element<'_,'_>,name:&str,min:i32,max:i32,default:Option<i32>)->Result<i32>{
    if e.attribute(name).is_none(){if let Some(n)=default{return Ok(n)}}
    required(e,name)?.trim().parse::<i32>().ok().filter(|n|(*n>=min)&&(*n<=max))
        .ok_or_else(||format!("{}: {name} must be {min} to {max}",e.tag_name().name()))
}
fn check(e:Element<'_,'_>,children:bool,attrs:&[&str])->Result<()>{
    if e.tag_name().namespace().is_some()||e.attributes().any(|a|a.namespace().is_some()||!attrs.contains(&a.name()))
       ||e.children().any(|n|n.is_text()&&!n.text().unwrap_or("").trim().is_empty()||!children&&n.is_element()){
        return Err(format!("Unexpected attributes or contents in {}",e.tag_name().name()))
    }Ok(())
}
fn key(s:&str)->Result<u8>{
    let k=s.to_ascii_uppercase();let b=k.as_bytes();
    if b.len()==1 {match b[0]{b'A'..=b'Z'=>return Ok(4+b[0]-b'A'),b'1'..=b'9'=>return Ok(30+b[0]-b'1'),b'0'=>return Ok(39),_=>{}}}
    if let Some(f)=k.strip_prefix('F').and_then(|x|x.parse::<u8>().ok()).filter(|f|(1..=24).contains(f)){return Ok(if f<=12{57+f}else{91+f})}
    if let Some(n)=k.strip_prefix("0X").and_then(|x|u8::from_str_radix(x,16).ok()).filter(|n|(4..=0x73).contains(n)||(0xe0..=0xe7).contains(n)){return Ok(n)}
    Ok(match k.as_str(){
        "ENTER"=>40,"ESC"|"ESCAPE"=>41,"BACKSPACE"=>42,"TAB"=>43,"SPACE"=>44,
        "MINUS"=>45,"EQUALS"=>46,"LEFTBRACKET"=>47,"RIGHTBRACKET"=>48,"BACKSLASH"=>49,
        "SEMICOLON"=>51,"QUOTE"=>52,"GRAVE"=>53,"COMMA"=>54,"PERIOD"=>55,"SLASH"=>56,
        "CAPSLOCK"=>57,"PRINTSCREEN"=>70,"SCROLLLOCK"=>71,"PAUSE"=>72,"INSERT"=>73,
        "HOME"=>74,"PAGEUP"=>75,"DELETE"=>76,"END"=>77,"PAGEDOWN"=>78,"RIGHT"=>79,"LEFT"=>80,"DOWN"=>81,"UP"=>82,
        "CTRL"|"LCTRL"=>224,"SHIFT"|"LSHIFT"=>225,"ALT"|"LALT"=>226,"WIN"|"LWIN"=>227,
        "RCTRL"=>228,"RSHIFT"=>229,"RALT"=>230,"RWIN"=>231,
        _=>return Err(format!("Unknown physical key: {s}")),
    })
}
fn text_key(c:char,layout:&str)->Result<(u8,bool)>{
    if !matches!(layout,"UK"|"US"){return Err("Text layout must be UK or US".into())}
    match c {'a'..='z'=>return Ok((4+c as u8-b'a',false)),'A'..='Z'=>return Ok((4+c as u8-b'A',true)),
        '1'..='9'=>return Ok((30+c as u8-b'1',false)),'0'=>return Ok((39,false)),' '=>return Ok((44,false)),
        '\n'=>return Ok((40,false)),'\t'=>return Ok((43,false)),_=>{}}
    if let Some(v)=match (layout,c){
        ("UK",'"')=>Some((31,true)),("UK",'@')=>Some((52,true)),("UK",'#')=>Some((50,false)),("UK",'~')=>Some((50,true)),
        ("UK",'\\')=>Some((100,false)),("UK",'|')=>Some((100,true)),("UK",'£')=>Some((32,true)),
        ("US",'"')=>Some((52,true)),("US",'@')=>Some((31,true)),("US",'#')=>Some((32,true)),("US",'~')=>Some((53,true)),
        ("US",'\\')=>Some((49,false)),("US",'|')=>Some((49,true)),(_, '`')=>Some((53,false)),_=>None}{return Ok(v)}
    Ok(match c{
        '!'=> (30,true),'$'=>(33,true),'%'=>(34,true),'^'=>(35,true),'&'=>(36,true),'*'=>(37,true),'('=>(38,true),')'=>(39,true),
        '-'=>(45,false),'_'=>(45,true),'=' =>(46,false),'+'=>(46,true),'['=>(47,false),'{'=>(47,true),']'=>(48,false),'}'=>(48,true),
        ';'=>(51,false),':'=>(51,true),'\''=>(52,false),','=>(54,false),'<'=>(54,true),'.'=>(55,false),'>'=>(55,true),'/'=>(56,false),'?'=>(56,true),
        _=>return Err(format!("Character U+{:04X} is not supported by {layout} physical keyboard text",c as u32)),
    })
}
fn mouse(e:Element<'_,'_>)->Result<u8>{Ok(match required(e,"button")?.to_ascii_lowercase().as_str(){"left"=>1,"right"=>2,"middle"=>4,_=>return Err("Use left, right or middle".into())})}
struct Compiler{body:Vec<u8>,slots:BTreeMap<String,u8>,advanced:bool,v3:bool,v4:bool,hold:bool,enable_v4:bool,long_requested:bool}
impl Compiler{
    fn emit(&mut self,op:u8,a:u8,b:u8,c:u8,value:u32)->Result<()>{
        if self.body.len()+8>16384-16{return Err("Macro exceeds 16 KiB compiled size".into())}
        self.body.extend_from_slice(&[op,a,b,c]);self.body.extend_from_slice(&value.to_le_bytes());Ok(())
    }
    fn op(&mut self,op:u8)->Result<()>{self.emit(op,0,0,0,0)}
    fn slot(&mut self,name:&str)->Result<u8>{
        let bytes=name.as_bytes();if bytes.is_empty()||bytes.len()>32||!(bytes[0].is_ascii_alphabetic()||bytes[0]==b'_')||!bytes.iter().all(|c|c.is_ascii_alphanumeric()||*c==b'_'){return Err(format!("Invalid variable name: {name}"))}
        self.advanced=true;let name=name.to_ascii_lowercase();
        if let Some(&n)=self.slots.get(&name){return Ok(n)}
        if self.slots.len()>=16{return Err("Maximum 16 variables per macro".into())}
        let n=self.slots.len() as u8;self.slots.insert(name,n);Ok(n)
    }
    fn operand(&mut self,e:Element<'_,'_>,name:&str,min:i32,max:i32)->Result<(u8,u32)>{
        if let Some(var)=required(e,name)?.strip_prefix('$'){return Ok((self.slot(var)?+1,0))}
        Ok((0,number(e,name,min,max,None)? as u32))
    }
    fn condition(&mut self,e:Element<'_,'_>,op:u8,second:bool)->Result<()>{
        let (var,cmp,val)=if second{("var2","op2","value2")}else{("var","op","value")};
        let (src,v)=self.operand(e,val,i32::MIN,i32::MAX)?;
        let slot=self.slot(required(e,var)?)?;
        let compare=match required(e,cmp)?{"eq"=>0,"ne"=>1,"lt"=>2,"le"=>3,"gt"=>4,"ge"=>5,_=>return Err("Use eq, ne, lt, le, gt or ge".into())};
        self.emit(op,slot,compare,src,v)
    }
    fn walk(&mut self,parent:Element<'_,'_>,depth:usize,loops:usize)->Result<()>{
        for e in parent.children().filter(Node::is_element){
            self.step(e,depth,loops).map_err(|err|format!("{}: {err}",e.tag_name().name()))?;
        }Ok(())
    }
    fn step(&mut self,e:Element<'_,'_>,depth:usize,loops:usize)->Result<()>{
        let tag=e.tag_name().name();
        match tag{
            "call"=>{check(e,true,&["name"])?;let n=required(e,"name")?;if n.trim().is_empty()||n.encode_utf16().count()>100||!e.children().any(|n|n.is_element()){return Err("Call needs a name and embedded steps".into())}self.walk(e,depth,0)?;}
            "tap"=>{check(e,false,&["key","ms"])?;let k=key(required(e,"key")?)?;self.emit(1,k,0,0,0)?;self.emit(6,0,0,0,number(e,"ms",8,600000,Some(30))? as u32)?;self.emit(2,k,0,0,0)?;}
            "text"=>{check(e,false,&["value","layout","ms"])?;let text=required(e,"value")?;let layout=required(e,"layout")?;
                let t=number(e,"ms",8,1000,Some(30))? as u32;
                if text.is_empty()||text.encode_utf16().count()>256{return Err("Type text needs 1 to 256 characters".into())}
                for c in text.chars(){let (k,shift)=text_key(c,layout)?;if shift{self.emit(1,225,0,0,0)?}self.emit(1,k,0,0,0)?;self.emit(6,0,0,0,t)?;self.emit(2,k,0,0,0)?;if shift{self.emit(2,225,0,0,0)?}self.emit(6,0,0,0,t)?}
            }
            "shortcut"=>{check(e,false,&["keys","ms"])?;let keys=required(e,"keys")?.split('+').map(|x|key(x.trim())).collect::<Result<Vec<_>>>()?;
                if !(2..=5).contains(&keys.len())||keys[..keys.len()-1].iter().any(|x|*x<224)||keys[keys.len()-1]>=224||keys.iter().enumerate().any(|(i,x)|keys[..i].contains(x)){return Err("Use unique modifiers then one key, e.g. CTRL+SHIFT+S".into())}
                for &k in &keys{self.emit(1,k,0,0,0)?}self.emit(6,0,0,0,number(e,"ms",8,1000,Some(30))? as u32)?;for &k in keys.iter().rev(){self.emit(2,k,0,0,0)?}self.emit(6,0,0,0,30)?;
            }
            "down"|"up"=>{check(e,false,&["key"])?;self.emit(if tag=="down"{1}else{2},key(required(e,"key")?)?,0,0,0)?}
            "click"=>{check(e,false,&["button","ms"])?;let b=mouse(e)?;self.emit(3,b,0,0,0)?;self.emit(6,0,0,0,number(e,"ms",8,600000,Some(30))? as u32)?;self.emit(4,b,0,0,0)?}
            "mouseDown"|"mouseUp"=>{check(e,false,&["button"])?;self.emit(if tag=="mouseDown"{3}else{4},mouse(e)?,0,0,0)?}
            "move"=>{check(e,false,&["x","y"])?;self.emit(5,number(e,"x",-127,127,None)? as u8,number(e,"y",-127,127,None)? as u8,0,0)?}
            "scroll"=>{check(e,false,&["ticks"])?;self.emit(5,0,0,number(e,"ticks",-127,127,None)? as u8,0)?}
            "delay"=>{check(e,false,&["ms"])?;let (s,v)=self.operand(e,"ms",0,600000)?;self.emit(6,0,0,s,v)?}
            "repeat"=>{check(e,true,&["count"])?;if depth>=4||!e.children().any(|n|n.is_element()){return Err("Repeat needs steps and a maximum of four nested control blocks".into())}let (s,v)=self.operand(e,"count",1,10000)?;self.emit(7,0,0,s,v)?;self.walk(e,depth+1,loops+1)?;self.op(8)?;}
            "set"|"add"|"sub"|"mul"|"div"|"random"=>{check(e,false,&["var","value"])?;let (s,v)=self.operand(e,"value",if tag=="random"{0}else{i32::MIN},i32::MAX)?;let slot=self.slot(required(e,"var")?)?;
                let op=match tag{"set"=>9,"add"=>10,"sub"=>11,"mul"=>12,"div"=>13,_=>14};self.emit(op,slot,0,s,v)?;}
            "if"|"ifAnd"|"ifOr"=>{
                let compound=tag!="if";check(e,true,if compound{&["var","op","value","var2","op2","value2"][..]}else{&["var","op","value"][..]})?;
                if depth>=4||compound&&depth>=3{return Err("Maximum four nested control levels; AND/OR uses two".into())}
                let b:Vec<_>=e.children().filter(Node::is_element).collect();
                if !(1..=2).contains(&b.len())||b[0].tag_name().name()!="then"||b.len()==2&&b[1].tag_name().name()!="else"{return Err("If requires a then block and optional else block".into())}
                for &branch in &b{check(branch,true,&[])?}
                self.condition(e,15,false)?;
                if !compound{self.walk(b[0],depth+1,loops)?;if b.len()==2{self.op(16)?;self.walk(b[1],depth+1,loops)?}}
                else if tag=="ifAnd"{self.condition(e,15,true)?;self.walk(b[0],depth+2,loops)?;self.op(16)?;if b.len()==2{self.walk(b[1],depth+2,loops)?}self.op(17)?;self.op(16)?;if b.len()==2{self.walk(b[1],depth+1,loops)?}}
                else{self.walk(b[0],depth+1,loops)?;self.op(16)?;self.condition(e,15,true)?;self.walk(b[0],depth+2,loops)?;self.op(16)?;if b.len()==2{self.walk(b[1],depth+2,loops)?}self.op(17)?}
                self.op(17)?;
            }
            "until"=>{check(e,true,&["var","op","value"])?;if depth>=4||!e.children().any(|n|n.is_element()){return Err("Until needs steps and a maximum of four nested control blocks".into())}self.condition(e,18,false)?;self.walk(e,depth+1,loops+1)?;self.op(19)?;}
            "break"=>{check(e,false,&[])?;if loops==0{return Err("Break must be inside a repeat or until".into())}self.advanced=true;self.op(20)?;}
            "prompt"|"promptYesNo"|"promptChoice"=>{
                if self.hold{return Err("Hold-to-run macros cannot open prompts".into())}
                check(e,false,if tag=="promptChoice"{&["var","default","title","choices","prompt","policy"][..]}else{&["var","default","title","prompt","policy"][..]})?;
                // Compile the explicit mode for EMAC4 only on the capable target.
                let long=prompt_long(e)?;
                if long{required(e,"default")?;self.long_requested=true;}
                let opcode=if long&&self.enable_v4{self.v4=true;23}else{21};
                let title=e.attribute("title").unwrap_or("");let choices:Vec<&str>=if tag=="promptChoice"{required(e,"choices")?.split('|').map(str::trim).collect()}else{vec![]};
                if tag=="promptChoice"&&!(2..=4).contains(&choices.len()){return Err("Use 2 to 4 choices separated by |".into())}
                let mode=if tag=="promptYesNo"{1}else{choices.len() as u8};
                let slot=self.slot(required(e,"var")?)?;
                if mode!=0||!title.is_empty(){self.v3=true;let title=if title.is_empty(){if mode==1{"Confirm?"}else{"Choose an option"}}else{title};
                    if std::iter::once(title).chain(choices.iter().copied()).any(|x|x.is_empty()||x.len()>36||!x.bytes().all(|b|(32..=126).contains(&b)&&b!=b'|')){return Err("Prompt title and options need 1–36 printable ASCII characters (no |)".into())}
                    let mut text=std::iter::once(title).chain(choices.iter().copied()).collect::<Vec<_>>().join("|").into_bytes();text.push(0);
                    let count=(text.len()+6)/7;if count>16{return Err("Prompt text too long (111 characters total)".into())}
                    let default=number(e,"default",if mode>=2{1}else{0},if mode==0{10000}else{mode as i32},Some(if mode==0{3}else{1}))?;
                    self.emit(opcode,slot,mode,count as u8,default as u32)?;
                    for chunk in text.chunks(7){let mut b=[0;7];b[..chunk.len()].copy_from_slice(chunk);self.emit(22,b[0],b[1],b[2],u32::from_le_bytes(b[3..7].try_into().unwrap()))?}
                }else{let default=number(e,"default",0,10000,Some(3))?;self.emit(opcode,slot,0,0,default as u32)?}
            }
            _=>return Err(format!("Unknown macro step: {tag}")),
        }Ok(())
    }
}
// Omitted mode is legacy "always". New visual blocks explicitly choose
// "long". The earlier Stage 7 preview's policy spelling is read-only compatible.
fn prompt_long(e:Element<'_,'_>)->Result<bool>{
    match (e.attribute("prompt"),e.attribute("policy")){
        (Some(_),Some(_))=>Err("Use prompt or legacy policy, not both".into()),
        (Some("long"),None)|(None,Some("default"))=>Ok(true),
        (Some("always"),None)|(None,Some("always"))|(None,None)=>Ok(false),
        _=>Err("Prompt must be always or long".into()),
    }
}
pub fn compile(xml:&str)->Result<Vec<u8>>{compile_info(xml).map(|(blob,_)|blob)}
// Default offline/legacy target is still v1–v3. A verified capable board
// enables the v4 target through the editor; CDC still checks the capability.
pub fn compile_info(xml:&str)->Result<(Vec<u8>,bool)>{compile_target(xml,false)}
pub fn compile_target(xml:&str,enable_v4:bool)->Result<(Vec<u8>,bool)>{compile_named(xml,enable_v4).map(|(b,p,_)|(b,p))}
pub fn explicit_long_prompt(xml:&str)->bool{
    if xml.encode_utf16().count()>131072||xml.contains("<!DOCTYPE"){return false}
    Document::parse_with_options(xml,roxmltree::ParsingOptions{allow_dtd:false,nodes_limit:32768}).is_ok_and(|doc|
        doc.descendants().filter(Node::is_element).any(|e|matches!(e.tag_name().name(),"prompt"|"promptChoice"|"promptYesNo")&&prompt_long(e).unwrap_or(false)))
}
pub fn compile_simulation(xml:&str)->Result<(Vec<u8>,bool,Vec<String>)>{compile_named(xml,false)}
fn compile_named(xml:&str,enable_v4:bool)->Result<(Vec<u8>,bool,Vec<String>)>{
    if xml.encode_utf16().count()>131072{return Err("Macro XML is too large".into())}
    // Explicitly reject DTDs, including internal entities; no resource resolver.
    if xml.contains("<!DOCTYPE"){return Err("DTDs are not supported".into())}
    let doc=Document::parse_with_options(xml,roxmltree::ParsingOptions{allow_dtd:false,nodes_limit:32768}).map_err(|e|format!("Invalid macro XML: {e}"))?;
    let root=doc.root_element();if root.tag_name().name()!="macro"{return Err("Expected <macro> root".into())}
    if doc.descendants().filter(Node::is_element).any(|n|n.ancestors().filter(Node::is_element).count()>12){return Err("Macro XML is nested too deeply".into())}
    check(root,true,&["run"])?;let run=root.attribute("run").unwrap_or("once");
    if !matches!(run,"once"|"toggle"|"hold"){return Err("run must be once, toggle or hold".into())}
    let mut c=Compiler{body:vec![],slots:BTreeMap::new(),advanced:run=="toggle",v3:run=="hold",v4:false,hold:run=="hold",enable_v4,long_requested:false};
    c.walk(root,0,0)?;if c.body.is_empty(){return Err("Add at least one step".into())}
    let mut out=vec![0;16];out[..4].copy_from_slice(b"EMAC");out[4]=if c.v4{4}else if c.v3{3}else if c.advanced{2}else{1};out[5]=if run=="hold"{2}else if run=="toggle"{1}else{0};
    out[8..12].copy_from_slice(&((16+c.body.len())as u32).to_le_bytes());out[12..16].copy_from_slice(&crc32(&c.body).to_le_bytes());out.extend_from_slice(&c.body);let mut names=vec![String::new();c.slots.len()];for (name,slot) in c.slots{names[slot as usize]=name;}Ok((out,c.long_requested,names))
}
#[cfg(test)]mod tests{
    use super::*;
    fn ops(b:&[u8])->Vec<u8>{b[16..].chunks_exact(8).map(|x|x[0]).collect()}
    #[test]fn tap_wire(){let b=compile(r#"<macro><tap key="A"/></macro>"#).unwrap();assert_eq!(&b[..8],b"EMAC\x01\0\0\0");assert_eq!(&b[16..],&[1,4,0,0,0,0,0,0,6,0,0,0,30,0,0,0,2,4,0,0,0,0,0,0]);assert_eq!(b[12..16],crc32(&b[16..]).to_le_bytes());}
    #[test]fn conditional(){let b=compile(r#"<macro><set var="n" value="1"/><if var="n" op="eq" value="1"><then><repeat count="2"><tap key="B"/></repeat></then><else><delay ms="200"/></else></if></macro>"#).unwrap();assert_eq!(b[4],2);assert_eq!(ops(&b),vec![9,15,7,1,6,2,8,16,6,17]);}
    #[test]fn prompt_and_hold(){let b=compile(r#"<macro><promptChoice var="n" title="Choose" choices="One|Two" default="2"/></macro>"#).unwrap();assert_eq!(b[4],3);assert_eq!(&b[16..20],&[21,0,2,3]);assert_eq!(ops(&b),vec![21,22,22,22]);let h=compile(r#"<macro run="hold"><delay ms="10"/></macro>"#).unwrap();assert_eq!(&h[4..6],&[3,2]);}
    #[test]fn compound_slot_order_and_mouse(){
        let xml=r#"<macro run="toggle"><ifAnd var="n" op="eq" value="$m" var2="m" op2="ne" value2="0"><then><move x="-127" y="127"/><scroll ticks="-1"/></then><else><click button="right" ms="40"/></else></ifAnd></macro>"#;
        let b=compile(xml).unwrap();
        assert_eq!(&b[4..6],&[2,1]);
        assert_eq!(ops(&b),vec![15,15,5,5,16,3,6,4,17,16,3,6,4,17]);
        assert_eq!(&b[16..24],&[15,1,0,1,0,0,0,0]);
        assert_eq!(&b[24..32],&[15,0,1,0,0,0,0,0]);
        assert_eq!(&b[32..40],&[5,129,127,0,0,0,0,0]);
    }
    #[test]fn keyboard_layout_and_text(){
        assert_eq!(text_key('@',"UK").unwrap(),(52,true));assert_eq!(text_key('@',"US").unwrap(),(31,true));
        assert_eq!(text_key('£',"UK").unwrap(),(32,true));
        let b=compile(r#"<macro><text value="A" layout="UK" ms="8"/></macro>"#).unwrap();
        assert_eq!(ops(&b),vec![1,1,6,2,2,6]);assert_eq!(b[17],225);assert_eq!(b[25],4);
    }
    #[test]fn deferred_and_future_prompt_wire(){
        let xml=r#"<macro><prompt var="n" default="7" prompt="long"/><prompt var="m" default="3"/></macro>"#;
        let legacy=r#"<macro><prompt var="n" default="7" prompt="always"/><prompt var="m" default="3"/></macro>"#;
        let (b,pending)=compile_info(xml).unwrap();assert!(pending);
        assert_eq!(b,compile(legacy).unwrap());assert_eq!(b[4],2);assert_eq!(ops(&b),vec![21,21]);
        let (b,_)=compile_target(xml,true).unwrap();assert_eq!(b[4],4);assert_eq!(ops(&b),vec![23,21]);assert_eq!(&b[16..24],&[23,0,0,0,7,0,0,0]);
        let choice=r#"<macro><promptChoice var="n" choices="One|Two" title="Pick" default="2" prompt="long"/></macro>"#;
        let (b,pending)=compile_info(choice).unwrap();assert!(pending);assert_eq!(b[4],3);assert_eq!(ops(&b),vec![21,22,22]);
        let (b,_)=compile_target(choice,true).unwrap();assert_eq!(b[4],4);assert_eq!(&b[16..20],&[23,0,2,2]);
        let (b,pending)=compile_info(r#"<macro><promptYesNo var="n" default="0" prompt="long"/></macro>"#).unwrap();assert!(pending);assert_eq!(b[4],3);assert_eq!(b[18],1);
        let (b,pending)=compile_info(r#"<macro><prompt var="n" default="7" policy="default"/></macro>"#).unwrap();assert!(pending);assert_eq!(b[4],2);
        for xml in [r#"<macro><prompt var="n" prompt="long"/></macro>"#,r#"<macro><prompt var="n" prompt="typo"/></macro>"#,r#"<macro><prompt var="n" prompt="long" policy="always" default="1"/></macro>"#,r#"<macro run="hold"><prompt var="n" default="1" prompt="long"/></macro>"#]{assert!(compile(xml).is_err());}
    }
    #[test]fn size_limit(){let x=format!("<macro>{}</macro>","<tap key=\"A\"/>".repeat(700));assert!(compile(&x).is_err());}
    #[test]fn rejection(){for x in [r#"<!DOCTYPE macro [<!ENTITY x "A">]><macro><tap key="&x;"/></macro>"#,r#"<macro run="hold"><prompt var="n"/></macro>"#,r#"<macro><break/></macro>"#,r#"<macro><tap key="A" bogus="x"/></macro>"#,r#"<macro><repeat count="0"><tap key="A"/></repeat></macro>"#,r#"<macro><text layout="US" value="£"/></macro>"#]{assert!(compile(x).is_err(),"{x}");}}
}
