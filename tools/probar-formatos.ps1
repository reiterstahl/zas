# Prueba los formatos que decodifica Windows (HEIC y AVIF), los perfiles de color y las animaciones.
# Pensado para GitHub Actions. Con -Falta heic se espera el aviso de que falta ese códec.
param([string]$Falta = '')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class V {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  public static int AlFrente() { uint p; GetWindowThreadProcessId(GetForegroundWindow(), out p); return (int)p; }
}
'@
[void][V]::SetProcessDPIAware()
# En una máquina recién creada, Windows 11 muestra encima su configuración inicial y el menú Inicio.
Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost*, StartMenuExperienceHost -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$raiz = Split-Path $PSScriptRoot; $cap = Join-Path $raiz 'capturas'; New-Item -ItemType Directory -Force $cap | Out-Null
$P = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $mx = [int]($P.Width / 2); $my = [int]($P.Height / 2)
$script:fallas = 0
function Exige($cond, $t) { if ($cond) { Write-Host "ok: $t" } else { Write-Host "FALLA: $t"; $script:fallas++ } }
function Captura($x, $y, $w, $h) {
  $b = New-Object Drawing.Bitmap $w, $h; $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($x, $y, 0, 0, $b.Size); $g.Dispose(); $b }
function Punto($x, $y) { $b = Captura $x $y 1 1; $c = $b.GetPixel(0, 0); $b.Dispose(); $c }
# Los códecs de video redondean: un poco de tolerancia no oculta un color mal convertido.
function Cerca($c, $r, $g, $b, $tol) {
  [Math]::Abs($c.R - $r) -le $tol -and [Math]::Abs($c.G - $g) -le $tol -and [Math]::Abs($c.B - $b) -le $tol }
