Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define PRODUCT "Dawkly Iced Preview"
!define EXE "dawkly-preview.exe"
!define ID "com.dawly.timetable.IcedPreview"
!define APPKEY "Software\Classes\AppUserModelId\${ID}"
!define REMOVEKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ID}"
!define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"

Name "${PRODUCT}"
Icon "..\..\src-tauri\icons\icon.ico"
UninstallIcon "..\..\src-tauri\icons\icon.ico"
OutFile "..\..\target\release\Dawkly-Iced-Preview-Setup.exe"
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

; Avoid overwriting a running binary or forcing a shutdown with edits pending.
!macro RequireClosed
  IfFileExists "$INSTDIR\${EXE}" 0 ready
  System::Call 'kernel32::CreateFileW(w "$INSTDIR\${EXE}", i 0x40000000, i 0, p 0, i 3, i 0, p 0) p.r0'
  IntPtrCmp $0 -1 busy
  System::Call 'kernel32::CloseHandle(p r0)'
  Goto ready
  busy:
    MessageBox MB_OK|MB_ICONSTOP "Quit ${PRODUCT} from the tray before continuing." /SD IDOK
    SetErrorLevel 1
    Abort
  ready:
!macroend

Function .onInit
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${PRODUCT}"
  !insertmacro RequireClosed
FunctionEnd

Function un.onInit
  StrCmp $INSTDIR "$LOCALAPPDATA\Programs\${PRODUCT}" +2
    Abort
  !insertmacro RequireClosed
FunctionEnd

Section
  SetOutPath "$INSTDIR"
  File "..\..\target\release\${EXE}"
  File "..\..\crates\dawkly-desktop\assets\emoji-LICENSE.txt"
  File "..\..\crates\dawkly-desktop\assets\flags-LICENSE.txt"
  WriteUninstaller "$INSTDIR\uninstall-iced.exe"
  CreateShortCut "$SMPROGRAMS\${PRODUCT}.lnk" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${APPKEY}" "DisplayName" "${PRODUCT}"
  WriteRegStr HKCU "${APPKEY}" "IconUri" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${REMOVEKEY}" "DisplayName" "${PRODUCT}"
  WriteRegStr HKCU "${REMOVEKEY}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${REMOVEKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${REMOVEKEY}" "UninstallString" '"$INSTDIR\uninstall-iced.exe"'
  WriteRegDWORD HKCU "${REMOVEKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${REMOVEKEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  ReadRegStr $0 HKCU "${RUNKEY}" "${PRODUCT}"
  StrCmp $0 '"$INSTDIR\${EXE}" --autostart' 0 +2
    DeleteRegValue HKCU "${RUNKEY}" "${PRODUCT}"
  ReadRegStr $0 HKCU "${APPKEY}" "IconUri"
  StrCmp $0 "$INSTDIR\${EXE}" 0 +2
    DeleteRegKey HKCU "${APPKEY}"
  ReadRegStr $0 HKCU "${REMOVEKEY}" "InstallLocation"
  StrCmp $0 "$INSTDIR" 0 +3
    Delete "$SMPROGRAMS\${PRODUCT}.lnk"
    DeleteRegKey HKCU "${REMOVEKEY}"
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\emoji-LICENSE.txt"
  Delete "$INSTDIR\flags-LICENSE.txt"
  Delete "$INSTDIR\uninstall-iced.exe"
  RMDir "$INSTDIR"
SectionEnd
