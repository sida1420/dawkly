!macro NSIS_HOOK_PREUNINSTALL
  ; Preserve the entry on upgrade and leave a different installation's entry alone.
  StrCmp $UpdateMode 1 dawkly_login_done
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\${BUNDLEID}"
  ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Dawkly"
  StrCmp $0 '$\"$INSTDIR\dawkly.exe$\" --autostart' 0 dawkly_login_done
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Dawkly"
dawkly_login_done:
!macroend
