# Prueba en un Windows real: instala Zas, lo usa como una persona y deja capturas en capturas/.
# Pensado para GitHub Actions: cambia preferencias y asociaciones del usuario que lo corre.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Runtime.InteropServices; using System.Text;
public static class W {
  public struct R { public int L, T, Rr, B; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetLastActivePopup(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct SE { public int n; public uint mask; public IntPtr h;
    public string verb, file, args, dir; public int show; public IntPtr inst, idl; public string cls; public IntPtr key; public uint hot; public IntPtr icon, proc; }
  [DllImport("shell32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool ShellExecuteEx(ref SE e);
  // Abre con el tipo indicado, que es lo que Windows hace con el programa predeterminado.
  public static bool AbreComo(string tipo, string archivo) {
    var e = new SE { mask = 1, verb = "open", file = archivo, cls = tipo, show = 1 }; e.n = Marshal.SizeOf(e); return ShellExecuteEx(ref e); }
  public static string Titulo(IntPtr h) { var s = new StringBuilder(300); GetWindowText(h, s, 300); return s.ToString(); }
  public static Bitmap Captura(int x, int y, int w, int h) {
    var b = new Bitmap(w, h); using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, b.Size); return b; }
}
'@
[void][W]::SetProcessDPIAware()
$raiz = Split-Path $PSScriptRoot; $cap = Join-Path $raiz 'capturas'
# Instala y desinstala: en una máquina que ya tiene Zas se lo llevaría.
if ((Test-Path "$env:LOCALAPPDATA\Programs\Zas") -or (Test-Path C:\fotos)) { throw 'esta máquina ya tiene Zas, o una carpeta C:\fotos' }
. $PSScriptRoot\probar-comun.ps1
New-Item -ItemType Directory -Force $cap, C:\fotos | Out-Null
$P = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$script:fallas = 0
function Falla($t) { Write-Host "FALLA: $t"; $script:fallas++ }
function Bien($t) { Write-Host "ok: $t" }
function Exige($cond, $t) { if ($cond) { Bien $t } else { Falla $t } }
function Foto($n) { $b = [W]::Captura(0, 0, $P.Width, $P.Height); $b.Save("$cap\$n.png"); $b.Dispose() }
function Punto($x, $y) { $b = [W]::Captura($x, $y, 1, 1); $c = $b.GetPixel(0, 0); $b.Dispose(); $c }
function Cerca($c, $r, $g, $b, $tol = 6) {
  [Math]::Abs($c.R - $r) -le $tol -and [Math]::Abs($c.G - $g) -le $tol -and [Math]::Abs($c.B - $b) -le $tol }
function Tecla([byte]$k) { [W]::keybd_event($k, 0, 0, 0); [W]::keybd_event($k, 0, 2, 0); Start-Sleep -Milliseconds 600 }
function Ventana { [W]::FindWindow('Zas', [NullString]::Value) }
function Espera {
  foreach ($i in 1..100) { $h = Ventana; if ($h -ne 0 -and [W]::IsWindowVisible($h)) { return $h }; Start-Sleep -Milliseconds 50 }
  Falla 'la ventana no apareció'; [IntPtr]::Zero }
function Marco($h) { $r = New-Object W+R; [void][W]::GetWindowRect($h, [ref]$r); "$($r.L),$($r.T),$($r.Rr),$($r.B)" }
# Busca el punto naranja del logo al comienzo de la barra de título.
function Icono($h) {
  $r = New-Object W+R; [void][W]::GetWindowRect($h, [ref]$r); $b = [W]::Captura($r.L + 8, $r.T + 4, 28, 26); $hay = $false
  foreach ($i in 0..27) { foreach ($j in 0..25) { $c = $b.GetPixel($i, $j); if ($c.R -gt 180 -and $c.B -lt 110 -and $c.G -lt 130) { $hay = $true } } }
  $b.Dispose(); $hay }
function Completa($h) { ([W]::GetWindowLong($h, -16) -band 0x80000000) -ne 0 }
function Pref($n, $v) {
  if (-not (Test-Path HKCU:\Software\Zas)) { New-Item HKCU:\Software\Zas | Out-Null }
  Set-ItemProperty HKCU:\Software\Zas $n $v -Type DWord }
function Abre($opciones = '') {
  Toma-Frente; Start-Process $zas -ArgumentList "$opciones `"C:\fotos\foto 1.png`""
  $h = Espera; Start-Sleep -Milliseconds 1800; $h }
function Cierra {
  Tecla 0x1B
  foreach ($i in 1..40) { if (-not (Get-Process zas -ErrorAction SilentlyContinue)) { return }; Start-Sleep -Milliseconds 50 }
  Falla 'el proceso sigue vivo'; Get-Process zas | Stop-Process -Force }

# Cuadrada: deja franjas de fondo a los costados. Azul con un centro rojo.
$b = New-Object Drawing.Bitmap 1500, 1500
$g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::Blue)
$g.FillRectangle([Drawing.Brushes]::Red, 600, 600, 300, 300); $g.Dispose()
$b.Save('C:\fotos\foto 1.png'); $b.Dispose()

# Detrás de todo, un verde conocido.
Pon-Fondo; Start-Sleep 3; Guarda-Preferencias
try {
$x = 12; $my = [int]($P.Height / 2); $mx = [int]($P.Width / 2)
Write-Host "Pantalla $($P.Width)x$($P.Height); $((Get-CimInstance Win32_VideoController).Name -join ', '); $([Environment]::OSVersion.Version)"
Exige (Cerca (Punto $x $my) 0 200 0) 'fondo verde de prueba'

# --- Instalar
$i = Get-Item "$raiz\dist\Instalar-Zas-*.exe"
Start-Process $i.FullName '/S' -Wait
$zas = "$env:LOCALAPPDATA\Programs\Zas\zas.exe"
Exige (Test-Path $zas) 'instalado'
Pref Presentado 1

# --- Opaco, a pantalla completa
$h = Abre; Foto 1-opaca
Exige (Completa $h) 'abre a pantalla completa'
$ext = (Get-ProcessMitigation -Id (Get-Process zas).Id).ExtensionPoint.DisableExtensionPoints
Exige ("$ext" -eq 'ON') "no deja que otros programas se carguen adentro: $ext"
Exige (Cerca (Punto $x $my) 0x16 0x18 0x1D) 'fondo opaco'
Exige (Cerca (Punto $mx $my) 255 0 0) 'la foto se ve'
Cierra

# --- Ctrl+O con una foto en caché. El centro de 400 px permite distinguir el zoom del ajuste.
function GuardaCentro($ruta, $pincel) {
  $b = New-Object Drawing.Bitmap 2400, 2400
  $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::Black)
  $g.FillRectangle($pincel, 1000, 1000, 400, 400); $g.Dispose()
  $b.Save($ruta, [Drawing.Imaging.ImageFormat]::Png); $b.Dispose()
}
function Reabre($ruta) {
  [Windows.Forms.SendKeys]::SendWait('^o')
  foreach ($i in 1..100) {
    $dialogo = [W]::GetLastActivePopup($h)
    if ($dialogo -ne $h -and [W]::IsWindowVisible($dialogo)) { break }
    Start-Sleep -Milliseconds 50
  }
  if ($dialogo -eq $h -or -not [W]::IsWindowVisible($dialogo)) { throw 'Ctrl+O no abrió el diálogo' }
  Start-Sleep -Milliseconds 500
  [Windows.Forms.SendKeys]::SendWait("$ruta{ENTER}")
  foreach ($i in 1..100) {
    if (-not [W]::IsWindowVisible($dialogo)) { break }
    Start-Sleep -Milliseconds 50
  }
  if ([W]::IsWindowVisible($dialogo)) { throw "No se pudo elegir $ruta" }
  Start-Sleep -Milliseconds 1000
}
New-Item -ItemType Directory -Force C:\fotos\reabrir | Out-Null
$a = 'C:\fotos\reabrir\a.png'; $vecina = 'C:\fotos\reabrir\b.png'
GuardaCentro $a ([Drawing.Brushes]::Red); GuardaCentro $vecina ([Drawing.Brushes]::Blue)
Toma-Frente; Start-Process $zas -ArgumentList $a
$h = Espera; Start-Sleep -Milliseconds 1800
Tecla 0x31
Exige (Cerca (Punto ($mx + 170) $my) 255 0 0) 'primera a escala real'
Reabre $a
Exige (Cerca (Punto ($mx + 170) $my) 255 0 0) 'sin cambios conserva el zoom'
GuardaCentro $a ([Drawing.Brushes]::Lime); Reabre $a
Exige (Cerca (Punto ($mx + 170) $my) 0 255 0) 'Ctrl+O renueva también la escala real'
Tecla 0x30
Exige (Cerca (Punto $mx $my) 0 255 0) 'la foto ajustada también se renovó'
GuardaCentro $vecina ([Drawing.Brushes]::Yellow); Reabre $vecina
Exige (Cerca (Punto $mx $my) 255 255 0) 'Ctrl+O renueva la vecina ya cargada'
Foto 1-reabierta; Cierra

# --- Bibliotecas plantadas: con copias junto al programa, Zas tiene que usar las de System32.
# Son copias legítimas de Windows; lo que importa es desde qué carpeta se cargan.
$portatil = 'C:\fotos\portatil'; New-Item -ItemType Directory -Force $portatil | Out-Null
Copy-Item $zas $portatil
$plantadas = 'dwmapi', 'uxtheme', 'version', 'd3d11', 'dxgi', 'dcomp', 'd2d1', 'dwrite', 'windowscodecs', 'propsys',
  'cryptbase', 'bcrypt', 'bcryptprimitives', 'winmm', 'textinputframework', 'coremessaging', 'coreuicomponents',
  'wintypes', 'profapi', 'userenv', 'msimg32', 'comctl32', 'kernel.appcore', 'dxcore', 'd3d10warp', 'oleacc'
foreach ($d in $plantadas) { Copy-Item "$env:SystemRoot\System32\$d.dll" $portatil -ErrorAction SilentlyContinue }
Write-Host "Copias junto al programa: $((Get-ChildItem $portatil *.dll).Count)"
foreach ($modo in '', '--pintor traslucido', '--efecto 200') {
  # La carpeta de trabajo también es la de las copias, como al abrir una foto desde el Explorador.
  Toma-Frente; Start-Process "$portatil\zas.exe" -ArgumentList "$modo `"C:\fotos\foto 1.png`"" -WorkingDirectory $portatil
  $h = Espera; Start-Sleep -Milliseconds 2500
  $todas = (Get-Process zas).Modules | ForEach-Object FileName
  $ajenas = $todas | Where-Object { $_ -like "$portatil\*.dll" }
  if ($ajenas) { Write-Host ($todas -join "`n") }
  Exige ($todas.Count -gt 5 -and -not $ajenas) "sin bibliotecas de su carpeta [$modo], $($todas.Count) cargadas: $($ajenas -join ', ')"
  Exige (Cerca (Punto $mx $my) 255 0 0) "la foto se ve igual [$modo]"
  Cierra
}

# --- Traslúcido
Pref Transparencia 60; Pref ColorFondo 0
$h = Abre; Foto 2-traslucida
$c = Punto $x $my
Exige (Cerca $c 0 120 0) "fondo traslúcido al 60 %: $c"
Exige (Cerca (Punto $mx $my) 255 0 0) 'la foto sigue opaca'
Tecla 0x31; $c = Punto $x $my; Foto 3-traslucida-ampliada
Exige (Cerca (Punto $mx $my) 255 0 0) 'zoom a tamaño real'
Tecla 0x30; Exige (Cerca (Punto $x $my) 0 120 0) 'al ajustar vuelve el fondo'
Cierra

# --- Efecto: compositor, recorrido y relevo sin saltos
Remove-Item C:\fotos\t.txt -ErrorAction SilentlyContinue
[void][W]::SetCursorPos(200, $my)
Toma-Frente; Start-Process $zas -ArgumentList '--efecto 300 --tiempos C:\fotos\t.txt "C:\fotos\foto 1.png"' -Wait
$t = Get-Content C:\fotos\t.txt; Write-Host $t
Exige ($t -match 'vuelo_compositor') 'el efecto lo hace el compositor'
Toma-Frente; Start-Process $zas -ArgumentList '--efecto 3000 "C:\fotos\foto 1.png"'
$null = Espera; $reloj = [Diagnostics.Stopwatch]::StartNew(); $serie = @(); $n = 0
while ($reloj.ElapsedMilliseconds -lt 4500) {
  $serie += (Punto $x 12).G
  if ($n -lt 5 -and $reloj.ElapsedMilliseconds -gt 80 + 500 * $n) { Foto "4-efecto-$n"; $n++ } }
Write-Host "Verde del fondo durante el efecto ($($serie.Count) muestras): $(($serie | Select-Object -Unique) -join ' ')"
$sube = 0; for ($j = 1; $j -lt $serie.Count; $j++) { if ($serie[$j] -gt $serie[$j - 1] + 2) { $sube++ } }
Exige ($sube -eq 0 -and $serie[-1] -ge 114 -and $serie[-1] -le 126) 'el fondo se apaga sin saltos y queda en su punto'
Exige (($serie | Measure-Object -Minimum).Minimum -ge 114) 'el fondo nunca se pasa de oscuro en el relevo'
Exige (Cerca (Punto $mx $my) 255 0 0) 'la foto llega a su lugar'; Foto 5-efecto-final
Cierra

# --- Girar con R y salir con un clic fuera de la foto
$b = New-Object Drawing.Bitmap 600, 300
$g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::Blue)
$g.FillRectangle([Drawing.Brushes]::Red, 0, 0, 300, 300); $g.Dispose()
New-Item -ItemType Directory -Force C:\fotos\giro | Out-Null; $b.Save('C:\fotos\giro\giro.png'); $b.Dispose()
# Qué hay a la izquierda, arriba, a la derecha y abajo del centro.
function Lados { ((-200, 0), (0, -200), (200, 0), (0, 200) | ForEach-Object {
  $c = Punto ($mx + $_[0]) ($my + $_[1])
  if (Cerca $c 255 0 0) { 'rojo' } elseif (Cerca $c 0 0 255) { 'azul' } else { 'fondo' } }) -join ' ' }
function Clic($cx, $cy, $veces = 1) {
  [void][W]::SetCursorPos($cx, $cy)
  foreach ($k in 1..$veces) { [W]::mouse_event(2, 0, 0, 0, 0); [W]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds 60 }
  Start-Sleep -Milliseconds 800 }
Toma-Frente; Start-Process $zas -ArgumentList 'C:\fotos\giro\giro.png'; $h = Espera; Start-Sleep -Milliseconds 1800
$vueltas = 'rojo fondo azul fondo', 'fondo rojo fondo azul', 'azul fondo rojo fondo', 'fondo azul fondo rojo', 'rojo fondo azul fondo'
foreach ($k in 0..4) { $l = Lados; Exige ($l -eq $vueltas[$k]) "tras $k R: $l"; if ($k -eq 1) { Foto 6-girada }; if ($k -lt 4) { Tecla 0x52 } }
Clic ($mx - 100) $my; Exige (Completa $h) 'un clic en la foto no sale de la pantalla completa'
Clic $x $my; Exige (-not (Completa $h)) 'un clic en el fondo pasa a ventana'; Foto 6-salida
# Doble clic justo donde va a aparecer el botón de cerrar.
$r = New-Object W+R; [void][W]::GetWindowRect($h, [ref]$r); Tecla 0x46
Exige (Completa $h) 'F vuelve a pantalla completa'
Clic ($r.Rr - 25) ($r.T + 15) 2; Foto 6-doble-clic
Exige ((Ventana) -eq $h -and -not (Completa $h) -and -not [W]::IsZoomed($h)) 'el segundo clic no cierra la ventana'
if ((Ventana) -eq $h) { Tecla 0x46; Cierra }

# --- Copiar: con Ctrl+C y desde el menú, entera, girada, con transparencia, y aunque se cierre enseguida
function Ctrl-C { [W]::keybd_event(0x11, 0, 0, 0); [W]::keybd_event(0x43, 0, 0, 0); [W]::keybd_event(0x43, 0, 2, 0); [W]::keybd_event(0x11, 0, 2, 0) }
# Medidas de lo copiado y el color de dos puntos, dados en fracciones del lado.
function Pegado($x1, $y1, $x2, $y2) {
  $i = [Windows.Forms.Clipboard]::GetImage(); if (-not $i) { return 'nada' }
  $b = New-Object Drawing.Bitmap $i; $de = { param($u, $v) $c = $b.GetPixel([int]($u * $b.Width), [int]($v * $b.Height)); "$($c.R),$($c.G),$($c.B)" }
  "$($b.Width)x$($b.Height) $(& $de $x1 $y1) $(& $de $x2 $y2)"; $b.Dispose(); $i.Dispose() }
function Limpia { [Windows.Forms.Clipboard]::Clear() }
Limpia; $h = Abre; Tecla 0x31; 1..3 | ForEach-Object { Tecla 0x6B }; Ctrl-C; Start-Sleep -Milliseconds 400; Foto 6-copiada; Start-Sleep 1
$q = Pegado 0.5 0.5 0.1 0.1; Exige ($q -eq '1500x1500 255,0,0 0,0,255') "Ctrl+C copia la foto entera aunque esté ampliada: $q"
Exige (-not [Windows.Forms.Clipboard]::ContainsData('PNG')) 'sin transparencia va solo el mapa de bits'
Limpia; [void][W]::SetCursorPos(200, 200); [W]::mouse_event(8, 0, 0, 0, 0); [W]::mouse_event(16, 0, 0, 0, 0); Start-Sleep -Milliseconds 700
1..3 | ForEach-Object { Tecla 0x28 }; Tecla 0x0D; Start-Sleep 1
$q = Pegado 0.5 0.5 0.1 0.1; Exige ($q -eq '1500x1500 255,0,0 0,0,255') "el menú copia: $q"; Cierra
$q = Pegado 0.5 0.5 0.1 0.1; Exige ($q -eq '1500x1500 255,0,0 0,0,255') "se puede pegar con Zas cerrado: $q"
Limpia; Toma-Frente; Start-Process $zas -ArgumentList 'C:\fotos\giro\giro.png'; $h = Espera; Start-Sleep -Milliseconds 1800; Tecla 0x52; Ctrl-C; Start-Sleep 1; Cierra
$q = Pegado 0.5 0.25 0.5 0.75; Exige ($q -eq '300x600 255,0,0 0,0,255') "copia la foto girada: $q"
# Transparente a la izquierda, verde a medias a la derecha. Grande, para que Esc llegue antes de que termine.
$b = New-Object Drawing.Bitmap 6000, 4000, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [Drawing.Graphics]::FromImage($b); $g.CompositingMode = 'SourceCopy'; $v = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(128, 0, 200, 0))
$g.FillRectangle($v, 3000, 0, 3000, 4000); $g.Dispose(); New-Item -ItemType Directory -Force C:\fotos\calada | Out-Null; $b.Save('C:\fotos\calada\calada.png'); $b.Dispose()
Limpia; Toma-Frente; Start-Process $zas -ArgumentList 'C:\fotos\calada\calada.png'; $h = Espera; Start-Sleep 3
$reloj = [Diagnostics.Stopwatch]::StartNew(); Ctrl-C; [W]::keybd_event(0x1B, 0, 0, 0); [W]::keybd_event(0x1B, 0, 2, 0)
$oculta = $null; while ((Get-Process zas -ErrorAction SilentlyContinue) -and $reloj.ElapsedMilliseconds -lt 12000) {
  if ($null -eq $oculta -and -not [W]::IsWindowVisible($h)) { $oculta = $reloj.ElapsedMilliseconds }; Start-Sleep -Milliseconds 5 }
$cerro = $reloj.ElapsedMilliseconds
$q = Pegado 0.25 0.5 0.75 0.5; Exige ($q -eq '6000x4000 255,255,255 127,227,127') "copiar y cerrar en el acto: $q; oculta a los $oculta ms, terminó a los $cerro"
$m = [Windows.Forms.Clipboard]::GetData('PNG'); Exige ([bool]$m) 'con transparencia lleva también el PNG'
# Contra el archivo: al crearlo, Windows puede correr en uno el color de lo que es transparente a medias.
if ($m) { $b = New-Object Drawing.Bitmap $m; $o = New-Object Drawing.Bitmap 'C:\fotos\calada\calada.png'
  $c1 = $b.GetPixel(10, 10); $c2 = $b.GetPixel(5000, 10); $o2 = $o.GetPixel(5000, 10); $o.Dispose()
  Exige ($c1.A -eq 0 -and $c2.A -eq 128 -and $c2.ToArgb() -eq $o2.ToArgb()) "el PNG conserva la transparencia: $c1 $c2, y en el archivo $o2"; $b.Dispose() }
Limpia

# --- Ventana: mover desde la foto, recordar lugar y modo
$h = Abre; Tecla 0x46
Exige (-not (Completa $h)) 'F pasa a ventana'
Foto 6-ventana; $antes = Marco $h
Exige (Icono $h) 'la barra de título tiene el icono'
[void][W]::SetCursorPos($mx, $my); [W]::mouse_event(2, 0, 0, 0, 0)
foreach ($k in 1..12) { [void][W]::SetCursorPos($mx + 8 * $k, $my + 4 * $k); Start-Sleep -Milliseconds 30 }
[W]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds 500
$despues = Marco $h; Foto 7-ventana-movida
Exige ($antes -ne $despues) "se mueve desde la foto: $antes -> $despues"
Cierra
$h = Abre; Exige ((Marco $h) -eq $despues -and -not (Completa $h)) "reabre en el mismo lugar: $(Marco $h)"
[void][W]::ShowWindow($h, 3); Start-Sleep -Milliseconds 700; Foto 8-maximizada; Cierra
$h = Abre; Exige ([W]::IsZoomed($h)) 'reabre maximizada'
[void][W]::ShowWindow($h, 9); Start-Sleep -Milliseconds 500
Exige ((Marco $h) -eq $despues) "al restaurar vuelve a su tamaño: $(Marco $h)"
Tecla 0x46; Exige (Completa $h) 'F vuelve a pantalla completa'; Cierra
$h = Abre; Exige (Completa $h) 'reabre a pantalla completa'; Cierra
Pref AlAbrir 2; $h = Abre; Exige (-not (Completa $h)) 'siempre en ventana'
Pref EfectoApertura 1; Cierra
$h = Abre; Foto 9-ventana-con-efecto; $r = New-Object W+R; [void][W]::GetWindowRect($h, [ref]$r)
Exige (Cerca (Punto ([int](($r.L + $r.Rr) / 2)) ([int](($r.T + $r.B) / 2 + 16))) 255 0 0) 'ventana con efecto'; Cierra
Pref EfectoApertura 0; Pref AlAbrir 1; $h = Abre; Exige (Completa $h) 'siempre a pantalla completa'

# --- Menú: con el teclado, elige «Ninguna» en la transparencia
[void][W]::SetCursorPos(200, 200); [W]::mouse_event(8, 0, 0, 0, 0); [W]::mouse_event(16, 0, 0, 0, 0); Start-Sleep -Milliseconds 700
Foto 10-menu
1..5 | ForEach-Object { Tecla 0x28 }; Tecla 0x27; Foto 11-submenu; Tecla 0x0D; Start-Sleep -Milliseconds 500
Exige ((Get-ItemProperty HKCU:\Software\Zas).Transparencia -eq 0) 'el menú cambia la transparencia'
Exige (Cerca (Punto $x $my) 0 0 0) 'y se ve en el momento'; Foto 12-sin-transparencia
Cierra

# --- Preparar la primera foto: novena opción del menú
$tarea = "Zas $env:USERNAME"
function Alterna-Preparar { $script:h = Abre; [void][W]::SetCursorPos(200, 200); [W]::mouse_event(8, 0, 0, 0, 0); [W]::mouse_event(16, 0, 0, 0, 0); Start-Sleep -Milliseconds 700
  1..9 | ForEach-Object { Tecla 0x28 }; Foto "$($args[0])-menu"; Tecla 0x0D; Start-Sleep -Milliseconds 1200; Foto $args[0]; Cierra }
Exige (-not (Get-ScheduledTask $tarea -ErrorAction SilentlyContinue)) 'de fábrica no hay ninguna tarea'
Alterna-Preparar 13-prepara
$t = Get-ScheduledTask $tarea -ErrorAction SilentlyContinue
Exige ($t -and $t.Actions[0].Execute -eq $zas -and $t.Actions[0].Arguments -eq '--preparar' -and @($t.Triggers).Count -eq 2) 'el menú crea la tarea'
Exige ($t.Principal.RunLevel -eq 'Limited') 'sin permisos de administrador'
Start-ScheduledTask $tarea; Start-Sleep 3
Exige ((Get-ScheduledTaskInfo $tarea).LastTaskResult -eq 0 -and -not (Get-Process zas -ErrorAction SilentlyContinue)) 'la tarea ejecuta Zas y no queda nada abierto'
Alterna-Preparar 14-no-prepara
Exige (-not (Get-ScheduledTask $tarea -ErrorAction SilentlyContinue)) 'el menú la quita'
Alterna-Preparar 15-prepara-de-nuevo
Exige ([bool](Get-ScheduledTask $tarea -ErrorAction SilentlyContinue)) 'y la vuelve a poner'

# --- Asociación y desinstalación
Toma-Frente; Exige ([W]::AbreComo('Zas.PNG', 'C:\fotos\foto 1.png')) 'Windows conoce el tipo Zas.PNG'; $h = Espera; Start-Sleep 1
Exige ([W]::Titulo($h) -eq 'foto 1.png - Zas') "abre por asociación: $([W]::Titulo($h))"
Start-Process "$env:LOCALAPPDATA\Programs\Zas\Desinstalar.exe" '/S' -Wait; Start-Sleep 4
Exige (-not (Get-Process zas -ErrorAction SilentlyContinue)) 'el desinstalador cierra Zas'
Exige (-not (Test-Path $zas)) 'desinstala con Zas abierto'
Exige (-not (Test-Path HKCU:\Software\Zas)) 'no deja preferencias'
Exige (-not (Get-ScheduledTask $tarea -ErrorAction SilentlyContinue)) 'no deja la tarea'

} finally {
  # Si se cortó a la mitad, no queda nada puesto.
  Get-Process zas -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  if (Test-Path "$env:LOCALAPPDATA\Programs\Zas\Desinstalar.exe") { Start-Process "$env:LOCALAPPDATA\Programs\Zas\Desinstalar.exe" '/S' -Wait; Start-Sleep 3 }
  Devuelve-Preferencias; Quita-Fondo; Remove-Item C:\fotos -Recurse -Force -ErrorAction SilentlyContinue }
Write-Host "Fallas: $script:fallas"; exit [Math]::Min($script:fallas, 1)
