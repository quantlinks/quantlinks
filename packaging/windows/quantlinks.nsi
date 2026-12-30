; NSIS installer for quantlinks Windows desktop, netd service, role binaries, and Wintun.
Unicode true
!include "MUI2.nsh"

!ifndef SourceDir
  !define SourceDir "..\..\dist\windows"
!endif
!ifndef OutFile
  !define OutFile "quantlinks-windows-installer.exe"
!endif

Name "quantlinks"
OutFile "${OutFile}"
InstallDir "$PROGRAMFILES64\quantlinks"
RequestExecutionLevel admin

Function .onInit
  SetRegView 64
  ReadRegStr $0 HKLM "Software\quantlinks" "InstallDir"
  StrCmp $0 "" ql_install_dir_done
  StrCpy $INSTDIR $0
  ql_install_dir_done:
FunctionEnd

Function un.onInit
  SetRegView 64
FunctionEnd

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "quantlinks (required)" SecMain
  SetOutPath "$INSTDIR"
  File /r "${SourceDir}\bin\*.*"
  File "${SourceDir}\share\quantlinks\windows\Install-NetdService.ps1"
  File "${SourceDir}\share\quantlinks\licenses\LICENSE"
  File "${SourceDir}\share\quantlinks\licenses\LICENSE-DOCS"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateDirectory "$SMPROGRAMS\quantlinks"
  CreateShortcut "$SMPROGRAMS\quantlinks\quantlinks.lnk" "$INSTDIR\quantlinks-desktop.exe"
  CreateShortcut "$SMPROGRAMS\quantlinks\uninstall.lnk" "$INSTDIR\uninstall.exe"
  CreateShortcut "$DESKTOP\quantlinks.lnk" "$INSTDIR\quantlinks-desktop.exe"
  WriteRegStr HKLM "Software\quantlinks" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\quantlinks" "DisplayName" "quantlinks"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\quantlinks" "DisplayVersion" "1.4.1"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\quantlinks" "Publisher" "quantlinks contributors"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\quantlinks" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\quantlinks" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\quantlinks" "NoModify" 1
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\quantlinks" "NoRepair" 1
  ; Register p2p:// desktop protocol handler for the signed desktop binary.
  WriteRegStr HKCR "p2p" "" "URL:quantlinks p2p Protocol"
  WriteRegStr HKCR "p2p" "URL Protocol" ""
  WriteRegStr HKCR "p2p\DefaultIcon" "" "$INSTDIR\quantlinks-desktop.exe,0"
  WriteRegStr HKCR "p2p\shell\open\command" "" '"$INSTDIR\quantlinks-desktop.exe" "%1"'
  ; Install the architecture-matched SCM service and Wintun driver at install time.
  nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$INSTDIR\Install-NetdService.ps1" -InstallDir "$INSTDIR" -WintunDllPath "$INSTDIR\wintun.dll" -NetdExePath "$INSTDIR\netd.exe" -NetctlExePath "$INSTDIR\netctl.exe" -DesktopExePath "$INSTDIR\quantlinks-desktop.exe"'
  Pop $0
  StrCmp $0 "0" netd_service_ok
  Abort "Install-NetdService.ps1 failed with exit code $0"
  netd_service_ok:
SectionEnd

Section "Uninstall"
  nsExec::ExecToLog 'sc.exe stop quantlinks-netd'
  nsExec::ExecToLog 'sc.exe delete quantlinks-netd'
  Sleep 2000
  Delete "$DESKTOP\quantlinks.lnk"
  RMDir /r "$SMPROGRAMS\quantlinks"
  DeleteRegKey HKCR "p2p"
  DeleteRegKey HKLM "Software\quantlinks"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\quantlinks"
  RMDir /r "$INSTDIR"
SectionEnd
