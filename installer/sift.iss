; sift Windows installer (Inno Setup 6), ported from scrub's installer/scrub.iss.
; CI builds it (.github/workflows/ci.yml). By hand on Windows, after packaging into dist\sift:
;   ISCC.exe /DAppVersion=X.Y.Z /DPkgDir=..\dist\sift installer\sift.iss
;
; Per-user by default (no admin, %LOCALAPPDATA%\Programs\sift); the wizard
; offers all users too. Adds a Start menu entry, Win+R "sift", and Explorer's
; "Open in sift" on folders, drives and folder backgrounds. The updater
; (src/update.rs) runs this silently with /CURRENTUSER or /ALLUSERS.
;
; AppId must never change: it's how Windows recognizes upgrades/uninstall.

#ifndef AppVersion
  #define AppVersion "0.0.0-dev"
#endif
; The packaged folder: sift.exe, libmpv-2.dll, libmpv-LICENSE.LGPL.txt
; (what CI's Package step and scripts/package-windows.sh put together).
#ifndef PkgDir
  #define PkgDir "..\dist\sift"
#endif

[Setup]
AppId={{7C3E2B9A-51D4-4E0B-9A8F-5B1F2C6D8E41}
AppName=sift
AppVersion={#AppVersion}
AppVerName=sift {#AppVersion}
AppPublisher=sift
AppPublisherURL=https://github.com/Gabriel-is/sift
DefaultDirName={autopf}\sift
DefaultGroupName=sift
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=sift-{#AppVersion}-windows-x64-setup
SetupIconFile=..\assets\sift.ico
UninstallDisplayIcon={app}\sift.exe
UninstallDisplayName=sift
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
ChangesAssociations=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "explorermenu"; Description: "Add ""Open in sift"" to folders and drives in Explorer's right-click menu"; GroupDescription: "Explorer:"

[Files]
Source: "{#PkgDir}\sift.exe"; DestDir: "{app}"; Flags: ignoreversion
; mpv's official LGPL build (scripts\fetch-libmpv.ps1), its own DLL so it can be swapped.
Source: "{#PkgDir}\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PkgDir}\libmpv-LICENSE.LGPL.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\sift"; Filename: "{app}\sift.exe"; Comment: "sift file explorer"
Name: "{autodesktop}\sift"; Filename: "{app}\sift.exe"; Comment: "sift file explorer"; Tasks: desktopicon

[Registry]
; Win+R -> "sift"
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\sift.exe"; ValueType: string; ValueName: ""; ValueData: "{app}\sift.exe"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\sift.exe"; ValueType: string; ValueName: "Path"; ValueData: "{app}"

; Explorer: "Open in sift" on a folder, a drive, and the empty space inside a folder.
Root: HKA; Subkey: "Software\Classes\Directory\shell\sift"; ValueType: string; ValueName: ""; ValueData: "Open in sift"; Flags: uninsdeletekey; Tasks: explorermenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\sift"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\sift.exe,0"; Tasks: explorermenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\sift\command"; ValueType: string; ValueName: ""; ValueData: """{app}\sift.exe"" ""%V"""; Tasks: explorermenu
Root: HKA; Subkey: "Software\Classes\Drive\shell\sift"; ValueType: string; ValueName: ""; ValueData: "Open in sift"; Flags: uninsdeletekey; Tasks: explorermenu
Root: HKA; Subkey: "Software\Classes\Drive\shell\sift"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\sift.exe,0"; Tasks: explorermenu
Root: HKA; Subkey: "Software\Classes\Drive\shell\sift\command"; ValueType: string; ValueName: ""; ValueData: """{app}\sift.exe"" ""%V"""; Tasks: explorermenu
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\sift"; ValueType: string; ValueName: ""; ValueData: "Open in sift"; Flags: uninsdeletekey; Tasks: explorermenu
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\sift"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\sift.exe,0"; Tasks: explorermenu
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\sift\command"; ValueType: string; ValueName: ""; ValueData: """{app}\sift.exe"" ""%V"""; Tasks: explorermenu

[Run]
Filename: "{app}\sift.exe"; Description: "{cm:LaunchProgram,sift}"; Flags: nowait postinstall skipifsilent
