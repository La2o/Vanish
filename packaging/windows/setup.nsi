Unicode True
RequestExecutionLevel user
ManifestDPIAware True
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!define APP "Vanish.exe"
!define ARP "Software\Microsoft\Windows\CurrentVersion\Uninstall\La2o.Vanish"
!define DIR "..\..\dist\Vanish-${VERSION}-windows-x64"
!define VANISH_DEFAULT "$LOCALAPPDATA\Programs\Vanish"
Name "Vanish"
OutFile "..\..\dist\Vanish-Windows-x64-Setup.exe"
InstallDir "${VANISH_DEFAULT}"
BrandingText "Vanish ${VERSION} - Created by La2o"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Vanish"
VIAddVersionKey "FileDescription" "Vanish Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright 2026 La2o and contributors"
!define MUI_ICON "..\..\icons\icon.ico"
!define MUI_UNICON "..\..\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TEXT "Install Vanish ${VERSION} and its command line tool for your Windows account.$\r$\n$\r$\nClose Vanish and eject any Ghost Drives before upgrading. Your past scans stay on this PC.$\r$\n$\r$\nFree for personal use. Commercial use requires a paid written license."
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP}"
!define MUI_FINISHPAGE_RUN_TEXT "Open Vanish"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${DIR}\LICENSE.md"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "This build needs 64-bit Windows." /SD IDOK
    Abort
  ${EndIf}
  ; A custom /D path is reserved for silent unpacking into an empty directory.
  StrCmp $INSTDIR "${VANISH_DEFAULT}" done
  IfSilent +2 0
  Abort
  IfFileExists "$INSTDIR\*.*" 0 done
  Abort
  done:
FunctionEnd

Section "Vanish"
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  SetOverwrite on
  File "${DIR}\Vanish.exe"
  File "${DIR}\vanish-cli.exe"
  File "${DIR}\LICENSE.md"
  File "${DIR}\COMMERCIAL.md"
  File "${DIR}\CLA.md"
  File "${DIR}\README.md"
  File "${DIR}\THIRD-PARTY-NOTICES.txt"
  File "${DIR}\SHA256SUMS.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  StrCmp $INSTDIR "${VANISH_DEFAULT}" 0 done
  CreateShortcut "$SMPROGRAMS\Vanish.lnk" "$INSTDIR\${APP}"
  WriteRegStr HKCU "${ARP}" "DisplayName" "Vanish"
  WriteRegStr HKCU "${ARP}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${ARP}" "Publisher" "La2o"
  WriteRegStr HKCU "${ARP}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${ARP}" "DisplayIcon" '"$INSTDIR\${APP}",0'
  WriteRegStr HKCU "${ARP}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${ARP}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${ARP}" "NoModify" 1
  WriteRegDWORD HKCU "${ARP}" "NoRepair" 1
  done:
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  IfFileExists "$INSTDIR\Vanish.exe" +2
  Abort
  Delete "$INSTDIR\Vanish.exe"
  IfErrors 0 +2
  Abort
  Delete "$INSTDIR\vanish-cli.exe"
  Delete "$INSTDIR\LICENSE.md"
  Delete "$INSTDIR\COMMERCIAL.md"
  Delete "$INSTDIR\CLA.md"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
  Delete "$INSTDIR\SHA256SUMS.txt"
  Delete "$INSTDIR\Uninstall.exe"
  StrCmp $INSTDIR "${VANISH_DEFAULT}" 0 done
  Delete "$SMPROGRAMS\Vanish.lnk"
  DeleteRegKey HKCU "${ARP}"
  done:
  RMDir "$INSTDIR"
SectionEnd
