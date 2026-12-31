; WinDown Windows Installer Script (Inno Setup 6)
; Builds a native Windows setup wizard that installs WinDown, registers it in
; Windows Installed Apps / Add or Remove Programs, adds Start Menu & Desktop
; shortcuts, registers Markdown file associations, and optionally adds `windown` to PATH.

#define MyAppName "WinDown"
#ifndef MyAppVersion
  #define MyAppVersion "1.0.1"
#endif
#define MyAppPublisher "Gourango Sutradhar"
#define MyAppURL "https://github.com/gsrajeni/windown"
#define MyAppExeName "WinDown.exe"
#define MyAppAssocExt ".md"
#define MyAppAssocKey "WinDown.Markdown"

[Setup]
AppId={{7F4A2D19-8E3B-4C5A-9D16-2B8E5C4A1F90}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
AppUpdatesURL={#MyAppURL}/releases
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
LicenseFile=..\..\LICENSE
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\..\dist
OutputBaseFilename=WinDown-{#MyAppVersion}-x64-Setup
SetupIconFile=windown.ico
UninstallDisplayName={#MyAppName}
UninstallDisplayIcon={app}\{#MyAppExeName},0
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=yes
ChangesEnvironment=yes
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "associate_md"; Description: "Register WinDown for Markdown files (.md, .markdown, .mdown, .mkd)"; GroupDescription: "File Associations:"
Name: "addtopath"; Description: "Add WinDown to PATH (enables `windown` command in Terminal)"; GroupDescription: "Command-Line Integration:"

[Files]
Source: "..\..\target\release\windown.exe"; DestDir: "{app}"; DestName: "{#MyAppExeName}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Comment: "Fast Pure-Rust Markdown Editor"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon; Comment: "Fast Pure-Rust Markdown Editor"

[Registry]
; Register Application Paths so Windows Run / ShellExecute / Open With can locate WinDown.exe
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#MyAppExeName}"; ValueType: string; ValueName: ""; ValueData: "{app}\{#MyAppExeName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#MyAppExeName}"; ValueType: string; ValueName: "Path"; ValueData: "{app}"

; Register WinDown Capabilities & Default Apps entry
Root: HKA; Subkey: "Software\WinDown\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#MyAppName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\WinDown\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Fast, lightweight pure-Rust Markdown editor ported from MacDown."
Root: HKA; Subkey: "Software\WinDown\Capabilities\FileAssociations"; ValueType: string; ValueName: ".md"; ValueData: "{#MyAppAssocKey}"
Root: HKA; Subkey: "Software\WinDown\Capabilities\FileAssociations"; ValueType: string; ValueName: ".markdown"; ValueData: "{#MyAppAssocKey}"
Root: HKA; Subkey: "Software\WinDown\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mdown"; ValueData: "{#MyAppAssocKey}"
Root: HKA; Subkey: "Software\WinDown\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mkd"; ValueData: "{#MyAppAssocKey}"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#MyAppName}"; ValueData: "Software\WinDown\Capabilities"; Flags: uninsdeletevalue

; Register ProgID and OpenWithProgids for Markdown files
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocKey}"; ValueType: string; ValueName: ""; ValueData: "Markdown Document"; Flags: uninsdeletekey; Tasks: associate_md
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocKey}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#MyAppExeName},0"; Tasks: associate_md
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocKey}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: associate_md
Root: HKA; Subkey: "Software\Classes\.md\OpenWithProgids"; ValueType: string; ValueName: "{#MyAppAssocKey}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associate_md
Root: HKA; Subkey: "Software\Classes\.markdown\OpenWithProgids"; ValueType: string; ValueName: "{#MyAppAssocKey}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associate_md
Root: HKA; Subkey: "Software\Classes\.mdown\OpenWithProgids"; ValueType: string; ValueName: "{#MyAppAssocKey}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associate_md
Root: HKA; Subkey: "Software\Classes\.mkd\OpenWithProgids"; ValueType: string; ValueName: "{#MyAppAssocKey}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associate_md

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[Code]
const
  EnvKeyUser = 'Environment';
  EnvKeySystem = 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment';

function GetEnvRootKey: Integer;
begin
  if IsAdminInstallMode then
    Result := HKEY_LOCAL_MACHINE
  else
    Result := HKEY_CURRENT_USER;
end;

function GetEnvSubKey: string;
begin
  if IsAdminInstallMode then
    Result := EnvKeySystem
  else
    Result := EnvKeyUser;
end;

procedure AddDirToPath(DirToAdd: string);
var
  Paths: string;
begin
  if not RegQueryStringValue(GetEnvRootKey, GetEnvSubKey, 'Path', Paths) then
    Paths := '';

  if Pos(';' + Uppercase(DirToAdd) + ';', ';' + Uppercase(Paths) + ';') > 0 then
    exit;

  if (Length(Paths) > 0) and (Paths[Length(Paths)] <> ';') then
    Paths := Paths + ';';
  Paths := Paths + DirToAdd;

  RegWriteExpandStringValue(GetEnvRootKey, GetEnvSubKey, 'Path', Paths);
end;

procedure RemoveDirFromPath(DirToRemove: string);
var
  Paths, UpperPaths, UpperDir: string;
  P: Integer;
begin
  if not RegQueryStringValue(GetEnvRootKey, GetEnvSubKey, 'Path', Paths) then
    exit;

  UpperPaths := ';' + Uppercase(Paths) + ';';
  UpperDir := ';' + Uppercase(DirToRemove) + ';';
  P := Pos(UpperDir, UpperPaths);
  if P = 0 then
    exit;

  Delete(Paths, P, Length(DirToRemove) + 1);
  if (Length(Paths) > 0) and (Paths[Length(Paths)] = ';') then
    Delete(Paths, Length(Paths), 1);
  if (Length(Paths) > 0) and (Paths[1] = ';') then
    Delete(Paths, 1, 1);

  RegWriteExpandStringValue(GetEnvRootKey, GetEnvSubKey, 'Path', Paths);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('addtopath') then
    AddDirToPath(ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemoveDirFromPath(ExpandConstant('{app}'));
end;
