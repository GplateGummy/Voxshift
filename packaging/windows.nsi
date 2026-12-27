; The Windows installer. No administrator needed: it installs for one user.
; makensis -DVERSION=0.6.1 -DBIN=<folder with the exe files> -DOUT=<file> windows.nsi
; "/S" installs without questions. "/UPDATE" is added when Voxshift updates itself.

; 64-bit, like Voxshift itself.
Target amd64-unicode
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "Sections.nsh"
!include "nsDialogs.nsh"

Name "Voxshift"
OutFile "${OUT}"
RequestExecutionLevel user
SetCompressor /SOLID lzma
InstallDir "$LOCALAPPDATA\Programs\Voxshift"
InstallDirRegKey HKCU "Software\Voxshift" "Folder"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Voxshift"
VIAddVersionKey "FileDescription" "Voxshift installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT licence"

!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voxshift"
!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_WELCOMEFINISHPAGE_BITMAP "..\assets\installer.bmp"
BrandingText "Voxshift ${VERSION}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\voxshift-app.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open Voxshift"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
Page custom CablePage
!define MUI_PAGE_CUSTOMFUNCTION_SHOW NoBack
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "This removes Voxshift, its settings and the voices it downloaded. Your projects stay on your PC."
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Var Update

; Windows doesn't let anyone write to a program that is running.
!macro WaitUntilClosed UN
Function ${UN}WaitUntilClosed
  StrCpy $1 0
  again:
    IfFileExists "$INSTDIR\voxshift-app.exe" 0 free
    ClearErrors
    FileOpen $0 "$INSTDIR\voxshift-app.exe" a
    IfErrors 0 closed
    IntOp $1 $1 + 1
    IntCmp $1 60 0 wait 0
    IfSilent give_up
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Voxshift is still open. Close it, then press Retry." IDRETRY retry
  give_up:
    Abort
  retry:
    StrCpy $1 0
  wait:
    Sleep 250
    Goto again
  closed:
    FileClose $0
  free:
FunctionEnd
!macroend
!insertmacro WaitUntilClosed ""
!insertmacro WaitUntilClosed "un."

; Asks for VB-CABLE and links to it. Voxshift never installs it by itself.
; Every PC that can run Voxshift needs VBCABLE_Setup_x64, also ARM ones. The other setup is for 32-bit Windows.
Function CablePage
  StrCmp $Update 1 0 ask
    Abort
  ask:
  ; Ends with 0 when there already is a virtual cable.
  nsExec::Exec '"$INSTDIR\voxshift.exe" cable-found'
  Pop $0
  StrCmp $0 "0" 0 show
    Abort
  show:
  !insertmacro MUI_HEADER_TEXT "Let others hear you" "One more free program is needed: VB-CABLE."
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 28u "Voxshift is installed. For Discord and games, it also needs VB-CABLE. It acts as your microphone there. Without it, only you can hear your voices and sounds."
  Pop $0
  ${NSD_CreateLabel} 0 34u 100% 10u "1.  Press the button and download VB-CABLE for Windows."
  Pop $0
  ${NSD_CreateLabel} 0 47u 100% 10u "2.  Extract the zip file."
  Pop $0
  ${NSD_CreateLabel} 0 60u 100% 18u "3.  Right-click VBCABLE_Setup_x64 (not VBCABLE_Setup)$\r$\n     and choose Run as administrator."
  Pop $0
  ${NSD_CreateLabel} 0 82u 100% 10u "4.  Restart your PC."
  Pop $0
  ${NSD_CreateButton} 0 97u 90u 16u "Get VB-CABLE"
  Pop $0
  ${NSD_OnClick} $0 OpenCable
  ${NSD_CreateLabel} 0 119u 100% 20u "VB-CABLE is made by VB-Audio (vb-cable.com). It is donationware: you can use it for free, and donations are welcome."
  Pop $0
  ; Voxshift is already installed, so there is nothing to go back to or to cancel.
  GetDlgItem $0 $HWNDPARENT 3
  EnableWindow $0 0
  GetDlgItem $0 $HWNDPARENT 2
  EnableWindow $0 0
  nsDialogs::Show
FunctionEnd

Function NoBack
  GetDlgItem $0 $HWNDPARENT 3
  EnableWindow $0 0
FunctionEnd

Function OpenCable
  Pop $0
  ExecShell "open" "https://vb-audio.com/Cable/"
FunctionEnd

Section "Voxshift" SecApp
  SectionIn RO
  Call WaitUntilClosed
  SetOutPath "$INSTDIR"
  File "${BIN}\voxshift-app.exe"
  File "${BIN}\voxshift.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "Software\Voxshift" "Folder" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}" "DisplayName" "Voxshift"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\voxshift-app.exe"
  WriteRegStr HKCU "${UNINST}" "Publisher" "GplateGummy"
  WriteRegStr HKCU "${UNINST}" "URLInfoAbout" "https://github.com/GplateGummy/Voxshift"
  WriteRegStr HKCU "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST}" "EstimatedSize" "$0"
SectionEnd

Section "Start menu shortcut" SecStart
  CreateShortcut "$SMPROGRAMS\Voxshift.lnk" "$INSTDIR\voxshift-app.exe"
SectionEnd

Section "Desktop shortcut" SecDesktop
  CreateShortcut "$DESKTOP\Voxshift.lnk" "$INSTDIR\voxshift-app.exe"
SectionEnd

Function .onInit
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  IfErrors not_update
    ; Shortcuts you removed stay away.
    StrCpy $Update 1
    !insertmacro UnselectSection ${SecStart}
    !insertmacro UnselectSection ${SecDesktop}
  not_update:
FunctionEnd

Function .onInstSuccess
  StrCmp $Update 1 0 end
    Exec '"$INSTDIR\voxshift-app.exe"'
  end:
FunctionEnd

Section "Uninstall"
  Call un.WaitUntilClosed
  ; Settings, downloaded voices and the voxshift command. Projects are never touched.
  nsExec::Exec '"$INSTDIR\voxshift.exe" uninstall-data'
  Pop $0
  Delete "$INSTDIR\voxshift-app.exe"
  Delete "$INSTDIR\voxshift.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Voxshift.lnk"
  Delete "$DESKTOP\Voxshift.lnk"
  DeleteRegKey HKCU "${UNINST}"
  DeleteRegKey HKCU "Software\Voxshift"
SectionEnd
