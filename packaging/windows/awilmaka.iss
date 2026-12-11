; Instalador de Awilmaka para Windows (Inno Setup 6).
; Se compila desde el workflow de release:
;   iscc /DAppVersion=1.2.3 /DSourceDir=<carpeta preparada> /DOutputDir=<salida> awilmaka.iss
; <carpeta preparada> contiene awilmaka.exe, LICENSE, README.md y ffmpeg\ (bin + licencia).

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\dist\windows"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

[Setup]
AppId={{6E0B7C1E-4F3A-4C55-9A8E-2D7A1B9C3F41}
AppName=Awilmaka
AppVersion={#AppVersion}
AppVerName=Awilmaka {#AppVersion}
AppPublisher=Victor Garcia Sanchez
AppPublisherURL=https://github.com/vgarcias/Awilmaka
AppSupportURL=https://github.com/vgarcias/Awilmaka/issues
DefaultDirName={autopf}\Awilmaka
DefaultGroupName=Awilmaka
DisableProgramGroupPage=yes
LicenseFile={#SourceDir}\LICENSE
OutputDir={#OutputDir}
OutputBaseFilename=Awilmaka-{#AppVersion}-windows-x64-setup
SetupIconFile=..\..\app\assets\awilmaka.ico
UninstallDisplayIcon={app}\awilmaka.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Instalación por usuario sin permisos de administrador; se puede elegir "para todos".
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Awilmaka"; Filename: "{app}\awilmaka.exe"
Name: "{autodesktop}\Awilmaka"; Filename: "{app}\awilmaka.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\awilmaka.exe"; Description: "{cm:LaunchProgram,Awilmaka}"; Flags: nowait postinstall skipifsilent
