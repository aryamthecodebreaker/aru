; Taken into Tauri's installer. Before Aru goes for good (not for an update),
; it takes its hooks out of Claude Code and the other agents: src/goodbye.rs.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --aru-goodbye'
  ${EndIf}
!macroend

; For whoever removes it without a window, like "winget uninstall --silent".
!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr SHCTX "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
!macroend
