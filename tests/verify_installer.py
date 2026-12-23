"""Structural guards only: execute Windows install/rollback tests on a test PC."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
read=lambda f:(r/f).read_text()
iss=read("installer/EmojiPadRust.iss")
mgr=read("installer/Manage-Install.ps1")
build=read("Build-Installer.ps1")
driver=read("installer/Fetch-PawnIO-Installer.ps1")
for f in ["EmojiPadTray.exe","EmojiPadStudio.exe","EmojiPadVerifiedFlash.exe"]:
    assert f in iss and f in build
assert "'sensor-service\\Build.ps1'" in build and 'EmojiPadSensorService.exe' in build
assert 'PrivilegesRequired=admin' in iss and 'runasoriginaluser' in iss
assert 'Name: "pawnio";' in iss and 'unchecked' not in iss.split('Name: "pawnio";')[1].split('\n')[0]
assert 'CloseApplications=no' in iss and 'Stop-Process' not in mgr
assert "Result := 'native'" in iss and "if not WizardIsTaskSelected('pawnio') then exit" in iss
assert iss.index("RegKeyExists(HKLM, 'SYSTEM\\CurrentControlSet\\Services\\PawnIO')") < iss.index("ExtractTemporaryFile('PawnIO_setup.exe')")
assert "GetSHA256OfFile(FileName)" in iss and "'-install -silent'" in iss
assert '-unrestricted' not in iss and 'bcdedit' not in mgr.lower()
assert "1F519A22E47187F70A1379A48CA604981C4FCF694F4E65B734AAA74A9FBA3032" in iss and "1F519A22E47187F70A1379A48CA604981C4FCF694F4E65B734AAA74A9FBA3032" in driver
assert 'EmojiPadSensorService' in mgr and 'Check-Existing $old' in mgr
assert '$old.PathName -in $slotA){$b}else{$a}' in mgr
assert mgr.index("Copy-Item -LiteralPath (Join-Path $payload $exeName)") < mgr.index("            Stop-Current\n            Change-ServicePath $new")
assert "Change-ServicePath ([string]$old.PathName) $oldMode" in mgr
assert "if($wasRunning){Start-Current}" in mgr
assert "$s.PathName -in $owned" in mgr
assert "MiniIPMI" not in mgr and "LOCALAPPDATA" not in mgr.upper()
assert "'-Mode UninstallPreflight'" in iss and "CurUninstallStep = usUninstall" in iss
assert "PawnIO_setup.exe" not in iss.split('procedure CurUninstallStepChanged')[1]
print("Stage 10D installer source guards passed.")
for board in ('JC4827W543C','JC4827W543R'):
    assert f'EmojiPad-{board}.epfactory' in iss and f'EmojiPad-{board}.epfactory' in build
assert "Build-FactoryImages.ps1" in build and "$mode $stagedPackage" in build
assert "App\\Firmware" in build and "{app}\\Firmware" in iss
print("Stage 10E mandatory offline factory images guarded.")

# Public installer owns only known Rust service paths, not .NET deployments.
assert "$known=$owned+$standalone\n" in mgr and "$legacyNet" not in mgr
assert "EmojiPad-legacy-" not in mgr
assert "A service with this name already exists." in (r/"sensor-service/Install-Service.ps1").read_text(encoding="utf-8")
