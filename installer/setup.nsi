; Stremio Zen's setup, made by tools/make-setup.sh with NSIS 3.09 or later.
;
; It installs for the current user, so it asks for no administrator, and writes:
;   %LOCALAPPDATA%\Programs\Stremio Zen   the app, libmpv, the licences and the uninstaller
;   Start menu, and the desktop if asked  a shortcut
;   HKCU\...\Uninstall\Stremio Zen        what Windows' Installed apps shows
; The app itself lists what opens Stremio's links, once that's asked for. The uninstaller takes it away.
; Its data, %LOCALAPPDATA%\stremio-zen, is where a copy run from source keeps it too, so a sign-in
; carries over. The setup never touches it; the uninstaller asks.
;
; /S installs or uninstalls without a word, keeps the data and starts nothing. /D=folder, last,
; says where. Update from source replaces the app's file alone (specs/updates.md).

!ifndef VERSION | FILES | OUT
  !error "Run tools/make-setup.sh"
!endif

Target amd64-unicode
Unicode true
!define NAME "Stremio Zen"
!define EXE "stremio-zen.exe"
!define LISTED "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"

Name "${NAME}"
OutFile "${OUT}"
BrandingText "${NAME} ${VERSION}"
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
InstallDirRegKey HKCU "${LISTED}" "InstallLocation"
RequestExecutionLevel user
ManifestDPIAware true
ManifestSupportedOS Win10
SetCompressor /SOLID lzma
SetCompressorDictSize 64
ShowInstDetails nevershow
ShowUninstDetails nevershow

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "FileDescription" "${NAME} setup"
VIAddVersionKey "CompanyName" "r1nzai"
VIAddVersionKey "LegalCopyright" "r1nzai"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "WinVer.nsh"
!include "WinMessages.nsh"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${FILES}\side.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "${FILES}\side.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP "${FILES}\top.bmp"
!define MUI_HEADERIMAGE_UNBITMAP "${FILES}\top.bmp"
!define MUI_ABORTWARNING

!define MUI_WELCOMEPAGE_TITLE "Install ${NAME} ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "Your films and series, from the addons in your Stremio account.$\r$\n$\r$\nIt installs for you alone and needs no administrator. If you ran ${NAME} before, you stay signed in and your settings stay as they are."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "${NAME} is installed"
!define MUI_FINISHPAGE_TEXT "It's in the Start menu. Later versions come through Updates, in the app."
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Open ${NAME}"
; The page's other box, which is meant for a readme.
!define MUI_FINISHPAGE_SHOWREADME ""
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Put a shortcut on the desktop"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION OnDesktop
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; What stays beside the clock once the window is closed (crates/app/src/door.rs). It has no window
; that shows, and isn't worth a question.
!define DOOR "StremioZen::Door"
!define ICON_DOOR "Stremio Zen's icon"

; Closes the app wherever it runs from, as its own close button does, which saves where a film is.
; Leaves with an error on Cancel, or if it can't be closed and nobody is there to ask.
!macro CLOSE_IT un
Function ${un}CloseIt
  Push $0
  Push $1
  look:
  FindWindow $0 "GPUI::Window" "${NAME}"
  ${If} $0 <> 0
    MessageBox MB_OKCANCEL|MB_ICONINFORMATION "${NAME} is open. It will be closed first, and remembers where you are in what's playing." /SD IDOK IDOK +3
      SetErrors
      Goto done
    SendMessage $0 ${WM_CLOSE} 0 0 /TIMEOUT=5000
  ${EndIf}
  ; Its file can be written to once it has gone.
  StrCpy $1 0
  ${Do}
    ; It comes as the window goes.
    FindWindow $0 "${DOOR}" "${ICON_DOOR}"
    ${If} $0 <> 0
      SendMessage $0 ${WM_CLOSE} 0 0 /TIMEOUT=2000
    ${EndIf}
    ClearErrors
    ${IfNot} ${FileExists} "$INSTDIR\${EXE}"
      Goto done
    ${EndIf}
    FileOpen $0 "$INSTDIR\${EXE}" a
    ${IfNot} ${Errors}
      FileClose $0
      Goto done
    ${EndIf}
    Sleep 250
    IntOp $1 $1 + 1
  ${LoopUntil} $1 > 40
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${NAME} hasn't closed yet. Close it, then try again." /SD IDCANCEL IDRETRY look
  SetErrors
  done:
  Pop $1
  Pop $0
