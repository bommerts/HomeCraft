#define AppVersion GetStringFileInfo(SourcePath + "HomeCraft.exe", "ProductVersion")

[Setup]
AppId=bommerts.HomeCraft
AppName=HomeCraft
AppVersion={#AppVersion}
AppPublisher=bommerts
AppPublisherURL=https://github.com/bommerts/HomeCraft
AppUpdatesURL=https://github.com/bommerts/HomeCraft/releases
DefaultDirName={localappdata}\Programs\HomeCraft
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableProgramGroupPage=yes
SetupIconFile=native\HomeCraft.ico
UninstallDisplayIcon={app}\HomeCraft.exe
VersionInfoVersion={#AppVersion}.0
VersionInfoProductName=HomeCraft
OutputDir=release
OutputBaseFilename=HomeCraft-{#AppVersion}-win-x64-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "HomeCraft.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\HomeCraft"; Filename: "{app}\HomeCraft.exe"
Name: "{userdesktop}\HomeCraft"; Filename: "{app}\HomeCraft.exe"; Tasks: desktopicon
