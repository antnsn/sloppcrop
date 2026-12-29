; Makes dist\SloppCrop-<version>-windows-setup.exe. Run packaging\windows.ps1 rather than this directly.
#ifndef Version
  #error Run packaging\windows.ps1
#endif

[Setup]
; Never change AppId: it is how a new version finds the old one.
AppId={{6E0B7C1D-52C4-4F0B-9B7E-51C0C409A7D2}
AppName=SloppCrop
AppVersion={#Version}
AppVerName=SloppCrop {#Version}
VersionInfoVersion={#Version}
; For the person signed in only, so no administrator password is needed.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\SloppCrop
DisableProgramGroupPage=yes
DisableDirPage=auto
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
SetupIconFile=..\icon.ico
UninstallDisplayIcon={app}\sloppcrop.exe
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=no
OutputDir=..\dist
OutputBaseFilename=SloppCrop-{#Version}-windows-setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "no"; MessagesFile: "compiler:Languages\Norwegian.isl"

[CustomMessages]
en.StartAtSignIn=Start SloppCrop when I sign in
no.StartAtSignIn=Start SloppCrop når jeg logger på
en.StillRunning=SloppCrop is still running, perhaps with pictures you haven't saved. Close it and try again.
no.StillRunning=SloppCrop kjører fortsatt, kanskje med bilder du ikke har lagret. Lukk den og prøv igjen.

[Tasks]
Name: "startup"; Description: "{cm:StartAtSignIn}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\sloppcrop.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\SloppCrop"; Filename: "{app}\sloppcrop.exe"
Name: "{autodesktop}\SloppCrop"; Filename: "{app}\sloppcrop.exe"; Tasks: desktopicon

[Registry]
; The same value as the switch in the app's Preferences writes, so either can turn it off.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "SloppCrop"; ValueData: """{app}\sloppcrop.exe"" --minimized"; Tasks: startup
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "SloppCrop"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\sloppcrop.exe"; Description: "{cm:LaunchProgram,SloppCrop}"; Flags: nowait postinstall skipifsilent
; After an update from inside the app.
Filename: "{app}\sloppcrop.exe"; Flags: nowait; Check: Relaunch

[Code]
const Running = 'Local\SloppCropRunning';

function Relaunch(): Boolean;
begin
  Result := ExpandConstant('{param:relaunch|0}') = '1';
end;

{ Asks the running copy to close. False if it is still there after a few seconds. }
function Closed(): Boolean;
var
  Code, I: Integer;
begin
  if CheckForMutexes(Running) and FileExists(ExpandConstant('{app}\sloppcrop.exe')) then
    Exec(ExpandConstant('{app}\sloppcrop.exe'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  for I := 1 to 25 do
    if CheckForMutexes(Running) then Sleep(200);
  Result := not CheckForMutexes(Running);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if not Closed() then Result := CustomMessage('StillRunning');
end;

function InitializeUninstall(): Boolean;
begin
  Result := Closed();
  if not Result then
    SuppressibleMsgBox(CustomMessage('StillRunning'), mbError, MB_OK, IDOK);
end;
