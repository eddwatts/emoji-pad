"""Source guards for the installer-only repair; not a Windows integration test."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
iss=(r/'installer/EmojiPadRust.iss').read_text()
ps=(r/'installer/Manage-Install.ps1').read_text()
build=(r/'Build-Installer.ps1').read_text()
manager=iss[iss.index('function Manager('):iss.index('function PrepareToInstall')]
assert '#if Ver >= EncodeVer(7,0,0,0)' in manager
assert 'ExecAndLogOutputWithNativeSysDir(ShellPath, Arguments,' in manager
assert '#else' in manager and 'ExecAndLogOutput(ShellPath, Arguments,' in manager
assert 'ewWaitUntilTerminated, ExitCode, @ManagerLog' in manager
assert 'ShellPath := ExpandConstant(\'{sys}\\WindowsPowerShell\\v1.0\\powershell.exe\')' in manager
assert 'Log(ManagerDetail)' in manager and 'SysErrorMessage(ExitCode)' in manager
assert 'SetupLogging=yes' in iss and 'UninstallLogging=yes' in iss
for mode in ['Preflight','CloseApps','Install -CpuMode','UninstallPreflight','Uninstall']:
    assert mode in iss and '-Mode '+mode in iss
assert iss.count('Manager(ExpandConstant(')==6 # now includes cooperative close and recheck
assert iss.count('+ #13#10 + ManagerDetail')==7
assert ps.index('try {') < ps.index('Process64Bit=') < ps.index('if(-not [Environment]::Is64BitProcess')
assert 'EMOJIPAD_ERROR: $message' in ps and 'install-error.txt' not in ps
assert 'Check-Processes $old' in ps and 'Check-Existing $old' in ps
assert 'Installation preflight passed.' in ps and 'Uninstall preflight passed.' in ps
assert 'if (-not $ReusePayload) {' in build
assert build.index('if (-not $ReusePayload) {') < build.index('Build-FactoryImages.ps1\') -Python') < build.index('# Validate the same fixed inputs') < build.index('$mode $stagedPackage')
assert 'Invalid staged PawnIO installer SHA256.' in build
assert 'Invalid staged PawnIO module:' in build
assert '0.11.11-win-x64.exe' in build and '#define AppVersion "0.11.11"' in iss
print('Stage 11D1 native PowerShell, diagnostics, and payload reuse source checks passed.')
