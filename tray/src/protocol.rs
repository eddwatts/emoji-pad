// Exact Stage 10.14C/10.15 vendor HID descriptor (firmware/src/pad_vendor_hid.h).
pub const LEN: usize = 64; // report ID + 63-byte payload
pub const REPORT_ID: u8 = 6;
pub const HEARTBEAT_MS: u64 = 500;
pub const DIAGNOSTIC_TIMEOUT_MS: u64 = 15_000;

pub fn diagnostic_query() -> [u8; LEN] {
    let mut r = [0; LEN];
    r[..6].copy_from_slice(&[REPORT_ID, 0x83, b'D', b'I', b'A', b'G']);
    r
}
// Existing maintenance-only E0 BOOT A5 request (firmware board.h).
pub fn enter_bootloader()->[u8;LEN]{
    let mut r=[0;LEN];r[..7].copy_from_slice(&[REPORT_ID,0xe0,b'B',b'O',b'O',b'T',0xa5]);r
}
pub fn enter_bootloader_for(board:&str)->[u8;LEN]{
    let mut report=enter_bootloader();
    if board==crate::firmware_release::BOARD_R{report[7]=b'R';}
    report
}
#[test]fn board_bootloader_vector(){
    assert_eq!(enter_bootloader_for(crate::firmware_release::BOARD_C),enter_bootloader());
    let report=enter_bootloader_for(crate::firmware_release::BOARD_R);
    assert_eq!(&report[..8],&[6,0xe0,66,79,79,84,0xa5,b'R']);
    assert!(report[8..].iter().all(|&b|b==0));
}
#[test]fn bootloader_vector(){assert_eq!(&enter_bootloader()[..7],&[6,0xe0,66,79,79,84,0xa5]);assert!(enter_bootloader()[7..].iter().all(|&b|b==0));}
pub fn heartbeat() -> [u8; LEN] {
    let mut r = [0; LEN];
    // clickAllowed=false, max CPS=0 (irrelevant while disabled), flags=0.
    // Initial unapproved heartbeat never enables the clicker or local automation.
    r[..6].copy_from_slice(&[REPORT_ID, 0x81, 0, 0, 0, 0]);
    r
}
// Ask the new firmware to resend its settled visible page on the initial
// heartbeat, even when a fast reconnect did not time out the old session.
pub fn heartbeat_with_page_request()->[u8;LEN]{
    let mut r=heartbeat();r[6..8].copy_from_slice(b"PG");r
}
// Standby preference extension is ignored by older firmware. Only the
// verified, approved live session may set the legacy clicker flag.
pub fn configured_heartbeat(clicker:bool,standby:bool,request_page:bool)->[u8;LEN]{
    let mut r=if request_page{heartbeat_with_page_request()}else{heartbeat()};
    if clicker{r[2]=1;r[3..5].copy_from_slice(&500u16.to_le_bytes());r[5]=1;}
    r[8..10].copy_from_slice(b"SB");r[10]=u8::from(standby);r
}
#[test]fn options_heartbeat_vectors(){
    assert_eq!(&configured_heartbeat(false,true,true)[..11],&[6,0x81,0,0,0,0,b'P',b'G',b'S',b'B',1]);
    assert_eq!(&configured_heartbeat(true,false,false)[..11],&[6,0x81,1,244,1,1,0,0,b'S',b'B',0]);
}
pub fn reports_visible_page(version:&str)->bool{crate::firmware_release::prompt_v4(version)}
pub fn display_power(on:bool)->[u8;LEN]{
    let mut r=[0;LEN];r[..5].copy_from_slice(&[REPORT_ID,0x87,u8::from(on),b'D',b'P']);r
}
#[test]fn display_power_vectors(){
    assert_eq!(&display_power(false)[..5],&[6,0x87,0,b'D',b'P']);
    assert_eq!(&display_power(true)[..5],&[6,0x87,1,b'D',b'P']);
    assert!(display_power(true)[5..].iter().all(|&n|n==0));
}
pub fn feedback(page:u8,id:u16,state:u8,tag:&str)->[u8;LEN]{
    let mut r=[0;LEN];r[0]=REPORT_ID;r[1]=0x82;r[2]=page;r[3..5].copy_from_slice(&id.to_le_bytes());r[5]=state.min(3);
    let bytes=tag.bytes().filter(|b|(32..=126).contains(b)).take(14).collect::<Vec<_>>();
    r[6]=bytes.len() as u8;r[7..7+bytes.len()].copy_from_slice(&bytes);r
}
#[test]fn feedback_packet(){assert_eq!(&feedback(9,0x1234,1,"REC")[..10],&[6,0x82,9,0x34,0x12,1,3,82,69,67]);}
pub fn telemetry_identity(report: &[u8]) -> bool {
    report.len() == 17 && report.starts_with(&[0x21, 0xe3, 1, b'E', b'P', b'T', b'M'])
}
pub fn physical_serial(id: &str) -> Option<String> {
    let mut parts = id.split('\\');
    if !parts.next()?.eq_ignore_ascii_case("USB") { return None; }
    let hw = parts.next()?.to_ascii_uppercase();
    if hw != "VID_303A&PID_1001" &&
        !hw.strip_prefix("VID_303A&PID_1001&REV_")
            .is_some_and(|r| r.len() == 4 && r.bytes().all(|c| c.is_ascii_hexdigit())) { return None; }
    let serial = parts.next()?;
    if parts.next().is_some() { return None; }
    let b = serial.as_bytes();
    if b.len() == 12 && b.iter().all(u8::is_ascii_hexdigit) { return Some(serial.to_ascii_uppercase()); }
    if b.len() == 17 && matches!(b[2], b':' | b'-') &&
        b.iter().enumerate().all(|(i,c)| if i%3==2 { *c==b[2] } else { c.is_ascii_hexdigit() }) {
        return Some(serial.replace(':',"").replace('-',"").to_ascii_uppercase());
    }
    None
}
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Emoji(String),
    Button { page:u8, id:u16 },
    Page(u8),
    Boot { firmware:String, board:String, build:String, boot_count:u32, uptime_ms:u32 },
    Debug,
    Ignored,
}
fn ascii(bytes:&[u8])->String {
    bytes.iter().take_while(|&&c|c!=0).map(|&c| if (32..=126).contains(&c) {c as char} else {'?'}).collect::<String>().trim().to_string()
}
fn u32_at(p:&[u8],i:usize)->u32{u32::from_le_bytes(p[i..i+4].try_into().unwrap())}
pub fn decode(report:&[u8])->Option<Event>{
    if report.len()!=LEN || report[0]!=REPORT_ID{return None}
    let p=&report[1..];
    Some(match p[0]{
        0x02=>{
            let count=p[1] as usize;
            if count==0||count>15{return None;}
            let mut text=String::new();
            for i in 0..count {let c=char::from_u32(u32_at(p,2+i*4))?;if c.is_control(){return None;}text.push(c);}
            Event::Emoji(text)
        }
        0x04 if p[1]!=0&&p[4]==1=>Event::Button{page:p[1],id:u16::from_le_bytes([p[2],p[3]])},
        0x05=>Event::Page(p[1]), // zero is a view exit, never a button/action
        0x06 if p[1]==2=>Event::Boot{firmware:ascii(&p[34..42]),board:crate::firmware_release::diagnostic_board(&ascii(&p[34..42]),p[62]).unwrap_or("").into(),build:ascii(&p[42..62]),boot_count:u32_at(p,26),uptime_ms:u32_at(p,10)},
        0x03 if p[1]<=61=>Event::Debug, // intentionally don't persist raw device text
        0x07..=0x09=>Event::Ignored, // favourites replies are not requested by this stage
        _=>return None,
    })
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn vectors(){assert_eq!(&diagnostic_query()[..6],&[6,0x83,68,73,65,71]);assert_eq!(&heartbeat()[..6],&[6,0x81,0,0,0,0]);assert!(heartbeat()[6..].iter().all(|&x|x==0));}
 #[test]fn events(){let mut r=[0;64]; r[..6].copy_from_slice(&[6,4,2,0x34,0x12,1]);assert_eq!(decode(&r),Some(Event::Button{page:2,id:0x1234}));r[5]=0;assert_eq!(decode(&r),None);r[0]=33;assert_eq!(decode(&r),None);assert_eq!(decode(&[6,5,1]),None);}
 #[test]fn visible_page_and_request(){
    let mut r=[0;64];r[..3].copy_from_slice(&[6,5,0]);assert_eq!(decode(&r),Some(Event::Page(0)));
    r[2]=7;assert_eq!(decode(&r),Some(Event::Page(7)));
    assert_eq!(&heartbeat_with_page_request()[..8],&[6,0x81,0,0,0,0,b'P',b'G']);
    assert!(reports_visible_page("10.15B"));assert!(reports_visible_page("10.15C"));assert!(reports_visible_page("10.15C-R"));assert!(!reports_visible_page("10.15A"));assert!(reports_visible_page("10.16A"));assert!(reports_visible_page("10.16A-R"));assert!(reports_visible_page("10.16B"));assert!(reports_visible_page("10.16B-R"));
 }
 #[test]fn emoji(){let mut r=[0;64];r[..3].copy_from_slice(&[6,2,1]);r[3..7].copy_from_slice(&0x1f600u32.to_le_bytes());assert_eq!(decode(&r),Some(Event::Emoji("😀".into())));r[2]=16;assert_eq!(decode(&r),None);r[2]=1;r[3..7].copy_from_slice(&0xd800u32.to_le_bytes());assert_eq!(decode(&r),None);}
 #[test]fn numeric_board_diagnostic(){
    let mut r=[0;64];r[..3].copy_from_slice(&[6,6,2]);r[35..42].copy_from_slice(b"10.17.0");
    r[63]=b'R';assert!(matches!(decode(&r),Some(Event::Boot{firmware,board,..}) if firmware=="10.17.0"&&board==crate::firmware_release::BOARD_R));
    r[63]=b'C';assert!(matches!(decode(&r),Some(Event::Boot{board,..}) if board==crate::firmware_release::BOARD_C));
    r[63]=0;assert!(matches!(decode(&r),Some(Event::Boot{board,..}) if board.is_empty()));
 }
 #[test]fn boot(){let mut r=[0;64];r[..3].copy_from_slice(&[6,6,2]);r[35..42].copy_from_slice(b"10.14C ");assert!(matches!(decode(&r),Some(Event::Boot{firmware,..}) if firmware=="10.14C"));r[2]=1;assert_eq!(decode(&r),None);}
 #[test]fn identity(){assert_eq!(physical_serial("USB\\VID_303A&PID_1001\\02:11:22:33:44:55").as_deref(),Some("021122334455"));assert!(physical_serial("USB\\VID_303A&PID_1001&MI_00\\021122334455").is_none());assert!(physical_serial("USB\\VID_0000&PID_1001\\021122334455").is_none());assert!(telemetry_identity(&[0x21,0xe3,1,69,80,84,77,0,0,0,0,0,0,0,0,0,0]));}
}
