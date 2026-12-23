"""Stage 11B structural guards. Native interaction/compile tests are in README."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
def read(p):return (r/p).read_text(encoding="utf-8")
ui=read("studio/ui/studio.slint")
sd=read("studio/src/dialog.rs")
sm=read("studio/src/main.rs")
dv=read("studio/src/deck_view.rs")
tr=read("tray/src/main.rs")
td=read("tray/src/dialog.rs")
wire=read("shared/dialog_ipc.rs")
up=read("tray/src/updater.rs")
assert 'background: #080e16b8' in ui and 'visible: root.dialog-open' in ui
assert 'root.dialog-answer(0)' in ui and 'modal-keys.focus()' in ui
assert 'capture-key-pressed' in ui and 'capture-key-released' in ui
assert 'ui.set_dialog_index(0)' in sd
assert sd.index('PENDING.with(|x|{') < sd.index('(p.answer)(ui,n)')
assert 'if dialog::busy(){dialog::answer(&u,0)' in sm
assert 'dialog::poll(&u);dialog::result(&u);' in sm
assert 'if n==0' in dv and 'pair_apply(u,&mut v,ticket)' in dv
assert 'dialog::confirm(&u,"Delete page?"' in dv
assert 'dialog::confirm(&u,"Delete button?"' in dv
assert 'dialog::confirm(&u,"Delete macro block?"' in read("studio/src/macro_blocks.rs")
assert '["Cancel","JC4827W543C","JC4827W543R"]' in tr
assert '["Cancel","Blank flash only","Replace demo"]' in tr
assert '["Cancel","Verify only","Install firmware"]' in up
assert '["Cancel","Install firmware"]' in up
assert 'if consent!=1{return Ok(None)}' in up
assert 'if !matches!(pick,1|2){return Ok(None)}' in up
assert 'write:pick==2' in up
assert 'GetOpenFileNameW' in tr and 'GetOpenFileNameW' in dv
assert 'MessageBoxW' not in up and 'MessageBoxW' not in dv
assert tr.count("MessageBoxW(")==3 and sm.count("MessageBoxW(")==2
assert 'slot.take().unwrap()' in td and 'p.prompt.accepts(p.hash,&r)' in td
assert 'r.hash==hash' in wire and 'r.choice<self.buttons.len()' in wire
assert 'self.expires>=now()' in wire and 'pub const TTL:u64=300' in wire
assert 'if s.tray_pid' not in wire # validated by exact observed PID below
assert 'p.tray_pid!=pid||!p.valid()' in wire
assert 'if !active()' in td and 'interactive_desktop()' in td
assert 'crate::dialog::cancel()' in tr
assert 'if n!=1' in sm[sm.index('dialog::show(&u,"Restore deck backup?"'):sm.index('match review.commit()')]
assert 'slint' not in read("tray/Cargo.toml")
assert 'thread::spawn' not in td and 'thread::spawn' not in sd
assert 'pid!=studio_pid' in read("tray/src/engine.rs")
assert 'publish_validated' in read("firmware-source/Build-FactoryImages.py")
print("Stage 11B modal, exact review, safe cancellation, no new tray UI runtime and factory ACL source guards passed.")
