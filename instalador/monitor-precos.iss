; Instalador do Monitor de Precos (Inno Setup 6). Por usuario, sem administrador.
; Compilar: iscc /DVersao=0.6.0 /DPastaExe=..\target\release /DIcone=..\target\monitor-precos.ico instalador\monitor-precos.iss

#ifndef Versao
  #define Versao "0.0.0"
#endif
#ifndef PastaExe
  #define PastaExe "..\target\release"
#endif
#ifndef Icone
  #define Icone "..\target\monitor-precos.ico"
#endif

; VersionInfoVersion so aceita numeros (a CI passa "0.0.0-teste"): tira o sufixo
#if Pos("-", Versao) > 0
  #define VersaoNum Copy(Versao, 1, Pos("-", Versao) - 1)
#else
  #define VersaoNum Versao
#endif

#define Nome "Monitor de Preços"
#define Exe "monitor-precos.exe"
#define Aumid "AlexLucs.MonitorPrecos"

[Setup]
AppId={{8900C2FB-3B87-4913-A4F5-F245869BF893}
AppName={#Nome}
AppVersion={#Versao}
AppVerName={#Nome} {#Versao}
AppPublisher=AlexLucs
AppPublisherURL=https://github.com/AlexLucs/monitor-precos
AppSupportURL=https://github.com/AlexLucs/monitor-precos/issues
AppUpdatesURL=https://github.com/AlexLucs/monitor-precos/releases
AppCopyright=Copyright (c) 2026 AlexLucs, licença MIT
; dados de versao do Setup.exe (Propriedades > Detalhes); instalador sem eles pesa
; contra nas heuristicas de antivirus
VersionInfoVersion={#VersaoNum}
VersionInfoProductVersion={#VersaoNum}
VersionInfoCompany=AlexLucs
VersionInfoDescription=Instalador do {#Nome}
VersionInfoProductName={#Nome}
VersionInfoCopyright=Copyright (c) 2026 AlexLucs
VersionInfoOriginalFileName=MonitorPrecos-Setup-{#Versao}.exe
DefaultDirName={autopf}\{#Nome}
DefaultGroupName={#Nome}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=saida
OutputBaseFilename=MonitorPrecos-Setup-{#Versao}
SetupIconFile={#Icone}
UninstallDisplayIcon={app}\{#Exe}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "atalho"; Description: "Criar atalho na área de trabalho"; Flags: unchecked

[Files]
Source: "{#PastaExe}\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Nome}"; Filename: "{app}\{#Exe}"; AppUserModelID: "{#Aumid}"
Name: "{autodesktop}\{#Nome}"; Filename: "{app}\{#Exe}"; AppUserModelID: "{#Aumid}"; Tasks: atalho

[Run]
Filename: "{app}\{#Exe}"; Description: "Abrir o {#Nome}"; Flags: postinstall nowait skipifsilent
; atualizacao automatica (instalador silencioso): abre o app de novo
Filename: "{app}\{#Exe}"; Flags: nowait; Check: WizardSilent

[UninstallRun]
Filename: "{cmd}"; Parameters: "/C taskkill /IM {#Exe} /F"; Flags: runhidden; RunOnceId: "Fechar"

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Dados: String;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'MonitorPrecos');
    Dados := ExpandConstant('{localappdata}\{#Nome}');
    if DirExists(Dados) and not UninstallSilent then
      if MsgBox('Apagar também os seus dados (produtos, histórico de preços e fotos)?' + #13#10 +
                Dados, mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        DelTree(Dados, True, True, True);
  end;
end;
