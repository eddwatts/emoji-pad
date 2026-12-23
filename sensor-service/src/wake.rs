// A counted signal avoids lost wakeups when a notification arrives between
// checking state and entering a wait. No periodic sleep slices.
use std::{sync::{Condvar,Mutex},time::Duration};
pub struct Signal{revision:Mutex<u64>,changed:Condvar}
impl Signal{
    pub const fn new()->Self{Self{revision:Mutex::new(0),changed:Condvar::new()}}
    pub fn token(&self)->u64{*self.revision.lock().unwrap()}
    pub fn notify(&self){
        let mut r=self.revision.lock().unwrap();*r=r.wrapping_add(1);self.changed.notify_all();
    }
    pub fn wait(&self,token:u64,timeout:Duration)->bool{
        let r=self.revision.lock().unwrap();
        let (r,_)=self.changed.wait_timeout_while(r,timeout,|r|*r==token).unwrap();
        *r!=token
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn notification_before_wait_is_not_lost(){let s=Signal::new();let t=s.token();s.notify();assert!(s.wait(t,Duration::ZERO));}
    #[test]fn timeout_does_not_change_revision(){let s=Signal::new();let t=s.token();assert!(!s.wait(t,Duration::from_millis(1)));assert_eq!(t,s.token());}
    #[test]fn wakes_all_waiters(){
        let s=Signal::new();let t=s.token();
        std::thread::scope(|scope|{
            let a=scope.spawn(||s.wait(t,Duration::from_secs(2)));
            let b=scope.spawn(||s.wait(t,Duration::from_secs(2)));
            s.notify();assert!(a.join().unwrap());assert!(b.join().unwrap());
        });
    }
}
