; Instalador de Zas. Se instala por usuario, sin permisos de administrador.
; Lo compila tools/compilar.sh: makensis -DVERSION=x.y.z instalador/zas.nsi
;
; Silencioso: Instalar-Zas.exe /S [/EFECTO=1]

Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "WinVer.nsh"
!include "x64.nsh"

Name "Zas"
OutFile "..\dist\Instalar-Zas-${VERSION}.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Zas"
InstallDirRegKey HKCU "Software\Zas" "Carpeta"
SetCompressor /SOLID lzma
ManifestDPIAware true
BrandingText "Zas ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Zas"
VIAddVersionKey "FileDescription" "Instalador de Zas"
VIAddVersionKey "LegalCopyright" "GPL-3.0"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

!define CLASES "Software\Classes"
!define DESINSTALAR "Software\Microsoft\Windows\CurrentVersion\Uninstall\Zas"
!define RUTAS "Software\Microsoft\Windows\CurrentVersion\App Paths\zas.exe"

; --- Páginas -------------------------------------------------------------------------------------

!define MUI_ICON "..\arte\zas.ico"
!define MUI_UNICON "..\arte\zas.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "..\arte\instalador.bmp"
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_ABORTWARNING

!define MUI_FINISHPAGE_TITLE "$(T_LISTO)"
!define MUI_FINISHPAGE_TEXT "$(T_PREDETERMINADO)"
!define MUI_FINISHPAGE_TEXT_LARGE
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "$(T_ABRIR_CONFIGURACION)"
!define MUI_FINISHPAGE_RUN_FUNCTION ElegirPredeterminado
!define MUI_FINISHPAGE_NOREBOOTSUPPORT

!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Spanish"

LangString T_LISTO ${LANG_SPANISH} "Zas está listo"
LangString T_LISTO ${LANG_ENGLISH} "Zas is ready"
LangString T_PREDETERMINADO ${LANG_SPANISH} "Windows pide que seas vos quien elija el visor predeterminado.$\r$\n$\r$\nEn la Configuración que se abre a continuación, elegí Zas para los formatos que quieras: JPG, PNG, WebP, GIF, BMP, HEIC, AVIF y SVG."
LangString T_PREDETERMINADO ${LANG_ENGLISH} "Windows asks you to choose the default viewer yourself.$\r$\n$\r$\nIn the Settings page that opens next, pick Zas for the formats you want: JPG, PNG, WebP, GIF, BMP, HEIC, AVIF and SVG."
LangString T_ABRIR_CONFIGURACION ${LANG_SPANISH} "Elegir Zas como visor predeterminado"
LangString T_ABRIR_CONFIGURACION ${LANG_ENGLISH} "Choose Zas as the default viewer"
LangString T_EFECTO ${LANG_SPANISH} "Efecto de apertura"
LangString T_EFECTO ${LANG_ENGLISH} "Opening effect"
LangString T_QUE_ES_ZAS ${LANG_SPANISH} "El visor de imágenes."
LangString T_QUE_ES_ZAS ${LANG_ENGLISH} "The image viewer."
LangString T_QUE_ES_EFECTO ${LANG_SPANISH} "La foto crece desde donde hiciste doble clic. Se cambia cuando quieras con la tecla E."
LangString T_QUE_ES_EFECTO ${LANG_ENGLISH} "The photo grows from where you double-clicked. Press E in Zas to change it at any time."
LangString T_DESCRIPCION ${LANG_SPANISH} "Visor de imágenes simple y muy rápido."
LangString T_DESCRIPCION ${LANG_ENGLISH} "A simple, very fast image viewer."
LangString T_IMAGEN ${LANG_SPANISH} "Imagen"
LangString T_IMAGEN ${LANG_ENGLISH} "Image"
LangString T_SISTEMA ${LANG_SPANISH} "Zas necesita Windows 10 o posterior, de 64 bits."
LangString T_SISTEMA ${LANG_ENGLISH} "Zas needs 64-bit Windows 10 or later."
LangString T_CERRAR ${LANG_SPANISH} "Zas está abierto y se va a cerrar para continuar."
LangString T_CERRAR ${LANG_ENGLISH} "Zas is open and will be closed to continue."
LangString T_NO_CIERRA ${LANG_SPANISH} "Zas sigue abierto. Cerralo y probá de nuevo."
LangString T_NO_CIERRA ${LANG_ENGLISH} "Zas is still open. Close it and try again."

; --- Formatos ------------------------------------------------------------------------------------

