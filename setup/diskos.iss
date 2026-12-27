; Makes the installer for Windows with Inno Setup 6:
;   iscc /DVersion=0.1.0 setup\diskos.iss
; It installs for one user, so Windows asks for no administrator.

#ifndef Version
  #error Give the version with /DVersion=
#endif

[Setup]
AppId={{A548717A-5AE2-45DD-BF42-2C0DF9FD254B}
AppName=Diskos
AppVersion={#Version}
AppPublisher=Kayera
AppPublisherURL=https://github.com/kayerajava/Diskos
VersionInfoVersion={#Version}
DefaultDirName={autopf}\Diskos
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
SetupIconFile=..\assets\diskos.ico
UninstallDisplayIcon={app}\Diskos.exe
UninstallDisplayName=Diskos
WizardStyle=modern
Compression=lzma2/ultra64
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
OutputDir=..\target\setup
OutputBaseFilename=Diskos-{#Version}-setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"

[Tasks]
Name: "desktop"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\diskos.exe"; DestDir: "{app}"; DestName: "Diskos.exe"; Flags: ignoreversion
Source: "..\target\release\diskos-scan.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\assets\fonts\OFL.txt"; DestDir: "{app}"; DestName: "Inter-OFL.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Diskos"; Filename: "{app}\Diskos.exe"
Name: "{autodesktop}\Diskos"; Filename: "{app}\Diskos.exe"; Tasks: desktop

[Run]
Filename: "{app}\Diskos.exe"; Description: "{cm:LaunchProgram,Diskos}"; Flags: nowait postinstall skipifsilent
