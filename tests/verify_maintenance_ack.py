"""Source integration checks; native Rust regression is in maintenance_receipt.rs."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
def read(p):return (r/p).read_text()
receipt=read('studio/src/maintenance_receipt.rs')
dialog=read('studio/src/dialog.rs')
main=read('studio/src/main.rs')
status=read('studio/src/device_status.rs')
ui=read('studio/ui/studio.slint')
assert 'GetProcessTimes(h,&mut created' in status and 'CloseHandle(h)' in status
assert 'if snapshot.update_id!=0{snapshot.process_started=process_started(pid);}' in status
assert 'format!("{}:{}:{}",s.pid,s.process_started,s.update_id)' in main
assert 'firmware-result-ack-v1.txt' in receipt and 'read_limited(&path().ok()?,96)' in receipt
assert 'crate::device_options::atomic_write' in receipt
assert 'matches!(state,"success"|"failed"|"cancelled"|"unknown")' in receipt
assert '.is_some_and(|n|n!=0)' in receipt # do not persist when process creation identity is unknown
assert 'maintenance_receipt::load(){ui.set_update_dismissed(key.into());}' in dialog
assert 'if ui.get_update_dismissed().as_str()==key.as_str(){return}' in dialog
assert 'let reviewed=key.clone();' in dialog
assert 'dismiss_result(u,&reviewed);if n==1' in dialog
assert 'ui.on_dismiss_update' in dialog and 'root.dismiss-update();' in ui
assert 'root.update-state == "active" ||' in ui # active progress cannot be hidden by an old receipt
assert '(root.update-id + ":" + root.update-state) != root.update-dismissed' in ui
assert 'exact_result_receipts' in receipt
assert 'key("42:133001:1","success")' in receipt # PID reuse
assert 'key("42:133000:2","success")' in receipt # new operation
assert 'key("42:133000:1","failed")' in receipt # distinct terminal result
assert 'key("42:133000:1","active").is_none()' in receipt
assert 'stats-units-v01111.txt' in read('Build-Installer.ps1')
print('Stage 11J persistent terminal-result acknowledgement and active progress integration guards passed.')
