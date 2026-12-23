"""Source-level wiring, not Windows/Slint or real-device tests."""
from pathlib import Path
root=Path(__file__).resolve().parents[1]
def read(p):return (root/p).read_text(encoding='utf-8')
d=read('tray/src/device.rs')
e=read('tray/src/engine.rs')
p=read('tray/src/protocol.rs')
f=read('firmware-source/firmware/src/main.cpp')
s=read('studio/ui/studio.slint')
m=read('studio/src/main.rs')
o=read('shared/obs_settings.rs')
assert 'options.clicker&&active()&&flags.actions.clicker_allowed()' in d
assert 'g.profile.is_some()&&g.approved_hash.is_some()&&g.deck_ready&&!g.syncing' in e
assert d.index('session.send(protocol::configured_heartbeat(false,flags.options.lock().unwrap().standby,false))?') < d.index('let result=updater::prepare(')
assert 'r[8..10].copy_from_slice(b"SB")' in p
assert "buf[7]=='S' && buf[8]=='B' && buf[9]<=1" in f
assert 'clicker::setGate(false);' in f and 'applyClickerEnabled(false);' in f
assert 'serviceHostStandby();' in f and 'temporaryTouchWake = displaySleepRequested();' in f
assert 'hostRequestedDisplayOff || hostStandby.asleep()' in f
assert 'input-type: password' in s and 'u.set_obs_password("".into());' in m
assert 'STANDARD.encode(crate::trust::protect(password)?)' in o
assert 'password.is_empty(){load()?.encrypted}' in o
assert 'EncryptedPassword' in o and 'atomic_write' in o
assert 'Ipv4Addr::LOCALHOST' in read('tray/src/obs.rs')
assert 'v.actions.link.obs.reload()' in read('tray/src/main.rs')
assert '10.17.1' in read('firmware-source/firmware/include/firmware_build.h')
for q in ('tray/src/protocol.rs','studio/src/device_status.rs'):
    assert 'crate::firmware_release::prompt_v4' in read(q)
print('Stage 11C standby, clicker guard and OBS settings source checks passed.')
