"""Portable source guards; optional firmware path is the Stage 10.15 firmware/src."""
from pathlib import Path
import ctypes as c
import re, sys, tomllib, json

r=Path(__file__).resolve().parents[1]
src=lambda p:(r/p).read_text(encoding="utf-8")
p=src("tray/src/protocol.rs")
h=src("tray/src/hid.rs")
d=src("tray/src/device.rs")
m=src("tray/src/main.rs")
s=src("studio/ui/studio.slint")
assert all(x in p for x in ["LEN: usize = 64","REPORT_ID: u8 = 6","HEARTBEAT_MS: u64 = 500","[REPORT_ID, 0x81, 0, 0, 0, 0]","[REPORT_ID, 0x83, b'D', b'I', b'A', b'G']"])
assert "HidD_SetFeature" not in h and "SetCommState" not in h and "SendInput" not in (h+d+m)
assert "SendInput" in src("tray/src/engine.rs")
assert "0xc0000000,0,0x40000000" in h
assert "telemetry_identity" in h and "parent(inst)" in h and "candidates.len()!=1" in h
assert "CancelIoEx" in h and "GetOverlappedResult" in h
assert "enabled:AtomicBool::new(false)" in d and "v.device.set_enabled(true)" in m
assert "pub fn heartbeat()" in p and "session.send(protocol::configured_heartbeat(" in d
assert "if !ready" in d and "No v2 boot diagnostic reply; host heartbeat withheld" in d
assert "root.blocks.length - 1" in s and "index - 1" in s
assert "Device link" in s and "page==4" in src("studio/src/main.rs")
for manifest,version in (("tray/Cargo.toml","0.11.11"),("studio/Cargo.toml","0.11.11")):
    assert tomllib.loads(src(manifest))["package"]["version"]==version
if (r/"tray/Cargo.lock").exists():
    assert any(p["name"]=="emojipad-tray" and p["version"]=="0.11.11" for p in tomllib.loads(src("tray/Cargo.lock"))["package"])
a=src("tray/src/actions.rs")
e=src("tray/src/engine.rs")
assert not (r/"migration").exists()
assert not (r/"Export-DeckAssets.ps1").exists()
assert not (r/"Import-DeckActions.ps1").exists()
assert not list(r.rglob("*.csproj"))
assert "Open Studio, link your device" in m
assert "flags.actions.connect(&candidate.serial)" in d and "flags.actions.disconnect()" in d
assert "flags.actions.emoji(text)" in d and "flags.actions.button(page,id)" in d
assert "if g.epoch!=epoch" in e and "g.profile=None" in e
assert "ordinary_user()" in e and "foreground()!=Some(self.focus)" in e
assert "self.held.drain(..).rev()" in e and "if g.busy" in e
assert "Shell_NotifyIconW(1" in m and "EmojiPadGray.ico" in m and "EmojiPadAmber.ico" in m
assert "flags.phase(2)" in d and "flags.phase(0)" in d
assert "MAX_STEPS:usize=1000" in a and "Duration::from_secs(60)" in a
assert "HostMacro" in a
assert "actions-v3.json" in a
assert "device-status-v4.txt" in d and "device-status-v4.txt" in src("studio/src/device_status.rs")
example=json.loads(src("examples/host-macro.json"))
assert example["version"]==1 and example["bindings"][0]["action"]["type"]=="host_macro"
assert example["bindings"][0]["action"]["steps"][1]["count"]==3
for f in ("EmojiPad.ico","EmojiPadGray.ico","EmojiPadAmber.ico"):
    raw=(r/"assets"/f).read_bytes()
    assert raw[:4]==b"\x00\x00\x01\x00" and int.from_bytes(raw[4:6],"little")>=1
class Keyboard(c.Structure):
    _fields_=[("vk",c.c_uint16),("scan",c.c_uint16),("flags",c.c_uint32),("time",c.c_uint32),("extra",c.c_uint64)]
class Mouse(c.Structure):
    _fields_=[("dx",c.c_int32),("dy",c.c_int32),("data",c.c_uint32),("flags",c.c_uint32),("time",c.c_uint32),("extra",c.c_uint64)]
class Payload(c.Union):
    _fields_=[("key",Keyboard),("mouse",Mouse)]
class Input(c.Structure):
    _fields_=[("kind",c.c_uint32),("payload",Payload)]
assert [c.sizeof(t) for t in (Keyboard,Mouse,Input)]==[24,32,40]

class Guid(c.Structure):
    _fields_=[("a",c.c_uint32),("b",c.c_uint16),("c",c.c_uint16),("d",c.c_uint8*8)]
class Interface(c.Structure):
    _fields_=[("size",c.c_uint32),("guid",Guid),("flags",c.c_uint32),("reserved",c.c_uint64)]
class Dev(c.Structure):
    _fields_=Interface._fields_
class Attr(c.Structure):
    _fields_=[("size",c.c_uint32),("vid",c.c_uint16),("pid",c.c_uint16),("version",c.c_uint16)]
class Caps(c.Structure):
    _fields_=[("usage",c.c_uint16),("page",c.c_uint16),("input",c.c_uint16),("output",c.c_uint16),("feature",c.c_uint16),("rest",c.c_uint16*27)]
class Ovl(c.Structure):
    _fields_=[("internal",c.c_uint64),("internal_high",c.c_uint64),("offset",c.c_uint32),("offset_high",c.c_uint32),("event",c.c_uint64)]
class Filter(c.Structure):
    _fields_=[("size",c.c_uint32),("kind",c.c_uint32),("reserved",c.c_uint32),("guid",Guid),("name",c.c_uint16*1)]
