"""Portable structural checks; Windows API behavior is tested by Rust/PC tests."""
from pathlib import Path
import ctypes as c
import hashlib
import tomllib

root = Path(__file__).resolve().parents[1]
read = lambda p: (root / p).read_text(encoding="utf-8")
runtime = read("sensor-service/src/runtime.rs")
usb = read("sensor-service/src/usb.rs")
pipe = read("sensor-service/src/pipe.rs")
signal = read("sensor-service/src/wake.rs")
watch = read("tray/src/deck_watch.rs")
sync = read("tray/src/deck_sync.rs")
assert "wait_timeout_while" in signal and "notification_before_wait_is_not_lost" in signal
assert "min(Duration::from_millis(100))" not in runtime
assert "SAMPLE.wait(sample_token,delay)" in runtime and "Duration::from_secs(10)" in runtime
assert "SNAPSHOT.notify()" in runtime and "SNAPSHOT.wait(token,left)" in runtime
assert "SetEvent(*h as Raw)" in runtime and "lifecycle_changed();" in runtime
assert "CM_Register_Notification" in usb and "CM_Unregister_Notification" in usb
assert "if notified&&!retry{30}else{4}" in usb
assert "if registered.is_none()&&!config.enroll" in usb
assert usb.index("if pads.contains(&serial)") < usb.index("match serial_open(&port)")
assert usb.index("if !verified") < usb.index("shared.set_serial(true)")
assert "HidD_GetFeature" in usb and "protocol::capability(&cap)" in usb
assert "0x80000|0x40000000|3,8" in pipe
assert "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;AU)" in pipe
assert "WaitForMultipleObjects(2,handles.as_ptr()" in pipe
assert "self.operation(u32::MAX,true" in pipe
assert "CancelIoEx(self.pipe.0,op);GetOverlappedResult(self.pipe.0,op,&mut n,1)" in pipe
assert "GET\\n" in pipe and "GET\\r\\n" in pipe
assert "PeekNamedPipe" not in pipe and "runtime::pause" not in pipe
assert "ReadDirectoryChangesW" in watch and "CreateFileW(wide.as_ptr(),1,7" in watch
assert "CancelIoEx(self.dir.0,ov);GetOverlappedResult(self.dir.0,ov,&mut bytes,1)" in watch
assert "device-status-v4.txt" in watch and "sees_directory_replacement" in watch
assert "cached_stamp.as_ref()!=Some(&observed)" in sync
assert "dirty||watch.is_none()||Instant::now()>=refresh_at" in sync
assert "Duration::from_secs(30)" in sync
assert sync.index("let fresh=decks::read_limited") < sync.index("let epoch=if link.approved_digest")
assert sync.index("if live_publish::hash(&fresh)!=revision") < sync.index("let epoch=if link.approved_digest")
assert sync.index("let (profile,disk_hash)") < sync.index("let epoch=if link.approved_digest")
assert "live_publish::approved_base" in sync and "live_publish::receipt_base" in sync
assert "rules.pages.iter().any(|r|r.visibility==\"auto\")" in sync
assert "link.finish_sync(epoch,r.is_ok()&&active())" in sync
class Ov(c.Structure):
    _fields_=[("internal",c.c_uint64),("high",c.c_uint64),("offset",c.c_uint32),("offset_high",c.c_uint32),("event",c.c_uint64)]
class Filter(c.Structure):
    _fields_=[("size",c.c_uint32),("flags",c.c_uint32),("kind",c.c_uint32),("reserved",c.c_uint32),("union",c.c_uint64*50)]
assert c.sizeof(Ov)==32 and Ov.event.offset==24
assert c.sizeof(Filter)==416 and Filter.union.offset==16
assert tomllib.loads(read("sensor-service/Cargo.toml"))["package"]["version"]=="0.3.8"
assert tomllib.loads(read("sensor-service/Cargo.lock"))["package"][0]["version"]=="0.3.8"
assert "0.11.11" in read("installer/EmojiPadRust.iss")
print("Stage 11A notification, wait, cancellation, discovery and fresh-sync guards passed (structural only).")