; Aplica una macro a cada extensión. Una prueba del núcleo verifica que sean las que lee el visor.
!macro POR_EXTENSION ACCION
  !insertmacro ${ACCION} "jpg" "JPEG"
  !insertmacro ${ACCION} "jpeg" "JPEG"
  !insertmacro ${ACCION} "jpe" "JPEG"
  !insertmacro ${ACCION} "jfif" "JPEG"
  !insertmacro ${ACCION} "png" "PNG"
  !insertmacro ${ACCION} "webp" "WebP"
  !insertmacro ${ACCION} "gif" "GIF"
  !insertmacro ${ACCION} "bmp" "BMP"
  !insertmacro ${ACCION} "heic" "HEIC"
  !insertmacro ${ACCION} "heif" "HEIC"
  !insertmacro ${ACCION} "hif" "HEIC"
  !insertmacro ${ACCION} "avif" "AVIF"
  !insertmacro ${ACCION} "svg" "SVG"
!macroend

!macro REGISTRAR EXT TIPO
  WriteRegStr HKCU "${CLASES}\Zas.${TIPO}" "" "$(T_IMAGEN) ${TIPO}"
  WriteRegStr HKCU "${CLASES}\Zas.${TIPO}\DefaultIcon" "" "$INSTDIR\zas.exe,0"
  WriteRegStr HKCU "${CLASES}\Zas.${TIPO}\shell\open\command" "" '"$INSTDIR\zas.exe" "%1"'
  WriteRegStr HKCU "${CLASES}\.${EXT}\OpenWithProgids" "Zas.${TIPO}" ""
  WriteRegStr HKCU "${CLASES}\Applications\zas.exe\SupportedTypes" ".${EXT}" ""
  WriteRegStr HKCU "Software\Zas\Capabilities\FileAssociations" ".${EXT}" "Zas.${TIPO}"
!macroend

; Deja las claves de cada extensión: son de Windows y las comparten otros programas.
!macro OLVIDAR EXT TIPO
  DeleteRegValue HKCU "${CLASES}\.${EXT}\OpenWithProgids" "Zas.${TIPO}"
  DeleteRegKey HKCU "${CLASES}\Zas.${TIPO}"
!macroend

!define SHCNE_ASSOCCHANGED 0x08000000
!macro AVISAR_AL_EXPLORADOR
  System::Call 'shell32::SHChangeNotify(i ${SHCNE_ASSOCCHANGED}, i 0, p 0, p 0)'
!macroend

!define /ifndef SYNCHRONIZE 0x00100000
; Zas no guarda nada pendiente: cerrarlo no pierde trabajo.
!macro CERRAR_ZAS
  FindWindow $0 "Zas"
  ${If} $0 P<> 0
    MessageBox MB_OKCANCEL|MB_ICONINFORMATION "$(T_CERRAR)" /SD IDOK IDOK +2
    Abort
    ${For} $1 1 10
      FindWindow $0 "Zas"
      ${If} $0 P= 0
        ${Break}
      ${EndIf}
      ; Se espera al proceso y no a la ventana: mientras viva, zas.exe no se puede reemplazar.
      System::Call 'user32::GetWindowThreadProcessId(p r0, *i .r2)'
      System::Call 'kernel32::OpenProcess(i ${SYNCHRONIZE}, i 0, i r2) p .r3'
      System::Call 'user32::PostMessage(p r0, i ${WM_CLOSE}, p 0, p 0)'
      System::Call 'kernel32::WaitForSingleObject(p r3, i 1500)'
      System::Call 'kernel32::CloseHandle(p r3)'
      Sleep 50
    ${Next}
    ${If} $0 P<> 0
      MessageBox MB_OK|MB_ICONEXCLAMATION "$(T_NO_CIERRA)" /SD IDOK
      Abort
    ${EndIf}
  ${EndIf}
!macroend

; --- Instalar ------------------------------------------------------------------------------------

