; Modules are installed by Dendro, outside its own folder, so the uninstaller has to be told.
; An installer that replaces an older version runs the uninstaller from its folder: keep them then.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} $EXEDIR != $INSTDIR
    SetShellVarContext current
    ; Modules close by themselves shortly after Dendro.
    StrCpy $R7 0
    ${Do}
      RMDir /r "$LOCALAPPDATA\${BUNDLEID}\modules"
      ${IfNot} ${FileExists} "$LOCALAPPDATA\${BUNDLEID}\modules\*.*"
        ${ExitDo}
      ${EndIf}
      Sleep 500
      IntOp $R7 $R7 + 1
    ${LoopUntil} $R7 >= 12
    ${If} $DeleteAppDataCheckboxState = 1
      RMDir /r "$LOCALAPPDATA\${BUNDLEID}.capture"
      RMDir /r "$APPDATA\${BUNDLEID}.capture"
    ${EndIf}
    RMDir "$LOCALAPPDATA\${BUNDLEID}"
  ${EndIf}
!macroend
