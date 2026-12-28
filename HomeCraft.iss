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
RestartApplications=no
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

[Run]
Filename: "{app}\HomeCraft.exe"; Description: "{cm:LaunchProgram,HomeCraft}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\HomeCraft.exe"; Flags: nowait postinstall skipifnotsilent; Check: ShouldRelaunch

[Code]
const
  SYNCHRONIZE = $00100000;

function OpenProcess(dwDesiredAccess: DWORD; bInheritHandle: BOOL; dwProcessId: DWORD): THandle;
  external 'OpenProcess@kernel32.dll stdcall';
function WaitForSingleObject(hHandle: THandle; dwMilliseconds: DWORD): DWORD;
  external 'WaitForSingleObject@kernel32.dll stdcall';
function CloseHandle(hObject: THandle): BOOL;
  external 'CloseHandle@kernel32.dll stdcall';

function ShouldRelaunch: Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|0}') = '1';
end;

function InitializeSetup: Boolean;
var
  Pid: Int64;
  Handle: THandle;
begin
  Pid := StrToInt64Def(ExpandConstant('{param:WAITPID|0}'), 0);
  if (Pid > 0) and (Pid <= $FFFFFFFF) then begin
    Handle := OpenProcess(SYNCHRONIZE, False, Pid);
    if Handle <> 0 then begin
      WaitForSingleObject(Handle, 30000);
      CloseHandle(Handle);
      Sleep(150);
    end;
  end;
  Result := True;
end;
