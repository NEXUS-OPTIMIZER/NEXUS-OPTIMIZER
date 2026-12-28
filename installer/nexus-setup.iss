; NEXUS Optimizer — Windows installer (Inno Setup 6).
; Built by GitHub Actions:  ISCC /DMyAppVersion=<version> /DMyExe=<path to nexus-optimizer.exe> installer\nexus-setup.iss
; Installs per user into %LOCALAPPDATA%\Programs\NEXUS Optimizer (no admin rights) — the same place the
; in-app installer and the self-updater use, so updates replace this copy in place.

#ifndef MyAppVersion
  #define MyAppVersion "0.0.0"
#endif
#ifndef MyExe
  #define MyExe "..\target\release\nexus-optimizer.exe"
#endif

#ifndef MySensors
  #define MySensors "..\target\release\nexus-sensors.exe"
#endif

#define MyAppName "NEXUS Optimizer"
#define MyAppExeName "nexus-optimizer.exe"
#define MyAppURL "https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER"

[Setup]
AppId={{6E1F4C2A-9B37-4D58-A0C4-3E2B7F91D5A8}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion} Release
AppPublisher=NEXUS
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
AppUpdatesURL={#MyAppURL}/releases
VersionInfoVersion={#MyAppVersion}
VersionInfoDescription={#MyAppName} Setup
DefaultDirName={localappdata}\Programs\{#MyAppName}
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\dist
OutputBaseFilename=NEXUS-Optimizer-Setup
SetupIconFile=..\assets\nexus.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=force
RestartApplications=no
; the language picked here is also the language of the program (see [Code])
ShowLanguageDialog=yes

[Languages]
Name: "polish"; MessagesFile: "compiler:Languages\Polish.isl"; LicenseFile: "..\USER_AGREEMENT.md"
Name: "english"; MessagesFile: "compiler:Default.isl"; LicenseFile: "..\USER_AGREEMENT.en.md"
Name: "german"; MessagesFile: "compiler:Languages\German.isl"; LicenseFile: "..\USER_AGREEMENT.en.md"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"; LicenseFile: "..\USER_AGREEMENT.en.md"

[CustomMessages]
polish.Autostart=Uruchamiaj NEXUS razem z Windows (schowany obok zegara)
english.Autostart=Start NEXUS with Windows (hidden next to the clock)
german.Autostart=NEXUS mit Windows starten (versteckt neben der Uhr)
spanish.Autostart=Iniciar NEXUS con Windows (oculto junto al reloj)
polish.LaunchNow=Uruchom NEXUS Optimizer
english.LaunchNow=Launch NEXUS Optimizer
german.LaunchNow=NEXUS Optimizer starten
spanish.LaunchNow=Iniciar NEXUS Optimizer
polish.LangCode=pl
english.LangCode=en
german.LangCode=de
spanish.LangCode=es

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "autostart"; Description: "{cm:Autostart}"; Flags: unchecked

[Files]
Source: "{#MyExe}"; DestDir: "{app}"; DestName: "{#MyAppExeName}"; Flags: ignoreversion
Source: "{#MySensors}"; DestDir: "{app}"; DestName: "nexus-sensors.exe"; Flags: ignoreversion
Source: "..\sensors\lib\LICENSE"; DestDir: "{app}"; DestName: "LibreHardwareMonitor-LICENSE.txt"; Flags: ignoreversion
Source: "..\sensors\lib\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
; start with Windows (same value the app's own setting uses) — and always removed on uninstall
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#MyAppName}"; ValueData: """{app}\{#MyAppExeName}"" --tray"; Tasks: autostart
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "{#MyAppName}"; Flags: uninsdeletevalue dontcreatekey

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchNow}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/IM {#MyAppExeName} /F"; Flags: runhidden; RunOnceId: "StopNexus"
; card settings after a start of Windows: asks for an administrator only when they were turned on
Filename: "{app}\{#MyAppExeName}"; Parameters: "--forget-card"; RunOnceId: "ForgetCard"

[UninstallDelete]
; previous-version backups left by the self-updater
Type: files; Name: "{app}\nexus-optimizer.previous-*.exe"

[Code]
{ The program reads its language from this file. A silent install asks nothing, so it keeps the language already set. }
procedure CurStepChanged(CurStep: TSetupStep);
var
  Dir, FileName: String;
  Code: AnsiString;
begin
  if CurStep <> ssPostInstall then Exit;
  Dir := ExpandConstant('{userappdata}\NEXUS-OPTIMIZER');
  FileName := Dir + '\language.txt';
  if WizardSilent and FileExists(FileName) then Exit;
  if ForceDirectories(Dir) then
  begin
    Code := ExpandConstant('{cm:LangCode}');
    SaveStringToFile(FileName, Code, False);
  end;
end;