assert [c.sizeof(t) for t in (Interface,Dev,Attr,Caps,Ovl,Filter)]==[32,32,12,64,32,32]
if len(sys.argv)>1:
    fw=Path(sys.argv[1])
    board=(fw/"board.h").read_text()
    for k,v in {"PROTO_REPORT_LEN":"63","MSG_HOST_STATE":"0x81","MSG_BUTTON_FEEDBACK":"0x82","MSG_DIAG_QUERY":"0x83","MSG_DIAG_REPLY":"0x06","MSG_DECK_BUTTON":"0x04","MSG_DECK_PAGE_SELECTED":"0x05","MSG_EMOJI":"0x02"}.items():
        assert re.search(r"#define\s+"+k+r"\s+"+v+r"\b",board), k
    vendor=(fw/"pad_vendor_hid.h").read_text()
    assert "report ID 6" in vendor and "kReportLength = 63" in vendor
    boot=(fw/"main.cpp").read_text()
    assert "msg[1] = 2" in boot and "msg + 34" in boot and "msg + 42" in boot
    assert "if (startLocalMacro(pageId,buttonId,false)) return;" in boot
o=src("tray/src/obs.rs")
t=src("tray/src/trust.rs")
assert "Ipv4Addr::LOCALHOST" in o and "TcpStream::connect_timeout" in o
assert "CryptProtectData" in t and "CryptUnprotectData" in t and "Sha256::digest(&bytes)" in a
assert "crate::trust::matches(serial,hash)" in e and "crate::trust::forget()" in e
assert "session.send(protocol::feedback" in d and "r[1]=0x82" in p
assert "eventSubscriptions" in o and "ToggleInputMute" in o and "SetCurrentProgramScene" in o
assert "root.obs-state" in s and "set_obs_state" in src("studio/src/main.rs")
print("Source guards and x64 layout cross-checks passed (not a Rust/Windows build).")

# Stage 5 portable guards: paired CDC only, original renderer and macro compiler reused,
# host consent suspended during asset transfer, and index committed after artwork.
c=src("tray/src/cdc.rs")
ds=src("tray/src/deck_sync.rs")
dv=src("studio/src/deck_view.rs")
assert "candidate.com_path()" in c and ".share_mode(0)" in c and "0x86e0d1e0" in h
assert "id==self.parent&&s==self.serial" in h
assert "0x72000000" in ds and ds.index("for &id in resident {") < ds.index("c.matches(0x72000000")
assert "cdc::crc32(&bytes)" in ds and "Sha256::digest(&bytes)" in ds
assert "crate::trust::forget().is_err()" in e and "finish_sync(epoch" in ds
assert "if g.syncing{return;}" in e and "g.approved_hash!=Some(hash)" in e
assert "MoveFileExW" in src("studio/src/editor.rs") and "visibility.json" in src("studio/src/editor.rs")
assert "deck-loaded" in s and "deck-names" in s and "root.deck-names.length - 1" in s
if len(sys.argv)>1:
    fw=Path(sys.argv[1])
    cdc=(fw/"cdc_assets.cpp").read_text()
    assert "MAX_ASSET_BYTES = 1024 * 1024" in cdc and "QUERY = 0x14" in cdc and "0x15" in cdc
    # 10.15A advertises EMAC 1–3 (15); the future prompt-capable firmware
    # advertises EMAC 4 as well (31). Check the matching VM below.
    assert any(f"reply(op, seq, OK, {bits}, 256 * 1024)" in cdc for bits in (15,31)) and "0x18" in cdc
print("Stage 5 source guards passed.")
ed=src("studio/src/editor.rs")
render=src("studio/src/render.rs")
assert "native-edited.guard" in src("shared/decks.rs")
assert "!crate::decks::requires_sync()" in e and "if deck_button&&(!g.deck_ready" in e
assert ed.index("write(&guard") < ed.index("fs::rename(&self.root,&backup)")
assert "previous-actions.json" in ed and "TrayLock::acquire()" in ed
assert "macro_blobs" in ed and "out.extend_from_slice(m)" in ed
assert "pub fn rgb565" in render and "fontdue" in render
assert "drag-zone" in s and "Publish deck" in s and "button-op" in s
assert "native-edited.guard" in src("shared/decks.rs") and "native-edited.guard" in src("tray/src/deck_watch.rs")
print("Stage 5B source safeguards passed (native Windows compilation still required).")

# Stage 6A: explicit draft-only macro assignment and launcher repair.
mc=src("studio/src/macro_compiler.rs")
assert 'allow_dtd:false' in mc and 'nodes_limit:32768' in mc and '16384-16' in mc
assert 'macro_compiler::compile(&b.macro_xml)' in ed and 'self.bindings.remove(&key);self.macros.insert(key,blob)' in ed
assert 'n.draft.apply_button_target(n.pi,n.bi,new,v4)' in dv and 'n.draft.replace_button(n.pi,i,b)' in dv
assert 'Choose saved macro' in s and 'Use for button' in s and 'root.browse-art("launch")' in s
assert '["none","text","hotkey","launch","url","media","sound","sound_stop","plugin","macro"]' in dv
assert 'native-edited.guard' in src("shared/decks.rs")
print("Stage 6A source safeguards passed.")

