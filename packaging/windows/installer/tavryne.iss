; Inno Setup script for Tavryne Code.
;
; Build from the repository root:
;   ISCC.exe packaging\windows\installer\tavryne.iss ^
;     /DAppVersion=1.3.1 ^
;     /DSourceDir=%CD% ^
;     /DOutputDir=%CD%\dist ^
;     /DIconFile=%CD%\packaging\windows\icon.ico
;
; The installer defaults to a per-user installation. Users can choose an
; all-users installation from the install-mode dialog. Settings live in the
; user's AppData directory and are never removed by the uninstaller.
;
; The optional "cli" task installs a dedicated tavrynecode.cmd launcher in
; {app}\bin and adds that directory to PATH. The whole application directory is
; not added to PATH.

#define AppName "Tavryne Code"
#define AppPublisher "Tavryne contributors"
#define AppURL "https://github.com/pjprogrammers/tavrynecode"

#ifndef AppVersion
  #define AppVersion "1.3.1"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\.."
#endif
#ifndef OutputDir
  #define OutputDir "..\..\..\dist"
#endif
#ifndef IconFile
  #define IconFile "..\icon.ico"
#endif

[Setup]
AppId={{1C9F0319-372A-4C89-B7BC-43EE2062872D}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}/issues
AppUpdatesURL={#AppURL}/releases
DefaultDirName={autopf}\Tavryne Code
DefaultGroupName=Tavryne Code
DisableProgramGroupPage=yes
LicenseFile={#SourceDir}\LICENSE
OutputDir={#OutputDir}
OutputBaseFilename=TavryneCode-Setup-{#AppVersion}-x64
SetupIconFile={#IconFile}
UninstallDisplayIcon={app}\tavryne.exe
UninstallDisplayName={#AppName} {#AppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
ChangesAssociations=yes
ChangesEnvironment=yes
CloseApplications=yes
RestartApplications=no
VersionInfoVersion={#AppVersion}.0
VersionInfoCompany={#AppPublisher}
VersionInfoDescription={#AppName} Setup
VersionInfoProductName={#AppName}
VersionInfoProductVersion={#AppVersion}

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "cli"; Description: "Install the tavrynecode and coderun command-line launchers and add them to PATH"; GroupDescription: "Integration:"; Flags: checkedonce
Name: "associate"; Description: "Show Tavryne Code in the ""Open with"" menu for source files"; GroupDescription: "Integration:"; Flags: checkedonce

[Files]
Source: "{#SourceDir}\target\release\tavryne.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\packaging\windows\tavrynecode.cmd"; DestDir: "{app}\bin"; Flags: ignoreversion; Tasks: cli
Source: "{#SourceDir}\packaging\coderun\install-coderun.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\packaging\coderun\install-coderun.cmd"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\packaging\coderun\release.env"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\themes\*"; DestDir: "{app}\themes"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#SourceDir}\assets\*"; DestDir: "{app}\assets"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Tavryne Code"; Filename: "{app}\tavryne.exe"; Comment: "A lightweight, native, Rust-first code editor"
Name: "{autodesktop}\Tavryne Code"; Filename: "{app}\tavryne.exe"; Tasks: desktopicon; Comment: "A lightweight, native, Rust-first code editor"

[Run]
Filename: "{app}\tavryne.exe"; Description: "{cm:LaunchProgram,Tavryne Code}"; Flags: nowait postinstall skipifsilent

[Registry]
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "{#AppName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\tavryne.exe,0"
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\tavryne.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".rs"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".c"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".h"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".cpp"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".cc"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".hpp"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".py"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".js"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".ts"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".tsx"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".jsx"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".html"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".css"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".json"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".toml"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".yaml"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".yml"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".md"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".sh"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".sql"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\tavryne.exe\SupportedTypes"; ValueType: string; ValueName: ".r"; ValueData: ""; Tasks: associate; Flags: uninsdeletevalue

[UninstallDelete]
Type: files; Name: "{app}\bin\coderun.ps1"
Type: files; Name: "{app}\bin\coderun.cmd"
Type: files; Name: "{localappdata}\TavryneCode\coderun.path"
Type: files; Name: "{commonappdata}\TavryneCode\coderun.path"
Type: dirifempty; Name: "{app}\bin"

[Code]
const
  EnvironmentKey = 'Environment';

function EnvironmentRoot(): Integer;
begin
  if IsAdminInstallMode then
    Result := HKEY_LOCAL_MACHINE
  else
    Result := HKEY_CURRENT_USER;
end;

function EnvironmentSubKey(): String;
begin
  if IsAdminInstallMode then
    Result := 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
  else
    Result := EnvironmentKey;
end;

procedure AddToPath();
var
  CurrentPath: String;
  BinDir: String;
begin
  BinDir := ExpandConstant('{app}\bin');
  if not RegQueryStringValue(EnvironmentRoot(), EnvironmentSubKey(), 'Path', CurrentPath) then
    CurrentPath := '';

  if Pos(';' + BinDir + ';', ';' + CurrentPath + ';') > 0 then
    Exit;

  if CurrentPath = '' then
    CurrentPath := BinDir
  else
    CurrentPath := CurrentPath + ';' + BinDir;

  RegWriteExpandStringValue(EnvironmentRoot(), EnvironmentSubKey(), 'Path', CurrentPath);
end;

procedure RemoveFromPath();
var
  CurrentPath: String;
  BinDir: String;
begin
  BinDir := ExpandConstant('{app}\bin');
  if not RegQueryStringValue(EnvironmentRoot(), EnvironmentSubKey(), 'Path', CurrentPath) then
    Exit;

  if Pos(';' + BinDir + ';', ';' + CurrentPath + ';') = 0 then
    Exit;

  CurrentPath := ';' + CurrentPath + ';';
  StringChangeEx(CurrentPath, ';' + BinDir + ';', ';', True);
  if Copy(CurrentPath, 1, 1) = ';' then
    Delete(CurrentPath, 1, 1);
  if (Length(CurrentPath) > 0) and (Copy(CurrentPath, Length(CurrentPath), 1) = ';') then
    Delete(CurrentPath, Length(CurrentPath), 1);

  RegWriteExpandStringValue(EnvironmentRoot(), EnvironmentSubKey(), 'Path', CurrentPath);
end;

procedure InstallCodeRun();
var
  Parameters: String;
  ResultCode: Integer;
begin
  { Silent installs skip the download; the editor retries on first launch. }
  if WizardSilent() then
    Exit;

  Parameters := '-NoProfile -ExecutionPolicy Bypass -File "' +
    ExpandConstant('{app}\install-coderun.ps1') + '" -Mode user -InstallDir "' +
    ExpandConstant('{app}\bin') + '" -BinDir "' +
    ExpandConstant('{app}\bin') + '" -NoPath -Quiet';
  if not Exec('powershell.exe', Parameters, '', SW_HIDE,
    ewWaitUntilTerminated, ResultCode) then
    Log('CodeRun installer could not be started');
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    if WizardIsTaskSelected('cli') then
      AddToPath();
    InstallCodeRun();
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemoveFromPath();
end;
