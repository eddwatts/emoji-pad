// A lossless-in-content visual editor for supported XML. No execution or USB.
// XML remains the single draft; unsupported structures stay in XML mode.
use crate::{Studio,VisualStep,VisualField,decks::Result};
use slint::{ComponentHandle,ModelRc,SharedString,VecModel};
use roxmltree::{Document,ParsingOptions};

#[derive(Clone,Debug,PartialEq,Eq)]
struct Block { tag:String, attrs:Vec<(String,String)>, children:Vec<Block> }
#[derive(Clone,Copy)]
struct Field { key:&'static str,label:&'static str,default:&'static str,options:&'static [&'static str] }
const fn f(key:&'static str,label:&'static str,default:&'static str)->Field{Field{key,label,default,options:&[]}}
const fn choice(key:&'static str,label:&'static str,default:&'static str,options:&'static [&'static str])->Field{Field{key,label,default,options}}
const COMPARE:&[&str]=&["eq","ne","lt","le","gt","ge"];
const BUTTONS:&[&str]=&["left","right","middle"];
const POLICY:&[&str]=&["long","always"];
const TYPES:&[(&str,&str)]=&[
    ("tap","Tap key"),("text","Type text"),("shortcut","Shortcut"),
    ("down","Key down"),("up","Key up"),("click","Mouse click"),("mouseDown","Mouse down"),("mouseUp","Mouse up"),
    ("move","Mouse move"),("scroll","Scroll"),("delay","Delay"),("repeat","Loop (repeat)"),
    ("set","Set variable"),("add","Add"),("sub","Subtract"),("mul","Multiply"),("div","Divide"),("random","Random"),
    ("if","If"),("ifAnd","If AND"),("ifOr","If OR"),("until","Loop until"),("break","Break loop"),("call","Call macro"),
    ("prompt","Number prompt"),("promptYesNo","Yes / No prompt"),("promptChoice","Choice prompt"),
];
// Short, explicit groups cover every supported block; no long popup list.
const GROUPS:&[(&str,&[&str])]=&[
    ("Keys",&["tap","text","shortcut","down","up"]),
    ("Mouse",&["move","click","mouseDown","mouseUp","scroll"]),
    ("Timing",&["delay"]),
    ("Control",&["if","ifAnd","ifOr","repeat","until","break","call"]),
    ("Vars",&["set","add","sub","mul","div","random"]),
    ("Prompts",&["prompt","promptYesNo","promptChoice"]),
];
// Colour is a secondary cue; titles still identify every block.
fn accent_group(tag:&str)->i32{
    match tag{
        "tap"|"text"|"shortcut"|"down"|"up"=>0,
        "move"|"click"|"mouseDown"|"mouseUp"|"scroll"=>1,
        "delay"=>2,
        "repeat"|"until"|"if"|"ifAnd"|"ifOr"|"then"|"else"|"break"|"call"=>3,
        "set"|"add"|"sub"|"mul"|"div"|"random"=>4,
        "prompt"|"promptYesNo"|"promptChoice"=>5,
        _=>6,
    }
}
#[test]fn every_block_has_accent(){assert!(TYPES.iter().all(|(tag,_)|accent_group(tag)<6));assert_eq!(accent_group("then"),accent_group("if"));assert_eq!(accent_group("else"),accent_group("if"));}
fn selected_tag(category:i32,index:i32)->Option<&'static str>{
    GROUPS.get(category as usize)?.1.get(index as usize).copied()
}
fn choose_group(ui:&Studio,index:i32){
    if let Some((_,tags))=GROUPS.get(index as usize){
        ui.set_visual_category(index);
        ui.set_visual_type_index(0);
        ui.set_visual_types(strings(&tags.iter().map(|tag|title(tag)).collect::<Vec<_>>()));
    }
}
fn title(tag:&str)->&str{if let Some((_,name))=TYPES.iter().find(|x|x.0==tag){name}else{match tag{"then"=>"Then","else"=>"Else",_=>tag}}}
fn fields(tag:&str)->Vec<Field>{
    let var=f("var","Variable","n");let val=f("value","Value or $variable","1");
    let cond=||vec![var,choice("op","Comparison","eq",COMPARE),val];
    let time=f("ms","Duration (ms)","30");let key=f("key","Physical key","A");
    let button=choice("button","Mouse button","left",BUTTONS);
    match tag{
        "tap"=>vec![key,time],"text"=>vec![f("value","Text","Hello!"),choice("layout","Keyboard layout","UK",&["UK","US"]),time],
        "shortcut"=>vec![f("keys","Keys (e.g. CTRL+S)","CTRL+S"),time],"down"|"up"=>vec![key],
        "click"=>vec![button,time],"mouseDown"|"mouseUp"=>vec![button],
        "move"=>vec![f("x","X relative","0"),f("y","Y relative","0")],"scroll"=>vec![f("ticks","Scroll ticks","1")],
        "delay"=>vec![f("ms","Delay (ms) or $variable","100")],"repeat"=>vec![f("count","Count or $variable","3")],
        "set"|"add"|"sub"|"mul"|"div"|"random"=>vec![var,val],"if"|"until"=>cond(),
        "ifAnd"|"ifOr"=>{let mut v=cond();v.extend([f("var2","Second variable","m"),choice("op2","Second comparison","eq",COMPARE),f("value2","Second value or $variable","1")]);v},
        "call"=>vec![f("name","Embedded macro name","Macro")],
        "prompt"|"promptYesNo"|"promptChoice"=>{
            let mut v=vec![var,f("default","Default value",if tag=="prompt"{"3"}else{"1"}),f("title","Prompt title",""),choice("prompt","When to ask","long",POLICY)];
            if tag=="promptChoice"{v.push(f("choices","Options separated by |","One|Two"));}v
        },
        "macro"=>vec![choice("run","Run mode","once",&["once","toggle","hold"])],
        _=>vec![],
    }
}
fn is_prompt(tag:&str)->bool{matches!(tag,"prompt"|"promptYesNo"|"promptChoice")}
fn branch(tag:&str)->bool{matches!(tag,"then"|"else")}
fn conditional(tag:&str)->bool{matches!(tag,"if"|"ifAnd"|"ifOr")}
fn container(tag:&str)->bool{matches!(tag,"macro"|"then"|"else"|"repeat"|"until"|"call")}
impl Block{
    fn new(tag:&str)->Self{
        let attrs=fields(tag).into_iter().map(|x|(x.key.into(),x.default.into())).collect();
        let children=if conditional(tag){vec![Self::new("then"),Self::new("else")]}else{vec![]};
        Self{tag:tag.into(),attrs,children}
    }
    fn get(&self,k:&str)->Option<&str>{self.attrs.iter().find(|x|x.0==k).map(|x|x.1.as_str())}
    fn set(&mut self,k:&str,v:&str){if let Some(a)=self.attrs.iter_mut().find(|x|x.0==k){a.1=v.into()}else{self.attrs.push((k.into(),v.into()))}}
    fn parse(xml:&str)->Result<Self>{
        if xml.trim().is_empty(){return Ok(Self::new("macro"))}
        if xml.encode_utf16().count()>131072{return Err("Macro XML too large for visual editing".into())}
        let d=Document::parse_with_options(xml,ParsingOptions{allow_dtd:false,nodes_limit:8192}).map_err(|e|format!("Invalid XML: {e}"))?;
        if d.root_element().tag_name().name()!="macro"||d.descendants().any(|n|n.is_comment()||n.is_pi()){return Err("XML contains comments, instructions or an unsupported root; use XML mode".into())}
        fn walk(n:roxmltree::Node<'_,'_>,depth:usize)->Result<Block>{
            if depth>12{return Err("Too deeply nested for block editing".into())}
            let tag=n.tag_name().name();let fs=fields(tag);
            if n.tag_name().namespace().is_some()||!(tag=="macro"||branch(tag)||TYPES.iter().any(|t|t.0==tag))||
                n.attributes().any(|a|a.namespace().is_some()||!fs.iter().any(|f|f.key==a.name())&&!(is_prompt(tag)&&a.name()=="policy"))||
                n.children().any(|x|x.is_text()&&!x.text().unwrap_or("").trim().is_empty()){
                return Err(format!("Unsupported XML in {tag}; use XML mode"))
            }
            let mut children=n.children().filter(|n|n.is_element()).map(|n|walk(n,depth+1)).collect::<Result<Vec<_>>>()?;
            if conditional(tag){
                if children.is_empty()||children.len()>2||children[0].tag!="then"||children.len()==2&&children[1].tag!="else"{return Err("Conditional needs Then and optional Else".into())}
                // The optional empty Else is available to edit; it has no actions.
                if children.len()==1{children.push(Block::new("else"))}
            }else if !container(tag)&&!children.is_empty()||children.iter().any(|x|x.tag=="macro"||branch(&x.tag)&&!conditional(tag)){
                return Err(format!("Unexpected nested block in {tag}"))
            }
            let mut attrs:Vec<(String,String)>=n.attributes().map(|a|(a.name().into(),a.value().into())).collect();
            if is_prompt(tag){
                let mode=match (n.attribute("prompt"),n.attribute("policy")){
                    (Some("long"),None)|(None,Some("default"))=>"long",
                    (Some("always"),None)|(None,Some("always"))|(None,None)=>"always",
                    _=>return Err("Invalid or conflicting prompt setting; use XML mode".into()),
                };
                attrs.retain(|(k,_)|k!="policy"&&k!="prompt");
                attrs.push(("prompt".into(),mode.into()));
            }
            Ok(Block{tag:tag.into(),attrs,children})
        }
        walk(d.root_element(),0)
    }
    fn xml(&self)->String{
        fn escape(s:&str)->String{let mut r=String::new();for c in s.chars(){match c{'&'=>r.push_str("&amp;"),'<'=>r.push_str("&lt;"),'>'=>r.push_str("&gt;"),'"'=>r.push_str("&quot;"),'\t'=>r.push_str("&#9;"),'\r'=>r.push_str("&#13;"),'\n'=>r.push_str("&#10;"),_=>r.push(c)}}r}
        fn write(n:&Block,r:&mut String,d:usize){let pad="  ".repeat(d);r.push_str(&pad);r.push('<');r.push_str(&n.tag);for(k,v)in &n.attrs{r.push(' ');r.push_str(k);r.push_str("=\"");r.push_str(&escape(v));r.push('"');}
            if n.children.is_empty(){r.push_str("/>\n")}else{r.push_str(">\n");for c in &n.children{write(c,r,d+1)}r.push_str(&pad);r.push_str("</");r.push_str(&n.tag);r.push_str(">\n");}}
        let mut r=String::new();write(self,&mut r,0);r
    }
    fn paths(&self)->Vec<Vec<usize>>{
        fn walk(n:&Block,p:&mut Vec<usize>,out:&mut Vec<Vec<usize>>){for(i,c)in n.children.iter().enumerate(){p.push(i);out.push(p.clone());walk(c,p,out);p.pop();}}
        let mut out=vec![];walk(self,&mut vec![],&mut out);out
    }
    fn at(&self,p:&[usize])->&Block{let mut n=self;for &i in p{n=&n.children[i]}n}
    fn at_mut(&mut self,p:&[usize])->&mut Block{let mut n=self;for &i in p{n=&mut n.children[i]}n}
}
fn model<T:'static+Clone>(v:Vec<T>)->ModelRc<T>{ModelRc::new(VecModel::from(v))}
fn strings(v:&[&str])->ModelRc<SharedString>{model(v.iter().map(|x|(*x).into()).collect())}
fn choose_path(tree:&Block,i:i32)->Vec<usize>{tree.paths().get(i as usize).cloned().unwrap_or_default()}
fn show_rows(ui:&Studio,t:&Block,path:&[usize]){
    let paths=t.paths();
    ui.set_visual_steps(model(paths.iter().map(|p|{
        let b=t.at(p);
        let summary=b.attrs.iter().map(|(k,v)|format!("{k}: {}",v.replace(['\r','\n','\t']," "))).collect::<Vec<_>>().join(" · ");
        VisualStep{accent_group:accent_group(&b.tag),title:title(&b.tag).into(),detail:summary.into(),depth:p.len() as i32 - 1,branch:branch(&b.tag),accepts_drop:container(&b.tag)||conditional(&b.tag)}
    }).collect()));
    ui.set_visual_selected(paths.iter().position(|p|p==path).map_or(-1,|i|i as i32));
    let b=t.at(path);
    ui.set_visual_can_inside(container(&b.tag));
    ui.set_visual_is_if(conditional(&b.tag));
    ui.set_visual_run_mode(t.get("run").unwrap_or("once").into());
    ui.set_visual_can_up(arrow_destination(t,path,-1).is_some());
    ui.set_visual_can_down(arrow_destination(t,path,1).is_some());
    ui.set_visual_can_out(out_destination(t,path,1).is_some());
    ui.set_visual_can_delete(!path.is_empty()&&!branch(&b.tag));
}
fn show(ui:&Studio,t:&Block,path:&[usize]){
    show_rows(ui,t,path);
    let b=t.at(path);
    ui.set_visual_heading(if path.is_empty(){"Macro settings"}else{title(&b.tag)}.into());
    ui.set_visual_fields(model(fields(&b.tag).iter().filter(|_|!path.is_empty()).map(|f|VisualField{
        key:f.key.into(),label:f.label.into(),value:b.get(f.key).unwrap_or(if matches!(f.key,"run"|"prompt"|"title"|"ms"|"default") {f.default} else {""}).into(),options:strings(f.options),
    }).collect()));
    ui.set_visual_prompt(matches!(b.tag.as_str(),"prompt"|"promptYesNo"|"promptChoice"));
    ui.set_visual_ready(true);
    ui.set_visual_error("".into());
}
pub fn refresh(ui:&Studio){
    match Block::parse(ui.get_button_macro_xml().as_str()){
        Ok(t)=>show(ui,&t,&[]),
        Err(e)=>{ui.set_visual_ready(false);ui.set_visual_error(e.into());}
    }
}
fn update(ui:&Studio,op:impl FnOnce(&mut Block,&mut Vec<usize>)->Result<()>,fields_changed:bool){
    if crate::dialog::busy(){return}
    let result=(||->Result<_>{
        let mut t=Block::parse(ui.get_button_macro_xml().as_str())?;let mut p=choose_path(&t,ui.get_visual_selected());
        op(&mut t,&mut p)?;let xml=t.xml();Block::parse(&xml)?;
        Ok((t,p,xml))
    })();
    match result{
        Ok((t,p,xml))=>{ui.set_button_macro_xml(xml.into());ui.set_macro_notice("Draft changed — validate before assigning.".into());if fields_changed{show(ui,&t,&p)}else{show_rows(ui,&t,&p)}},
        Err(e)=>ui.set_macro_notice(e.into())
    }
}
fn insert(t:&mut Block,p:&mut Vec<usize>,tag:&str,inside:bool)->Result<()>{
    if !TYPES.iter().any(|x|x.0==tag){return Err("Choose a block type".into())}
    if p.is_empty()||inside{
        if conditional(&t.at(p).tag){p.push(0)}
        if !container(&t.at(p).tag){return Err("Select a loop or branch to insert inside".into())}
        let children=&mut t.at_mut(p).children;let i=children.len();children.push(Block::new(tag));p.push(i);
    }else{
        if branch(&t.at(p).tag){return Err("Insert inside Then or Else, not next to it".into())}
        let i=p.pop().unwrap()+1;t.at_mut(p).children.insert(i,Block::new(tag));p.push(i);
    }Ok(())
}
fn insert_branch(t:&mut Block,p:&mut Vec<usize>,tag:&str,which:usize)->Result<()>{
    if which>1||!conditional(&t.at(p).tag){return Err("Select an If block first".into())}
    p.push(which);
    insert(t,p,tag,true)
}
// Destinations are expressed in the ORIGINAL tree, before detaching the
// source. Moving across branches must adjust sibling indices after removal.
#[derive(Clone,Debug,PartialEq,Eq)]
struct Destination {parent:Vec<usize>,index:usize}
fn inside_destination(t:&Block,path:&[usize],append:bool)->Option<Destination>{
    let mut parent=path.to_vec();
    if conditional(&t.at(&parent).tag){parent.push(0)} // explicit If defaults to Then
    if !container(&t.at(&parent).tag){return None}
    let index=if append{t.at(&parent).children.len()}else{0};
    Some(Destination{parent,index})
}
fn beside_destination(t:&Block,path:&[usize],after:bool)->Option<Destination>{
    let (&i,parent)=path.split_last()?;
    if branch(&t.at(path).tag){return None}
    Some(Destination{parent:parent.to_vec(),index:i+if after{1}else{0}})
}
fn out_destination(t:&Block,source:&[usize],dir:i32)->Option<Destination>{
    if source.len()<2||branch(&t.at(source).tag){return None}
    let parent=&source[..source.len()-1];
    // Then and Else are structural children of If, not movable blocks.
    let owner=if branch(&t.at(parent).tag){&parent[..parent.len()-1]}else{parent};
    beside_destination(t,owner,dir>0)
}
fn arrow_destination(t:&Block,source:&[usize],dir:i32)->Option<Destination>{
    if !matches!(dir,-1|1)||source.is_empty()||branch(&t.at(source).tag){return None}
    let (&i,parent)=source.split_last()?;
    let neighbor=i as i32+dir;
    if neighbor<0||neighbor as usize>=t.at(parent).children.len(){
        return out_destination(t,source,dir)
    }
    let mut other=parent.to_vec();other.push(neighbor as usize);
    // Up from below enters the previous container at its end; down from
    // above enters the next container at its start. Else is explicit drop.
    inside_destination(t,&other,dir<0).or_else(||beside_destination(t,&other,dir>0))
}
fn drop_destination(t:&Block,target:i32,mode:i32)->Option<Destination>{
    if mode==3&&target==-1{return inside_destination(t,&[],true)}
    let paths=t.paths();let path=paths.get(target as usize)?;
    match mode{
        0=>beside_destination(t,path,false),
        1=>inside_destination(t,path,true),
        2=>beside_destination(t,path,true),
        _=>None,
    }
}
fn relocate(t:&mut Block,source:&mut Vec<usize>,mut dest:Destination)->Result<()>{
    let (&i,parent)=source.split_last().ok_or("Select a movable block")?;
    if branch(&t.at(source).tag){return Err("Then and Else cannot be moved independently of their If".into())}
    if dest.parent.starts_with(source.as_slice()){return Err("A block cannot be moved into itself or its children".into())}
    if !container(&t.at(&dest.parent).tag)||dest.index>t.at(&dest.parent).children.len(){
        return Err("Invalid drop position".into())
    }
    // Remove the original exactly once, preserving its properties and subtree.
    // If a destination is inside a sibling following the source, that
    // sibling's original index shifts down by one when the source is removed.
    if dest.parent.as_slice()==parent{
        if dest.index>i{dest.index-=1}
    }else if dest.parent.starts_with(parent)&&dest.parent[parent.len()]>i{
        dest.parent[parent.len()]-=1;
    }
    let node=t.at_mut(parent).children.remove(i);
    t.at_mut(&dest.parent).children.insert(dest.index,node);
    dest.parent.push(dest.index);
    *source=dest.parent;
    Ok(())
}
fn edit_field(t:&mut Block,p:&[usize],key:&str,value:&str)->Result<()>{
    let b=t.at_mut(p);
    if !fields(&b.tag).iter().any(|f|f.key==key){return Err("Unknown block property".into())}
    b.set(key,value);
    if key=="prompt"&&value=="long"&&b.get("default").is_none(){let v=if b.tag=="prompt"{"3"}else{"1"};b.set("default",v)}
    Ok(())
}
pub fn install(ui:&Studio){
    ui.set_visual_categories(strings(&GROUPS.iter().map(|x|x.0).collect::<Vec<_>>()));
    choose_group(ui,0);
    {let w=ui.as_weak();ui.on_choose_visual_category(move|i|if let Some(u)=w.upgrade(){choose_group(&u,i)});}
    {let w=ui.as_weak();ui.on_set_visual_run(move|v|if let Some(u)=w.upgrade(){
        if matches!(v.as_str(),"once"|"toggle"|"hold"){
            update(&u,|t,_|{t.set("run",v.as_str());Ok(())},false);
        }
    });}
    {let w=ui.as_weak();ui.on_refresh_blocks(move||if let Some(u)=w.upgrade(){refresh(&u)});}
    {let w=ui.as_weak();ui.on_select_visual(move|i|if let Some(u)=w.upgrade(){if let Ok(t)=Block::parse(u.get_button_macro_xml().as_str()){let p=choose_path(&t,i);show(&u,&t,&p)}});}
    {let w=ui.as_weak();ui.on_edit_visual_field(move|k,v|if let Some(u)=w.upgrade(){update(&u,|t,p|edit_field(t,p,k.as_str(),v.as_str()),false)});}
    {let w=ui.as_weak();ui.on_add_visual(move|inside|if let Some(u)=w.upgrade(){if let Some(tag)=selected_tag(u.get_visual_category(),u.get_visual_type_index()){update(&u,|t,p|insert(t,p,tag,inside),true)}});}
    {let w=ui.as_weak();ui.on_add_visual_branch(move|which|if let Some(u)=w.upgrade(){
        if let Some(tag)=selected_tag(u.get_visual_category(),u.get_visual_type_index()){
            update(&u,|t,p|insert_branch(t,p,tag,which as usize),true)
        }
    });}
    {let w=ui.as_weak();ui.on_move_visual(move|dir|if let Some(u)=w.upgrade(){update(&u,|t,p|{
        let dest=arrow_destination(t,p,dir).ok_or("No block position in that direction")?;
        relocate(t,p,dest)
    },true)});}
    {let w=ui.as_weak();ui.on_move_visual_out(move||if let Some(u)=w.upgrade(){update(&u,|t,p|{
        let dest=out_destination(t,p,1).ok_or("Select a nested block")?;
        relocate(t,p,dest)
    },true)});}
    {let w=ui.as_weak();ui.on_drop_visual(move|source,target,mode|if let Some(u)=w.upgrade(){
        if source==target{return}
        update(&u,|t,p|{
            *p=t.paths().get(source as usize).cloned().ok_or("Invalid source block")?;
            let dest=drop_destination(t,target,mode).ok_or("Drop on a block, branch or macro end")?;
            relocate(t,p,dest)
        },true)
    });}
    {let w=ui.as_weak();ui.on_delete_visual(move||if let Some(u)=w.upgrade(){
        crate::dialog::confirm(&u,"Delete macro block?","Delete the selected block and its nested steps?","Delete block",true,|u|{
            update(u,|t,p|{if p.is_empty()||branch(&t.at(p).tag){return Err("Select a removable block".into())}let i=p.pop().unwrap();t.at_mut(p).children.remove(i);Ok(())},true)
        });
    });}
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn palette_complete(){
        let mut all=GROUPS.iter().flat_map(|g|g.1.iter().copied()).collect::<Vec<_>>();
        let mut expected=TYPES.iter().map(|x|x.0).collect::<Vec<_>>();
        all.sort_unstable();expected.sort_unstable();
        assert_eq!(all,expected);
        assert!(GROUPS.iter().all(|g|!g.1.is_empty()&&g.1.len()<=7));
        assert_eq!(selected_tag(1,0),Some("move"));assert_eq!(selected_tag(2,0),Some("delay"));
        assert_eq!(selected_tag(3,0),Some("if"));assert_eq!(selected_tag(-1,0),None);
        assert_eq!(GROUPS[2],("Timing",&["delay"][..]));
        assert_eq!(GROUPS[3].0,"Control");
        assert_eq!(selected_tag(3,3),Some("repeat"));assert_eq!(selected_tag(3,4),Some("until"));
        assert_eq!(selected_tag(3,5),Some("break"));assert_eq!(selected_tag(3,6),Some("call"));
        assert_eq!(selected_tag(3,7),None);
        assert_eq!(title("repeat"),"Loop (repeat)");assert_eq!(title("until"),"Loop until");
    }
    #[test]fn control_palette_loops_compile(){
        let mut t=Block::new("macro");let mut p=vec![];
        insert(&mut t,&mut p,"set",false).unwrap();
        insert(&mut t,&mut p,selected_tag(3,3).unwrap(),false).unwrap();
        insert(&mut t,&mut p,"tap",true).unwrap();
        assert_eq!(p,vec![1,0]);assert_eq!(t.at(&[1]).tag,"repeat");
        p=vec![1];
        insert(&mut t,&mut p,selected_tag(3,4).unwrap(),false).unwrap();
        insert(&mut t,&mut p,"add",true).unwrap();
        insert(&mut t,&mut p,selected_tag(3,5).unwrap(),false).unwrap();
        assert_eq!(p,vec![2,1]);assert_eq!(t.at(&[2]).tag,"until");
        assert_eq!(t.at(&p).tag,"break");
        assert_eq!(Block::parse(&t.xml()).unwrap(),t);
        assert!(crate::macro_compiler::compile(&t.xml()).is_ok());
    }
    #[test]fn direct_branches_and_run_mode(){
        let mut t=Block::new("macro");let mut p=vec![];
        insert(&mut t,&mut p,"if",false).unwrap();
        insert_branch(&mut t,&mut p,"move",0).unwrap();assert_eq!(p,vec![0,0,0]);
        p=vec![0];insert_branch(&mut t,&mut p,"delay",1).unwrap();assert_eq!(p,vec![0,1,0]);
        t.set("run","toggle");
        let round=Block::parse(&t.xml()).unwrap();
        assert_eq!(round.get("run"),Some("toggle"));
        assert_eq!(round.at(&[0,0,0]).tag,"move");assert_eq!(round.at(&[0,1,0]).tag,"delay");
        assert!(crate::macro_compiler::compile(&t.xml()).is_ok());
        assert!(insert_branch(&mut t,&mut p,"tap",1).is_err());
    }
    #[test]fn arrows_enter_and_leave_if(){
        let mut t=Block::parse(r#"<macro><set var="n" value="1"/><if var="n" op="eq" value="1"><then><tap key="A"/></then><else><tap key="B"/></else></if><delay ms="20"/></macro>"#).unwrap();
        let original=t.clone();let mut p=vec![2];
        let d=arrow_destination(&t,&p,-1).unwrap();relocate(&mut t,&mut p,d).unwrap();
        assert_eq!(p,vec![1,0,1]);assert_eq!(t.at(&p).tag,"delay");
        let d=arrow_destination(&t,&p,1).unwrap();relocate(&mut t,&mut p,d).unwrap();
        assert_eq!(p,vec![2]);assert_eq!(t,original);
        let mut p=vec![0];let d=arrow_destination(&t,&p,1).unwrap();
        relocate(&mut t,&mut p,d).unwrap();
        assert_eq!(p,vec![0,0,0]);assert_eq!(t.at(&p).tag,"set");
        let d=arrow_destination(&t,&p,-1).unwrap();relocate(&mut t,&mut p,d).unwrap();
        assert_eq!(t,original);
        assert!(crate::macro_compiler::compile(&t.xml()).is_ok());
    }
    #[test]fn drag_between_branches_and_root(){
        let mut t=Block::parse(r#"<macro><if var="n" op="eq" value="1"><then><repeat count="2"><tap key="A"/></repeat></then><else><delay ms="5"/></else></if><tap key="B"/></macro>"#).unwrap();
        let count=t.paths().len();
        let mut p=vec![0,0,0];let saved=t.at(&p).clone();
        let target=t.paths().iter().position(|p|p==&vec![0,1]).unwrap() as i32;
        let d=drop_destination(&t,target,1).unwrap();
        relocate(&mut t,&mut p,d).unwrap();
        assert_eq!(p,vec![0,1,1]);assert_eq!(t.at(&p),&saved);assert_eq!(t.paths().len(),count);
        let d=drop_destination(&t,-1,3).unwrap();relocate(&mut t,&mut p,d).unwrap();
        assert_eq!(p,vec![2]);assert_eq!(t.at(&p),&saved);
        let d=drop_destination(&t,0,0).unwrap();relocate(&mut t,&mut p,d).unwrap();
        assert_eq!(p,vec![0]);assert_eq!(t.at(&p),&saved);assert_eq!(t.paths().len(),count);
        assert_eq!(Block::parse(&t.xml()).unwrap(),t);
        assert!(crate::macro_compiler::compile(&t.xml()).is_ok());
    }
    #[test]fn drag_rejects_cycles_and_structural_rows(){
        let mut t=Block::parse(r#"<macro><repeat count="2"><if var="n" op="eq" value="1"><then><tap key="A"/></then></if></repeat><delay ms="10"/></macro>"#).unwrap();
        let original=t.clone();let mut p=vec![0];
        let d=inside_destination(&t,&[0,0,0],true).unwrap();
        assert!(relocate(&mut t,&mut p,d).is_err());assert_eq!(t,original);
        let d=inside_destination(&t,&[0],true).unwrap();
        assert!(relocate(&mut t,&mut p,d).is_err());assert_eq!(t,original);
        let mut p=vec![0,0,0];let d=inside_destination(&t,&[],true).unwrap();
        assert!(relocate(&mut t,&mut p,d).is_err());assert_eq!(t,original);
        assert!(inside_destination(&t,&[1],true).is_none());
        assert!(beside_destination(&t,&[0,0,0],true).is_none());
        assert!(drop_destination(&t,-2,1).is_none());
        assert!(arrow_destination(&t,&[0],-1).is_none());
    }
    #[test]fn drag_adjusts_indices_and_outdent(){
        let mut t=Block::parse(r#"<macro><tap key="A"/><repeat count="2"><tap key="B"/><tap key="C"/></repeat><tap key="D"/></macro>"#).unwrap();
        let mut p=vec![0];let d=inside_destination(&t,&[1],false).unwrap();
        relocate(&mut t,&mut p,d).unwrap();
        assert_eq!(p,vec![0,0]);assert_eq!(t.at(&p).get("key"),Some("A"));
        let d=out_destination(&t,&p,1).unwrap();relocate(&mut t,&mut p,d).unwrap();
        assert_eq!(p,vec![1]);assert_eq!(t.at(&p).get("key"),Some("A"));
        let d=arrow_destination(&t,&p,1).unwrap();relocate(&mut t,&mut p,d).unwrap();
        assert_eq!(p,vec![2]);assert_eq!(t.at(&p).get("key"),Some("A"));
        assert!(crate::macro_compiler::compile(&t.xml()).is_ok());
    }
    #[test]fn exhaustive_tree_destinations_preserve_blocks(){
        let original=Block::parse(r#"<macro><tap key="A"/><if var="n" op="eq" value="1"><then><repeat count="2"><tap key="B"/><tap key="C"/></repeat></then><else><delay ms="50"/></else></if><until var="n" op="gt" value="3"><add var="n" value="1"/></until><tap key="D"/></macro>"#).unwrap();
        let paths=original.paths();
        for source in &paths{
            if branch(&original.at(source).tag){continue}
            for (target,mode) in (-1..paths.len() as i32).flat_map(|target|(0..4).map(move|mode|(target,mode))){
                let Some(dest)=drop_destination(&original,target,mode) else{continue};
                let mut copy=original.clone();let mut p=source.clone();
                let node=original.at(source).clone();
                if dest.parent.starts_with(source){
                    assert!(relocate(&mut copy,&mut p,dest).is_err());assert_eq!(copy,original);
                }else{
                    relocate(&mut copy,&mut p,dest).unwrap();
                    assert_eq!(copy.at(&p),&node);
                    assert_eq!(copy.paths().len(),paths.len());
                    assert_eq!(Block::parse(&copy.xml()).unwrap(),copy);
                }
            }
        }
    }
    #[test]fn nested_and_escaped(){let raw=r#"<macro><if var="n" op="eq" value="1"><then><text value="A&amp;B&#10;C" layout="UK"/></then></if></macro>"#;let t=Block::parse(raw).unwrap();assert_eq!(t.at(&[0,0,0]).get("value"),Some("A&B\nC"));assert_eq!(Block::parse(&t.xml()).unwrap(),t);assert!(crate::macro_compiler::compile(&t.xml()).is_ok());}
    #[test]fn insert_edit_prompt(){let mut t=Block::new("macro");let mut p=vec![];insert(&mut t,&mut p,"repeat",false).unwrap();insert(&mut t,&mut p,"prompt",true).unwrap();assert_eq!(t.at(&p).get("prompt"),Some("long"));let (b,pending)=crate::macro_compiler::compile_info(&t.xml()).unwrap();assert_eq!(b[4],2);assert!(pending);edit_field(&mut t,&p,"prompt","always").unwrap();assert!(!crate::macro_compiler::compile_info(&t.xml()).unwrap().1);}
    #[test]fn legacy_mode_preserved(){
        let t=Block::parse(r#"<macro><prompt var="n" default="3"/></macro>"#).unwrap();
        assert_eq!(t.children[0].get("prompt"),Some("always"));
        let t=Block::parse(r#"<macro><prompt var="n" default="3" policy="default"/></macro>"#).unwrap();
        assert_eq!(t.children[0].get("prompt"),Some("long"));assert!(!t.xml().contains("policy="));
    }
    #[test]fn all_starters_open_as_blocks(){
        for i in 0..10 {let (_,xml)=crate::macro_library::load_starter(i).unwrap();let t=Block::parse(&xml).unwrap();
            assert_eq!(crate::macro_compiler::compile(&xml).unwrap(),crate::macro_compiler::compile(&t.xml()).unwrap());}
    }
    #[test]fn rejects_lossy(){for x in ["<macro><!-- comment --><tap key='A'/></macro>","<macro><tap key='A' extra='1'/></macro>","<macro><then/></macro>"]{assert!(Block::parse(x).is_err());}}
}

// Explicit append from the recording review, never from the capture routine.
pub fn append_recording(ui:&Studio,recorded:&str)->Result<()> {
    let mut draft=Block::parse(ui.get_button_macro_xml().as_str())?;
    let imported=Block::parse(recorded)?;
    if imported.children.is_empty(){return Err("Recording is empty".into())}
    draft.children.extend(imported.children);
    let xml=draft.xml();
    Block::parse(&xml)?;
    crate::macro_compiler::compile(&xml)?;
    ui.set_button_macro_xml(xml.into());
    refresh(ui);
    ui.set_macro_notice("Recording appended to draft. Review, then Use for button.".into());
    Ok(())
}