# Stage 6B live publication: checks are structural, not a Windows execution test.
lp=src("shared/live_publish.rs")
assert "WaitForSingleObject(h,0)" in lp and "ReleaseMutex" in lp
assert "studio-publication-v1.dpapi" in lp and "trust::protect" in lp
assert "crate::live_publish::Lock::acquire()?" in ed and "live_publish::Lock::try_acquire()?" in ds
assert "Bundle::from_bytes(&raw)" in ds and "last=None" in ds
assert "link.invalidate_publication()?" in ds and "begin_published_sync" in e
assert "if !crate::trust::matches(serial,base)||crate::trust::forget().is_err()" in e
assert e.index("g.syncing=true;g.sync_new_profile=true") < e.index("g.approved_hash=Some(hash);g.profile=Some(Arc::new(profile))")
assert "let success=link.finish_sync(epoch,r.is_ok()&&active());" in ds
assert "crate::live_publish::set_auto_sync(false)" in m and "live_publish::set_auto_sync(false)" in ds
assert 'op2="ne" value2="0"' in mc
print("Stage 6B source safeguards passed.")

# Stage 6C: default-on preference does not replace explicit device/profile trust.
ml=src("studio/src/macro_library.rs")
assert "auto-sync-v2.paused" in lp and "auto_sync_at" in lp and "symlink_metadata" in lp
assert "sync_default_and_persistent_pause" in lp
assert 'wide("Advanced")' in m and 'AppendMenuW(menu,0x10' in m
assert 'Pause automatic sync' in m and 'Resume automatic sync' in m and 'Stop actions / forget approval' in m
assert "link.approved_digest().is_some()&&link.deck_ready()&&last.as_ref()" in ds
assert "auto_sync()" in d and "live_publish::approved_base" in ds
assert "macro-library-v1" in ml and "macro_compiler::compile(xml)?" in ml
assert "create_new(true)" in ml and "MoveFileExW" in ml and "fs::remove_file(p)" in ml
assert "saved_library_roundtrip" in ml and "name_checks" in ml
assert "root.macro-library-op" in s and "ui.on_macro_library_op" in dv
assert "Assigned macros on decks are kept" in dv and "GetSaveFileNameW" in dv
print("Stage 6C source safeguards passed.")

# Stage 6D: all ten immutable starter XML templates are embedded in Studio.
import xml.etree.ElementTree as ET
starter_dir=r/"assets"/"starter-macros"
expected={"Copy to previous window","Find","Move down N rows","Open File Explorer","Reopen browser tab","Save","Screenshot snipping tool","Switch virtual desktop left","Switch virtual desktop right","Undo"}
assert {f.stem for f in starter_dir.glob("*.xml")}==expected
for f in starter_dir.glob("*.xml"):
    doc=ET.parse(f).getroot()
    assert doc.tag=="macro" and len(doc)>0
    assert f'("{f.stem}",include_str!("../../assets/starter-macros/{f.name}"))' in ml
assert "all_original_starters_compile" in ml and "load_starter(index:i32)" in ml
assert "root.load-starter()" in s and "ui.on_load_starter" in dv
assert 'u.set_macro_library_name("".into())' in dv
print("Stage 6D original starter XML and embedding checks passed.")

# Stage 7: no old firmware asset writes for EMAC v4; one dispatch per gesture.
mb=src("studio/src/macro_blocks.rs")
assert 'allow_dtd:false' in mb and 'Unsupported XML' in mb and 'root.edit-visual-field' in s
assert 'crate::macro_blocks::refresh(ui)' in dv and 'macro_blocks::install(&ui)' in src("studio/src/main.rs")
assert 'self.v4=true;23' in mc and 'if c.v4{4}' in mc
assert 'compile_target(xml,false)' in mc and 'long&&self.enable_v4' in mc
assert 'deferred_and_future_prompt_wire' in mc and 'choice("prompt","When to ask","long"' in mb
assert 'requires_v4 |= validate_manifest' in ds and ds.index('c.hello(requires_v4)?') < ds.index('c.upload(asset_id')
assert 'require_v4 && cap.value&16==0' in src("tray/src/cdc.rs")
assert 'EmojiPadRustLivePublish_v2' in lp
if len(sys.argv)>1:
    vm=(fw/"macro_vm.h").read_text()
    hit=(fw/"streamdeck.cpp").read_text()
    assert 'LV_EVENT_SHORT_CLICKED' in hit and 'if (deckSwipeSuppressClick) return;' in boot
    if "reply(op, seq, OK, 31, 256 * 1024)" in cdc:
        assert 'case PromptDefault' in vm and 'p[4]<4' in vm and '!overridePrompts' in vm
        assert 'LV_EVENT_CLICKED && buttonLongPress' in hit and ('macro_vm::hasPrompt(bytes,length)' in boot or 'macro_vm::hasDefaultPrompt(bytes,length)' in boot)
    else:
        assert 'p[4]>3' in vm and 'case PromptDefault' not in vm
        assert 'require_v4 && cap.value&16==0' in src("tray/src/cdc.rs")
print("Stage 7 visual editor and prompt capability source checks passed.")

