!macro NSIS_HOOK_POSTINSTALL
  ; Force Windows Explorer to flush any stale cached shortcut/exe icons immediately
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  nsExec::ExecToStack 'ie4uinit.exe -show'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Remove Windows Startup entry if present
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "MacMoji"
  ; Revert Windows system emoji font back to seguiemj.ttf cleanly without flashing console windows
  ReadRegStr $0 HKLM "SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts" "Segoe UI Emoji (TrueType)"
  StrCmp $0 "AppleColorEmoji-Windows.ttf" 0 +2
    ExecWait '"$INSTDIR\macmoji.exe" --request-uninstall-font'
!macroend
