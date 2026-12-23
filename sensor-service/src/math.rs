// Pure conversion functions, independent of Windows or any driver.
pub fn amd_temperature(raw: u32) -> Option<f64> {
    if raw == 0 || raw == u32::MAX { return None; }
    let correction = if raw & 0x80000 != 0 || raw & 0x30000 == 0x30000 { 49.0 } else { 0.0 };
    let t = f64::from((raw >> 21) & 0x7ff) / 8.0 - correction;
    (0.0..=150.0).contains(&t).then_some(t)
}

pub fn intel_temperature(target: u64, status: u64) -> Option<f64> {
    let tjmax = ((target >> 16) & 0xff) as f64;
    if status & (1 << 31) == 0 || !(50.0..=125.0).contains(&tjmax) { return None; }
    let t = tjmax - ((status >> 16) & 0x7f) as f64;
    (0.0..=150.0).contains(&t).then_some(t)
}

pub fn rate(now: u64, before: u64, secs: f64) -> Option<f64> {
    if !secs.is_finite() || secs <= 0.0 { return None; }
    now.checked_sub(before).map(|delta| delta as f64 / secs)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn amd() {
        assert_eq!(amd_temperature(480 << 21), Some(60.0));
        assert_eq!(amd_temperature((872 << 21) | 0x80000), Some(60.0));
        assert_eq!(amd_temperature((872 << 21) | 0x30000), Some(60.0));
        assert_eq!(amd_temperature(0), None);
        assert_eq!(amd_temperature(u32::MAX), None);
    }
    #[test] fn intel() {
        assert_eq!(intel_temperature(100 << 16, (1 << 31) | (35 << 16)), Some(65.0));
        assert_eq!(intel_temperature(100 << 16, 35 << 16), None);
        assert_eq!(intel_temperature(0, 1 << 31), None);
    }
    #[test] fn rates() {
        assert_eq!(rate(800, 400, 2.0), Some(200.0));
        assert_eq!(rate(10, 400, 1.0), None);
        assert_eq!(rate(10, 0, 0.0), None);
    }
}

// ACPI current temperature in tenths of kelvin, not necessarily CPU temperature.
pub fn acpi_temperature(raw:u32)->Option<f64>{
    if raw==0 || raw==u32::MAX{return None;}
    let t=raw as f64/10.0-273.15;
    (-30.0..=150.0).contains(&t).then_some(t)
}
// Only an explicit unique user-validated ACPI instance may be selected.
pub fn unique_zone_temp<'a>(wanted:Option<&str>,zones:impl IntoIterator<Item=(&'a str,Option<f64>)>)->Option<f64>{
    let wanted=wanted?;
    let mut matches=zones.into_iter().filter(|(name,_)|name.eq_ignore_ascii_case(wanted));
    let value=matches.next()?.1;
    if matches.next().is_some(){None}else{value}
}
#[derive(Default)]
pub struct Stats { pub count:u64,pub min:f64,pub max:f64,pub mean:f64 }
impl Stats {
    pub fn add(&mut self,v:f64){
        if !v.is_finite(){return;}
        if self.count==0{self.min=v;self.max=v;}
        self.count+=1;
        self.min=self.min.min(v);
        self.max=self.max.max(v);
        self.mean+=(v-self.mean)/self.count as f64;
    }
}
#[cfg(test)]
mod more_tests {
    use super::*;
    #[test] fn acpi(){
        assert!((acpi_temperature(3132).unwrap()-40.05).abs()<0.00001);
        assert_eq!(acpi_temperature(0),None);
        assert_eq!(acpi_temperature(u32::MAX),None);
        assert_eq!(acpi_temperature(300),None);
    }
    #[test] fn zone_selection(){
        let zones=[("TZ00",Some(40.0)),("TZ01",Some(60.0))];
        assert_eq!(unique_zone_temp(None,zones),None);
        assert_eq!(unique_zone_temp(Some("tz01"),zones),Some(60.0));
        assert_eq!(unique_zone_temp(Some("missing"),zones),None);
        assert_eq!(unique_zone_temp(Some("TZ00"),[("TZ00",Some(40.0)),("TZ00",Some(42.0))]),None);
        assert_eq!(unique_zone_temp(Some("TZ00"),[("TZ00",None)]),None);
    }
    #[test] fn summaries(){
        let mut s=Stats::default();s.add(2.0);s.add(4.0);s.add(f64::NAN);s.add(6.0);
        assert_eq!((s.count,s.min,s.max,s.mean),(3,2.0,6.0,4.0));
    }
}