# Stage 7B: all editor types reachable from the short visible palette; safe shutdown.
group_body=mb.split("const GROUPS:",1)[1].split("];",1)[0]
type_body=mb.split("const TYPES:",1)[1].split("];",1)[0]
tags=re.findall(r'\("([^"]+)","[^"]+"\)',type_body)
groups=re.findall(r'\("([^"]+)",&\[([^\]]+)\]\)',group_body)
group_tags=[re.findall(r'"([^"]+)"',g[1]) for g in groups]
assert sorted(sum(group_tags,[]))==sorted(tags) and len(tags)==27
assert all(0<len(g)<=7 for g in group_tags)
assert 'root.add-visual-branch(0)' in s and 'root.add-visual-branch(1)' in s
assert 'root.visual-types[5]' in s and 'root.choose-visual-category(i)' in s
assert 'root.set-visual-run(value)' in s and 'current-value: root.visual-run-mode' in s
assert 'set_macro_baseline_xml' in dv and 'get_macro_baseline_xml()' in src("studio/src/main.rs")
main=src("studio/src/main.rs")
assert 'CancelSynchronousIo(worker.as_raw_handle())' in main and 'worker.is_finished()' in main
assert 'close_timer.stop()' in main and 'stop_for_ui.load(Ordering::Acquire)' in main
assert 'while rx.recv().is_ok()' in main and 'let _=tx.try_send(())' in main and 'telemetry::read(&stop)' in main
assert 'already_closing_never_opens_pipe' in src("studio/src/telemetry.rs")
print("Stage 7B block coverage, branch selection and cooperative shutdown guards passed.")

# Stage 7C nested moves preserve structural Then/Else rows and use one
# validated relocation path for arrows, outdent and drag/drop.
assert 'accepts_drop:container' in mb
assert 'arrow_destination(t,p,dir)' in mb and 'out_destination(t,p,1)' in mb
assert 'dest.parent.starts_with(source.as_slice())' in mb
assert 'dest.parent[parent.len()]-=1' in mb and 'dest.index-=1' in mb
assert 'let node=t.at_mut(parent).children.remove(i)' in mb
assert 't.at_mut(&dest.parent).children.insert(dest.index,node)' in mb
assert 'relocate(t,p,dest)' in mb and 'exhaustive_tree_destinations_preserve_blocks' in mb
assert 'root.drop-visual(index, target_row, target_mode)' in s
assert 'mouse-drag-pan-enabled: false' in s and 'self.content-y' in s
assert 'PointerEventKind.cancel' in s and 'Move out' in s
assert 'Drop at macro end' in s and 'accepts-drop' in s
print("Stage 7C nested move and drag/drop structural guards passed.")

# Stage 7D: auto-scroll follows a fixed viewport pointer, updates drop
# coordinates when content-y changes and starts only at a scrollable edge.
assert 'drag-content-y: root.visual-drag-view-y - self.content-y' in s
assert s.count('root.visual-drag-view-y = index * 49px + self.mouse-y + block-list.content-y;')==2
assert 'scroll-min-y: min(0px, self.visible-height - self.content-height)' in s
assert 'running: root.page == 1 && root.visual-mode && root.visual-ready && block-list.edge-scroll-step != 0px;' in s
assert 'clamp(block-list.content-y + block-list.edge-scroll-step, block-list.scroll-min-y, 0px)' in s
assert 'root.visual-drag-active = false;\n                                                            if target_row' in s
assert 'changed page => { root.visual-drag-active = false;' in s
print("Stage 7D edge-scroll coordinate and timer structural guards passed.")

# Stage 8: same compiler path and no new wire version, captured input stays in
# Studio's transient draft. A recording can only start from the explicit UI.
rec=src("studio/src/recorder.rs")
sim=src("studio/src/simulation.rs")
assert "accent-group: int" in s and "accent_group:accent_group(&b.tag)" in mb
assert all(c in s for c in ["#79d7ca","#8ebcf0","#efc381","#e8a185","#b9a4eb","#efa5c3"])
assert "every_block_has_accent" in mb and "append_recording" in mb
assert "root.record-start()" in s and "running: root.record-active" in s
assert "State::Armed" in rec and "State::Running" in rec and "State::Idle" in rec
assert "foreground()!=s.target" in rec and "pid==std::process::id()" in rec
assert "UnhookWindowsHookEx" in rec and "impl Drop for Hooks" in rec
assert "MAX_DURATION:Duration=Duration::from_secs(120)" in rec and "MAX_EVENTS:usize=400" in rec
assert "CallNextHookEx" in rec and "k.flags&0x10==0" in rec and "m.flags&1==0" in rec
assert "recorder::shutdown();" in main and "root.record-cancel()" in s
assert "compile_named(xml,false)" in mc and "compile_simulation" in sim
assert "MAX_STEPS" in sim and "BATCH:usize=500" in sim and "log.len()>=200" in sim
assert "debug-discard" in s and "on_debug_discard" in sim
assert all(x not in sim for x in ["SendInput","SetWindowsHookExW","std::net","std::fs"])
assert "recording_balances_and_compiles" in rec and "loops_branches_prompts" in sim
print("Stage 8 colour coverage, capture lifecycle and simulation source safeguards passed.")

# Stage 8A first-run: offline seed uses a lowercase marker that can never
# equal the uppercase physical serial returned by the unchanged tray.
editor=src("studio/src/editor.rs")
dv=src("studio/src/deck_view.rs")
assert "set_maximized(true)" in main and "set_fullscreen(full)" in main
assert 'text: root.fullscreen-active ? "Exit full screen" : "Full screen"' in s
assert "Draft::open_or_initialise" in dv and "starter_deck" in editor
assert 'UNPAIRED_SERIAL:&str="00000000000a"' in editor
assert "serial.to_ascii_uppercase()" in p and "b.serial!=candidate.serial" in src("tray/src/deck_sync.rs")
assert "move_new(&pending,pp)" in editor and "move_new(&stage,root)" in editor
assert "MoveFileExW(wide(from).as_ptr(),wide(to).as_ptr(),8)" in editor
assert "if present(pp)?" in editor and "fs::remove_dir(root)" in editor
assert 'FIRST_RUN_GUARD' in editor and 'name.ends_with(".bak")' in editor
assert "if changed_serial||current.serial==UNPAIRED_SERIAL{None}" in editor and "paired.publish_inner(selected,true)" in editor
assert ".ticket()" in dv and "pair_review" in dv
assert "initialises_and_opens_without_migration" in editor and "preserves_existing_partial_files" in editor and "recovers_only_pending_starter" in editor
print("Stage 8A first-run no-overwrite, offline marker and pairing source guards passed.")

