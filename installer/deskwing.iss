; Installs Deskwing and the driver of its virtual screen in one go.
; Built by build.ps1, which gives the version.

#ifndef Version
  #error Run build.ps1 instead
#endif

#define DriverFile "parsec-vdd-0.45.0.0.exe"
#define DriverUrl "https://builds.parsec.app/vdd/" + DriverFile
#define DriverHash "e23332448fdaf5aa017cb308db5ef6855fac526a7ded05d80c039404126d5362"

[Setup]
AppId={{6E0B6C4B-2F0C-4C6B-9C53-7B1C5D6D2A10}
AppName=Deskwing
AppVersion={#Version}
AppVerName=Deskwing {#Version}
AppPublisher=Rúben Tomé
AppPublisherURL=https://github.com/RubanTome/Deskwing
DefaultDirName={autopf}\Deskwing
DisableProgramGroupPage=yes
DisableDirPage=yes
SetupIconFile=..\crates\deskwing-host\assets\deskwing.ico
UninstallDisplayIcon={app}\Deskwing.exe
OutputDir=..\target\installer
OutputBaseFilename=Deskwing-Setup
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Oldest version the driver accepts.
MinVersion=10.0.19044
WizardStyle=modern
CloseApplications=force
RestartApplications=no
; The startup entry belongs to the person, and is only removed here.
UsedUserAreasWarning=no

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"

[Files]
Source: "..\target\release\deskwing.exe"; DestDir: "{app}"; DestName: "Deskwing.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Deskwing"; Filename: "{app}\Deskwing.exe"
Name: "{autodesktop}\Deskwing"; Filename: "{app}\Deskwing.exe"; Tasks: desktopicon

[Registry]
; Resolutions of the iPads, which the driver reads when it starts. It has five
; places for them, and other programs may already use some.
#define Mode(Slot, Width, Height) \
  "Root: HKLM64; Subkey: ""SOFTWARE\Parsec\vdd\" + Slot + """; ValueType: dword; ValueName: ""width""; ValueData: " + Width + "; Flags: createvalueifdoesntexist" + NewLine + \
  "Root: HKLM64; Subkey: ""SOFTWARE\Parsec\vdd\" + Slot + """; ValueType: dword; ValueName: ""height""; ValueData: " + Height + "; Flags: createvalueifdoesntexist" + NewLine + \
  "Root: HKLM64; Subkey: ""SOFTWARE\Parsec\vdd\" + Slot + """; ValueType: dword; ValueName: ""hz""; ValueData: 60; Flags: createvalueifdoesntexist"
#emit Mode("0", "2360", "1640")
#emit Mode("1", "2420", "1668")
#emit Mode("2", "2388", "1668")
#emit Mode("3", "2732", "2048")
#emit Mode("4", "2160", "1620")
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Deskwing"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\Deskwing.exe"; Description: "{cm:LaunchProgram,Deskwing}"; Flags: nowait postinstall skipifsilent runasoriginaluser
; Updates are silent, and bring the application back.
Filename: "{app}\Deskwing.exe"; Flags: nowait skipifnotsilent runasoriginaluser; Check: Updating

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM Deskwing.exe"; Flags: runhidden; RunOnceId: "StopDeskwing"

[Code]
var
  DriverPage: TDownloadWizardPage;
  DriverReady: Boolean;

function Updating: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/UPDATE') = 0 then
      Result := True;
end;

function DriverInstalled: Boolean;
var
  Key: String;
begin
  Key := 'Software\Microsoft\Windows\CurrentVersion\Uninstall\ParsecVDD';
  Result := RegKeyExists(HKLM64, Key) or RegKeyExists(HKLM32, Key);
end;

procedure ReportDriverProblem(Reason: String);
begin
  SuppressibleMsgBox(
    'L''écran virtuel n''a pas pu être installé : ' + Reason + #13#10#13#10 +
    'Deskwing fonctionnera, mais l''iPad ne montrera qu''une copie du PC. ' +
    'Relance cet installateur pour réessayer.', mbError, MB_OK, IDOK);
end;

procedure InitializeWizard;
begin
  DriverPage := CreateDownloadPage('Écran virtuel',
    'Téléchargement du pilote signé par Parsec, qui fait de l''iPad un vrai écran.', nil);
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if (CurPageID <> wpReady) or DriverInstalled then
    Exit;
  DriverPage.Clear;
  { The installation of the driver is refused if the file is not the known one. }
  DriverPage.Add('{#DriverUrl}', '{#DriverFile}', '{#DriverHash}');
  DriverPage.Show;
  try
    try
      DriverPage.Download;
      DriverReady := True;
    except
      ReportDriverProblem(GetExceptionMessage);
    end;
  finally
    DriverPage.Hide;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  { After the registry entries, which the driver only reads when it starts. }
  if (CurStep <> ssPostInstall) or not DriverReady then
    Exit;
  WizardForm.StatusLabel.Caption := 'Installation de l''écran virtuel...';
  if not Exec(ExpandConstant('{tmp}\{#DriverFile}'), '/S', '', SW_HIDE, ewWaitUntilTerminated, Code) then
    ReportDriverProblem(SysErrorMessage(Code))
  else if Code <> 0 then
    ReportDriverProblem('code ' + IntToStr(Code));
end;
