; Installazione per il solo utente corrente, senza privilegi di amministratore.
#define Version GetEnv("PROSPICIO_VERSION")

[Setup]
AppId={{6B0E3B1C-6A0B-4C64-9B7B-3C1B7D0F5E21}
AppName=Prospicio
AppVersion={#Version}
AppPublisher=Andrea17982
AppPublisherURL=https://github.com/Andrea17982/prospicio
DefaultDirName={localappdata}\Programs\Prospicio
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=Prospicio-Setup
SetupIconFile=..\assets\prospicio.ico
UninstallDisplayIcon={app}\prospicio.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\prospicio.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"
Source: "..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"
Source: "..\data\README.md"; DestDir: "{app}\data"
Source: "..\data\LICENSE-justdeleteme.txt"; DestDir: "{app}\data"

[Icons]
Name: "{autoprograms}\Prospicio"; Filename: "{app}\prospicio.exe"
Name: "{autodesktop}\Prospicio"; Filename: "{app}\prospicio.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\prospicio.exe"; Description: "{cm:LaunchProgram,Prospicio}"; Flags: nowait postinstall skipifsilent