# Stage 8B: offers only after boot-verified session; durable per-serial
# dismissal and explicit one-click consent, independent from the trust record.
onboard=src("shared/onboarding.rs")
status=src("studio/src/device_status.rs")
assert d.index('set_state(s,p,"Connected — verified heartbeat active".into());') < d.index("crate::onboarding::VERIFIED")
assert "epoch={}\\n" in d and 'crate::onboarding::Ticket::new(&self.serial,self.epoch,self.pid)' in status
assert 'b.serial!=serial' in onboard and 'create_new(true).open(&path)' in onboard
assert 'onboarding-offered-v1-{serial}' in onboard and 'offer_once_per_device_and_preserve_partial_profile' in onboard
assert "v.offer=None;1" in m and "v.offer.as_ref()!=Some(&ticket)" in m
assert "consent_exact_session_and_digests" in onboard and "PACKET_LEN:usize=88" in onboard
assert "SendMessageTimeoutW" in onboard and "Some(3)=>std::thread::sleep" in onboard
assert "if !c.matches(&ticket,hash,crate::live_publish::hash(&raw))" in m
approval=m[m.index('fn approve_onboarding'):m.index('fn toggle_device')]
assert approval.index("try_acquire()") < approval.index("c.matches") < approval.index("link.arm") < approval.index("set_auto_sync(true)")
review=dv[dv.index("fn pair_review"):dv.index("pub fn install")]
assert review.index('dialog::show(ui,"Link new EmojiPad?"') < review.index("ticket().as_ref()!=Some(&ticket)") < review.index("v.draft.pair") < review.index("crate::onboarding::approve")
assert "actions:commit.actions,bundle:commit.bundle" in review
assert "if changed_serial!=rebind" in editor and "if changed_serial||current.serial==UNPAIRED_SERIAL{None}" in editor
assert "clean_for_pairing" in dv and "ui.get_record_active()" in dv and "on_check_onboarding" in dv
assert "Link different board" in s and "callback check-onboarding()" in s
assert "offer_timer.stop()" in main and "close_offer.stop()" in main
import ctypes as ct
class CopyData(ct.Structure):
    _fields_=[("tag",ct.c_uint64),("size",ct.c_uint32),("data",ct.c_void_p)]
assert ct.sizeof(CopyData)==24 and CopyData.data.offset==16
print("Stage 8B one-time offer, exact-session/digest approval, no-overwrite and IPC structural safeguards passed.")

# Stage 8C: loops belong to Control; all seven entries visible, and native
# window maximisation occurs after show without a resident startup worker.
assert dict(zip((g[0] for g in groups),group_tags))["Timing"]==["delay"]
assert dict(zip((g[0] for g in groups),group_tags))["Control"]==["if","ifAnd","ifOr","repeat","until","break","call"]
assert '("repeat","Loop (repeat)")' in mb and '("until","Loop until")' in mb
assert "control_palette_loops_compile" in mb
for i in range(7):
    assert f"root.visual-types[{i}]" in s and f"root.visual-type-index = {i};" in s
assert 'if root.visual-types.length > 6: HorizontalLayout' in s
assert main.index("let result=ui.show().and_then") < main.index("maximize_startup(&ui);") < main.index("slint::run_event_loop()")
assert "Timer::single_shot(Duration::from_millis(50)" in main
assert "pid!=std::process::id()" in main and "IsZoomed(hwnd)" in main and "ShowWindow(hwnd,3)" in main
assert "let hidden=ui.hide();" in main and "hidden?;" in main
print("Stage 8C Control palette, loop regression and native window startup source safeguards passed.")

# Stage 9A: actual PE icons and the visible taskbar HWND, with the
# existing per-device tray states preserved. Build-only dependency.
for folder in ("tray","studio"):
    assert tomllib.loads(src(folder+"/Cargo.toml"))["build-dependencies"]["embed-resource"]=="=3.0.11"
    assert '101 ICON "../assets/EmojiPad.ico"' in src(folder+"/app.rc")
    assert 'embed_resource::compile("app.rc", embed_resource::NONE).manifest_required()' in src(folder+"/build.rs")
