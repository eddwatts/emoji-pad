// Shared, bounded UTC day identifiers and filenames; no external dependency.
pub const MESSAGE:u32=0x805A;
pub const MAX_BYTES:usize=16*1024*1024;
pub const HEADER:&str="segment,boot,uptime_ms,utc_epoch_ms,cpu_temp_c,cpu_load_pct,gpu_temp_c,gpu_load_pct,ram_pct,vram_pct,gpu_cable_a_c,gpu_cable_b_c,event,event_value\r\n";
pub fn valid_day(day:u32)->bool{day==0||(18262..=47482).contains(&day)}
pub fn valid_retention(days:u32)->bool{matches!(days,1|7|30)}
pub fn date(day:u32)->String{
    if day==0{return "Unsynchronised".into()}
    if !valid_day(day){return "Invalid date".into()}
    let leap=|y:u32|y%4==0&&(y%100!=0||y%400==0);
    let(mut y,mut d)=(1970,day);
    while d>=365+u32::from(leap(y)){d-=365+u32::from(leap(y));y+=1;}
    let months=[31,28+u32::from(leap(y)),31,30,31,30,31,31,30,31,30,31];
    let mut m=0;while d>=months[m]{d-=months[m];m+=1;}
    format!("{y:04}-{:02}-{:02}",m+1,d+1)
}
pub fn validate_csv(bytes:&[u8],day:u32)->bool{
    if !valid_day(day)||!bytes.starts_with(HEADER.as_bytes())||!bytes.ends_with(b"\n"){return false}
    let Ok(text)=std::str::from_utf8(bytes)else{return false};
    text.lines().skip(1).all(|line|{
        let fields:Vec<_>=line.split(',').collect();
        if fields.len()!=14||fields[0].parse::<u32>().ok()!=Some(day)||
            fields[1].len()!=8||!fields[1].bytes().all(|b|b.is_ascii_hexdigit())||
            fields[2].parse::<u32>().is_err()||fields[13].parse::<u16>().is_err(){return false}
        if day==0{if !fields[3].is_empty(){return false}}
        else if !fields[3].parse::<u64>().ok().is_some_and(|ms|ms/86400000==u64::from(day)){return false}
        if !fields[4..12].iter().all(|v|v.is_empty()||v.split_once('.').is_some_and(|(a,b)|!a.is_empty()&&a.bytes().all(|c|c.is_ascii_digit())&&b.len()==1&&b.bytes().all(|c|c.is_ascii_digit()))){return false}
        matches!(fields[12],"sample"|"telemetry_lost"|"telemetry_resumed"|"cable_fault"|"cable_clear"|"cable_gap_warning"|"cable_gap_clear")
    })
}
pub fn encode(kind:u32,value:u32)->Option<u32>{
    if matches!((kind,value),(0,0)|(3,0)|(4,0))||kind==1&&valid_day(value)||kind==2&&valid_retention(value){Some((kind<<24)|value)}else{None}
}
pub fn decode(v:u32)->Option<(u32,u32)>{let(kind,value)=(v>>24,v&0xffffff);encode(kind,value).map(|_|(kind,value))}
#[test]fn dates_and_requests(){
    assert_eq!(date(18262),"2020-01-01");assert_eq!(date(19782),"2024-02-29");assert_eq!(date(47482),"2100-01-01");
    let row=format!("{HEADER}19675,00000065,10,1700000000010,42.3,,,,,,,37.5,sample,0\r\n");
    assert!(validate_csv(row.as_bytes(),19675));assert!(!validate_csv(row.as_bytes(),19676));
    assert!(!validate_csv(row.trim_end().as_bytes(),19675));
    assert!(!validate_csv(row.replace("42.3","=invalid").as_bytes(),19675));
    assert_eq!(date(0),"Unsynchronised");assert_eq!(decode(encode(2,30).unwrap()),Some((2,30)));assert!(encode(2,2).is_none());assert!(encode(1,1).is_none());
}
