// Acknowledgement is a local UI preference, not an update authorisation.
// Only one small, exact terminal-result key is remembered. Logs remain intact.
use std::path::PathBuf;

pub fn key(id:&str,state:&str)->Option<String>{
    if id.is_empty()||!matches!(state,"success"|"failed"|"cancelled"|"unknown"){return None}
    let mut parts=id.split(':');
    let (pid,birth,operation)=(parts.next()?,parts.next()?,parts.next()?);
    if parts.next().is_some()||pid.parse::<u32>().ok()?==0||operation.parse::<u64>().ok()?==0 {return None}
    birth.parse::<u64>().ok()?;
    Some(format!("{id}:{state}"))
}
fn durable(value:&str)->bool{
    if value.len()>96{return false}
    let Some((id,state))=value.rsplit_once(':')else{return false};
    // A zero creation time is a safe in-session fallback, never stored or
    // loaded as a receipt: Windows can reuse a PID after a tray restart.
    key(id,state).as_deref()==Some(value)&&id.split(':').nth(1).and_then(|s|s.parse::<u64>().ok()).is_some_and(|n|n!=0)
}
fn path()->Result<PathBuf,String>{
    Ok(crate::actions::profile_path().map_err(|e|e.to_string())?.with_file_name("firmware-result-ack-v1.txt"))
}
pub fn load()->Option<String>{
    let bytes=crate::decks::read_limited(&path().ok()?,96).ok()?;
    let value=String::from_utf8(bytes).ok()?;
    durable(&value).then_some(value)
}
pub fn save(value:&str)->Result<(),String>{
    if !durable(value){return Err("Maintenance operation identity unavailable; dismissed for this Studio session only".into())}
    crate::device_options::atomic_write(&path()?,value.as_bytes())
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn exact_result_receipts(){
        let acknowledged=key("42:133000:1","success").unwrap();
        assert!(durable(&acknowledged));
        assert_eq!(key("42:133000:1","success").as_deref(),Some(acknowledged.as_str()));
        assert_ne!(key("42:133000:2","success").as_deref(),Some(acknowledged.as_str()));
        assert_ne!(key("42:133001:1","success").as_deref(),Some(acknowledged.as_str()));
        assert_ne!(key("42:133000:1","failed").as_deref(),Some(acknowledged.as_str()));
        assert_ne!(key("42:133000:1","unknown").as_deref(),Some(acknowledged.as_str()));
        assert!(key("42:133000:1","active").is_none());
        assert!(!durable("42:0:1:success"));
        assert!(!durable("42:133000:1:success\n"));
        assert!(!durable("42:133000:1:active"));
        assert!(!durable("42:133000:1:success:extra"));
        assert!(!durable("0:133000:1:success"));
        assert!(!durable("42:133000:0:success"));
        assert!(!durable("broken"));
    }
}