assert '102 ICON "../assets/EmojiPadAmber.ico"' in src("tray/app.rc")
assert '103 ICON "../assets/EmojiPadGray.ico"' in src("tray/app.rc")
assert '[103usize,102,101][i]' in m and 'LoadImageW(hinst,resource,1,0,0,0x8000|0x40)' in m
assert 'SendMessageW(hwnd,0x0080,kind,icon as isize)' in main and 'pid!=std::process::id()' in main
# Existing data approval/USB rules remain. Dynamic scene names use the
# existing transient HID badge, not a modified on-disk deck or CDC upload.
assert 'bytes:[u8;14]' in o and 'Tag::scene(t)' in o and 'tag.as_str()' in d
assert 'live_scene_badges_and_catalogue' in o and 'GetInputList' in o
assert 'picker_name(n)' in o and 'PICKER_LIMIT:usize=16' in o
assert 'rpc.actual.dirty&&job.command=="scene.select"' in o
assert 'catalogue_lines' in d and 'if text==self.last' in d
assert 'live_obs_catalogue_bounds' in status and 's.obs_scenes.len()<16' in status
assert 's.obs_scenes.clear();s.obs_inputs.clear();' in status
assert 'same_choices(ui.get_obs_scenes()' in main and 'same_choices(ui.get_obs_inputs()' in main
assert 'model: root.obs-scenes' in s and 'model: root.obs-inputs' in s
assert all(f'"{name}"' in s for name in ["PLAY_PAUSE","NEXT_TRACK","PREV_TRACK","STOP","MUTE","VOLUME_DOWN","VOLUME_UP"])
assert 'root.page-op("obs")' in s and 'n.draft.add_obs_page()?' in dv
assert 'obs_starter_is_draft_only' in editor and 'd.auto_executable="obs64.exe".into()' in editor
assert 'self.pages.push(d);self.dirty=true;' in editor
print("Stage 9A icon resource, live OBS catalogue/badge and native starter deck source guards passed.")

# Stage 9B: one-shot window sizing, bounded local playback and event-driven
# backlight commands on the existing verified HID connection.
sound=src("tray/src/sound.rs")
display=src("shared/display_settings.rs")
assert 'max-width: 16384px' in s and 'max-height: 16384px' in s
assert 'Timer::single_shot(Duration::from_millis(350)' in main
assert 'GetMonitorInfoW' in main and 'GetWindowRect' in main and 'covers_work(actual,work)' in main
assert 'ShowWindow(hwnd,9);ShowWindow(hwnd,3)' in main and 'SetWindowPos(hwnd' in main
assert 'rejects_false_maximised_geometry' in main
assert tomllib.loads(src("tray/Cargo.toml"))["target"]["cfg(windows)"]["dependencies"]["rodio"]["features"]==["playback","wav","mp3"]
assert 'sound_ok(value,volume)?' in sound and 'canonicalize()' in sound and 'meta.is_file()' in sound
assert 'MAX_DURATION:Duration=Duration::from_secs(10*60)' in sound and 'MAX_FILE:u64=128*1024*1024' in sound
assert 'OutputStreamBuilder::open_default_stream()' in sound and 'decoder.take_duration(MAX_DURATION)' in sound
assert 'sound.reap()' in e and 'if sound.active()' in e and 'rx.recv_timeout' in e
assert 'g.profile.is_some()&&g.deck_ready&&!g.syncing&&interactive_desktop()' in e
assert 'sound_binding_uses_legacy_volume' in editor and 'old.sound_volume()!=b.sound_volume()' in editor
assert 'sound_stop' in a and 'SoundStop' in a
assert "[REPORT_ID,0x87,u8::from(on),b'D',b'P']" in p
assert 'if last_display!=Some(on)' in d and 'session.send(protocol::display_power(on))?' in d
assert 'RegisterPowerSettingNotification(hwnd,&SESSION_DISPLAY,0)' in m and 'UnregisterPowerSettingNotification' in m
assert 'state!=0' in m and 'screen_notification(l)' in m
assert 'safe_display_policy' in display and 'MoveFileExW' in display
assert 'root.save-display()' in s and 'on_save_display' in main and 'display_settings::RELOAD' in main
assert 'set_display_state' in main and '"display"=>s.display=value' in status
print("Stage 9B geometry, audio permission/lifecycle and display command source guards passed.")

# Stage 9C: shared, bounded buffer allocation, verified deck page events,
# no additional idle polling, page preference carried in exact profile.
assert 'cache_disabled_pages' in a and 'skip_serializing_if="Vec::is_empty"' in a
assert 'flags.actions.page(page)' in d and 'link.page(chosen)' in src("tray/src/deck_sync.rs")
assert 'flags.actions.audio_refresh()' in d and 'g.audio_wakeup' in e
assert 'budget/4' in sound and 'samples.try_reserve_exact(extra)' in sound and 'bytes.try_reserve_exact(len)' in sound
assert 'self.limit.saturating_sub(self.usage())' in sound and 'Duration::from_secs(5)' in sound
assert 'if epoch!=self.epoch{self.reset()' in sound and 'Arc<Vec<f32>>' in sound
assert 'cache_budget_and_reuse' in sound and 'audio_cache_snapshot' in status
assert 'root.deck-cache-enabled' in s and 'root.save-audio-limit()' in s
assert 'set_sound_cache' in editor and 'cache_disabled_pages:self.pages' in editor
assert 'pub const DEFAULT:usize=30' in src("shared/audio_settings.rs")
assert 'audio_settings::RELOAD' in m and 'audio_settings::RELOAD' in main
print("Stage 9C page-driven cache, bounded buffers, shared limit and approval source guards passed.")

# Stage 9D: no foreign executable/plugin loading and no auto-publication.
pi=src("studio/src/profile_import.rs")
assert "zip = " in src("studio/Cargo.toml") and "zip = " not in src("tray/Cargo.toml")
assert "safe_relative" in pi and "MAX_ZIP" in pi and "remaining_read" in pi
assert "create_new(true)" in pi and "impl Drop for Assets" in pi
assert 'b.action="none".into()' in pi and 'Launch disabled' in pi
assert 'StreamDeckActionJson".into()' not in pi and 'std::process::Command' not in pi
assert 'append_imported_pages' in dv and 'imported.report.review()' in dv and "retain_assets()" in dv
assert 'if u.get_profile_import_busy()||dialog::busy(){return}' in main
assert 'exported_profile_fixture' in pi
import zipfile
with zipfile.ZipFile(r/"examples/EmojiPad_Import_Test.streamDeckProfile") as z:
    assert z.testzip() is None
    assert len(json.loads(z.read("Example.sdProfile/manifest.json"))["Pages"]["Pages"])==2
    assert z.read("Resources/tone.wav").startswith(b"RIFF")
