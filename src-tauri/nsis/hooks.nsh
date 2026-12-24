!macro NSIS_HOOK_POSTINSTALL
  ; Force Windows Explorer to flush any stale cached shortcut/exe icons immediately
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  nsExec::ExecToStack 'ie4uinit.exe -show'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Preserve Startup entry and Apple Emoji font during in-place app updates (/UPDATE)
  IntCmp $UpdateMode 1 done_preun
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "MacMoji"
    ReadRegStr $0 HKLM "SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts" "Segoe UI Emoji (TrueType)"
    StrCmp $0 "AppleColorEmoji-Windows.ttf" 0 done_preun
      ExecWait '"$INSTDIR\macmoji.exe" --request-uninstall-font'
  done_preun:
!macroend
