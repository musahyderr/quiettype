; Quiet Type's Windows installer (Inno Setup 6). Build it with scripts/build-installer.ps1.
; Per-user: no administrator rights needed. Your voices, history and settings live in
; %LOCALAPPDATA%\mello and are kept unless you choose to remove them when uninstalling.

#define AppName "Quiet Type"
#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif
#define AppExe "Quiet Type.exe"
#define Release "..\target\dist\release"
#define Crt "..\target\installer\crt"

[Setup]
AppId={{6E0B3C2E-5B7A-4C1D-9E2F-3A8D4F1B7C90}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppName}
AppPublisherURL=https://quiet-type.pages.dev/
AppSupportURL=https://quiet-type.pages.dev/
VersionInfoVersion={#AppVersion}
VersionInfoProductName={#AppName}
VersionInfoDescription={#AppName} setup
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\target\installer
OutputBaseFilename=QuietType-{#AppVersion}-x64-setup
SetupIconFile=..\assets\logo\quiet-type.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
RestartApplications=no

[Tasks]
Name: "desktopicon"; Description: "Put a {#AppName} icon on the desktop"; Flags: unchecked
Name: "autostart"; Description: "Start {#AppName} when Windows starts"; Flags: unchecked

[Files]
Source: "{#Release}\mello.exe"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion
Source: "{#Release}\onnxruntime.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Release}\onnxruntime_providers_shared.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Release}\sherpa-onnx-c-api.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Release}\sherpa-onnx-cxx-api.dll"; DestDir: "{app}"; Flags: ignoreversion
; Microsoft's C++ runtime, beside the program, for PCs that don't have it yet.
Source: "{#Crt}\*.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\installer\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; Parameters: "--open"
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Parameters: "--open"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#AppName}"; ValueData: """{app}\{#AppExe}"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\{#AppExe}"; Parameters: "--open"; Description: "Open {#AppName} now"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/IM ""{#AppExe}"" /F"; Flags: runhidden; RunOnceId: "StopQuietType"

[Code]
// Your voices, dictations and settings: removed only if you say so.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var Data: String;
begin
  if CurUninstallStep = usPostUninstall then begin
    Data := ExpandConstant('{localappdata}\mello');
    if DirExists(Data) then
      // Silent uninstalls (/SUPPRESSMSGBOXES) take the safe answer: keep them.
      if SuppressibleMsgBox('Also delete your Quiet Type voices, history and settings?' #13#10 + Data,
                mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
        DelTree(Data, True, True, True);
  end;
end;