print("Stage 9D data-only importer structural guards and fixture integrity passed.")

# Stage 10A — structural maintenance guards (Windows hardware tests still needed).
u=src("tray/src/updater.rs")
f=src("updater/verified_flash.py")
assert "[REPORT_ID,0xe0,b'B',b'O',b'O',b'T',0xa5]" in p
assert d.count("session.send(protocol::enter_bootloader_for(&board))")==1
assert d.index("drop(session);") < d.index("prepared.run(",d.index("drop(session);"))
assert d.index("let lock=crate::live_publish::Lock::acquire()",d.index("fn connected(")) < d.index("drop(decks.take())") < d.index("updater::prepare(") < d.index("updater::fresh_boot(") < d.index("session.send(protocol::enter_bootloader_for(&board))")
assert 'if stable>=3' in u and 'hid::rom_port(&self.serial)' in u and 'arg("--mac").arg(&self.serial)' in u
assert "if names.len()==1" in h and "interfaces_for_mode(guid,true)" in h
assert "Mini-IPMI; update refused" in u and "SetThreadExecutionState" in u
assert '&["Cancel","Verify only","Install firmware"]' in u and "if !matches!(pick,1|2)" in u and "write:pick==2" in u
assert "read_flash(esp, PART_OFFSET, 4096)" in f and f.index("if current != partitions") < f.index("write_flash(esp,")
assert "write_flash(esp, [(APP_OFFSET, image)]" in f and "verify_flash(esp, [(APP_OFFSET, image)]" in f
assert "Firmware update / verify" in s and "root.open-firmware()" in s
print("Stage 10A source safeguards passed.")

# Stage 10A1 — existing CDC SD feedback, one-shot + manual request.
assert 'let state=c.cmd(0x19,&[])?' in c and 'Some(c.cmd(0x1a,&[])?)' in c
sd_body=c.split('pub fn read_storage(',1)[1].split('#[test]',1)[0]
assert 'c.claim()?' in sd_body and 'c.release()?' in sd_body
assert '0x1b' not in sd_body.lower() and 'upload(' not in sd_body
assert 'r.value>r.extra' in c and 'r.extra!=status.extra' in c
assert 'sd_requested.swap(false,Ordering::AcqRel)' in ds and 'next_sd=Instant::now()+Duration::from_secs(5)' in ds
assert ds.index('match live_publish::Lock::try_acquire(){') < ds.index('cdc::read_storage(')
assert 'maintenance.load(Ordering::Acquire)' in ds
assert 'status.storage.clear()' in d and 's.storage=w.storage()' in d
assert 'crate::device::REFRESH_SD' in m and 'current_ticket(v).is_some(){v.device.refresh_sd();}' in m
assert 'Refresh SD' in s and 'root.refresh-sd()' in s
assert 's.storage.clear()' in src('studio/src/device_status.rs')
print("Stage 10A1 read-only SD feedback source safeguards passed.")

# Stage 10A2 — status survives ROM disconnect and appears on all Studio pages.
assert 's.begin_update();let _=p.publish(s);' in d
assert 'status.finish_update("success")' in d and 'status.finish_update("failed")' in d
assert 'update_id={}\\nupdate_state={}\\nupdate_step={}\\nupdate_percent={}' in d
assert 'report(detail,progress.step,if self.factory{None}else{progress.percent})' in u
assert 'real_write_progress_and_phases' in u and 'write_percent(line)' in u
assert 'firmware_progress_survives_rom_disconnect' in status
assert 'update_refresh(&u,&result);' in main and 'if u.get_page()==4{device_refresh(&u,&status);}' in main
assert '(root.update-id + ":" + root.update-state) != root.update-dismissed' in s and 'root.update-percent >= 0' in s
assert 'root.update-percent < 0' in s and 'root.dismiss-update();' in s
assert s.index('Firmware maintenance — keep USB connected') < s.index('width: 185px;')
print("Stage 10A2 global maintenance progress source safeguards passed.")

# Stage 10B: firmware view exit affects audio only, not remembered deck.
assert '0x05=>Event::Page(p[1])' in p and 'configured_heartbeat(false,flags.options.lock().unwrap().standby,visible_reporting)' in d
assert 'flags.actions.page(page);if page!=0' in d
assert 'if visible_reporting{let _=s.compare_exchange' in ds
assert 'else{s.store(chosen,Ordering::Release);link.page(chosen);}' in ds
assert 'supports_prompt_v4' in status and 'self.serial==serial' in status
assert 'upgrade_only_explicit_long_prompts' in ed and 'self.macro_dirty.contains(&d.page_id)' in ed
assert 'upgrade_prompts()?' in dv and 'if let Err(e)=next.validate()' in dv and 'v.draft=next;' in dv and 'root.upgrade-prompts()' in s
assert 'require_v4 && cap.value&16==0' in src("tray/src/cdc.rs")
if len(sys.argv)>1 and any(v in (fw.parent/"include/firmware_build.h").read_text() for v in ("10.15B","10.15C","10.16A","10.16B","10.17.3")):
    assert 'serviceDeckView();' in boot and 'deckViewReporter.poll(hostOnline, page, millis(), sendPageSelected)' in boot
    assert "buf[5] == 'P' && buf[6] == 'G'" in boot
