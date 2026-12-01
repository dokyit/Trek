; Trek Inno Setup Installer Script
; Defaults to user folder: {localappdata}\Programs\Trek (no admin privileges needed)

#ifndef AppVersion
#define AppVersion "0.4.5"
#endif

#ifndef BinDir
#define BinDir "..\target\release"
#endif

[Setup]
AppName=Trek
AppVersion={#AppVersion}
AppPublisher=Trek
DefaultDirName={localappdata}\Programs\Trek
DefaultGroupName=Trek
DisableProgramGroupPage=yes
OutputBaseFilename=Trek-Setup-x86_64
Compression=lzma
SolidCompression=yes
PrivilegesRequired=lowest
OutputDir=..\target\installer
SetupIconFile=..\assets\brand\trek.ico
UninstallDisplayIcon={app}\trek.exe

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#BinDir}\trek.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\trek-mcp.exe"; DestDir: "{app}"; Flags: ignoreversion
; If trek-update exists
Source: "{#BinDir}\trek-update.exe"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "Uninstall-Trek.ps1"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
; The licence and the third-party notices, beside the program (Apache-2.0 and the fonts' and icons' licences ask for it)
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\NOTICE"; DestDir: "{app}"; DestName: "NOTICE.txt"; Flags: ignoreversion

[Icons]
Name: "{group}\Trek"; Filename: "{app}\trek.exe"
Name: "{autodesktop}\Trek"; Filename: "{app}\trek.exe"; Tasks: desktopicon

[Code]
const
  // The keys Trek writes for itself at launch, in the user's classes (crates/trek-app/src/winsys.rs).
  TrekProtocolKey = 'Software\Classes\trek';
  TrekIdentityKey = 'Software\Classes\AppUserModelId\dev.trek.Trek';

var
  FinishPage: TWizardPage;
  Option1Radio, Option2Radio, Option3Radio: TRadioButton;

// Remove the trek:// link protocol while it still opens this install's trek.exe (another Trek the
// user runs may have taken the links since, and keeps them), and the identity (AppUserModelID)
// Trek's notifications show under. Only these keys, and only the current user's.
procedure RemoveTrekKeys;
var
  Command, Exe: String;
begin
  Exe := Lowercase(ExpandConstant('{app}\trek.exe'));
  // The command is `"C:\...\trek.exe" --link "%1"`.
  if RegQueryStringValue(HKEY_CURRENT_USER, TrekProtocolKey + '\shell\open\command', '', Command) and
     (Pos('"' + Exe + '"', Lowercase(Command)) > 0) then
    RegDeleteKeyIncludingSubkeys(HKEY_CURRENT_USER, TrekProtocolKey);
  RegDeleteKeyIncludingSubkeys(HKEY_CURRENT_USER, TrekIdentityKey);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    RemoveTrekKeys;
end;

procedure InitializeWizard;
begin
  FinishPage := CreateCustomPage(wpInstalling, 'Trek is Ready!', 'Installation completed successfully. Please choose how to finish:');
  
  Option1Radio := TRadioButton.Create(WizardForm);
  Option1Radio.Parent := FinishPage.Surface;
  Option1Radio.Caption := 'Finish and open up Trek';
  Option1Radio.Left := ScaleX(20);
  Option1Radio.Top := ScaleY(30);
  Option1Radio.Width := ScaleX(300);
  Option1Radio.Checked := True;

  Option2Radio := TRadioButton.Create(WizardForm);
  Option2Radio.Parent := FinishPage.Surface;
  Option2Radio.Caption := 'Finish and open up folder';
  Option2Radio.Left := ScaleX(20);
  Option2Radio.Top := ScaleY(70);
  Option2Radio.Width := ScaleX(300);

  Option3Radio := TRadioButton.Create(WizardForm);
  Option3Radio.Parent := FinishPage.Surface;
  Option3Radio.Caption := 'Finish and close installer';
  Option3Radio.Left := ScaleX(20);
  Option3Radio.Top := ScaleY(110);
  Option3Radio.Width := ScaleX(300);
end;

// ssDone runs after the user clicks Finish, so the choice on the "Trek is Ready!" page is
// final by then (ssPostInstall fires while files are still being installed, before that page).
procedure CurStepChanged(CurStep: TSetupStep);
var
  ResultCode: Integer;
begin
  // A silent install (install.ps1, winget) finishes without opening anything.
  if (CurStep = ssDone) and not WizardSilent then
  begin
    if Option1Radio.Checked then
      Exec(ExpandConstant('{app}\trek.exe'), '', ExpandConstant('{app}'), SW_SHOW, ewNoWait, ResultCode)
    else if Option2Radio.Checked then
      Exec('explorer.exe', ExpandConstant('"{app}"'), '', SW_SHOW, ewNoWait, ResultCode);
  end;
end;
