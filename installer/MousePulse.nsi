Unicode true
RequestExecutionLevel user
SetCompressor /SOLID zlib
ManifestDPIAware true
AllowSkipFiles off
Name "MousePulse"
OutFile "${DIST}\MousePulse-Setup.exe"
BrandingText "MousePulse  ${APPVERSION}"
VIProductVersion "${APPVERSION}.0"
VIAddVersionKey "ProductName" "MousePulse"
VIAddVersionKey "FileDescription" "MousePulse Setup"
VIAddVersionKey "FileVersion" "${APPVERSION}"
VIAddVersionKey "ProductVersion" "${APPVERSION}"
VIAddVersionKey "LegalCopyright" "MousePulse contributors"

!include "MUI2.nsh"
!include "x64.nsh"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\MousePulse"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"

!define MUI_WELCOMEPAGE_TEXT "$(InstallInfo)"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "$(RemovalInfo)"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Russian"

LangString InstallInfo ${LANG_ENGLISH} "Install MousePulse for the current user in:$\r$\n$INSTDIR$\r$\n$\r$\nA shortcut will be added to the Start menu. Your local history and preferences will be kept."
LangString InstallInfo ${LANG_RUSSIAN} "MousePulse будет установлен для текущего пользователя в папку$\r$\n$INSTDIR$\r$\n$\r$\nВ меню «Пуск» появится ярлык приложения. Локальная история и настройки сохранятся."
LangString RemovalInfo ${LANG_ENGLISH} "Remove MousePulse, its shortcut and startup entry? Your local history and preferences will remain in $LOCALAPPDATA\MousePulse."
LangString RemovalInfo ${LANG_RUSSIAN} "Удалить MousePulse, ярлык и запись автозапуска? Локальная история и настройки останутся в папке $LOCALAPPDATA\MousePulse."
LangString Busy ${LANG_ENGLISH} "Close MousePulse from the tray, including any demo instance or other setup window, then try again."
LangString Busy ${LANG_RUSSIAN} "Завершите MousePulse через меню в трее, закройте демоверсию и другие окна установщика, затем повторите попытку."
LangString WrongOS ${LANG_ENGLISH} "MousePulse requires 64-bit Windows."
LangString WrongOS ${LANG_RUSSIAN} "Для MousePulse требуется 64-разрядная Windows."
LangString Failed ${LANG_ENGLISH} "The operation could not be completed. Check the installation directory and file permissions."
LangString Failed ${LANG_RUSSIAN} "Не удалось завершить операцию. Проверьте папку установки и права на файлы."

; Keep both handles until process exit, preventing a launch during replacement.
!macro Acquire name
    System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\${name}") p .r0 ?e'
    Pop $1
    ${If} $0 == 0
    ${OrIf} $1 == 183
        MessageBox MB_ICONEXCLAMATION|MB_OK "$(Busy)" /SD IDOK
        SetErrorLevel 2
        Abort
    ${EndIf}
!macroend

!macro UserInstall
    SetShellVarContext current
    SetRegView 64
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\MousePulse"
    !insertmacro Acquire "MousePulse.0.1"
    !insertmacro Acquire "MousePulse.Demo.0.1"
!macroend

Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_ICONSTOP|MB_OK "$(WrongOS)" /SD IDOK
        SetErrorLevel 3
        Abort
    ${EndIf}
    !insertmacro UserInstall
FunctionEnd

Function un.onInit
    !insertmacro UserInstall
FunctionEnd

!macro CheckResult
    ${If} ${Errors}
        MessageBox MB_ICONSTOP|MB_OK "$(Failed)" /SD IDOK
        SetErrorLevel 4
        Abort
    ${EndIf}
!macroend

Section
    ClearErrors
    SetOutPath "$INSTDIR"
    !insertmacro CheckResult
    File "${DIST}\MousePulse.exe"
    File "${DIST}\LICENSE"
    File "${DIST}\THIRD-PARTY.txt"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    !insertmacro CheckResult
    CreateShortcut "$SMPROGRAMS\MousePulse.lnk" "$INSTDIR\MousePulse.exe"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "MousePulse"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${APPVERSION}"
    WriteRegStr HKCU "${UNINSTALL}" "Publisher" "MousePulse contributors"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\MousePulse.exe,0"
    WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
    WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
    !insertmacro CheckResult
SectionEnd

Section "Uninstall"
    ; Delete only this installation's files. Never recurse or touch the SQLite directory.
    ClearErrors
    Delete "$INSTDIR\MousePulse.exe"
    !insertmacro CheckResult
    Delete "$INSTDIR\THIRD-PARTY.txt"
    Delete "$INSTDIR\LICENSE"
    Delete "$SMPROGRAMS\MousePulse.lnk"
    ReadRegStr $0 HKCU "${RUN}" "MousePulse"
    ${If} $0 == '"$INSTDIR\MousePulse.exe"'
    ${OrIf} $0 == "$INSTDIR\MousePulse.exe"
        DeleteRegValue HKCU "${RUN}" "MousePulse"
    ${EndIf}
    DeleteRegKey HKCU "${UNINSTALL}"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
SectionEnd
