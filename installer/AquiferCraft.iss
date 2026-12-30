; AquiferCraft Windows Installer Script (Inno Setup 6+)
; Build via: ISCC.exe /DMyAppVersion=0.2.0 installer\AquiferCraft.iss
; Or run:    powershell -ExecutionPolicy Bypass -File scripts\build_windows_installer.ps1

#ifndef MyAppVersion
  #define MyAppVersion "0.2.0"
#endif
#define MyAppName "AquiferCraft"
#define MyAppPublisher "AquiferCraft Contributors"
#define MyAppExeName "aquifer-craft.exe"
#define MyAppCliName "aquifer-craft-cli.exe"
#define MyAssocExt ".aqc"
#define MyAssocKey "AquiferCraft.Project"
#define MyAssocName "AquiferCraft Hydrogeology Project"

[Setup]
AppId={{8E4C7A2B-1F53-4B94-9D0A-5A3C8B2F0200}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
LicenseFile=..\LICENSE-MIT
OutputDir=..\dist
OutputBaseFilename=AquiferCraft-v{#MyAppVersion}-windows-x86_64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ChangesAssociations=yes
ChangesEnvironment=yes

[Languages]
Name: "chinesesimplified"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "assoc_aqc"; Description: "Associate .aqc project files with {#MyAppName} / 关联 .aqc 工程文件双击打开"; GroupDescription: "File Associations / 文件关联"
Name: "add_path"; Description: "Add {#MyAppName} CLI directory to user PATH / 将命令行工具加入用户 PATH"; GroupDescription: "CLI Integration / 命令行集成"; Flags: unchecked

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\{#MyAppCliName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\docs\USER_MANUAL.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\tests\fixtures\*"; DestDir: "{app}\examples"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\scripts\register_aqc_association.ps1"; DestDir: "{app}\scripts"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\AquiferCraft User Manual"; Filename: "{app}\docs\USER_MANUAL.md"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
; Per-user HKCU .aqc association (works without admin rights; uses HKLM when installed per-machine)
Root: HKA; Subkey: "Software\Classes\{#MyAssocExt}"; ValueType: string; ValueName: ""; ValueData: "{#MyAssocKey}"; Flags: uninsdeletevalue; Tasks: assoc_aqc
Root: HKA; Subkey: "Software\Classes\{#MyAssocKey}"; ValueType: string; ValueName: ""; ValueData: "{#MyAssocName}"; Flags: uninsdeletekey; Tasks: assoc_aqc
Root: HKA; Subkey: "Software\Classes\{#MyAssocKey}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"",0"; Tasks: assoc_aqc
Root: HKA; Subkey: "Software\Classes\{#MyAssocKey}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: assoc_aqc

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurStepChanged(CurStep: TSetupStep);
var
  OrigPath: string;
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('add_path') then
  begin
    if RegQueryStringValue(HKCU, 'Environment', 'Path', OrigPath) then
    begin
      if Pos(Lowercase(ExpandConstant('{app}')), Lowercase(OrigPath)) = 0 then
      begin
        if (Length(OrigPath) > 0) and (OrigPath[Length(OrigPath)] <> ';') then
          OrigPath := OrigPath + ';';
        RegWriteExpandStringValue(HKCU, 'Environment', 'Path', OrigPath + ExpandConstant('{app}'));
      end;
    end
    else
      RegWriteExpandStringValue(HKCU, 'Environment', 'Path', ExpandConstant('{app}'));
  end;
end;
