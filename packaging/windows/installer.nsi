Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include LogicLib.nsh
!include FileFunc.nsh

!define APP_ID "dev.arnab.tether"
!define INSTALL_GUID "f0f7f4c8-2f53-5a9d-b198-f4ef402f4606"
!define INSTALL_KEY "Software\${INSTALL_GUID}"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${INSTALL_GUID}"
!define NOTIFICATION_KEY "Software\Classes\AppUserModelId\${APP_ID}"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"

Name "Tether"
Icon "${ICON}"
UninstallIcon "${ICON}"
OutFile "${OUT}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Tether"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "Tether installer"
VIAddVersionKey "LegalCopyright" "Arnab Chakraborty"

Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Function .onInit
  ReadRegStr $INSTDIR HKCU "${INSTALL_KEY}" "InstallLocation"
  ${If} $INSTDIR == ""
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\tether"
  ${EndIf}
FunctionEnd

!macro CloseTether
  StrCpy $0 0
  ${DoWhile} ${FileExists} "$INSTDIR\tether.exe"
    ClearErrors
    Delete "$INSTDIR\tether.exe"
    ${IfNot} ${Errors}
      ${ExitDo}
    ${EndIf}
    ${If} $0 == 20
      nsExec::Exec 'taskkill /F /IM tether.exe'
    ${ElseIf} $0 > 40
      SetErrorLevel 2
      Abort "Tether is still running. Quit it from the tray and try again."
    ${EndIf}
    IntOp $0 $0 + 1
    Sleep 250
  ${Loop}
!macroend

Section
  SetShellVarContext current
  !insertmacro CloseTether
  ${If} ${FileExists} "$INSTDIR\resources\app.asar"
    RMDir /r "$INSTDIR"
  ${EndIf}
  SetOutPath "$INSTDIR"
  File "/oname=tether.exe" "${BINARY}"
  File "/oname=tether.ico" "${ICON}"
  WriteUninstaller "$INSTDIR\Uninstall Tether.exe"

  CreateShortCut "$SMPROGRAMS\Tether.lnk" "$INSTDIR\tether.exe"
  ${IfNot} ${Silent}
    CreateShortCut "$DESKTOP\Tether.lnk" "$INSTDIR\tether.exe"
  ${EndIf}

  WriteRegStr HKCU "${INSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${NOTIFICATION_KEY}" "DisplayName" "Tether"
  WriteRegStr HKCU "${NOTIFICATION_KEY}" "IconUri" "$INSTDIR\tether.ico"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Tether"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\tether.ico"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Arnab"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall Tether.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall Tether.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1

  ${GetParameters} $1
  ClearErrors
  ${GetOptions} $1 "--force-run" $2
  ${IfNot} ${Errors}
  ${OrIfNot} ${Silent}
    Exec '"$INSTDIR\tether.exe"'
  ${EndIf}
SectionEnd

Section Uninstall
  SetShellVarContext current
  !insertmacro CloseTether
  Delete "$INSTDIR\tether.ico"
  Delete "$INSTDIR\Uninstall Tether.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Tether.lnk"
  Delete "$DESKTOP\Tether.lnk"
  DeleteRegValue HKCU "${RUN_KEY}" "${APP_ID}"
  DeleteRegKey HKCU "${NOTIFICATION_KEY}"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${INSTALL_KEY}"
SectionEnd
