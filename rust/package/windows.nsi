Unicode true
RequestExecutionLevel user
Name "AKV Studio"
OutFile "${DIST}\AKV-Studio-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\AKV Studio"
Icon "..\desktop\icons\icon.ico"
Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
Section
  SetOutPath "$INSTDIR"
  File "${BUILD}\akv-desktop.exe"
  File "${BUILD}\akv-server.exe"
  File "..\..\LICENSE"
  File "..\..\NOTICE.md"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\AKV Studio.lnk" "$INSTDIR\akv-desktop.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AKVStudio" "DisplayName" "AKV Studio"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AKVStudio" "UninstallString" '$\"$INSTDIR\Uninstall.exe$\"'
SectionEnd
Section "Uninstall"
  Delete "$SMPROGRAMS\AKV Studio.lnk"
  Delete "$INSTDIR\akv-desktop.exe"
  Delete "$INSTDIR\akv-server.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\NOTICE.md"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AKVStudio"
SectionEnd
