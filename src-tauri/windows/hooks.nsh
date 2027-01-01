; Taken into Tauri's installer. Before Aru goes for good (not for an update),
; it takes its hooks out of Claude Code and the other agents, and its sign-ins
; out of Windows: src/goodbye.rs. An installer that puts another version in its
; place runs it where it is; anything else runs a copy from a temporary folder.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ${If} $EXEDIR == $INSTDIR
      ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --aru-goodbye --replaced'
    ${Else}
      ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --aru-goodbye'
    ${EndIf}
  ${EndIf}
  Delete "$INSTDIR\first-start"
!macroend

; Where there was no Aru, it asks before it opens what an earlier one left
; (src/leftovers.rs).
!macro NSIS_HOOK_PREINSTALL
  ${IfNot} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
  ${AndIf} $UpdateMode <> 1
    FileOpen $0 "$INSTDIR\first-start" w
    FileClose $0
  ${EndIf}
!macroend

; For whoever removes it without a window, like "winget uninstall --silent".
!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr SHCTX "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
!macroend