print("Stage 10B page-exit and explicit prompt migration structural guards passed.")

# Stage 10C — manual recovery and deck snapshots.
recover=u.split('pub fn prepare_recovery(',1)[1].split('pub fn prepare(',1)[0]
assert 'req.epoch!=0' in recover and 'req.serial!=recovery_serial()?' in recover
assert 'registered_check(&req.serial)?' in recover and recover.count('hid::rom_port(&req.serial)')>=3
assert recover.index('let (helper,hash,version,board)=inspect(')<recover.index('let pick=crate::dialog::ask(')<recover.index('if pick!=1{return Ok(None)}')<recover.index('write:true')
assert 'enter_bootloader' not in recover and 'registered_check(&self.serial)?' in u
assert 'flags.update.lock().unwrap()' in d and 'r.epoch==0' in d and 'prepare_recovery(req,lock,&active' in d
assert 'request_recovery' in m and 'crate::updater::RECOVERY' in m and 'epoch:0,path' in m
assert 'fn offline()' in ed and 'offline&&error==183' in ed
maint=src('studio/src/maintenance.rs')
copy_body=maint.split('fn copy_snapshot(',1)[1].split('pub fn create_backup',1)[0]
assert 'ordinary_dir(source)?' in copy_body and 'Bundle::from_bytes' in copy_body
assert 'Draft::open_with_profile' in copy_body and 'draft.validate()?' in copy_body
assert 'RECEIPT' not in copy_body and 'approval-v4' not in copy_body and 'read_dir(' not in copy_body
restore=maint.split('pub fn prepare_restore(',1)[1].split('pub fn report(',1)[0]
assert restore.index('TrayLock::offline()?')<restore.index('live_publish::Lock::acquire()?')<restore.index('copy_snapshot(')<restore.index('Ok(RestoreReview{')<restore.index('ensure_guard(')<restore.index('set_auto_sync(false)?')<restore.index('trust::forget()?')<restore.index('move_new(&root,&backup)')<restore.index('move_new(&stage,&root)')<restore.index('atomic_replace(&fresh,&profile)')
assert 'move_new(&root,&failed)' in restore and 'move_new(&backup,&root)' in restore
assert 'snapshot_copies_only_validated_native_files' in maint
report=maint.split('pub fn report()',1)[1].split('pub fn save_report',1)[0]
for field in ('s.last','s.serial','s.action_last','s.obs_current','s.obs_scenes','s.maintenance','s.obs_inputs'):
    assert field not in report
assert 'u.get_diagnostic_text().as_str()' in main
assert 'root.page == 5' in s and 'root.backup-decks()' in s and 'root.restore-decks()' in s
print("Stage 10C manual recovery, backup transaction and privacy source safeguards passed.")

# Dual hardware: normal updates check exact board before the only boot request.
assert 'require_matching_board(installed,actual,&board)?' in u
assert u.index('require_matching_board(installed,actual,&board)?') < u.index('let pick=crate::dialog::ask(',u.index('pub fn prepare('))
assert 'arg("--board").arg(&self.board)' in u
assert 'ROM mode cannot distinguish C (GT911) from R (XPT2046)' in u
assert 'report[7]=b\'R\'' in p and '"10.15C-R"' in p and 'crate::firmware_release::prompt_v4' in status
assert 'validate_board_image' in f and f.index('m[\'board\'] != expected_board') < f.index('from esptool.cmds import')
if len(sys.argv)>1:
    pin=(fw/"board.h").read_text()
    touch=(fw/"resistive_touch.cpp").read_text()
    sd=(fw/"sd_asset_cache.cpp").read_text()
    assert "#define TOUCH_XPT2046_CS 38" in pin and "#define SDCARD_CS 10" in pin
    assert "#define TOUCH_XPT2046_INT 3" in pin and "SPIClass &spi=sd_asset_cache::sharedSpi()" in touch
    assert "digitalWrite(SDCARD_CS,HIGH)" in touch and '&& buf[6] == \'R\'' in boot
    assert sd.count("SPIClass cardSPI(HSPI)") == 1 and "cardSPI.begin(SDCARD_SCK" in sd
print("Stage 10D1 dual-board source guards passed.")

# Stage 10E: factory provisioning is explicitly independent from app recovery.
factory=src('updater/factory_package.py')
assert 'root.provision-device()' in s and '0x8054' in main and 'crate::updater::PROVISION' in m
assert 'factory-inspect' in u and 'factory-flash' in u and 'factory_board:None' in m
assert 'hid::unique_factory_rom()' in u and 'eq_ignore_ascii_case(serial)' in u
assert 'physicals.len()!=1' in h
assert 'factory_target(&self.serial)?!=port' in u and 'req.epoch!=0' in u
assert factory.index('load_factory(package, package_hash)') < factory.index('from esptool.cmds import')
assert factory.index('get_secure_boot_enabled()') < factory.index('run_stub(rom)')
assert factory.index('if not replace_existing:') < factory.index('erase_flash(esp)')
assert factory.index('write_flash(esp, segments') < factory.index('verify_flash(esp, segments') < factory.index('reset_chip(esp')
assert 'NoUnknownComProbe' in src('sensor-service/src/usb.rs') and 'NoUnknownComProbe' in ds
assert 'GetProcessTimes' in ds and 'publish_rom_policy(!config.mini_ipmi||!config.enroll)' in src('sensor-service/src/runtime.rs')
assert 'factory_inputs' in src('firmware-source/firmware/factory_build.py')
print("Stage 10E factory source guards passed.")
