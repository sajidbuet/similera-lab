; Copyright (c) 2026 Sajid Muhaimin Choudhury.
; Licensed under the Apache License, Version 2.0.
;
; Per-user setup program of SIMILERA (DEC-121): installs a bundle folder made by make-bundle.ps1 into the user's own profile, with a
; Start-menu shortcut and an uninstaller; no administrator rights. Made by make-bundle.ps1 -Installer (Inno Setup 6.7.3, THIRD_PARTY.md).
; Two editions from this one script (DEC-119, DEC-120): Lab (students' PCs: no similera-cli.exe in the bundle) and Full (TAs). They have
; different AppIds and folders, so a TA can have both.
;
; Defines passed by make-bundle.ps1 (iscc /D...):
;   AppVersion   the crate version, e.g. 1.0.0-alpha.1
;   Edition      Lab or Full
;   SourceDir    the bundle folder
;   OutputDir    where the setup program is written
;   RepoDir      the repository root (LICENSE, licenses\LICENSE.innosetup.txt)

#ifndef AppVersion
  #error AppVersion is not defined (run make-bundle.ps1 -Installer)
#endif
#ifndef Edition
  #error Edition is not defined
#endif

; A pre-release (a version with "-", e.g. 2.0.0-alpha.1) is a program of its own: other AppId, folder, shortcut name and icon, so that it never
; replaces the released program (docs/release/2.0.0-alpha-phases.md, phase 0). The beta takes the place of the alpha: same AppId, folder and settings. Its settings folder is separate too (core/src/datapack.rs, PRERELEASE).
#define Alpha Pos("-", AppVersion) > 0
#if Pos("-alpha", AppVersion) > 0
  #define Stage "Alpha"
#else
  #define Stage "Beta"
#endif

#if Edition == "Lab" && Alpha
  #define AppName "SIMILERA Lab " + Stage
  #define AppIdGuid "{{6B0C7E52-3D1A-4C55-9E0B-2F8B4C1A7D03}"
  #define FullVersion AppVersion + "+lab"
  #define DirName "similera-lab-alpha"
  #define IconFile "similera-lab-" + LowerCase(Stage) + ".ico"
#elif Alpha
  #define AppName "SIMILERA " + Stage
  #define AppIdGuid "{{6B0C7E52-3D1A-4C55-9E0B-2F8B4C1A7D04}"
  #define FullVersion AppVersion
  #define DirName "SIMILERA-alpha"
  #define IconFile "similera-" + LowerCase(Stage) + ".ico"
#elif Edition == "Lab"
  #define AppName "SIMILERA Lab"
  #define AppIdGuid "{{6B0C7E52-3D1A-4C55-9E0B-2F8B4C1A7D01}"
  #define FullVersion AppVersion + "+lab"
  ; S-02: the folder name has no space and no capitals: {localappdata}\Programs\similera-lab
  #define DirName "similera-lab"
  #define IconFile "similera-lab.ico"
#else
  #define AppName "SIMILERA"
  #define AppIdGuid "{{6B0C7E52-3D1A-4C55-9E0B-2F8B4C1A7D02}"
  #define FullVersion AppVersion
  #define DirName "SIMILERA"
  #define IconFile "similera.ico"
#endif

[Setup]
AppId={#AppIdGuid}
AppName={#AppName}
AppVersion={#FullVersion}
AppVerName={#AppName} {#FullVersion}
AppPublisher=Sajid Muhaimin Choudhury
AppPublisherURL=https://sajidlab.org/similera/
AppCopyright=Copyright (c) 2026 Sajid Muhaimin Choudhury
; per user, no administrator rights (the lab-PC smoke test GP-2 starts the program without admin)
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#DirName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
UsePreviousAppDir=yes
LicenseFile={#RepoDir}\LICENSE
OutputDir={#OutputDir}
OutputBaseFilename=SIMILERA-{#FullVersion}-setup
SetupIconFile={#RepoDir}\similera\gui\assets\{#IconFile}
UninstallDisplayIcon={app}\similera.exe
UninstallDisplayName={#AppName} {#FullVersion}
Compression=lzma2/max
SolidCompression=yes
LZMANumBlockThreads=4
DiskSpanning=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern
; a program left running would keep files open: ask to close it
CloseApplications=yes
RestartApplications=no

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#RepoDir}\licenses\LICENSE.innosetup.txt"; DestDir: "{app}\LICENSES"; Flags: ignoreversion

#if Alpha && Stage == "Beta"
; the shortcuts of the alpha that this beta replaces
[InstallDelete]
Type: files; Name: "{autoprograms}\{#StringChange(AppName, 'Beta', 'Alpha')}.lnk"
Type: files; Name: "{autodesktop}\{#StringChange(AppName, 'Beta', 'Alpha')}.lnk"
#endif

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\similera.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\similera.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Run]
Filename: "{app}\similera.exe"; Description: "Start {#AppName}"; WorkingDir: "{app}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; files the program writes beside itself at run time (not the user's projects, which live in their own folders)
Type: filesandordirs; Name: "{app}\samples\logo-breaker\build"
Type: filesandordirs; Name: "{app}\samples\logo-breaker\runs"
Type: filesandordirs; Name: "{app}\samples\lab-station\build"
Type: filesandordirs; Name: "{app}\samples\lab-station\runs"
