// CPU backend selection. Driver-free mode never opens PawnIO.
// Unmapped ACPI zones are diagnostics, never silently CPU package temperature.
use crate::{acpi::{Worker,Reading},pawnio::CpuTemp,math::unique_zone_temp};
use std::time::{Duration,Instant};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Mode { Auto, Native, Acpi, Pawnio }
impl Mode {
    pub fn parse(s:&str)->Result<Self,String>{
        match s {
            "auto"=>Ok(Self::Auto),"native"=>Ok(Self::Native),
            "acpi"=>Ok(Self::Acpi),"pawnio"=>Ok(Self::Pawnio),
            _=>Err("CPU mode must be auto, native, acpi or pawnio".into())
        }
    }
    pub fn allows_pawnio(self)->bool{matches!(self,Self::Auto|Self::Pawnio)}
}
pub struct CpuSample {pub temp:Option<f64>, pub source:String, pub acpi:Option<Reading>}
pub struct CpuSensor {
    mode:Mode,vendor:String,family:u32,package:bool,
    pawnio:Option<CpuTemp>,retry:Duration,next_retry:Instant,
    acpi:Option<Worker>,acpi_compare:bool,acpi_zone:Option<String>,
    last_pawnio_error:Option<String>,last_acpi_error:Option<String>,last_source:String,
    simulated_until:Option<Instant>,
}
impl CpuSensor {
    pub fn new(mode:Mode,vendor:String,family:u32,package:bool,retry:Duration,compare:bool,zone:Option<String>)->Self {
        Self{mode,vendor,family,package,pawnio:None,retry,next_retry:Instant::now(),acpi:None,acpi_compare:compare,acpi_zone:zone,
            last_pawnio_error:None,last_acpi_error:None,last_source:String::new(),simulated_until:None}
    }
    pub fn simulate_loss(&mut self,duration:Duration){
        if self.mode.allows_pawnio(){
            self.pawnio=None;
            self.simulated_until=Some(Instant::now()+duration);
            self.next_retry=Instant::now()+duration;
            println!("  TEST: closed the probe's own PawnIO handle for {} seconds (no driver/service changes)",duration.as_secs());
        }
    }
    pub fn sample(&mut self)->CpuSample {
        let mut value=None;
        let mut source="unavailable".to_string();
        // Prefer real direct-package temperature. Opening the official DLL/module does
        // not install or stop a driver, and failure is nonfatal.
        if self.mode.allows_pawnio(){
            if self.pawnio.is_none() && Instant::now()>=self.next_retry{
                match CpuTemp::open(&self.vendor,self.family,self.package){
                    Ok(sensor)=>{
                        crate::runtime::log(&format!("CPU backend opened: PawnIO / {}",sensor.label()));
                        self.pawnio=Some(sensor);
                        self.last_pawnio_error=None;
                        self.simulated_until=None;
                    }
                    Err(e)=>{
                        if self.last_pawnio_error.as_ref()!=Some(&e){crate::runtime::log(&format!("PawnIO unavailable: {e}"));}
                        self.last_pawnio_error=Some(e);
                        self.next_retry=Instant::now()+self.retry;
                    }
                }
            }
            if let Some(sensor)=&self.pawnio{
                match sensor.sample(){
                    Ok(t)=>{value=Some(t);source=format!("PawnIO / {}",sensor.label());}
                    Err(e)=>{
                        crate::runtime::log(&format!("PawnIO sample failed: {e}; releasing handle and retrying in {}s",self.retry.as_secs()));
                        self.pawnio=None;
                        self.next_retry=Instant::now()+self.retry;
                    }
                }
            }
        }
        // AUTO requests ACPI only for an explicitly selected zone when PawnIO is unavailable. An
        // explicitly validated instance name is needed before using an ACPI reading.
        let use_acpi=self.mode==Mode::Acpi || self.acpi_compare || (self.mode==Mode::Auto && value.is_none() && self.acpi_zone.is_some());
        let use_acpi=use_acpi && self.mode!=Mode::Native;
        if use_acpi && self.acpi.is_none(){
            match Worker::start(){
                Ok(worker)=>{self.acpi=Some(worker);self.last_acpi_error=None;println!("  Native ACPI/WMI worker started");}
                Err(e)=>{
                    if self.last_acpi_error.as_ref()!=Some(&e){println!("  ACPI unavailable: {e}");}
                    self.last_acpi_error=Some(e);
                }
            }
        }
        if let Some(worker)=&self.acpi{worker.enable(use_acpi);}
        let acpi=if use_acpi{self.acpi.as_ref().and_then(|w|w.latest())}else{None};
        let acpi_allowed=matches!(self.mode,Mode::Auto|Mode::Acpi);
        if value.is_none() && acpi_allowed {
            if let (Some(wanted),Some(Reading{result:Ok(zones),..}))=(&self.acpi_zone,&acpi){
                value=unique_zone_temp(Some(wanted.as_str()),zones.iter().map(|z|(z.name.as_str(),z.temp)));
                if value.is_some(){source=format!("ACPI user-selected zone: {wanted}");}
            }
        }
        if self.mode==Mode::Native{source="native only (CPU temp disabled)".into();}
        if self.simulated_until.is_some_and(|t|Instant::now()<t) && value.is_none(){source="unavailable (simulated PawnIO loss)".into();}
        if source!=self.last_source {
            crate::runtime::log(&format!("CPU temperature source: {source}"));
            self.last_source=source.clone();
        }
        CpuSample{temp:value,source,acpi}
    }
}