# Las máquinas de GitHub abren ventanas por su cuenta: se apartan antes de cada foto.
$escritorio = New-Object -ComObject Shell.Application
function Abre($archivo, $intento = 1) {
  $escritorio.MinimizeAll(); Start-Sleep -Milliseconds 400
  $script:visor = Start-Process "$raiz\dist\zas.exe" -ArgumentList "`"$raiz\tools\muestras\$archivo`"" -PassThru
  foreach ($i in 1..200) { if ([V]::FindWindow('Zas', "$archivo - Zas") -ne 0) { break }; Start-Sleep -Milliseconds 50 }
  Start-Sleep -Milliseconds 2500; $b = Captura 0 0 $P.Width $P.Height; $b.Save("$cap\$archivo.png"); $e = $b.GetPixel(4, $P.Height - 8); $b.Dispose()
  # A pantalla completa tapa la barra de tareas, y el teclado es suyo.
  $frente = (Get-Process -Id ([V]::AlFrente()) -ErrorAction SilentlyContinue).ProcessName
  # En Windows 11 ARM, la búsqueda, la terminal y OneDrive se abren solos y tapan a cualquier programa.
  if ($frente -in 'SearchHost', 'StartMenuExperienceHost', 'WindowsTerminal', 'OneDrive' -and $intento -lt 4) {
    Write-Host "aviso: $frente tapó a $archivo; se repite"
    # La terminal puede ser la de esta prueba: alcanza con minimizarla, y de eso se encarga Abre.
    if ($frente -ne 'WindowsTerminal') { Stop-Process -Name $frente -Force -ErrorAction SilentlyContinue }
    Cierra; Start-Sleep 2
    Abre $archivo ($intento + 1); return }
  Exige ((Cerca $e 22 24 29 1) -and $frente -eq 'zas') "$archivo ocupa toda la pantalla: $e, al frente $frente" }
function Cierra { if (-not $script:visor.HasExited) { $script:visor.Kill(); $script:visor.WaitForExit() }; Start-Sleep -Milliseconds 300 }

if (-not (Test-Path HKCU:\Software\Zas)) { New-Item HKCU:\Software\Zas | Out-Null }
Set-ItemProperty HKCU:\Software\Zas Presentado 1 -Type DWord
Start-Sleep 15; Get-Process StartMenuExperienceHost, SearchHost -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Write-Host "Pantalla $($P.Width)x$($P.Height); $([Environment]::OSVersion.Version); $env:PROCESSOR_ARCHITECTURE"
# Con el escritorio de 1024x768, la muestra girada (600x900) se ve reducida.
$esc = [Math]::Min(1, $P.Height / 900)
foreach ($ext in 'heic', 'avif', 'jpg') {
  if ($ext -ne 'jpg') {
    Abre "girada.$ext"
    if ($ext -eq $Falta) {
      # Dos renglones: el segundo dice qué instalar.
      $b = Captura ($mx - 200) ($my - 40) 400 80; $filas = @(0..79 | Where-Object { $f = $_; (0..399 | Where-Object { $b.GetPixel($_, $f).R -gt 150 }).Count -gt 0 }); $b.Dispose()
      $renglones = 1 + @(1..($filas.Count - 1) | Where-Object { $filas[$_] -gt $filas[$_ - 1] + 3 }).Count
      Exige ($filas.Count -gt 10 -and $renglones -eq 2) "$ext sin códec: avisa en $renglones renglones"
      Cierra; continue
    }
    $dx = [int](150 * $esc); $dy = [int](225 * $esc)
    $e = @((Punto ($mx - $dx) ($my - $dy)), (Punto ($mx + $dx) ($my - $dy)), (Punto ($mx - $dx) ($my + $dy)), (Punto ($mx + $dx) ($my + $dy)))
    Exige ((Cerca $e[0] 255 0 0 12) -and (Cerca $e[1] 0 255 0 12) -and (Cerca $e[2] 0 0 255 12) -and (Cerca $e[3] 255 255 255 10)) "$ext derecha: $e"
    Cierra
  }
  if ($ext -ne $Falta) { Abre "p3.$ext"; $c = Punto $mx $my; Exige (Cerca $c 209 147 91 5) "$ext con perfil Display P3: $c"; Cierra }
}
# Gris con perfil y transparente a la izquierda: el fondo tiene que quedar con su color.
Abre 'nada.png'; $i = Punto ($mx - 100) $my; $d = Punto ($mx + 100) $my
Exige ((Cerca $i 22 24 29 1) -and (Cerca $d 128 128 128 2)) "png gris con perfil y transparencia: $i $d"; Cierra
# SVG: llena el alto de la pantalla. Los textos usan las fuentes del sistema.
Abre 'zas.svg'; $dy = [int]($P.Height / 4); $dx = $dy
$e = @((Punto ($mx - $dx) ($my - $dy)), (Punto ($mx + $dx) ($my - $dy)), (Punto ($mx - $dx) ($my + $dy)), (Punto ($mx + $dx) ($my + 12)))
Exige ((Cerca $e[0] 255 0 0 1) -and (Cerca $e[1] 0 255 0 1) -and (Cerca $e[2] 0 0 255 1) -and (Cerca $e[3] 255 255 255 1)) "svg con sus colores: $e"
$b = Captura ($mx + 10) ($my + 10) ($dx * 2 - 20) ($dy * 2 - 20); $negros = 0
for ($y = 0; $y -lt $b.Height; $y += 3) { for ($x = 0; $x -lt $b.Width; $x += 3) { if ($b.GetPixel($x, $y).R -lt 60) { $negros++ } } }
$parte = [Math]::Round(900 * $negros / $b.Width / $b.Height, 1); $b.Dispose()
Exige ($parte -gt 4 -and $parte -lt 25) "svg con su texto: $parte % de tinta"; Cierra
# Cada cuadro dura 400 ms: en 4,2 s caben unos 10 cambios. Lo que se elige en el menú: 0 no repite, 1 sí, 2 lo que haga cada uno.
foreach ($caso in 'mueve.gif 2 sigue', 'mueve.webp 2 sigue', 'mueve.svg 2 sigue', 'una-vez.svg 2 quieta', 'mueve.gif 0 quieta', 'mueve.svg 0 quieta', 'una-vez.svg 1 vuelve') {
  $f, $repetir, $espera = $caso -split ' '; Set-ItemProperty HKCU:\Software\Zas RepetirAnimacion ([int]$repetir) -Type DWord
  foreach ($intento in 1..3) {
    Abre $f; $vistos = @(); $reloj = [Diagnostics.Stopwatch]::StartNew(); $cambios = @()
    while ($reloj.ElapsedMilliseconds -lt 4200) {
      $c = Punto $mx $my; $n = "$($c.R),$($c.G),$($c.B)"
      if ($vistos.Count -eq 0 -or $vistos[-1] -ne $n) { $vistos += $n; $cambios += $reloj.ElapsedMilliseconds } }
    $solo = ($vistos | Sort-Object -Unique) -join ' '
    $frente = (Get-Process -Id ([V]::AlFrente()) -ErrorAction SilentlyContinue).ProcessName
    if ($frente -ne 'zas' -and $intento -lt 3) { Write-Host "aviso: $frente tapó a $f; se repite"; Cierra; continue }
    $dos = $solo -eq '0,255,0 255,0,0'; $n = $cambios.Count
    # El que vuelve a empezar espera un segundo en el final: una vuelta entera dura 1,8 s.
    $bien = switch ($espera) { 'sigue' { $dos -and $n -ge 9 -and $n -le 13 } 'vuelve' { $dos -and $n -ge 4 -and $n -le 7 } 'quieta' { $solo -eq '0,255,0' } }
    Exige $bien "$f con la preferencia en $repetir, $espera`: $n cambios, colores $solo"
    Cierra; break
  } }
