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
en.DesktopIcon=Put a %1 icon on the desktop
en.AutoStart=Start %1 when Windows starts
en.OpenNow=Open %1 now
en.DeleteData=Also delete your %1 voices, history and settings?
es.DesktopIcon=Poner un icono de %1 en el escritorio
es.AutoStart=Iniciar %1 al arrancar Windows
es.OpenNow=Abrir %1 ahora
es.DeleteData=¿Eliminar también las voces, el historial y los ajustes de %1?
fr.DesktopIcon=Placer une icône %1 sur le bureau
fr.AutoStart=Lancer %1 au démarrage de Windows
fr.OpenNow=Ouvrir %1 maintenant
fr.DeleteData=Supprimer aussi les voix, l'historique et les paramètres de %1 ?
de.DesktopIcon=Ein %1-Symbol auf dem Desktop anlegen
de.AutoStart=%1 beim Start von Windows starten
de.OpenNow=%1 jetzt öffnen
de.DeleteData=Auch die Stimmen, den Verlauf und die Einstellungen von %1 löschen?
pt.DesktopIcon=Criar um ícone do %1 na área de trabalho
pt.AutoStart=Iniciar o %1 junto com o Windows
pt.OpenNow=Abrir o %1 agora
pt.DeleteData=Apagar também as vozes, o histórico e as configurações do %1?
ru.DesktopIcon=Создать значок %1 на рабочем столе
ru.AutoStart=Запускать %1 вместе с Windows
ru.OpenNow=Открыть %1 сейчас
ru.DeleteData=Удалить также голоса, историю и настройки %1?
ar.DesktopIcon=ضع أيقونة %1 على سطح المكتب
ar.AutoStart=شغّل %1 عند بدء تشغيل Windows
ar.OpenNow=افتح %1 الآن
ar.DeleteData=هل تريد أيضًا حذف الأصوات والسجل والإعدادات في %1؟

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopIcon,{#AppName}}"; Flags: unchecked
Name: "autostart"; Description: "{cm:AutoStart,{#AppName}}"; Flags: unchecked

[Files]
Source: "{#Release}\mello.exe"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion
Source: "{#Release}\onnxruntime.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Release}\onnxruntime_providers_shared.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Release}\sherpa-onnx-c-api.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Release}\sherpa-onnx-cxx-api.dll"; DestDir: "{app}"; Flags: ignoreversion
; Microsoft's C++ runtime, beside the program, for PCs that don't have it yet.
Source: "{#Crt}\*.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\installer\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
; Quiet Type's own licence (GPL-3.0).
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; Parameters: "--open"
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Parameters: "--open"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#AppName}"; ValueData: """{app}\{#AppExe}"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\{#AppExe}"; Parameters: "--open"; Description: "{cm:OpenNow,{#AppName}}"; Flags: nowait postinstall skipifsilent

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
      if SuppressibleMsgBox(FmtMessage(CustomMessage('DeleteData'), ['{#AppName}']) + #13#10 + Data,
                mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
        DelTree(Data, True, True, True);
  end;
end;
