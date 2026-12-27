"""Source integration guards in addition to the executable portable tests."""
from pathlib import Path
root=Path(__file__).resolve().parents[1]
def read(p):return (root/p).read_text()
for folder in ('updater','firmware-source/updater'):
    code=read(folder+'/verified_flash.py').split('def update(',1)[1]
    assert code.index('get_secure_boot_enabled()') < code.index('esp = run_stub(rom)') < code.index('write_flash(esp')
runtime=read('sensor-service/src/runtime.rs')
assert 'Config::load().and_then(run)' in runtime
assert runtime.index('ready_rx.recv_timeout') < runtime.index('status(4,0)')
assert 'file.take(16385)' in runtime and 'file.take(1024*1024+1)' in read('sensor-service/src/pawnio.rs')
pipe=read('sensor-service/src/pipe.rs').split('pub fn worker',1)[1]
assert pipe.index('Io::new()') < pipe.index('ready.send(Ok(()))')
assert 'Conflicting USB identities' in read('sensor-service/src/usb.rs')
installer=read('installer/Manage-Install.ps1')
assert installer.index('Staged sensor executable differs') < installer.index('$current=Service') < installer.index('$wasRunning=')
assert 'stats-units-v01111.txt' in read('Build-Installer.ps1')
assert '10.17.3' in read('firmware-source/firmware/include/firmware_build.h')
assert 'self.cmd(0x13,&[])?' in read('tray/src/cdc.rs')
assert '.take(33)' in read('shared/firmware_release.rs')
assert 'README_STAGE11H_RELEASE_HARDENING.md' in read('installer/EmojiPadRust.iss')
print('Stage 11H release hardening integration source guards passed.')
