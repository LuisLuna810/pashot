; Instalador de pashot para Windows (Inno Setup 6). Lo compila GitHub Actions:
;   set PASHOT_VERSION=0.1.0 && iscc installer\windows\pashot.iss
#define AppVersion GetEnv("PASHOT_VERSION")
#if AppVersion == ""
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6A3F8C2E-4B1D-4E7A-9C55-2F0B7D1E8A41}
AppName=pashot
AppVersion={#AppVersion}
AppPublisher=LuisLuna810
AppPublisherURL=https://github.com/LuisLuna810/pashot
DefaultDirName={localappdata}\Programs\pashot
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\..\dist
OutputBaseFilename=pashot-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\pashot.exe
UninstallDisplayName=pashot
CloseApplications=force

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "autostart"; Description: "Iniciar pashot al encender el equipo"

[Files]
Source: "..\..\target\release\pashot.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\pashot"; Filename: "{app}\pashot.exe"
Name: "{userprograms}\pashot — Capturar"; Filename: "{app}\pashot.exe"; Parameters: "capture"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Pashot"; ValueData: """{app}\pashot.exe"""; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\pashot.exe"; Description: "Iniciar pashot ahora"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/IM pashot.exe /F"; Flags: runhidden; RunOnceId: "StopPashot"
