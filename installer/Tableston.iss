; Tableston setup (Inno Setup 6.6+). Do not compile directly, run build.ps1: it builds the programs
; and collects what they need in deps\.
;
; Installed:
;   Tableston.exe          monitor, tray icon; runs without administrator rights and starts the rest
;   TablestonHelper        the same exe as a service: switches the virtual monitor, fixed commands only
;   tableston-bridge.exe   link to the tablet
;   panel\                 the panel: the agent of PhoneBox as tableston-panel.exe, first settings
;   tableston_cam.dll      webcam, loaded by Windows' camera service through the CLSID below

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef CamClsid
  #error run build.ps1
#endif

[Setup]
AppId={{B7C1E6A0-52F4-4D0B-9E37-7A41C0D85E12}
AppName=Tableston
AppVersion={#AppVersion}
AppVerName=Tableston {#AppVersion}
AppPublisher=Tableston
AppPublisherURL=https://github.com/rogalKraft/tableston
DefaultDirName={autopf}\Tableston
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
OutputDir=Output
OutputBaseFilename=Tableston-Setup-{#AppVersion}
SetupIconFile=Tableston.ico
UninstallDisplayIcon={app}\Tableston.ico
UninstallDisplayName=Tableston
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern dynamic
WizardImageFile=wizard\large-*.png
WizardImageFileDynamicDark=wizard\large-*.png
WizardSmallImageFile=wizard\small-*.png
WizardSmallImageFileDynamicDark=wizard\small-*.png
ShowLanguageDialog=yes
LanguageDetectionMethod=uilanguage
CloseApplications=no
UsedUserAreasWarning=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"; InfoBeforeFile: "before-install.en.txt"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"; InfoBeforeFile: "before-install.ru.txt"

[CustomMessages]
TaskVbCable=Install the virtual speaker for sound on the tablet (VB-CABLE, downloaded from vb-audio.com)
ru.TaskVbCable=Установить виртуальный динамик для звука на планшете (VB-CABLE, загрузится с vb-audio.com)
TaskAutostart=Start with Windows
ru.TaskAutostart=Запускать вместе с Windows
IconComment=Tablet as a second monitor and panel
ru.IconComment=Планшет как второй монитор и панель
IconDiagnose=Tableston – diagnosis
ru.IconDiagnose=Tableston – диагностика
ReplaceUsbcd=USBCD is installed. Tableston does the same job and cannot run next to it.%n%nRemove USBCD now? Your settings are taken over.
ru.ReplaceUsbcd=Установлена программа USBCD. Tableston делает то же самое и рядом с ней работать не может.%n%nУдалить USBCD сейчас? Её настройки перейдут в Tableston.
UsbcdStays=Tableston was not installed, because USBCD is still there.
ru.UsbcdStays=Tableston не установлен, потому что осталась USBCD.
VbDownloadFailed=VB-CABLE could not be downloaded.%nThe picture works anyway; for sound, run this setup again later.
ru.VbDownloadFailed=Не удалось загрузить VB-CABLE.%nКартинка будет работать; для звука запустите установщик позже ещё раз.
VbFailed=VB-CABLE could not be installed (code %1).%nDetails: %2
ru.VbFailed=Не удалось установить VB-CABLE (код %1).%nПодробности: %2
StatusSecure=Securing folders …
ru.StatusSecure=Настраиваю права на папки …
StatusMonitor=Setting up the virtual monitor …
ru.StatusMonitor=Устанавливаю виртуальный монитор …
MonitorFailed=The monitor driver could not be installed (code %1).%nDetails: %2
ru.MonitorFailed=Не удалось установить драйвер монитора (код %1).%nПодробности: %2
StatusSpeaker=Installing the virtual speaker (VB-CABLE) …
ru.StatusSpeaker=Устанавливаю виртуальный динамик (VB-CABLE) …
StatusService=Setting up the helper service …
ru.StatusService=Настраиваю вспомогательную службу …
ServiceFailed=The helper service could not be set up; without it the tablet monitor cannot be switched on.%nDetails: %1
ru.ServiceFailed=Не удалось настроить вспомогательную службу; без неё монитор планшета не включится.%nПодробности: %1
SecureFailed=The folders could not be secured.%nDetails: %1
ru.SecureFailed=Не удалось настроить права на папки.%nПодробности: %1
AppDirInsecure=The installation folder could not be secured. Please choose another one, for example under "Program Files".
ru.AppDirInsecure=Не удалось настроить права на папку установки. Выберите другую, например в «Program Files».
AskRemoveVb=Also remove the virtual speaker (VB-CABLE)?%n%nChoose “No” if other programs use it.
ru.AskRemoveVb=Удалить и виртуальный динамик (VB-CABLE)?%n%nВыберите «Нет», если им пользуются другие программы.
AskRemoveData=Also delete the settings, the panel and the data of the widgets?
ru.AskRemoveData=Удалить также настройки, панель и данные виджетов?
HexStays=The dictation program Hex stays. If you do not need it, remove it in Windows Settings > Apps.
ru.HexStays=Программа диктовки Hex останется. Если она не нужна, удалите её в «Параметры» → «Приложения».

[Tasks]
Name: "vbcable"; Description: "{cm:TaskVbCable}"; Check: not VbCableInstalled
Name: "autostart"; Description: "{cm:TaskAutostart}"

[Files]
Source: "..\host\target\release\Tableston.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\host\target\release\tableston_cam.dll"; DestDir: "{app}"; Flags: ignoreversion restartreplace uninsrestartdelete
Source: "..\bridge\target\release\tableston-bridge.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\bridge\target\release\tableston-run.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "deps\ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "deps\platform-tools\adb.exe"; DestDir: "{app}\platform-tools"; Flags: ignoreversion
Source: "deps\platform-tools\AdbWin*.dll"; DestDir: "{app}\platform-tools"; Flags: ignoreversion
Source: "deps\platform-tools\NOTICE.txt"; DestDir: "{app}\platform-tools"; Flags: ignoreversion
Source: "deps\phonebox\PhoneBoxAgent.exe"; DestDir: "{app}\panel"; DestName: "tableston-panel.exe"; Flags: ignoreversion
Source: "deps\phonebox\*"; DestDir: "{app}\panel"; Excludes: "*.pdb,PhoneBoxAgent.exe"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "deps\panel\*"; DestDir: "{app}\panel\defaults"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\window\target\release\tableston-window.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "deps\vdd\*"; DestDir: "{app}\drivers\vdd"; Flags: ignoreversion
; runs only when the user turns dictation on in the window
Source: "deps\hex-setup.exe"; DestDir: "{app}\dictation"; Flags: ignoreversion nocompression
; the monitor driver reads its settings from this fixed place
Source: "deps\vdd\vdd_settings.xml"; DestDir: "C:\VirtualDisplayDriver"; Flags: onlyifdoesntexist
Source: "deps\Tableston.apk"; DestDir: "{app}"; Flags: ignoreversion
Source: "deps\Tableston.apk.version"; DestDir: "{app}"; Flags: ignoreversion
Source: "setup-helper.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "diagnose.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "Tableston*.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "Tableston-logo.png"; DestDir: "{app}"; Flags: ignoreversion
Source: "THIRD-PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[InstallDelete]
; places of 0.6.0
Type: filesandordirs; Name: "{app}\phonebox"
Type: files; Name: "{app}\panel\config.json"
Type: files; Name: "{app}\panel\wallpaper.jpg"

[Icons]
Name: "{autoprograms}\Tableston"; Filename: "{app}\Tableston.exe"; Parameters: "--show"; IconFilename: "{app}\Tableston.ico"; Comment: "{cm:IconComment}"; AppUserModelID: "Tableston.App"
Name: "{autoprograms}\{cm:IconDiagnose}"; Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\diagnose.ps1"""; IconFilename: "{app}\Tableston.ico"

[Registry]
; written by Tableston.exe itself, removed with it
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Tableston"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"; ValueType: none; ValueName: "Tableston"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\Tableston.App"; ValueType: none; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\tableston"; ValueType: none; Flags: uninsdeletekey dontcreatekey
; Windows keeps the switches for our notifications here
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\Tableston.App"; ValueType: none; Flags: uninsdeletekey dontcreatekey
; source of the webcam; the camera itself exists only while it is switched on in the menu
Root: HKLM64; Subkey: "Software\Classes\CLSID\{{{#CamClsid}}"; ValueType: string; ValueName: ""; ValueData: "Tableston Tablet Webcam"; Flags: uninsdeletekey
Root: HKLM64; Subkey: "Software\Classes\CLSID\{{{#CamClsid}}\InprocServer32"; ValueType: string; ValueName: ""; ValueData: "{app}\tableston_cam.dll"; Flags: uninsdeletekey
Root: HKLM64; Subkey: "Software\Classes\CLSID\{{{#CamClsid}}\InprocServer32"; ValueType: string; ValueName: "ThreadingModel"; ValueData: "Both"

[UninstallRun]
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=""Tableston"""; Flags: runhidden; RunOnceId: "RemoveFirewall"
Filename: "{app}\Tableston.exe"; Parameters: "--uninstall-service"; Flags: runhidden waituntilterminated; RunOnceId: "RemoveService"
Filename: "{app}\Tableston.exe"; Parameters: "--remove-autostart-tasks"; Flags: runhidden waituntilterminated; RunOnceId: "RemoveAutostart"
; the bridge and the panel end with it
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM Tableston.exe /IM tableston-window.exe"; Flags: runhidden; RunOnceId: "KillHost"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM tableston-bridge.exe"; Flags: runhidden; RunOnceId: "KillBridge"
; normally gone with Tableston.exe; after a crash it would hold its files
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM tableston-panel.exe"; Flags: runhidden; RunOnceId: "KillPanel"
; the camera service lets go of tableston_cam.dll (it starts again when needed)
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -Command ""Stop-Service -Name FrameServer -Force -ErrorAction SilentlyContinue"""; Flags: runhidden waituntilterminated; RunOnceId: "UnloadCamera"
Filename: "{app}\platform-tools\adb.exe"; Parameters: "kill-server"; Flags: runhidden; RunOnceId: "KillAdb"
Filename: "{app}\Tableston.exe"; Parameters: "--remove-device Root\MttVDD"; Flags: runhidden waituntilterminated; RunOnceId: "RemoveVdd"
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\setup-helper.ps1"" -Action vdd-remove"; Flags: runhidden waituntilterminated; RunOnceId: "RemoveVddPackage"

[UninstallDelete]
Type: filesandordirs; Name: "{app}\vbcable"
Type: filesandordirs; Name: "{commonappdata}\Tableston"
Type: filesandordirs; Name: "C:\VirtualDisplayDriver"
Type: dirifempty; Name: "{app}"

[Code]
const
  HexKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{6ED48C92-5177-41F4-B8D6-37B7B02CFDF4}_is1';
  UsbcdKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{8C4E2B1A-6D3F-4A7E-9B21-5F0C3D7E9A41}_is1';

var
  DownloadPage: TDownloadWizardPage;
  RebootNeeded: Boolean;

function VbCableInstalled: Boolean;
var
  Rec: TFindRec;
begin
  // newer versions are only in the driver store, older ones under drivers
  Result := FindFirst(ExpandConstant('{sys}\DriverStore\FileRepository\vbmmecable*'), Rec);
  if Result then
    FindClose(Rec)
  else
  begin
    Result := FindFirst(ExpandConstant('{sys}\drivers\vbaudio_cable*.sys'), Rec);
    if Result then
      FindClose(Rec);
  end;
end;

procedure InitializeWizard;
begin
  DownloadPage := CreateDownloadPage(SetupMessage(msgWizardPreparing), SetupMessage(msgPreparingDesc), nil);
end;

function TryDownload(const Url: String): Boolean;
begin
  DownloadPage.Clear;
  DownloadPage.Add(Url, 'vbcable.zip', '');
  try
    DownloadPage.Download;
    Result := True;
  except
    Log('Download failed: ' + Url + ' - ' + GetExceptionMessage);
    Result := False;
  end;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if (CurPageID = wpReady) and WizardIsTaskSelected('vbcable') then
  begin
    DownloadPage.Show;
    try
      // setup-helper.ps1 checks the signature of the unpacked setup (VB-Audio)
      if not TryDownload('https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip') then
        if not TryDownload('https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack45.zip') then
          SuppressibleMsgBox(CustomMessage('VbDownloadFailed'), mbError, MB_OK, IDOK);
    finally
      DownloadPage.Hide;
    end;
  end;
end;

function RunQuiet(const Exe, Params: String): Integer;
var
  RC: Integer;
begin
  if not Exec(Exe, Params, '', SW_HIDE, ewWaitUntilTerminated, RC) then
    RC := -1;
  Log(Exe + ' ' + Params + ' -> ' + IntToStr(RC));
  Result := RC;
end;

function PowerShell: String;
begin
  Result := ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe');
end;

function RunHelper(const Args: String): Integer;
begin
  Result := RunQuiet(PowerShell, '-NoProfile -ExecutionPolicy Bypass -File "' +
    ExpandConstant('{app}\setup-helper.ps1') + '" ' + Args);
end;

function IsReparsePoint(const Path: String): Boolean;
var
  Rec: TFindRec;
begin
  Result := False;
  if FindFirst(RemoveBackslashUnlessRoot(Path), Rec) then
  begin
    Result := (Rec.Attributes and FILE_ATTRIBUTE_REPARSE_POINT) <> 0;
    FindClose(Rec);
  end;
end;

// Only SYSTEM and administrators may write here, wherever the folder is: the helper service
// (LocalSystem) and the webcam (camera service) run from it.
function SecureAppDir: Boolean;
var
  Dir, Icacls: String;
begin
  Result := False;
  Dir := ExpandConstant('{app}');
  Icacls := ExpandConstant('{sys}\icacls.exe');
  if IsReparsePoint(Dir) then
    exit;
  if not ForceDirectories(Dir) then
    exit;
  RunQuiet(Icacls, '"' + Dir + '" /setowner *S-1-5-32-544 /T /C /Q');
  if RunQuiet(Icacls, '"' + Dir + '" /inheritance:r /grant:r *S-1-5-18:(OI)(CI)F *S-1-5-32-544:(OI)(CI)F *S-1-5-32-545:(OI)(CI)RX *S-1-5-19:(OI)(CI)RX /Q') <> 0 then
    exit;
  RunQuiet(Icacls, '"' + Dir + '\*" /reset /T /C /Q');
  Result := True;
end;

// USBCD uses the same driver, ports and speaker. True = it is gone.
function ReplaceUsbcd: Boolean;
var
  Uninst: String;
  RC, I: Integer;
begin
  Result := True;
  if not RegQueryStringValue(HKLM64, UsbcdKey, 'UninstallString', Uninst) then
    exit;
  Result := False;
  if SuppressibleMsgBox(CustomMessage('ReplaceUsbcd'), mbConfirmation, MB_YESNO, IDNO) <> IDYES then
    exit;
  // its uninstaller deletes its settings: put a copy aside, as the user who is signed in
  ExecAsOriginalUser(ExpandConstant('{cmd}'),
    '/c mkdir "%LOCALAPPDATA%\Tableston" 2>nul & copy /y "%LOCALAPPDATA%\USBCD\usbcd.toml" "%LOCALAPPDATA%\Tableston\usbcd-import.toml"',
    '', SW_HIDE, ewWaitUntilTerminated, RC);
  RunQuiet(RemoveQuotes(Uninst), '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART');
  // Inno's uninstaller continues in a copy of itself
  for I := 1 to 60 do
  begin
    if not RegKeyExists(HKLM64, UsbcdKey) then
    begin
      Result := True;
      exit;
    end;
    Sleep(1000);
  end;
end;

// "Quit" of the menu next to the clock: Tableston gives sound and monitor back before it ends
procedure QuitTableston;
var
  I: Integer;
  Wnd: HWND;
begin
  Wnd := FindWindowByClassName('Tableston_Tray');
  if Wnd = 0 then
    exit;
  PostMessage(Wnd, $0111, 5, 0);
  for I := 1 to 40 do
  begin
    if FindWindowByClassName('Tableston_Tray') = 0 then
      break;
    Sleep(200);
  end;
  Sleep(500);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  QuitTableston;
  // what ran from the user's folder before this setup existed, and our own running parts
  RunQuiet(ExpandConstant('{sys}\taskkill.exe'), '/F /IM Tableston.exe /IM tableston-window.exe');
  RunQuiet(PowerShell, '-NoProfile -Command "Get-Process PhoneBoxAgent,tableston-panel -ErrorAction SilentlyContinue | Where-Object Path -like ''*\Tableston\*'' | Stop-Process -Force"');
  if not ReplaceUsbcd then
  begin
    Result := CustomMessage('UsbcdStays');
    exit;
  end;
  RunQuiet(ExpandConstant('{sys}\taskkill.exe'), '/F /IM tableston-bridge.exe');
  if not SecureAppDir then
  begin
    Result := CustomMessage('AppDirInsecure');
    exit;
  end;
  RunQuiet(PowerShell, '-NoProfile -Command "Stop-Service -Name TablestonHelper -Force -ErrorAction SilentlyContinue"');
  if FileExists(ExpandConstant('{app}\tableston_cam.dll')) then
    RunQuiet(PowerShell, '-NoProfile -Command "Stop-Service -Name FrameServer -Force -ErrorAction SilentlyContinue"');
  if FileExists(ExpandConstant('{app}\platform-tools\adb.exe')) then
    RunQuiet(ExpandConstant('{app}\platform-tools\adb.exe'), 'kill-server');
  // never write through a link somebody put in the place of the driver's folder
  if IsReparsePoint('C:\VirtualDisplayDriver') then
    RunQuiet(ExpandConstant('{cmd}'), '/c rmdir "C:\VirtualDisplayDriver"');
  Result := '';
end;

// The tablet reaches the panel through the bridge, from inside the PC. Nobody else needs to, and
// with a rule in place Windows does not ask about it.
procedure CloseToNetwork(const Exe: String);
begin
  RunQuiet(ExpandConstant('{sys}\netsh.exe'), 'advfirewall firewall add rule name="Tableston" dir=in action=block enable=yes program="' +
    ExpandConstant(Exe) + '"');
end;

function VerySilent: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/VERYSILENT') = 0 then
      Result := True;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Host, Details: String;
  R: Integer;
begin
  if CurStep <> ssPostInstall then
    exit;
  Host := ExpandConstant('{app}\Tableston.exe');
  Details := ExpandConstant('{commonappdata}\Tableston\setup.log');

  WizardForm.StatusLabel.Caption := CustomMessage('StatusSecure');
  if RunHelper('-Action harden -Dest "' + ExpandConstant('{app}') + '"') <> 0 then
    SuppressibleMsgBox(FmtMessage(CustomMessage('SecureFailed'), [ExpandConstant('{commonappdata}\Tableston\setup-helper.log')]), mbError, MB_OK, IDOK);

  WizardForm.StatusLabel.Caption := CustomMessage('StatusMonitor');
  R := RunQuiet(Host, '--install-driver "' + ExpandConstant('{app}\drivers\vdd\MttVDD.inf') + '" Root\MttVDD');
  if R = 3010 then
    RebootNeeded := True
  else if R <> 0 then
    SuppressibleMsgBox(FmtMessage(CustomMessage('MonitorFailed'), [IntToStr(R), Details]), mbError, MB_OK, IDOK);

  if WizardIsTaskSelected('vbcable') and FileExists(ExpandConstant('{tmp}\vbcable.zip')) then
  begin
    WizardForm.StatusLabel.Caption := CustomMessage('StatusSpeaker');
    R := RunHelper('-Action vbcable -Zip "' + ExpandConstant('{tmp}\vbcable.zip') + '" -Dest "' + ExpandConstant('{app}\vbcable') + '"');
    if R <> 0 then
      SuppressibleMsgBox(FmtMessage(CustomMessage('VbFailed'), [IntToStr(R), ExpandConstant('{commonappdata}\Tableston\setup-helper.log')]), mbError, MB_OK, IDOK);
    RebootNeeded := True; // recommended by VB-Audio
  end;

  WizardForm.StatusLabel.Caption := CustomMessage('StatusService');
  if RunQuiet(Host, '--install-service') <> 0 then
    SuppressibleMsgBox(FmtMessage(CustomMessage('ServiceFailed'), [Details]), mbError, MB_OK, IDOK);

  RunQuiet(ExpandConstant('{sys}\netsh.exe'), 'advfirewall firewall delete rule name="Tableston"');
  CloseToNetwork('{app}\panel\tableston-panel.exe');
  CloseToNetwork('{app}\platform-tools\adb.exe');

  // the language chosen here is the one of the program, until another one is chosen there
  ExecAsOriginalUser(ExpandConstant('{cmd}'),
    '/c mkdir "%LOCALAPPDATA%\Tableston" 2>nul & if not exist "%LOCALAPPDATA%\Tableston\language.txt" (echo ' + ActiveLanguage + ')>"%LOCALAPPDATA%\Tableston\language.txt"',
    '', SW_HIDE, ewWaitUntilTerminated, R);
  // as the signed-in user, without administrator rights
  if WizardIsTaskSelected('autostart') then
    ExecAsOriginalUser(Host, '--autostart on', '', SW_HIDE, ewWaitUntilTerminated, R)
  else
    ExecAsOriginalUser(Host, '--autostart off', '', SW_HIDE, ewWaitUntilTerminated, R);
  if not VerySilent then
    ExecAsOriginalUser(Host, '--show', '', SW_SHOWNORMAL, ewNoWait, R);
end;

function NeedRestart(): Boolean;
begin
  Result := RebootNeeded;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if (CurUninstallStep = usUninstall) and VbCableInstalled then
  begin
    if (not UninstallSilent) and (MsgBox(CustomMessage('AskRemoveVb'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES) then
      RunHelper('-Action vbcable-remove -Dest "' + ExpandConstant('{app}\vbcable') + '"')
    else
      RunQuiet(ExpandConstant('{app}\Tableston.exe'), '--restore-audio');
  end;
  // not removed from here: its uninstaller lies in a folder of the user, and we have administrator rights
  if (CurUninstallStep = usPostUninstall) and (not UninstallSilent) and RegKeyExists(HKCU, HexKey) then
    MsgBox(CustomMessage('HexStays'), mbInformation, MB_OK);
  if (CurUninstallStep = usPostUninstall) and (not UninstallSilent) then
    if MsgBox(CustomMessage('AskRemoveData'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      DelTree(ExpandConstant('{localappdata}\Tableston'), True, True, True);
end;