Remove-ItemProperty HKCU:\Software\Zas RepetirAnimacion
# --- Cuánto tarda un SVG, y cuánto suma buscar las fuentes del sistema para el primer texto
$conTexto = "$raiz\tools\muestras\zas.svg"; $sinTexto = Join-Path $env:TEMP 'sin-texto.svg'
(Get-Content $conTexto) -notmatch '<text' | Set-Content $sinTexto -Encoding ascii
foreach ($svg in $sinTexto, $conTexto, $sinTexto, $conTexto) {
  $t = Join-Path $env:TEMP 'svg.txt'; Remove-Item $t -ErrorAction SilentlyContinue
  $v = Start-Process "$raiz\dist\zas.exe" -ArgumentList "--pintor gdi --tiempos `"$t`" `"$svg`"" -PassThru
  Exige ($v.WaitForExit(15000)) "$(Split-Path -Leaf $svg): $(Get-Content $t -ErrorAction SilentlyContinue)" }
# --- Muchas aperturas seguidas de una foto de 24 MP: ninguna se puede colgar
$b = New-Object Drawing.Bitmap 1500, 1000; $azar = New-Object Random 7
foreach ($i in 1..6000) {
  $g = [Drawing.Graphics]::FromImage($b); $t = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb($azar.Next(256), $azar.Next(256), $azar.Next(256)))
  $g.FillEllipse($t, $azar.Next(1500), $azar.Next(1000), 3 + $azar.Next(40), 3 + $azar.Next(40)); $g.Dispose(); $t.Dispose() }
$grande = New-Object Drawing.Bitmap $b, 6000, 4000; $foto = Join-Path $env:TEMP 'grande.jpg'
$codec = [Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq 'image/jpeg'
$calidad = New-Object Drawing.Imaging.EncoderParameters 1
$calidad.Param[0] = New-Object Drawing.Imaging.EncoderParameter ([Drawing.Imaging.Encoder]::Quality), 97L
$grande.Save($foto, $codec, $calidad); $grande.Dispose(); $b.Dispose()
Write-Host "Foto de $([Math]::Round((Get-Item $foto).Length / 1MB, 1)) MB; $env:NUMBER_OF_PROCESSORS procesadores"
$tiempos = Join-Path $env:TEMP 'tiempos.txt'; Remove-Item $tiempos -ErrorAction SilentlyContinue; $colgadas = 0
foreach ($i in 1..40) {
  $pintor = if ($i % 2) { 'gdi' } else { 'traslucido' }
  $v = Start-Process "$raiz\dist\zas.exe" -ArgumentList "--pintor $pintor --tiempos `"$tiempos`" `"$foto`"" -PassThru
  if (-not $v.WaitForExit(8000)) { $colgadas++; $v.Kill(); $v.WaitForExit() } }
$lineas = @(Get-Content $tiempos); $lineas | Select-Object -Last 6 | Write-Host
Exige ($colgadas -eq 0 -and $lineas.Count -eq 40) "40 aperturas seguidas: $colgadas colgadas, $($lineas.Count) completas"
Write-Host "Fallas: $script:fallas"; exit [Math]::Min($script:fallas, 1)
