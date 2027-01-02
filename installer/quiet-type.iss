; Quiet Type's Windows installer (Inno Setup 6). Build it with scripts/build-installer.ps1.
; Per-user: no administrator rights needed. Your voices, history and settings live in
; %LOCALAPPDATA%\Quiet Type (called %LOCALAPPDATA%\mello up to 1.1.3) and are kept unless you
; choose to remove them when uninstalling.

#define AppName "Quiet Type"
#ifndef AppVersion
  #define AppVersion "1.2.2"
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
; One step for people: double-click, a progress bar, and Quiet Type opens on its welcome.
; No folder, options or "ready" pages; the desktop icon is always made.
DisableWelcomePage=yes
DisableDirPage=yes
DisableReadyPage=yes
DisableFinishedPage=yes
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
; The installer speaks the app's languages that Inno Setup has: picked from Windows' language.
ShowLanguageDialog=no
LanguageDetectionMethod=uilanguage

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "ar"; MessagesFile: "compiler:Languages\Arabic.isl"

[CustomMessages]
; The same words the app uses (ui/lang/*.json): Voices, History, Settings.
en.DeleteData=Also delete your %1 voices, history and settings?
es.DeleteData=¿Eliminar también las voces, el historial y los ajustes de %1?
fr.DeleteData=Supprimer aussi les voix, l'historique et les paramètres de %1 ?
de.DeleteData=Auch die Stimmen, den Verlauf und die Einstellungen von %1 löschen?
pt.DeleteData=Apagar também as vozes, o histórico e as configurações do %1?
ru.DeleteData=Удалить также голоса, историю и настройки %1?
ar.DeleteData=هل تريد أيضًا حذف الأصوات والسجل والإعدادات في %1؟

[Files]
Source: "{#Release}\mello.exe"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion
Source: "{#Release}\onnxruntime.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Release}\onnxruntime_providers_shared.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Release}\sherpa-onnx-c-api.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Release}\sherpa-onnx-cxx-api.dll"; DestDir: "{app}"; Flags: ignoreversion
; The engine for the Cohere voices and Tidy Up (llama.cpp, see scripts/build-installer.ps1).
Source: "..\target\installer\engine\*"; DestDir: "{app}\engine"; Flags: ignoreversion
; Microsoft's C++ runtime, beside the program, for PCs that don't have it yet.
Source: "{#Crt}\*.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\installer\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
; Quiet Type's own licence (GPL-3.0).
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; Parameters: "--open"
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Parameters: "--open"

[Registry]
; Version 1.0.0 could add Quiet Type to "start with Windows"; uninstalling still removes that.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "{#AppName}"; Flags: uninsdeletevalue dontcreatekey

[Run]
Filename: "{app}\{#AppExe}"; Parameters: "--open"; Flags: nowait skipifsilent
; An update from inside Quiet Type runs this installer silently with /RELAUNCH=1: open it again.
Filename: "{app}\{#AppExe}"; Parameters: "--open"; Flags: nowait; Check: Relaunch

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/IM ""{#AppExe}"" /F"; Flags: runhidden; RunOnceId: "StopQuietType"

[Code]
// Updating while Quiet Type runs: close it first, so no "close the app" page asks you to.
// It opens again by itself when the update is done ([Run] above).
function InitializeSetup(): Boolean;
var Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/IM "{#AppExe}" /F', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Result := True;
end;

// Started by Quiet Type's own updater (src/update/mod.rs), silently: reopen it when done.
function Relaunch(): Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:RELAUNCH|0}') = '1');
end;

// Your voices, dictations and settings: removed only if you say so. They are in
// "Quiet Type", or still in "mello" if this version never started after updating from 1.1.3.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var Data, Old, Both: String;
begin
  if CurUninstallStep = usPostUninstall then begin
    Data := ExpandConstant('{localappdata}\{#AppName}');
    Old := ExpandConstant('{localappdata}\mello');
    if not DirExists(Data) then Data := Old;
    Both := Data;
    if (Data <> Old) and DirExists(Old) then Both := Data + #13#10 + Old; // name all that would go
    if DirExists(Data) then
      // Silent uninstalls (/SUPPRESSMSGBOXES) take the safe answer: keep them.
      if SuppressibleMsgBox(FmtMessage(CustomMessage('DeleteData'), ['{#AppName}']) + #13#10 + Both,
                mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then begin
        DelTree(Data, True, True, True);
        if DirExists(Old) then DelTree(Old, True, True, True);
      end;
  end;
end;
