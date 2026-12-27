"""11I source integration guards; run alongside native tests on Windows."""
from pathlib import Path
import tomllib
root=Path(__file__).resolve().parents[1]
def read(p):return (root/p).read_text()
main=read('studio/src/main.rs')
timer=main.split('let offer_timer=',1)[1].split('let (w,stop,close_timer',1)[0]
# Independent of deck loading and matching library; onboarding still gets priority.
assert 'if u.get_deck_loaded()&&!dialog::busy(){u.invoke_check_onboarding();}' in timer
assert timer.index('status.firmware_offer_ready()') < timer.index('if u.get_deck_loaded(){')
assert 'status.serial==u.get_library_serial()' not in timer
assert 'if !offered.borrow().contains(&key)&&offer_firmware(&u,&status)' in timer
assert 'f.ticket().as_ref()==Some(&ticket)' in main
assert 'not the linked deck library' in main
assert 'offer_for_verified_unlinked_board' in read('studio/src/device_status.rs')
assert 'req.serial!=candidate.serial' in read('tray/src/updater.rs')
editor=read('studio/src/editor.rs')
assert 'live_pid!=Some(p.pid)' in editor and 'dialog_ipc::tray_window()' in editor
updater=read('tray/src/updater.rs')
assert 'pid!=std::process::id()' in updater and 'rom_safe_service(pid)' in updater
for folder,name,version in [('tray','EmojiPadTray','0.11.11'),('studio','EmojiPadStudio','0.11.11'),('sensor-service','EmojiPadSensorService','0.3.8')]:
    cargo=tomllib.loads(read(folder+'/Cargo.toml'))
    assert cargo['package']['version']==version and cargo['bin'][0]['name']==name
    if folder!='sensor-service':
        rc=read(folder+'/app.rc')
        assert 'ICON' in rc and 'FILEVERSION 0,11,11,0' in rc and f'"{name}.exe\\0"' in rc
    else:
        assert not cargo.get('dependencies') and not cargo.get('build-dependencies')
        assert 'OriginalFilename","EmojiPadSensorService.exe"' in read('sensor-service/build.rs')
    assert name+'.exe' in read('Build-Installer.ps1')
for p in ['tray/src/main.rs','studio/src/main.rs','shared/onboarding.rs','studio/src/deck_view.rs','studio/ui/studio.slint']:
    assert 'EmojiPad Studio | Rust preview' not in read(p)
ps=read('installer/Manage-Install.ps1')
assert "$exeName='EmojiPadSensorService.exe'" in ps and "$legacyExeName='EmojiPadRustSensorService.exe'" in ps
for slot in ('a','b'):
    assert f'(CommandLine ${slot}),(CommandLine ${slot} $legacyExeName)' in ps
assert '$old.PathName -in $slotA){$b}else{$a}' in ps
assert '$old.PathName -in @((CommandLine $a),(CommandLine $b))' in ps
assert '$old.PathName -in ($owned+$standalone)' in ps
assert 'Change-ServicePath ([string]$old.PathName) $oldMode' in ps
assert 'Get-Window' not in ps and 'Stop-Process' not in ps
iss=read('installer/EmojiPadRust.iss')
assert 'AppName=EmojiPad\n' in iss and 'DefaultDirName={autopf}\\EmojiPad Rust' in iss
assert iss.index("else if Code <> 0 then\n      RaiseException('Sensor service setup failed") < iss.index("DeleteFile(ExpandConstant('{app}\\EmojiPadRustTrayPreview.exe'))")
assert 'EmojiPad-Rust-Setup-' in iss and 'EmojiPad-Rust-Setup-' in read('studio/src/app_updates.rs')
pawnio=read('sensor-service/src/pawnio.rs')
assert 'let (kind, file)' in pawnio and 'let module_file = std::fs::File::open' in pawnio and 'module_file.take(1024*1024+1)' in pawnio and 'verify_module(file,&data)?' in pawnio
print('Stage 11I firmware offer, exact tray identity, product filenames and upgrade compatibility guards passed.')