Section "Zas" S_ZAS
  SectionIn RO
  !insertmacro CERRAR_ZAS
  SetOutPath "$INSTDIR"
  File "..\dist\zas.exe"
  File "..\dist\LICENCIAS.txt"
  File "..\LICENSE"
  WriteUninstaller "$INSTDIR\Desinstalar.exe"
  CreateShortcut "$SMPROGRAMS\Zas.lnk" "$INSTDIR\zas.exe"

  !insertmacro POR_EXTENSION REGISTRAR
  WriteRegStr HKCU "${CLASES}\Applications\zas.exe" "FriendlyAppName" "Zas"
  WriteRegStr HKCU "${CLASES}\Applications\zas.exe\shell\open\command" "" '"$INSTDIR\zas.exe" "%1"'
  WriteRegStr HKCU "Software\Zas" "Carpeta" "$INSTDIR"
  WriteRegStr HKCU "Software\Zas\Capabilities" "ApplicationName" "Zas"
  WriteRegStr HKCU "Software\Zas\Capabilities" "ApplicationDescription" "$(T_DESCRIPCION)"
  WriteRegStr HKCU "Software\Zas\Capabilities" "ApplicationIcon" "$INSTDIR\zas.exe,0"
  WriteRegStr HKCU "Software\RegisteredApplications" "Zas" "Software\Zas\Capabilities"
  WriteRegStr HKCU "${RUTAS}" "" "$INSTDIR\zas.exe"

  WriteRegStr HKCU "${DESINSTALAR}" "DisplayName" "Zas"
  WriteRegStr HKCU "${DESINSTALAR}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${DESINSTALAR}" "Publisher" "Centeran"
  WriteRegStr HKCU "${DESINSTALAR}" "URLInfoAbout" "https://zas.centeran.com/"
  WriteRegStr HKCU "${DESINSTALAR}" "DisplayIcon" "$INSTDIR\zas.exe,0"
  WriteRegStr HKCU "${DESINSTALAR}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${DESINSTALAR}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
  WriteRegStr HKCU "${DESINSTALAR}" "QuietUninstallString" '"$INSTDIR\Desinstalar.exe" /S'
  WriteRegDWORD HKCU "${DESINSTALAR}" "NoModify" 1
  WriteRegDWORD HKCU "${DESINSTALAR}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${DESINSTALAR}" "EstimatedSize" $0

  WriteRegDWORD HKCU "Software\Zas" "EfectoApertura" 0
  !insertmacro AVISAR_AL_EXPLORADOR
SectionEnd

; El antivirus revisa un programa nuevo antes de dejarlo arrancar. Que sea ahora, y no con la primera foto.
Section "-Preparar"
  Exec '"$INSTDIR\zas.exe" --preparar'
SectionEnd

Section /o "$(T_EFECTO)" S_EFECTO
  WriteRegDWORD HKCU "Software\Zas" "EfectoApertura" 1
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${S_ZAS} "$(T_QUE_ES_ZAS)"
  !insertmacro MUI_DESCRIPTION_TEXT ${S_EFECTO} "$(T_QUE_ES_EFECTO)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "$(T_SISTEMA)" /SD IDOK
    Abort
  ${EndIf}
  ; Al actualizar se respeta lo que ya estaba elegido.
  ReadRegDWORD $0 HKCU "Software\Zas" "EfectoApertura"
  ${GetParameters} $1
  ClearErrors
  ${GetOptions} $1 "/EFECTO=" $2
  ${IfNot} ${Errors}
    StrCpy $0 $2
  ${EndIf}
  ${If} $0 == 1
    !insertmacro SelectSection ${S_EFECTO}
  ${EndIf}
FunctionEnd

; Windows 11 puede abrir la página de Zas; Windows 10, la general de aplicaciones predeterminadas.
Function ElegirPredeterminado
  ReadRegStr $0 HKLM "Software\Microsoft\Windows NT\CurrentVersion" "CurrentBuildNumber"
  ${If} $0 >= 22000
    ExecShell "open" "ms-settings:defaultapps?registeredAppUser=Zas"
  ${Else}
    ExecShell "open" "ms-settings:defaultapps"
  ${EndIf}
FunctionEnd

; --- Desinstalar ---------------------------------------------------------------------------------

Section "Uninstall"
  !insertmacro CERRAR_ZAS
  ; La tarea que prepara la primera foto, si se encendió. El nombre lo arma preparar.rs.
  ReadRegDWORD $0 HKCU "Software\Zas" "PrepararPrimera"
  ${If} $0 == 1
    ReadEnvStr $1 "USERNAME"
    nsExec::Exec '"$SYSDIR\schtasks.exe" /Delete /F /TN "Zas $1"'
    Pop $0
  ${EndIf}
  !insertmacro POR_EXTENSION OLVIDAR
  DeleteRegKey HKCU "${CLASES}\Applications\zas.exe"
  DeleteRegValue HKCU "Software\RegisteredApplications" "Zas"
  DeleteRegKey HKCU "Software\Zas"
  DeleteRegKey HKCU "${RUTAS}"
  DeleteRegKey HKCU "${DESINSTALAR}"
  Delete "$SMPROGRAMS\Zas.lnk"
  ; Archivo por archivo: nunca se borra una carpeta con cosas ajenas adentro.
  Delete "$INSTDIR\zas.exe"
  Delete "$INSTDIR\LICENCIAS.txt"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\Desinstalar.exe"
  RMDir "$INSTDIR"
  !insertmacro AVISAR_AL_EXPLORADOR
SectionEnd