FunctionEnd
!macroend
!insertmacro CLOSE_IT ""
!insertmacro CLOSE_IT "un."

; Stremio's links, if they were asked for in the app (crates/app/src/links.rs) and by this copy.
; Another app's entries stay as they are.
!define LINK "Software\Classes\StremioZen.Link"
!define RUNS "shell\open\command"
Function un.GiveLinksBack
  Push $0
  Push $1
  StrCpy $1 '"$INSTDIR\${EXE}" "%1"'
  ReadRegStr $0 HKCU "Software\Classes\stremio\${RUNS}" ""
  ${If} $0 == $1
    DeleteRegKey HKCU "Software\Classes\stremio"
  ${EndIf}
  ReadRegStr $0 HKCU "${LINK}\${RUNS}" ""
  ${If} $0 == $1
    DeleteRegKey HKCU "${LINK}"
    DeleteRegKey HKCU "Software\${NAME}"
    DeleteRegValue HKCU "Software\RegisteredApplications" "${NAME}"
    ; SHCNE_ASSOCCHANGED: browsers and Explorer look again.
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  ${EndIf}
  Pop $1
  Pop $0
FunctionEnd

Function .onInit
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "${NAME} needs Windows 10 or 11." /SD IDOK
    SetErrorLevel 1
    Quit
  ${EndIf}
FunctionEnd

Function OnDesktop
  CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\${EXE}"
FunctionEnd

Section "${NAME}"
  Call CloseIt
  ${If} ${Errors}
    SetErrorLevel 1
    Abort "${NAME} is still open. Nothing was changed."
  ${EndIf}

  SetOutPath "$INSTDIR"
  File "${FILES}\${EXE}"
  File "${FILES}\libmpv-2.dll"
  File "${FILES}\licences.txt"
  ; Left by an update from source.
  Delete "$INSTDIR\${EXE}.old*"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${EXE}"

  WriteRegStr HKCU "${LISTED}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${LISTED}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${LISTED}" "DisplayIcon" "$INSTDIR\${EXE},0"
  WriteRegStr HKCU "${LISTED}" "Publisher" "r1nzai"
  WriteRegStr HKCU "${LISTED}" "URLInfoAbout" "https://github.com/r1nzai/stremio-zen"
  WriteRegStr HKCU "${LISTED}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${LISTED}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${LISTED}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${LISTED}" "NoModify" 1
  WriteRegDWORD HKCU "${LISTED}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${LISTED}" "EstimatedSize" "$0"
SectionEnd

Section "Uninstall"
  Call un.CloseIt
  ${If} ${Errors}
    SetErrorLevel 1
    Abort "${NAME} is still open. Nothing was removed."
  ${EndIf}

  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\${EXE}.old*"
  Delete "$INSTDIR\libmpv-2.dll"
  Delete "$INSTDIR\licences.txt"
  Delete "$INSTDIR\uninstall.exe"
  ; Only if there's nothing of anyone else's in it.
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  Delete "$DESKTOP\${NAME}.lnk"
  DeleteRegKey HKCU "${LISTED}"
  Call un.GiveLinksBack

  ${If} ${FileExists} "$LOCALAPPDATA\stremio-zen\*.*"
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also delete what ${NAME} keeps on this PC: your sign-in, settings and saved pictures?$\r$\n$\r$\nYour library, addons and history stay in your Stremio account." /SD IDNO IDNO +2
      RMDir /r "$LOCALAPPDATA\stremio-zen"
  ${EndIf}
SectionEnd
