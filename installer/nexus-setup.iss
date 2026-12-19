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

#define MyAppName "NEXUS Optimizer"
#define MyAppExeName "nexus-optimizer.exe"
#define MyAppURL "https://github.com/jakiszjeb/NEXUS-OPTIMIZER"

[Setup]
AppId={{6E1F4C2A-9B37-4D58-A0C4-3E2B7F91D5A8}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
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
LicenseFile=..\USER_AGREEMENT.md
ShowLanguageDialog=auto

[Languages]
Name: "polish"; MessagesFile: "compiler:Languages\Polish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
polish.Autostart=Uruchamiaj NEXUS razem z Windows (schowany obok zegara)
english.Autostart=Start NEXUS with Windows (hidden next to the clock)
polish.LaunchNow=Uruchom NEXUS Optimizer
english.LaunchNow=Launch NEXUS Optimizer

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "autostart"; Description: "{cm:Autostart}"; Flags: unchecked

[Files]
Source: "{#MyExe}"; DestDir: "{app}"; DestName: "{#MyAppExeName}"; Flags: ignoreversion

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

[UninstallDelete]
; previous-version backups left by the self-updater
Type: files; Name: "{app}\nexus-optimizer.previous-*.exe"
