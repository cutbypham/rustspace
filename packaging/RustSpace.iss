#define MyAppName "RustSpace"
#ifndef MyAppVersion
  #define MyAppVersion "0.2.13"
#endif
#define MyAppPublisher "Cut By Pham"
#define MyAppURL "https://github.com/cutbypham/rustspace"

[Setup]
AppId={{C47908DB-FD58-4EBC-9F1F-9F3010AD0B8A}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
AppUpdatesURL={#MyAppURL}/releases/latest
DefaultDirName={localappdata}\Programs\RustSpace
DefaultGroupName=RustSpace
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64
CloseApplications=yes
RestartApplications=no
UninstallDisplayIcon={app}\rustspace.exe
SetupIconFile=..\assets\rustspace.ico
OutputDir=..\dist
OutputBaseFilename=RustSpace-Setup-v{#MyAppVersion}
VersionInfoCompany={#MyAppPublisher}
VersionInfoDescription=RustSpace Windows installer
VersionInfoProductName={#MyAppName}
VersionInfoProductVersion={#MyAppVersion}
WizardStyle=modern
SolidCompression=yes

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\rustspace.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\RustSpace"; Filename: "{app}\rustspace.exe"; AppUserModelID: "CutByPham.RustSpace"
Name: "{autodesktop}\RustSpace"; Filename: "{app}\rustspace.exe"; AppUserModelID: "CutByPham.RustSpace"; Tasks: desktopicon

[Run]
Filename: "{app}\rustspace.exe"; Description: "Launch RustSpace"; Flags: nowait postinstall skipifsilent
Filename: "{app}\rustspace.exe"; Parameters: "--background"; Flags: nowait skipifnotsilent
