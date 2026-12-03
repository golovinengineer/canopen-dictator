; SPDX-License-Identifier: MIT OR Apache-2.0
;
; Inno Setup script for the Windows installer. Needs the release build with
; dictatorw.exe next to dictator.exe (see .github/workflows/release.yml):
;
;   iscc /DAppVersion=<version> scripts\dictator.iss
;
; Output: target\windows\Dictator-<version>-windows-x64-setup.exe

[Setup]
AppId={{475661A7-CD6B-48B1-8F7D-D5AC1B6CEFC9}
AppName=Dictator
AppVersion={#AppVersion}
DefaultDirName={autopf}\Dictator
DisableProgramGroupPage=yes
; For the current user by default; the dialog offers all users.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
MinVersion=10.0
; x64compatible also takes Windows 11 on Arm, which runs x64 by emulation.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes
ChangesAssociations=yes
ChangesEnvironment=yes
SetupIconFile=..\assets\icon\dictator.ico
UninstallDisplayIcon={app}\dictatorw.exe
WizardStyle=modern
OutputDir=..\target\windows
OutputBaseFilename=Dictator-{#AppVersion}-windows-x64-setup

[Tasks]
Name: path; Description: "Add Dictator to PATH, for the dictator command in a terminal"
Name: cmake; Description: "Register the CMake package, for find_package(Dictator)"

[Files]
Source: "..\target\release\dictator.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\dictatorw.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE-*"; DestDir: "{app}"
Source: "..\crates\canopen-dictator-canfestival\COPYING"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\Dictator"; Filename: "{app}\dictatorw.exe"

[Registry]
Root: HKA; Subkey: "{code:EnvKey}"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Tasks: path; Check: NeedsAddPath
; .objdict is ours; PerceivedType keeps the preview pane and Open with Notepad.
Root: HKA; Subkey: "Software\Classes\.objdict"; ValueType: string; ValueName: ""; ValueData: "Dictator.Project"; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.objdict"; ValueType: string; ValueName: "PerceivedType"; ValueData: "text"; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\Dictator.Project"; ValueType: string; ValueName: ""; ValueData: "Dictator project"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Dictator.Project\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\dictatorw.exe,0"
Root: HKA; Subkey: "Software\Classes\Dictator.Project\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\dictatorw.exe"" ""%1"""
; The files Dictator imports only get it in Open With.
Root: HKA; Subkey: "Software\Classes\.od\OpenWithProgids"; ValueType: string; ValueName: "Dictator.Project"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.dcf\OpenWithProgids"; ValueType: string; ValueName: "Dictator.Project"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.xdd\OpenWithProgids"; ValueType: string; ValueName: "Dictator.Project"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.xdc\OpenWithProgids"; ValueType: string; ValueName: "Dictator.Project"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.eds\OpenWithProgids"; ValueType: string; ValueName: "Dictator.Project"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty

[Run]
; dictator cmake writes to the user's profile: for all users, it registers
; the package for the user who ran the installer, and the uninstaller removes
; it for the user who uninstalls.
Filename: "{app}\dictator.exe"; Parameters: "cmake install"; Flags: runhidden runasoriginaluser; Tasks: cmake

[UninstallRun]
Filename: "{app}\dictator.exe"; Parameters: "cmake uninstall"; Flags: runhidden; Tasks: cmake; RunOnceId: "cmake"

[Code]
// The key holding Path: the user's, or for all users the system's.
function EnvKey(Param: string): string;
begin
  if IsAdminInstallMode then
    Result := 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
  else
    Result := 'Environment';
end;

function NeedsAddPath: Boolean;
var
  Path: string;
begin
  Result := not RegQueryStringValue(HKA, EnvKey(''), 'Path', Path) or
    (Pos(';' + Uppercase(ExpandConstant('{app}')) + ';', ';' + Uppercase(Path) + ';') = 0);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Path: string;
begin
  if (CurUninstallStep = usUninstall) and RegQueryStringValue(HKA, EnvKey(''), 'Path', Path) then
  begin
    Path := ';' + Path + ';';
    if StringChangeEx(Path, ';' + ExpandConstant('{app}') + ';', ';', True) > 0 then
      RegWriteExpandStringValue(HKA, EnvKey(''), 'Path', Copy(Path, 2, Length(Path) - 2));
  end;
end;
