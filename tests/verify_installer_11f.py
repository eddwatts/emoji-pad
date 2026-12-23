"""Structural installer and update-check guards. No Windows execution implied."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
iss=(r/'installer/EmojiPadRust.iss').read_text()
mgr=(r/'installer/Manage-Install.ps1').read_text()
tray=(r/'tray/src/main.rs').read_text()
updates=(r/'studio/src/app_updates.rs').read_text()
main=(r/'studio/src/main.rs').read_text()
ui=(r/'studio/ui/studio.slint').read_text()
assert 'Name: "serviceonly"' in iss and 'Types: full serviceonly' in iss
for line in iss.splitlines():
    if line.startswith('Source: "payload\\App\\') or line.startswith('Name: "{group}\\EmojiPad ') or line.startswith('Name: "{commonstartup}\\EmojiPad Tray"') or line.startswith('Filename: "{app}\\EmojiPadTray.exe"') or line.startswith('Name: "autostart";'):
        assert 'Components: desktop' in line,line
assert 'ExistingFull and not WizardIsComponentSelected' in iss
assert 'VersionNumber(InstalledVersion) > VersionNumber' in iss and 'WizardSilent or' in iss
assert 'Dots >= 3' in iss and 'Dots >= 2' in iss and 'Int64' in iss
assert 'UsePreviousSetupType=yes' in iss and 'UsePreviousTasks=yes' in iss
assert 'SetupMutex=Global' in iss
assert iss.index("'-Mode Preflight'") < iss.index("'-Mode CloseApps'") < iss.rindex("'-Mode Preflight'")
assert 'Get-Window' not in mgr and 'Stop-Process' not in mgr and 'CloseMainWindow()' in mgr
assert 'GetWindowThreadProcessId' in mgr and '$ownerPid -ne $app.Id' in mgr and '0x8058' in mgr
guard=tray[tray.index('0x8058=>'):tray.index('0x0010=>')]
for check in ('a.busy','a.syncing','!updating()','!crate::dialog::busy()','!PICKING'):
    assert check in guard
assert mgr.index('if($identical){') < mgr.index("New-Item -ItemType Directory -Path (Join-Path $dest 'modules')")
assert mgr.index('Bad module: $m') < mgr.index('if($identical){')
assert "Change-ServicePath ([string]$old.PathName) $oldMode" in mgr
assert "if($wasRunning){Start-Current}" in mgr
assert 'option_env!("EMOJIPAD_RELEASE_REPO")' in updates and 'api.github.com' in updates
assert 'releases/latest' in updates and 'WinHttpSetOption(request.0,88' in updates and 'MAX_REPLY' in updates
assert 'release.draft||release.prerelease' in updates and 'remote<=current' in updates
assert 'browser_download_url' not in updates and 'Command::new' not in updates
assert 'open_releases' in updates and 'https://github.com/{repo}/releases/latest' in updates
assert 'on_check_app_updates' in main and 'upgrade_in_event_loop' in main
assert 'Check for updates' in ui and 'Open release page' in ui
print('Stage 11F service-only, safe close, skip-identical, rollback and release-check source guards passed.')
