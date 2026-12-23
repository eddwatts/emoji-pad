// Studio-only interpreter of compiled EMAC. No device or host input APIs.
use crate::decks::Result;
use std::collections::VecDeque;
const MAX_STEPS:usize=100_000;
const MAX_MS:u64=3_600_000;
const BATCH:usize=500;
#[derive(Debug,Clone)]
struct Prompt {slot:usize, mode:u8, default:i32, text:String}
#[derive(Debug)]
struct Loop {begin:usize,end:usize,remaining:i32}
pub struct Simulation{
    code:Vec<u8>, names:Vec<String>, pending:bool, pc:usize, steps:usize,
    ms:u64, vars:[i32;16], loops:Vec<Loop>, prompt:Option<Prompt>, done:bool,
    rng:u32, log:VecDeque<String>, status:String,
}
impl Simulation{
    pub fn new(xml:&str)->Result<Self>{
        let (code,pending,names)=crate::macro_compiler::compile_simulation(xml)?;
        Ok(Self{code,names,pending,pc:16,steps:0,ms:40,vars:[0;16],loops:vec![],prompt:None,done:false,rng:1,log:VecDeque::new(),status:"Ready".into()})
    }
    fn instruction(&self)->usize{(self.pc-16)/8+1}
    fn next_name(&self)->&'static str{
        match self.code.get(self.pc).copied(){Some(1)=>"Key down",Some(2)=>"Key up",Some(3)=>"Mouse down",Some(4)=>"Mouse up",Some(5)=>"Mouse movement / wheel",Some(6)=>"Delay",Some(7)=>"Repeat",Some(8)=>"End repeat",Some(9)=>"Set",Some(10)=>"Add",Some(11)=>"Subtract",Some(12)=>"Multiply",Some(13)=>"Divide",Some(14)=>"Random",Some(15)=>"If",Some(16)=>"Else",Some(17)=>"End if",Some(18)=>"Until",Some(19)=>"End until",Some(20)=>"Break",Some(21)=>"Prompt",_=>"End / next cycle"}
    }
    fn record(&mut self,s:String){
        if self.log.len()>=200{self.log.pop_front();} self.log.push_back(s);
    }
    fn boundary(&self,from:usize,allow_else:bool)->Result<usize>{
        let mut nested=0;
        for i in (from..self.code.len()).step_by(8){
            match self.code[i]{
                7|15|18=>nested+=1,
                8|17|19=>{if nested==0{return Ok(i)}nested-=1;},
                16 if nested==0&&allow_else=>return Ok(i),
                _=>{}
            }
        }
        Err("Missing control boundary".into())
    }
    fn next(&mut self)->Result<String>{
        let op=self.code[self.pc];let a=self.code[self.pc+1] as usize;let b=self.code[self.pc+2];let c=self.code[self.pc+3];
        let raw=i32::from_le_bytes(self.code[self.pc+4..self.pc+8].try_into().unwrap());
        let v=if (1..=16).contains(&c){self.vars[c as usize-1]}else{raw};
        self.pc+=8;self.steps+=1;
        let name=self.names.get(a).cloned().unwrap_or_default();
        let condition=if matches!(op,15|18){let lhs=self.vars[a];match b{0=>lhs==v,1=>lhs!=v,2=>lhs<v,3=>lhs<=v,4=>lhs>v,_=>lhs>=v}}else{false};
        let mut duration=8;
        let msg=match op{
            1|2=>format!("Key {} HID 0x{a:02X}",if op==1{"down"}else{"up"}),
            3|4=>format!("Mouse {} mask {a}",if op==3{"down"}else{"up"}),
            5=>format!("Move {}, {}; wheel {}",a as i8,b as i8,c as i8),
            6=>{if !(0..=600000).contains(&v){return Err("Delay out of range".into())}duration=v as u64;format!("Wait {v} ms")},
            7=>{if !(0..=10000).contains(&v){return Err("Repeat out of range".into())}let end=self.boundary(self.pc,false)?;if v==0{self.pc=end+8}else{self.loops.push(Loop{begin:self.pc,end,remaining:v});}format!("Repeat {v}")},
            8=>{let mut l=self.loops.pop().ok_or("Missing repeat")?;l.remaining-=1;let left=l.remaining;if left>0{self.pc=l.begin;self.loops.push(l);}format!("End repeat; {left} remaining")},
            9..=14=>{
                let left=self.vars[a];let value=match op{
                    9=>Some(v),10=>left.checked_add(v),11=>left.checked_sub(v),12=>left.checked_mul(v),13=>left.checked_div(v),
                    _=>{if v<0{return Err("Random maximum negative".into())}self.rng^=self.rng<<13;self.rng^=self.rng>>17;self.rng^=self.rng<<5;Some((self.rng%(v as u32+1)) as i32)}
                }.ok_or("Arithmetic overflow or division by zero")?;
                self.vars[a]=value;format!("{name} = {value}")
            },
            15=>{let yes=condition;if !yes{self.pc=self.boundary(self.pc,true)?+8;}format!("If: {yes}")},
            16=>{self.pc=self.boundary(self.pc,false)?+8;"Skip else".into()},
            17=>"End if".into(),
            18=>{let yes=condition;let end=self.boundary(self.pc,false)?;if yes{self.pc=end+8}else{self.loops.push(Loop{begin:self.pc-8,end,remaining:0});}format!("Until: {yes}")},
            19=>{self.pc=self.loops.pop().ok_or("Missing until")?.begin;"Repeat until".into()},
            20=>{self.pc=self.loops.pop().ok_or("Break outside loop")?.end+8;"Break".into()},
            21=>{
                let mut text=Vec::new();for _ in 0..c{if self.pc+8>self.code.len()||self.code[self.pc]!=22{return Err("Invalid prompt metadata".into())}text.extend_from_slice(&self.code[self.pc+1..self.pc+8]);self.pc+=8;}
                let text=String::from_utf8_lossy(&text).trim_end_matches('\0').replace('|'," / ");
                self.prompt=Some(Prompt{slot:a,mode:b,default:raw,text:text.clone()});
                format!("Prompt {name}: {text} (default {raw}) — simulated input release")
            },
            _=>return Err("Unknown instruction".into()),
        };
        self.ms+=duration;Ok(msg)
    }
    fn step(&mut self){
        if self.done||self.prompt.is_some(){return}
        if self.steps>=MAX_STEPS||self.ms>=MAX_MS{self.stop("Simulation limit reached");return}
        if self.pc>=self.code.len(){
            if self.code[5]!=0{self.pc=16;self.loops.clear();self.ms+=40;self.record("Repeat cycle — simulated input release".into());self.status="Next cycle".into();}
            else{self.stop("Finished");}
            return
        }
        let i=self.instruction();
        match self.next(){Ok(m)=>{self.status=if self.prompt.is_some(){"Waiting for prompt".into()}else{"Paused".into()};self.record(format!("{i}: {m}"));},Err(e)=>self.stop(&format!("FAULT: {e}"))}
    }
    fn stop(&mut self,reason:&str){self.done=true;self.prompt=None;self.status=reason.into();self.record(format!("{reason} — simulated release all inputs"));}
    fn answer(&mut self,value:i32)->Result<()>{
        let p=self.prompt.as_ref().ok_or("No pending prompt")?;
        if value<(if p.mode>=2{1}else{0})||value>(if p.mode==0{10000}else{p.mode as i32}){return Err("Answer outside allowed range".into())}
        self.vars[p.slot]=value;self.prompt=None;self.ms+=40;self.status="Paused".into();self.record(format!("Prompt answer: {value}"));Ok(())
    }
    fn run_batch(&mut self,breakpoint:usize){
        // Run synchronous bounded chunks; first instruction may step past a breakpoint
        // only via Step. Run always stops *before* the requested instruction.
        for _ in 0..BATCH {
            if self.done||self.prompt.is_some(){return}
            if breakpoint>0&&self.pc<self.code.len()&&self.instruction()==breakpoint{self.status="Breakpoint reached — Step to continue".into();return}
            self.step();
        }
        if !self.done&&self.prompt.is_none(){self.status="Paused after 500 steps — Run again to continue".into();}
    }
}
use crate::Studio;
use slint::ComponentHandle;
use std::{cell::RefCell,rc::Rc};
fn show(ui:&Studio,s:&Simulation,refresh_answer:bool){
    ui.set_debug_status(format!("{} · Next: {} / {} ({}) · {} steps · {} ms simulated{}",s.status,s.instruction().min((s.code.len()-16)/8),(s.code.len()-16)/8,s.next_name(),s.steps,s.ms,if s.pending{" · Simulation asks for long-press prompts to test alternate values"}else{""}).into());
    ui.set_debug_done(s.done);
    ui.set_debug_waiting(s.prompt.is_some());
    ui.set_debug_vars(s.names.iter().enumerate().map(|(i,n)|format!("{n} = {}",s.vars[i])).collect::<Vec<_>>().join("\n").into());
    ui.set_debug_log_lines(s.log.len() as i32);
    ui.set_debug_log(s.log.iter().cloned().collect::<Vec<_>>().join("\n").into());
    if let Some(p)=&s.prompt{
        let range=if p.mode==0{"0–10000".into()}else if p.mode==1{"0 = No, 1 = Yes".into()}else{format!("1–{} (option number)",p.mode)};
        ui.set_debug_prompt(format!("{} — {} · Enter {range} · Default {}",s.names[p.slot],p.text,p.default).into());
        if refresh_answer{ui.set_debug_answer(p.default.to_string().into());}
    }else{ui.set_debug_prompt("".into());}
}
pub fn install(ui:&Studio){
    let state=Rc::new(RefCell::new(None::<Simulation>));
    {let state=state.clone();let w=ui.as_weak();ui.on_debug_discard(move||{*state.borrow_mut()=None;if let Some(u)=w.upgrade(){
        u.set_debug_done(true);u.set_debug_waiting(false);u.set_debug_log_lines(0);
        u.set_debug_log("".into());u.set_debug_vars("".into());u.set_debug_prompt("".into());u.set_debug_answer("".into());
    }});}
    {let(w,state)=(ui.as_weak(),state.clone());ui.on_debug_reset(move||{if let Some(u)=w.upgrade(){
        *state.borrow_mut()=None;u.set_debug_done(true);u.set_debug_waiting(false);u.set_debug_log_lines(0);u.set_debug_log("".into());u.set_debug_vars("".into());
        match Simulation::new(u.get_button_macro_xml().as_str()){Ok(s)=>{show(&u,&s,true);*state.borrow_mut()=Some(s);},Err(e)=>u.set_debug_status(e.into())}
    }});}
    {let(w,state)=(ui.as_weak(),state.clone());ui.on_debug_command(move|cmd|{if let Some(u)=w.upgrade(){if let Some(s)=state.borrow_mut().as_mut(){
        match cmd.as_str(){
            "step"=>s.step(),
            "run"=>{let Ok(bp)=u.get_debug_breakpoint().trim().parse::<usize>()else{u.set_debug_status("Enter a non-negative instruction number (0 = none)".into());return};if bp>(s.code.len()-16)/8{u.set_debug_status("Breakpoint exceeds compiled instruction count".into());return}s.run_batch(bp);},
            "stop"=>s.stop("Stopped"),
            "answer"=>{match u.get_debug_answer().trim().parse::<i32>().map_err(|_|"Enter an integer answer".to_string()).and_then(|v|s.answer(v)){Ok(())=>{},Err(e)=>{u.set_debug_status(e.into());return}}},
            _=>return,
        }show(&u,s,true);
    }}});}
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn loops_branches_prompts(){
        let mut s=Simulation::new(r#"<macro><set var="n" value="0"/><repeat count="3"><add var="n" value="2"/></repeat><if var="n" op="eq" value="6"><then><prompt var="answer" default="4"/></then><else><set var="n" value="99"/></else></if><add var="n" value="$answer"/></macro>"#).unwrap();
        s.run_batch(2);assert_eq!(s.instruction(),2);s.run_batch(0);assert_eq!(s.vars[0],6);assert!(s.prompt.is_some());assert!(s.answer(-1).is_err());s.answer(4).unwrap();s.run_batch(0);assert_eq!(s.vars[0],10);assert!(s.done);
    }
    #[test]fn bound_and_fault(){let mut s=Simulation::new(r#"<macro run="toggle"><delay ms="1"/></macro>"#).unwrap();s.run_batch(0);assert!(!s.done&&s.steps<=BATCH);assert!(s.log.len()<=200);
        let mut s=Simulation::new(r#"<macro><div var="n" value="0"/></macro>"#).unwrap();s.run_batch(0);assert!(s.done&&s.status.contains("FAULT"));}
    #[test]fn until_break(){let mut s=Simulation::new(r#"<macro><until var="n" op="ge" value="10"><add var="n" value="1"/><if var="n" op="eq" value="2"><then><break/></then></if></until></macro>"#).unwrap();s.run_batch(0);assert_eq!(s.vars[0],2);assert!(s.done);}
}
