"""Stage 11G integration guards (not a substitute for Windows/hardware testing)."""
from pathlib import Path
root=Path(__file__).resolve().parents[1]
def read(p):return (root/p).read_text()
firmware=read('firmware-source/firmware/src/main.cpp')
release=read('shared/firmware_release.rs')
updater=read('tray/src/updater.rs')
device=read('tray/src/device.rs')
tray=read('tray/src/main.rs')
studio=read('studio/src/main.rs')
build=read('Build-Installer.ps1')
iss=read('installer/EmojiPadRust.iss')
assert 'msg[62] = EMOJIPAD_BOARD_CODE;' in firmware
assert 'diagnostic_board(&ascii(&p[34..42]),p[62])' in read('tray/src/protocol.rs')
assert 'Some(b)) if b>a' in release
assert 'release::newer(installed,&version)' in updater
assert 'require_matching_board(installed,actual,&board)?' in updater
assert 'firmware==installed&&board==actual&&boot_count==boots' in updater
assert 'firmware.as_str()==expected.as_str()&&board==self.board' in updater
assert 'enter_bootloader_for(&board)' in device
assert 'ticket.epoch!=epoch||ticket.tray_pid!=pid' in tray
assert 'factory_board:None,bundled:true' in tray
assert 'offer_firmware(&u,&status)' in studio and 'offered.borrow_mut().insert(key)' in studio
assert 'f.ticket().as_ref()==Some(&ticket)' in studio
for board in ('JC4827W543C','JC4827W543R'):
    assert ('EmojiPad-'+board+'.epfw') in build
    assert any('EmojiPad-'+board+'.epfw' in line and 'Components: desktop' in line for line in iss.splitlines())
assert '$inspection -notcontains "VERSION=$firmwareVersion"' in build
assert '$inspection -notcontains "BOARD=$board"' in build
print('Stage 11G numeric versions, board checks, bundled package and once-per-session offer source guards passed.')
