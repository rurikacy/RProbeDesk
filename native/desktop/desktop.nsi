Unicode true
ManifestDPIAware true
RequestExecutionLevel user
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "WordFunc.nsh"
!include "x64.nsh"
!define ARP "Software\Microsoft\Windows\CurrentVersion\Uninstall\RProbeDesk"
!define WEBVIEW "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
Name "RProbeDesk"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\RProbeDesk"
InstallDirRegKey HKCU "${ARP}" "InstallLocation"
Icon "..\..\app\src\desktopMain\resources\rprobedesk.ico"
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "RProbeDesk"
VIAddVersionKey CompanyName "Rurikacy"
VIAddVersionKey FileDescription "RProbeDesk Windows installer"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright "AGPL-3.0-only"
AutoCloseWindow true
Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
Var UpdatePID

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "64-bit Windows required." /SD IDOK
    Abort
  ${EndIf}
  ReadRegStr $0 HKLM "${WEBVIEW}" "pv"
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKCU "${WEBVIEW}" "pv"
    ${If} $0 == ""
    ${OrIf} $0 == "0.0.0.0"
      MessageBox MB_OK|MB_ICONSTOP "Please install Microsoft Edge WebView2 Runtime." /SD IDOK
      Abort
    ${EndIf}
  ${EndIf}
  ReadRegStr $0 HKCU "${ARP}" "DisplayVersion"
  ${VersionCompare} "$0" "${VERSION}" $1
  ${If} $1 == 1
    MessageBox MB_OK|MB_ICONSTOP "A newer RProbeDesk version is installed." /SD IDOK
    Abort
  ${EndIf}
  ${GetParameters} $0
  ${GetOptions} $0 "/UPDATEPID=" $UpdatePID
  IfErrors done
  System::Call 'kernel32::OpenProcess(i 0x100000, i 0, i $UpdatePID) p.r1 ?e'
  Pop $2
  ${If} $1 != 0
    System::Call 'kernel32::WaitForSingleObject(p r1, i 60000) i.r2'
    System::Call 'kernel32::CloseHandle(p r1)'
    ${If} $2 != 0
      Abort
    ${EndIf}
  ${ElseIf} $2 != 87
    ; ERROR_INVALID_PARAMETER means the process has already exited.
    Abort
  ${EndIf}
  done:
FunctionEnd

Section
  ; Extract everything before moving the existing installation.
  ClearErrors
  SetOutPath "$INSTDIR"
  IfErrors stop
  GetTempFileName $0 "$INSTDIR"
  IfErrors stop
  Delete "$0"
  SetOutPath "$0"
  IfErrors stop
  File /r "${STAGE}\*"
  WriteUninstaller "$0\uninstall.exe"
  SetOutPath "$INSTDIR"
  IfErrors failed
  StrCpy $1 "$0.old"
  IfFileExists "$INSTDIR\app\*.*" 0 activate
  IfFileExists "$INSTDIR\app\RProbeDesk.exe" 0 failed
  IfFileExists "$INSTDIR\app\uninstall.exe" 0 failed
  Rename "$INSTDIR\app" "$1"
  IfErrors failed
  activate:
  Rename "$0" "$INSTDIR\app"
  IfErrors rollback
  WriteRegStr HKCU "${ARP}" "DisplayName" "RProbeDesk"
  WriteRegStr HKCU "${ARP}" "Publisher" "Rurikacy"
  WriteRegStr HKCU "${ARP}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${ARP}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${ARP}" "DisplayIcon" "$INSTDIR\app\RProbeDesk.exe"
  WriteRegStr HKCU "${ARP}" "UninstallString" '"$INSTDIR\app\uninstall.exe"'
  SetOutPath "$INSTDIR\app"
  CreateShortCut "$SMPROGRAMS\RProbeDesk.lnk" "$INSTDIR\app\RProbeDesk.exe"
  CreateShortCut "$DESKTOP\RProbeDesk.lnk" "$INSTDIR\app\RProbeDesk.exe"
  IfFileExists "$1\uninstall.exe" 0 done
  RMDir /r "$1"
  Goto done
  rollback:
  Rename "$1" "$INSTDIR\app"
  failed:
  RMDir /r "$0"
  stop:
  MessageBox MB_OK|MB_ICONSTOP "Could not install RProbeDesk. Close RProbeDesk and retry." /SD IDOK
  Abort
  done:
SectionEnd

Function .onInstSuccess
  Exec '"$INSTDIR\app\RProbeDesk.exe"'
FunctionEnd

Section "Uninstall"
  ReadRegStr $0 HKCU "${ARP}" "InstallLocation"
  StrCmp "$0\app" "$INSTDIR" 0 invalid
  Delete "$SMPROGRAMS\RProbeDesk.lnk"
  Delete "$DESKTOP\RProbeDesk.lnk"
  DeleteRegKey HKCU "${ARP}"
  RMDir /r "$INSTDIR"
  RMDir "$0"
  Goto done
  invalid:
  Abort
  done:
SectionEnd
