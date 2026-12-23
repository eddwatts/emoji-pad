"""Portable source guards, not a Slint/Rust build or hardware test."""
from pathlib import Path
from struct import unpack
r=Path(__file__).resolve().parents[1]
def read(p): return (r/p).read_text(encoding="utf-8")
n=read("studio/src/navigation.rs")
e=read("studio/src/editor.rs")
ui=read("studio/ui/studio.slint")
view=read("studio/src/deck_view.rs")
fw=read("firmware-source/firmware/src/main.cpp")
deck=read("tray/src/deck_sync.rs")
sensor=read("sensor-service/src/win.rs")
obs=read("tray/src/obs.rs")
device=read("tray/src/device.rs")
assert 'model: ["Title", "Icon", "Both"]' in ui
assert 'x: root.deck-nav-mode == "Icon" ? 8px : 3px' in ui
assert 'x: root.deck-nav-mode == "Both" ? 29px : 4px' in ui
assert '79px : 104px' in ui and 'overflow: elide' in ui
assert 'lv_obj_set_pos(deckNavImage[i], 3, 5)' in fw
assert 'lv_obj_set_pos(deckPageLabel[i], 29, 7)' in fw
assert 'navigation::load(&mut d,p)?' in e and 'navigation::wire(d)?' in e
assert 'nav_mode,nav,image:asset' in e and 'nav.len()!=1152' in deck
assert 'let art=nav_changed||' in view and 'navigation::set(d,mode.as_str(),icon.as_str())' in view
assert 'RustNavigationIcon565' in n and 'b.len()!=BYTES' in n and '24*24*2' in n
for file in ("apps-nav.png","gaming-nav.png","obs-navigation.png","system-monitor-nav.png"):
    assert f'../../assets/navigation/{file}' in n
    raw=(r/"assets/navigation"/file).read_bytes()
    assert raw[:8]==b"\x89PNG\r\n\x1a\n" and raw[12:16]==b"IHDR"
    w,h=unpack(">II",raw[16:24]);assert 0<w<=8192 and 0<h<=8192
assert 'new.nvml=old.nvml' in sensor and 'if nv_error{' in sensor
assert 'self.next_nvml=now+Duration::from_secs(60)' in sensor
assert 'feedback:Arc<Feedback>,catalogue:Arc<str>' in obs
assert 'snapshot.as_deref().unwrap_or(&empty)' in device
print("Stage 11D navigation/efficiency source guards passed.")
