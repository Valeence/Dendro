; The settings of a module are in a folder of its own.
!macro REMOVE_MODULE_DATA ID
  RMDir /r "$LOCALAPPDATA\${BUNDLEID}.${ID}"
  RMDir /r "$APPDATA\${BUNDLEID}.${ID}"
!macroend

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
      !insertmacro REMOVE_MODULE_DATA capture
      !insertmacro REMOVE_MODULE_DATA windows
      !insertmacro REMOVE_MODULE_DATA pc
      !insertmacro REMOVE_MODULE_DATA components
      !insertmacro REMOVE_MODULE_DATA devices
      !insertmacro REMOVE_MODULE_DATA remote
    ${EndIf}
    RMDir "$LOCALAPPDATA\${BUNDLEID}"
  ${EndIf}
!macroend
