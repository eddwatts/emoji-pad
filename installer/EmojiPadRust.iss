#define AppVersion "0.11.12"
#ifndef SharedSensorVersion
  #error "Use Build-Installer.ps1 to set shared service metadata"
#endif
#ifndef SharedSensorHash
  #error "Missing shared installer hash"
#endif
#ifndef SharedManagerHash
  #error "Missing shared preflight hash"
#endif
#define PawnHash "1F519A22E47187F70A1379A48CA604981C4FCF694F4E65B734AAA74A9FBA3032"

[Setup]
; Keep the Rust installer GUID stable for upgrades.
AppId={{52C883F4-C65A-4FB4-8E2B-8CF16B1747FB}
AppName=EmojiPad
AppVersion={#AppVersion}
AppPublisher=EmojiPad
DefaultDirName={autopf}\EmojiPad Rust
DisableDirPage=yes
DefaultGroupName=EmojiPad Rust
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0.17763
SetupIconFile=..\assets\EmojiPad.ico
UninstallDisplayIcon={app}\setup\EmojiPad.ico
OutputDir=output
OutputBaseFilename=EmojiPad-Rust-Setup-{#AppVersion}-win-x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; Never terminate a tray/helper during firmware maintenance.
CloseApplications=no
RestartApplications=no
UsePreviousAppDir=no
UsePreviousSetupType=yes
UsePreviousTasks=yes
SetupMutex=Global\EmojiPadRustInstaller_v1
DisableWelcomePage=no
SetupLogging=yes
UninstallLogging=yes

[Types]
Name: "full"; Description: "Full EmojiPad (Studio, tray and sensor service)"
Name: "serviceonly"; Description: "Sensor service only (PC Stats display / Mini-IPMI)"

[Components]
Name: "sensor"; Description: "Shared PC Stats Sensor Service"; Types: full serviceonly; Flags: fixed
Name: "desktop"; Description: "Studio, tray and firmware maintenance"; Types: full; Flags: fixed

[Tasks]
Name: "autostart"; Description: "Start EmojiPad tray when users sign in"; GroupDescription: "Startup:"; Components: desktop
Name: "pawnio"; Description: "Enable CPU temperature using official signed PawnIO driver (optional)"; GroupDescription: "Hardware monitoring:"

[Files]
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "Manage-Install.ps1"; Flags: dontcopy
Source: "payload\ThirdParty\PawnIO_setup.exe"; Flags: dontcopy
Source: "payload\App\EmojiPadTray.exe"; DestDir: "{app}"; Flags: ignoreversion; Components: desktop
Source: "payload\App\EmojiPadStudio.exe"; DestDir: "{app}"; Flags: ignoreversion; Components: desktop
Source: "payload\App\*.ico"; DestDir: "{app}"; Flags: ignoreversion; Components: desktop
Source: "payload\App\Updater\EmojiPadVerifiedFlash.exe"; DestDir: "{app}\Updater"; Flags: ignoreversion; Components: desktop
Source: "payload\App\Firmware\EmojiPad-JC4827W543C.epfactory"; DestDir: "{app}\Firmware"; Flags: ignoreversion; Components: desktop
Source: "payload\App\Firmware\EmojiPad-JC4827W543R.epfactory"; DestDir: "{app}\Firmware"; Flags: ignoreversion; Components: desktop
Source: "payload\App\Firmware\EmojiPad-JC4827W543R.epfw"; DestDir: "{app}\Firmware"; Flags: ignoreversion; Components: desktop
Source: "payload\App\Firmware\EmojiPad-JC4827W543C.epfw"; DestDir: "{app}\Firmware"; Flags: ignoreversion; Components: desktop
Source: "payload\App\Firmware\version.txt"; DestDir: "{app}\Firmware"; Flags: ignoreversion; Components: desktop
Source: "..\README_STAGE10E_FACTORY.md"; DestDir: "{app}\setup"; Flags: ignoreversion; Components: desktop
; Staging files, not the running LocalSystem executable.
Source: "payload\SharedSensorService\PCStatsSensorServiceSetup.exe"; Flags: dontcopy
Source: "payload\SharedSensorService\SharedServiceManager.ps1"; Flags: dontcopy
Source: "Manage-Install.ps1"; DestDir: "{app}\setup"; Flags: ignoreversion
Source: "..\assets\EmojiPad.ico"; DestDir: "{app}\setup"; Flags: ignoreversion
Source: "..\README_STAGE11F_INSTALLER_UPDATES.md"; DestDir: "{app}\setup"; Flags: ignoreversion
Source: "..\README_STAGE11G_NUMERIC_FIRMWARE.md"; DestDir: "{app}\setup"; Flags: ignoreversion
Source: "..\README_STATS_HISTORY.md"; DestDir: "{app}\setup"; Flags: ignoreversion
Source: "..\README_STAGE11J_MAINTENANCE_ACK.md"; DestDir: "{app}\setup"; Flags: ignoreversion
Source: "..\README_STAGE11I_RELEASE_NAMING.md"; DestDir: "{app}\setup"; Flags: ignoreversion
Source: "..\README_STAGE11H_RELEASE_HARDENING.md"; DestDir: "{app}\setup"; Flags: ignoreversion
Source: "..\README_STAGE10D_INSTALLER.md"; DestDir: "{app}\setup"; Flags: ignoreversion
Source: "THIRD_PARTY.md"; DestDir: "{app}\setup"; Flags: ignoreversion
Source: "LGPL-2.1.txt"; DestDir: "{app}\setup"; Flags: ignoreversion

[InstallDelete]
Type: files; Name: "{commonstartup}\EmojiPad Tray.lnk"; Tasks: not autostart; Components: desktop

[Icons]
Name: "{group}\EmojiPad Studio"; Filename: "{app}\EmojiPadStudio.exe"; WorkingDir: "{app}"; Components: desktop
Name: "{group}\EmojiPad Tray"; Filename: "{app}\EmojiPadTray.exe"; WorkingDir: "{app}"; Components: desktop
Name: "{group}\Installation and update guide"; Filename: "{app}\setup\README_STAGE11J_MAINTENANCE_ACK.md"
Name: "{commonstartup}\EmojiPad Tray"; Filename: "{app}\EmojiPadTray.exe"; WorkingDir: "{app}"; Tasks: autostart; Components: desktop

[Run]
Filename: "{app}\EmojiPadTray.exe"; Description: "Start EmojiPad tray"; WorkingDir: "{app}"; Flags: postinstall nowait skipifsilent runasoriginaluser; Components: desktop; Tasks: autostart

[Code]
var
  PawnRestart: Boolean;
  ManagerError, ManagerTail, ManagerDetail: String;
  InstalledVersion: String;
  ExistingFull: Boolean;
  DowngradeConfirmed: Boolean;
  LegacyApproved: Boolean;
  NamePage: TInputQueryWizardPage;
  NameQueryOk, NameRequested, NameNewer: Boolean;
  SavedDisplayName, InitialDisplayName, SelectedDisplayName: String;


{ Numeric release comparison, not lexicographic. Reject unexpected formats. }
function VersionNumber(const Value: String): Int64;
var
  I, Part, Digits, Dots: Integer;
  N: Int64;
begin
  Result := -1;
  Part := 0; Digits := 0; Dots := 0; N := 0;
  for I := 1 to Length(Value) do
  begin
    if Value[I] = '.' then
    begin
      if (Digits = 0) or (Dots >= 3) then exit;
      N := N * 1000 + Part;
      Part := 0; Digits := 0; Dots := Dots + 1;
    end
    else
    begin
      if (Value[I] < '0') or (Value[I] > '9') or (Digits >= 3) then exit;
      Part := Part * 10 + Ord(Value[I]) - Ord('0');
      Digits := Digits + 1;
    end;
  end;
  if (Dots >= 2) and (Digits > 0) then
  begin
    Result := N * 1000 + Part;
    if Dots = 2 then Result := Result * 1000;
  end;
end;

procedure InitFriendlyName(); forward;

procedure InitializeWizard();
var
  Prior, Current: Int64;
  Description: String;
begin
  InstalledVersion := '';
  RegQueryStringValue(HKLM64,
    'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{52C883F4-C65A-4FB4-8E2B-8CF16B1747FB}_is1',
    'DisplayVersion', InstalledVersion);
  ExistingFull := FileExists(ExpandConstant('{autopf}\EmojiPad Rust\EmojiPadStudio.exe')) or
    FileExists(ExpandConstant('{autopf}\EmojiPad Rust\EmojiPadTray.exe')) or
    FileExists(ExpandConstant('{autopf}\EmojiPad Rust\EmojiPadRustStudio.exe')) or
    FileExists(ExpandConstant('{autopf}\EmojiPad Rust\EmojiPadRustTrayPreview.exe'));
  Prior := VersionNumber(InstalledVersion);
  Current := VersionNumber('{#AppVersion}');
  if InstalledVersion = '' then Description := 'Install EmojiPad'
  else if Prior < 0 then Description := 'Review existing EmojiPad installation'
  else if Prior < Current then Description := 'Update EmojiPad'
  else if Prior = Current then Description := 'Repair / reinstall EmojiPad'
  else Description := 'Downgrade EmojiPad';
  WizardForm.WelcomeLabel1.Caption := Description;
  if InstalledVersion <> '' then
    WizardForm.WelcomeLabel2.Caption := 'Installed version: ' + InstalledVersion + #13#10 +
      'Installer version: {#AppVersion}' + #13#10#13#10 +
      'Your saved decks and settings will be retained. The separately installed shared service is kept or upgraded if necessary.';
  InitFriendlyName();
end;

{ Shared by install, upgrade and uninstall. Inno 7 changed Exec's WOW64
  redirection behaviour; its native-directory API explicitly selects System32.
  For 6.3+ the old Exec behaviour already honours 64-bit install mode. }
procedure ManagerLog(const S: String; const Error, FirstLine: Boolean);
begin
  if FirstLine then Log('EmojiPad PowerShell output:');
  if Error then Log('PowerShell capture error: ' + S)
  else Log(S);
  if Pos('EMOJIPAD_ERROR: ', S) = 1 then
    ManagerError := Copy(S, Length('EMOJIPAD_ERROR: ') + 1, 1200);
  if Pos('PCSTATS_DISPLAY_NAME:', S) = 1 then
    SavedDisplayName := Trim(Copy(S, Length('PCSTATS_DISPLAY_NAME:') + 1, 100));
  if Pos('PCSTATS_ERROR: ', S) = 1 then
    ManagerError := Copy(S, Length('PCSTATS_ERROR: ') + 1, 1200);
  ManagerTail := ManagerTail + #13#10 + S;
  if Length(ManagerTail) > 1200 then
    ManagerTail := Copy(ManagerTail, Length(ManagerTail) - 1199, 1200);
end;

function Manager(const Script, Params: String; var ExitCode: Integer): Boolean;
var
  ShellPath, Arguments: String;
begin
  ManagerError := '';
  SavedDisplayName := '';
  ManagerTail := '';
  ManagerDetail := '';
  ExitCode := -1;
  Result := False;
  ShellPath := ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe');
  Arguments := '-NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "' + Script + '" ' + Params;
  Log('EmojiPad PowerShell executable: ' + ShellPath);
  Log('EmojiPad PowerShell arguments: ' + Arguments);
  try
#if Ver >= EncodeVer(7,0,0,0)
    Log('Using Inno Setup 7 native system directory launcher.');
    Result := ExecAndLogOutputWithNativeSysDir(ShellPath, Arguments,
      ExpandConstant('{sys}'), SW_SHOWNORMAL, ewWaitUntilTerminated, ExitCode, @ManagerLog);
#else
    Log('Using Inno Setup 6 64-bit install-mode launcher.');
    Result := ExecAndLogOutput(ShellPath, Arguments,
      ExpandConstant('{sys}'), SW_SHOWNORMAL, ewWaitUntilTerminated, ExitCode, @ManagerLog);
#endif
  except
    ManagerDetail := 'Could not execute or capture PowerShell: ' + GetExceptionMessage;
    Log(ManagerDetail);
    exit;
  end;
  if not Result then
    ManagerDetail := 'PowerShell launch failed (' + IntToStr(ExitCode) + '): ' + SysErrorMessage(ExitCode)
  else
  begin
    ManagerDetail := 'PowerShell exit code: ' + IntToStr(ExitCode);
    if (ExitCode <> 0) then
    begin
      if ManagerError <> '' then ManagerDetail := ManagerDetail + #13#10 + ManagerError
      else ManagerDetail := ManagerDetail + ManagerTail;
    end;
  end;
  Log(ManagerDetail);
end;

function HasParam(const Wanted: String): Boolean;
var I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), Wanted) = 0 then
    begin
      Result := True;
      exit;
    end;
end;

function NormalizeDisplayName(const Value: String; var Name: String): Boolean;
var I: Integer; C: Char; AlphaNum: Boolean;
begin
  Result := False;
  Name := Trim(Value);
  if Length(Name) > 36 then exit;
  for I := 1 to Length(Name) do
  begin
    C := Name[I];
    if C = ' ' then C := '-';
    AlphaNum := ((C >= 'A') and (C <= 'Z')) or ((C >= 'a') and (C <= 'z')) or
      ((C >= '0') and (C <= '9'));
    if (I = 1) and not AlphaNum then exit;
    if not AlphaNum and (C <> '-') and (C <> '_') then exit;
    Name[I] := C;
  end;
  Result := True;
end;

procedure CreateNamePage();
begin
  NamePage := CreateInputQueryPage(wpWelcome, 'PC display name',
    'Choose how this computer appears on your status displays',
    'Use the default Windows computer name or enter a friendly name. Spaces become hyphens. Leave blank to use the Windows computer name automatically.');
  NamePage.Add('Display name:', False);
  if not NormalizeDisplayName(GetEnv('COMPUTERNAME'), InitialDisplayName) then
    InitialDisplayName := 'PC';
  if InitialDisplayName = '' then InitialDisplayName := 'PC';
  NamePage.Values[0] := InitialDisplayName;
end;

function ReadNamePage(): Boolean;
begin
  Result := NormalizeDisplayName(NamePage.Values[0], SelectedDisplayName);
  if Result then
  begin
    NamePage.Values[0] := SelectedDisplayName;
    NameRequested := SelectedDisplayName <> InitialDisplayName;
  end;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = NamePage.ID then
  begin
    Result := ReadNamePage();
    if not Result then
      MsgBox('Enter up to 36 letters, numbers, spaces, hyphens or underscores, starting with a letter or number. Blank uses the Windows name.', mbError, MB_OK);
  end;
end;

procedure InitFriendlyName();
var Code: Integer; Script: String;
begin
  CreateNamePage();
  NameQueryOk := True;
  if WizardSilent then exit;
  if not FileExists(ExpandConstant('{tmp}\SharedServiceManager.ps1')) then ExtractTemporaryFile('SharedServiceManager.ps1');
  Script := ExpandConstant('{tmp}\SharedServiceManager.ps1');
  if CompareText(GetSHA256OfFile(Script), '{#SharedManagerHash}') <> 0 then
  begin
    NameQueryOk := False;
    exit;
  end;
  NameQueryOk := Manager(Script, '-Mode QueryDisplayName -TargetVersion {#SharedSensorVersion}', Code);
  NameNewer := NameQueryOk and (Code = 10);
  NameQueryOk := NameQueryOk and ((Code = 0) or NameNewer);
  if NameQueryOk and (SavedDisplayName <> '') then
  begin
    InitialDisplayName := SavedDisplayName;
    NamePage.Values[0] := InitialDisplayName;
  end;
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := (PageID = NamePage.ID) and NameNewer;
end;

function NameArgs(): String;
begin
  Result := '';
  if NameRequested then
    if SelectedDisplayName = '' then Result := ' /USEWINDOWSNAME'
    else Result := ' /DISPLAYNAME="' + SelectedDisplayName + '"';
end;

function SharedPreflight(): String;
var Code: Integer; Args, Script: String;
begin
  Result := '';
  if not Manager(ExpandConstant('{tmp}\Manage-Install.ps1'), '-Mode SharedServiceStatus -TargetVersion {#SharedSensorVersion}', Code) then
  begin
    Result := 'Unable to check existing shared service. ' + ManagerDetail;
    exit;
  end;
  if (Code = 10) and not NameRequested then exit;
  if (Code <> 0) and (Code <> 10) then
  begin
    Result := 'Shared service check refused. ' + ManagerDetail;
    exit;
  end;
  if RegKeyExists(HKLM, 'SYSTEM\CurrentControlSet\Services\EmojiPadSensorService') and not LegacyApproved then
  begin
    if HasParam('/MIGRATELEGACY') then LegacyApproved := True
    else if not WizardSilent then
      LegacyApproved := SuppressibleMsgBox('Setup will migrate the recognised legacy EmojiPadSensorService to the independent PCStatsSensorService, preserving settings. Telemetry is briefly unavailable; make sure the PC is safe. Continue?', mbConfirmation, MB_YESNO, IDNO) = IDYES;
    if not LegacyApproved then
    begin
      Result := 'Legacy service migration not approved. No service changes.';
      exit;
    end;
  end;
  if not FileExists(ExpandConstant('{tmp}\SharedServiceManager.ps1')) then ExtractTemporaryFile('SharedServiceManager.ps1');
  Script := ExpandConstant('{tmp}\SharedServiceManager.ps1');
  if CompareText(GetSHA256OfFile(Script), '{#SharedManagerHash}') <> 0 then
  begin
    Result := 'Shared service preflight checksum failed.';
    exit;
  end;
  Args := '-Mode Preflight -TargetVersion {#SharedSensorVersion}';
  if LegacyApproved then Args := Args + ' -AllowLegacyMigration';
  if not Manager(Script, Args, Code) or (Code <> 0) then
    Result := 'Shared service preflight refused. ' + ManagerDetail;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Result := '';
  if not NameQueryOk then
  begin
    Result := 'Could not safely read the PC display name. Review the setup log.';
    exit;
  end;
  if not WizardSilent and not NameNewer then
    if not ReadNamePage() then
    begin
      Result := 'Invalid PC display name.';
      exit;
    end;
  if ExistingFull and not WizardIsComponentSelected('desktop') then
  begin
    Result := 'This PC already has the full suite. Select Full EmojiPad to update it. To switch to service-only, uninstall the full suite first (your saved data is kept).';
    exit;
  end;
  if (InstalledVersion <> '') and (VersionNumber(InstalledVersion) < 0) then
  begin
    Result := 'The existing installed version could not be verified. Do not replace it blindly.';
    exit;
  end;
  if (VersionNumber(InstalledVersion) > VersionNumber('{#AppVersion}')) and not DowngradeConfirmed then
  begin
    if WizardSilent or (SuppressibleMsgBox('A newer EmojiPad version is installed. Older versions may not understand your saved decks. Continue with this downgrade?', mbConfirmation, MB_YESNO, IDNO) <> IDYES) then
    begin
      Result := 'Downgrade not approved. No changes made.';
      exit;
    end;
    DowngradeConfirmed := True;
  end;
  if CompareText(ExpandConstant('{app}'), ExpandConstant('{autopf}\EmojiPad Rust')) <> 0 then
  begin
    Result := 'EmojiPad requires its protected Program Files folder. Custom installation paths are unsupported.';
    exit;
  end;
  ExtractTemporaryFile('Manage-Install.ps1');
  if not Manager(ExpandConstant('{tmp}\Manage-Install.ps1'), '-Mode Preflight', Code) then
  begin
    Result := 'Could not run the EmojiPad installation preflight.' + #13#10 + ManagerDetail;
    exit;
  end;
  if Code = 0 then
  begin
    Result := SharedPreflight();
    exit;
  end;
  { Request a close only when preflight specifically identifies open apps. }
  if not WizardSilent and (Pos('Save work and close both EmojiPad trays', ManagerDetail) > 0) then
  begin
    if SuppressibleMsgBox('EmojiPad is open. Setup can request a normal close of the installed apps. Finish firmware maintenance and save your work first. Request closure now?', mbConfirmation, MB_YESNO, IDNO) = IDYES then
    begin
      if not Manager(ExpandConstant('{tmp}\Manage-Install.ps1'), '-Mode CloseApps', Code) then
        Log('Graceful close request could not run; preflight will check again.')
      else if Code <> 0 then Log('Graceful close not completed; preflight will check again.');
      if Manager(ExpandConstant('{tmp}\Manage-Install.ps1'), '-Mode Preflight', Code) then
        if Code = 0 then
        begin
          Result := SharedPreflight();
          exit;
        end;
    end;
  end;
  Result := 'Preflight refused the install.' + #13#10 + ManagerDetail;
end;

function PawnMode(): String;
var
  Code: Integer;
  FileName: String;
begin
  Result := 'native';
  if not WizardIsTaskSelected('pawnio') then exit;
  { Never upgrade/downgrade/remove a shared already-installed driver. }
  if FileExists(ExpandConstant('{autopf}\PawnIO\PawnIOLib.dll')) or
    RegKeyExists(HKLM, 'SYSTEM\CurrentControlSet\Services\PawnIO') then
  begin
    Result := 'auto';
    exit;
  end;
  ExtractTemporaryFile('PawnIO_setup.exe');
  FileName := ExpandConstant('{tmp}\PawnIO_setup.exe');
  if CompareText(GetSHA256OfFile(FileName), '{#PawnHash}') <> 0 then
  begin
    SuppressibleMsgBox('PawnIO installer verification failed. EmojiPad will continue in driver-free mode.', mbError, MB_OK, IDOK);
    exit;
  end;
  WizardForm.StatusLabel.Caption := 'Installing optional official PawnIO driver...';
  if not Exec(FileName, '-install -silent', ExpandConstant('{tmp}'), SW_HIDE, ewWaitUntilTerminated, Code) then
  begin
    SuppressibleMsgBox('PawnIO could not start. Continuing with driver-free telemetry.', mbInformation, MB_OK, IDOK);
    exit;
  end;
  if (Code = 0) or (Code = 3010) then
  begin
    PawnRestart := Code = 3010;
    if PawnRestart or FileExists(ExpandConstant('{autopf}\PawnIO\PawnIOLib.dll')) then
    begin
      Result := 'auto';
      exit;
    end;
  end;
  Log('PawnIO optional installation not confirmed; exit code ' + IntToStr(Code));
  SuppressibleMsgBox('PawnIO installation was not confirmed. EmojiPad will continue with driver-free telemetry; CPU temperature may be unavailable.', mbInformation, MB_OK, IDOK);
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  CpuMode, SetupFile, Args: String;
  Code: Integer;
begin
  if CurStep = ssPostInstall then
  begin
    if not Manager(ExpandConstant('{app}\setup\Manage-Install.ps1'), '-Mode SharedServiceStatus -TargetVersion {#SharedSensorVersion}', Code) then
      RaiseException('Could not recheck the shared service. ' + ManagerDetail);
    if (Code = 10) and not NameRequested then
      Log('Existing shared service is current or newer; no downgrade or restart.')
    else
    begin
      if (Code <> 0) and (Code <> 10) then RaiseException('Shared service check refused. ' + ManagerDetail);
      CpuMode := PawnMode();
      WizardForm.StatusLabel.Caption := 'Installing the independent PC Stats Sensor Service...';
      ExtractTemporaryFile('PCStatsSensorServiceSetup.exe');
      SetupFile := ExpandConstant('{tmp}\PCStatsSensorServiceSetup.exe');
      if CompareText(GetSHA256OfFile(SetupFile), '{#SharedSensorHash}') <> 0 then
        RaiseException('Shared service installer checksum failed.');
      Args := '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /LOG="' + ExpandConstant('{app}\setup\shared-service-install.log') + '"';
      if CpuMode = 'native' then Args := Args + ' /CPUMODE=NATIVE';
      if LegacyApproved then Args := Args + ' /MIGRATELEGACY';
      Args := Args + NameArgs();
      if not Exec(SetupFile, Args, ExpandConstant('{tmp}'), SW_SHOWNORMAL, ewWaitUntilTerminated, Code) then
        RaiseException('Could not start the shared Sensor Service installer.')
      else if Code <> 0 then
        RaiseException('Shared service installation failed. Review the shared-service-install.log and migration receipt. The installer does not retry automatically.');
      if not Manager(ExpandConstant('{app}\setup\Manage-Install.ps1'), '-Mode SharedServiceStatus -TargetVersion {#SharedSensorVersion}', Code) or (Code <> 10) then
        RaiseException('Shared service did not pass its final check. Review the service state and migration receipt before retrying. ' + ManagerDetail);
    end;
    { Only retire exact former desktop files after successful service configuration. }
    if WizardIsComponentSelected('desktop') then
    begin
      if FileExists(ExpandConstant('{app}\EmojiPadRustTrayPreview.exe')) then
        if not DeleteFile(ExpandConstant('{app}\EmojiPadRustTrayPreview.exe')) then
          Log('Old tray executable could not be removed.');
      if FileExists(ExpandConstant('{app}\EmojiPadRustStudio.exe')) then
        if not DeleteFile(ExpandConstant('{app}\EmojiPadRustStudio.exe')) then
          Log('Old Studio executable could not be removed.');
      if FileExists(ExpandConstant('{commonstartup}\EmojiPad Rust Tray.lnk')) then
        if not DeleteFile(ExpandConstant('{commonstartup}\EmojiPad Rust Tray.lnk')) then
          Log('Old startup shortcut could not be removed.');
    end;
  end;
end;

function NeedRestart(): Boolean;
begin
  Result := PawnRestart;
end;

function InitializeUninstall(): Boolean;
var
  Code: Integer;
begin
  Result := Manager(ExpandConstant('{app}\setup\Manage-Install.ps1'), '-Mode UninstallPreflight', Code);
  if Result then Result := Code = 0;
  if not Result then
    SuppressibleMsgBox('Uninstall preflight refused.' + #13#10 + ManagerDetail, mbError, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Code: Integer;
begin
  if CurUninstallStep = usUninstall then
  begin
    if not Manager(ExpandConstant('{app}\setup\Manage-Install.ps1'), '-Mode Uninstall', Code) then
      RaiseException('Could not check app removal. Uninstall stopped.' + #13#10 + ManagerDetail)
    else if Code <> 0 then
      RaiseException('App removal check refused. Uninstall stopped.' + #13#10 + ManagerDetail);
  end;
end;
