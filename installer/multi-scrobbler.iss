; Inno Setup script for Multi-Scrobbler on Windows 11 (x64), per-user install.
;
; Requires Node.js 24+ installed on the PC. Bundles the built frontend assets,
; backend source, Windows x64 production node_modules, and ms-launcher.exe
; (with a system tray icon to open the portal or stop the server).
;
; Everything lives under %LOCALAPPDATA%\Programs\multi-scrobbler (no admin rights).
; Data, config (.env, config.json), database, and logs live in {app}\data.
;
; Silent install:
;   Multi-Scrobbler-Setup-0.21.7-x64.exe /VERYSILENT /PORT=9078

#ifndef AppVersion
  #define AppVersion "0.21.7"
#endif
#ifndef DistDir
  #define DistDir "..\dist-win"
#endif
#define DefaultPort "9078"

[Setup]
AppId={{6D2B8E14-9F4A-4C7A-B1C3-8A5D2E7F4B10}
AppName=Multi-Scrobbler
AppVersion={#AppVersion}
AppVerName=Multi-Scrobbler {#AppVersion}
AppPublisher=FoxxMD (community Windows installer)
AppPublisherURL=https://github.com/FoxxMD/multi-scrobbler
AppSupportURL=https://docs.multi-scrobbler.app
; With PrivilegesRequired=lowest, {autopf} is %LOCALAPPDATA%\Programs.
DefaultDirName={autopf}\multi-scrobbler
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
Compression=lzma2/fast
SolidCompression=yes
WizardStyle=modern
OutputDir=..\dist-installer
OutputBaseFilename=Multi-Scrobbler-Setup-{#AppVersion}-x64
UninstallDisplayName=Multi-Scrobbler
UninstallDisplayIcon={app}\ms.ico
VersionInfoVersion={#AppVersion}.0
SetupLogging=yes

[Tasks]
Name: "autostart"; Description: "Start Multi-Scrobbler automatically when I sign in to Windows"
Name: "desktopicon"; Description: "Create a &desktop shortcut that opens Multi-Scrobbler"; Flags: unchecked

[Files]
Source: "{#DistDir}\app\*"; DestDir: "{app}\app"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "stage\ms-launcher.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\favicon.ico"; DestDir: "{app}"; DestName: "ms.ico"; Flags: ignoreversion
Source: "scripts\configure.ps1"; DestDir: "{app}\scripts"; Flags: ignoreversion
Source: "scripts\stop-ms.ps1"; DestDir: "{app}\scripts"; Flags: ignoreversion
Source: "scripts\test-port.ps1"; DestDir: "{tmp}"; Flags: dontcopy

[Icons]
Name: "{autoprograms}\Multi-Scrobbler"; Filename: "{app}\ms-launcher.exe"; IconFilename: "{app}\ms.ico"
Name: "{autodesktop}\Multi-Scrobbler"; Filename: "{app}\ms-launcher.exe"; IconFilename: "{app}\ms.ico"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Multi-Scrobbler"; ValueType: string; ValueName: "Port"; ValueData: "{code:GetPort}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Multi-Scrobbler"; ValueData: """{app}\ms-launcher.exe"" --background"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\ms-launcher.exe"; Description: "Open Multi-Scrobbler"; Flags: postinstall nowait skipifsilent

[UninstallRun]
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File ""{app}\scripts\stop-ms.ps1"" -InstallDir ""{app}"""; RunOnceId: "StopMultiScrobbler"; Flags: runhidden waituntilterminated

[UninstallDelete]
Type: filesandordirs; Name: "{app}\app"
Type: filesandordirs; Name: "{app}\scripts"
Type: files; Name: "{app}\ms-launcher.exe"
Type: files; Name: "{app}\ms.ico"

[Code]
var
  PortPage: TWizardPage;
  PortEdit: TNewEdit;

function PowerShellExe: String;
begin
  Result := ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe');
end;

function RunHidden(const FileName, Params: String): Integer;
var
  Code: Integer;
begin
  if not Exec(FileName, Params, '', SW_HIDE, ewWaitUntilTerminated, Code) then
    Code := -1;
  Log(Format('Run: %s %s -> %d', [FileName, Params, Code]));
  Result := Code;
end;

function RunScript(const ScriptPath, Args: String): Integer;
begin
  Result := RunHidden(PowerShellExe,
    '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "' + ScriptPath + '" ' + Args);
end;

function DataDir: String;
begin
  Result := ExpandConstant('{app}\data');
end;

function PreviousPort: String;
var
  S: String;
begin
  if RegQueryStringValue(HKCU, 'Software\Multi-Scrobbler', 'Port', S) and (S <> '') then
    Result := S
  else
    Result := '{#DefaultPort}';
end;

function CurrentPort: Integer;
begin
  Result := StrToIntDef(Trim(PortEdit.Text), -1);
end;

function GetPort(Param: String): String;
begin
  Result := IntToStr(CurrentPort);
end;

procedure InitializeWizard;
var
  PortLabel, PortHint: TNewStaticText;
begin
  PortPage := CreateCustomPage(wpSelectDir, 'Portal settings',
    'Choose the port for the Multi-Scrobbler web dashboard.');

  PortLabel := TNewStaticText.Create(PortPage);
  PortLabel.Parent := PortPage.Surface;
  PortLabel.Caption := 'Port number:';
  PortLabel.Left := 0;
  PortLabel.Top := 0;

  PortEdit := TNewEdit.Create(PortPage);
  PortEdit.Parent := PortPage.Surface;
  PortEdit.Left := 0;
  PortEdit.Top := PortLabel.Top + PortLabel.Height + ScaleY(4);
  PortEdit.Width := ScaleX(80);
  PortEdit.Text := ExpandConstant('{param:PORT|' + PreviousPort + '}');

  PortHint := TNewStaticText.Create(PortPage);
  PortHint.Parent := PortPage.Surface;
  PortHint.AutoSize := False;
  PortHint.WordWrap := True;
  PortHint.Left := 0;
  PortHint.Top := PortEdit.Top + PortEdit.Height + ScaleY(8);
  PortHint.Width := PortPage.SurfaceWidth;
  PortHint.Height := ScaleY(96);
  PortHint.Caption := 'Multi-Scrobbler defaults to 9078. Setup checks that Windows lets it listen ' +
    'on the port before installing.' + #13#10 + #13#10 +
    'Requires Node.js 24+ (from https://nodejs.org/). Open the dashboard at ' +
    'http://127.0.0.1:<port>/ once installed. Everything (including your config and logs) is ' +
    'stored inside the install folder.';
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Port: Integer;
  StopScript: String;
begin
  Result := '';
  Port := CurrentPort;
  if (Port < 1024) or (Port > 65535) then
  begin
    Result := 'The port must be a number between 1024 and 65535. Go back and change it.';
    Exit;
  end;

  StopScript := ExpandConstant('{app}\scripts\stop-ms.ps1');
  if FileExists(StopScript) then
    RunScript(StopScript, '-InstallDir "' + ExpandConstant('{app}') + '"');

  ExtractTemporaryFile('test-port.ps1');
  if RunScript(ExpandConstant('{tmp}\test-port.ps1'),
       '-Port ' + IntToStr(Port) + ' -BindAddress 127.0.0.1') <> 0 then
  begin
    Result := Format('Windows will not let Multi-Scrobbler listen on port %d. It is either in use ' +
      'by another program or reserved by Windows. Go back and choose a different port (for example 9079).', [Port]);
  end;
end;

function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo,
  MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
begin
  Result := MemoDirInfo + NewLine + NewLine +
    'Dashboard:' + NewLine +
    Space + 'http://127.0.0.1:' + IntToStr(CurrentPort) + '/' + NewLine + NewLine +
    'Data folder:' + NewLine +
    Space + DataDir;
  if MemoTasksInfo <> '' then
    Result := Result + NewLine + NewLine + MemoTasksInfo;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  AppDir: String;
  Code: Integer;
begin
  if CurStep <> ssPostInstall then
    Exit;

  AppDir := ExpandConstant('{app}');

  if RunScript(AppDir + '\scripts\configure.ps1',
       '-Port ' + IntToStr(CurrentPort) + ' -DataDir "' + DataDir + '"') <> 0 then
  begin
    SuppressibleMsgBox('Setup could not write the Multi-Scrobbler configuration in ' + DataDir +
      '. Multi-Scrobbler was not started.', mbError, MB_OK, IDOK);
    Exit;
  end;

  if not WizardIsTaskSelected('autostart') then
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Multi-Scrobbler');

  // For silent installs, launch Multi-Scrobbler detached without blocking setup exit.
  // Interactive installs launch via the Finish-page [Run] checkbox ("Open Multi-Scrobbler").
  if WizardSilent then
    Exec(AppDir + '\ms-launcher.exe', '--background --quiet', '', SW_HIDE, ewNoWait, Code);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    if DirExists(DataDir) and (not UninstallSilent) then
    begin
      if MsgBox('Also delete your Multi-Scrobbler data (config, database, cache and logs) in ' +
           DataDir + '?' + #13#10 + #13#10 +
           'Choose No to keep it for a future reinstall.',
           mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        DelTree(DataDir, True, True, True);
        RemoveDir(ExpandConstant('{app}'));
      end;
    end;
  end;
end;
