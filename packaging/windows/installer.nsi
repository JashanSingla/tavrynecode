; Tavryne Code's Windows installer: one .exe that installs for the current user (no admin).
;   makensis /DBUILD=v0.0.1-pre.1 /DEXE=path\TavryneCode.exe /DOUT=dist\Tavryne Code-Setup.exe packaging\windows\installer.nsi
;
; It does what install.ps1 does, so either can install or replace the other: the app in
; %USERPROFILE%\.tavrynecode\app (where Tavryne Code updates itself), a Start Menu shortcut (so
; Windows Search finds "Tavryne Code"), a Desktop shortcut, and an entry in Settings > Apps
; with a working Uninstall. Settings and the session in %APPDATA%\TavryneCode-GPUI are kept.
; An option on the components page (on by default) adds "Open with Tavryne Code" to Explorer:
; TavryneCode.exe --register-shell does it, so the list of file types lives in src/shell.rs.
;
; The folder is outside AppData on purpose: from a packaged (MSIX) host, writes to
; AppData\Local are redirected into that host's private folder.

!ifndef BUILD
  !error "pass /DBUILD=v0.0.1-pre.1"
!endif
!ifndef EXE
  !error "pass /DEXE=path\to\TavryneCode.exe"
!endif
!ifndef OUT
  !define OUT "Tavryne Code-${BUILD}-windows-x64-setup.exe"
!endif

Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma
; The whole exe in one window: LZMA finds more repeats than with the default 8 MB.
SetCompressorDictSize 64

!define APP "Tavryne Code"
!define REGKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Tavryne Code"

Name "${APP}"
Caption "${APP} setup"
BrandingText "${BUILD}"
OutFile "${OUT}"
InstallDir "$PROFILE\.tavrynecode\app"

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "Sections.nsh"

!define MUI_ICON "..\..\assets\icon.ico"
!define MUI_UNICON "..\..\assets\icon.ico"
!define MUI_ABORTWARNING

!define MUI_WELCOMEPAGE_TITLE "Install ${APP}"
!define MUI_WELCOMEPAGE_TEXT "A native code editor that runs as one process.$\r$\n$\r$\nThis installs build ${BUILD} for your Windows account only. No administrator rights are needed.$\r$\n$\r$\nTavryne Code goes in $INSTDIR and updates itself there. Your settings are kept."
!insertmacro MUI_PAGE_WELCOME
!define MUI_COMPONENTSPAGE_SMALLDESC
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\TavryneCode.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open Tavryne Code"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; A running Tavryne Code from this folder keeps the exe locked.
!macro StopRunning
  nsExec::Exec `powershell.exe -NoProfile -NonInteractive -Command "Get-Process Tavryne Code -ErrorAction SilentlyContinue | Where-Object { $$_.Path -and $$_.Path.StartsWith('$INSTDIR', 'OrdinalIgnoreCase') } | Stop-Process -Force"`
  Pop $0
  Sleep 300
!macroend

Section "Tavryne Code" SecApp
  SectionIn RO
  !insertmacro StopRunning
  SetOutPath "$INSTDIR"
  File "/oname=TavryneCode.exe" "${EXE}"
  ; What the last self-update left behind.
  Delete "$INSTDIR\TavryneCode.exe.old"
  Delete "$INSTDIR\TavryneCode.exe.new"
  ; install.ps1's uninstaller, replaced by this one.
  Delete "$INSTDIR\uninstall.ps1"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  SetOutPath "$PROFILE"
  CreateShortcut "$SMPROGRAMS\Tavryne Code.lnk" "$INSTDIR\TavryneCode.exe" "" "$INSTDIR\TavryneCode.exe" 0 SW_SHOWNORMAL "" "Tavryne Code - lightweight native code editor"
  CreateShortcut "$DESKTOP\Tavryne Code.lnk" "$INSTDIR\TavryneCode.exe" "" "$INSTDIR\TavryneCode.exe" 0 SW_SHOWNORMAL "" "Tavryne Code - lightweight native code editor"

  WriteRegStr HKCU "${REGKEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${REGKEY}" "DisplayVersion" "${BUILD}"
  WriteRegStr HKCU "${REGKEY}" "Publisher" "Jashan Singla"
  WriteRegStr HKCU "${REGKEY}" "DisplayIcon" "$INSTDIR\TavryneCode.exe,0"
  WriteRegStr HKCU "${REGKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${REGKEY}" "URLInfoAbout" "https://github.com/JashanSingla/tavrynecode"
  WriteRegStr HKCU "${REGKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${REGKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${REGKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${REGKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${REGKEY}" "EstimatedSize" "$0"

  ; The shell caches a shortcut's icon by path: a reinstall with a new icon kept the
  ; old one on the taskbar and in Start until this.
  nsExec::Exec '"$SYSDIR\ie4uinit.exe" -show'
  Pop $0
SectionEnd

; Right-click "Open with Tavryne Code" on files and folders, and Tavryne Code in "Open with" for
; code and text files (the default where no app opens a type yet). Settings > Windows
; turns it on and off later.
Section "Open with Tavryne Code in Explorer" SecShell
  ExecWait '"$INSTDIR\TavryneCode.exe" --register-shell'
SectionEnd

; A reinstall without the option takes the entries away again.
Function .onInstSuccess
  ${IfNot} ${SectionIsSelected} ${SecShell}
    ExecWait '"$INSTDIR\TavryneCode.exe" --unregister-shell'
  ${EndIf}
FunctionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecApp} "The editor, a Start Menu and a Desktop shortcut."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecShell} "Open files by double-click or the right-click menu: adds $\"Open with Tavryne Code$\" to Explorer and Tavryne Code to Open with for .js, .ts, .json, .html, .css, .py and other code files."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  !insertmacro StopRunning
  ExecWait '"$INSTDIR\TavryneCode.exe" --unregister-shell'
  Delete "$SMPROGRAMS\Tavryne Code.lnk"
  Delete "$DESKTOP\Tavryne Code.lnk"
  Delete "$INSTDIR\TavryneCode.exe"
  Delete "$INSTDIR\TavryneCode.exe.old"
  Delete "$INSTDIR\TavryneCode.exe.new"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${REGKEY}"
SectionEnd
