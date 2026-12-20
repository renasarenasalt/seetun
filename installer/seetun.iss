; Windows installer. Per user, no administrator rights, same folder as install.ps1,
; so the built-in updater and the script keep working on what it installs.
; Build:  iscc /DAppVersion=0.4.0 installer\seetun.iss   (from the repository root)
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6F3C2C1E-5B0A-4F0B-9B83-5E7C0E1D7A41}
AppName=Seetun
AppVersion={#AppVersion}
AppPublisher=renas
AppPublisherURL=https://github.com/renasarenasalt/seetun
DefaultDirName={localappdata}\Programs\Seetun
DefaultGroupName=Seetun
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\target\installer
OutputBaseFilename=seetun-setup
SetupIconFile=..\crates\seetun\assets\icon.ico
UninstallDisplayIcon={app}\seetun.exe
UninstallDisplayName=Seetun
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes

[Files]
Source: "..\target\release\seetun.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\seetun-live.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Seetun"; Filename: "{app}\seetun.exe"
Name: "{autodesktop}\Seetun"; Filename: "{app}\seetun.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Run]
Filename: "{app}\seetun.exe"; Description: "Start Seetun"; Flags: nowait postinstall skipifsilent

; Downloads and settings are kept when Seetun is removed.
