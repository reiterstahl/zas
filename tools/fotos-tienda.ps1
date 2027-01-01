# Las capturas de la ficha de la Microsoft Store, en español y en inglés: Zas de verdad, con los paisajes de
# tienda/paisajes, y un título que acomoda Edge. Necesita una pantalla de 1920 x 1080.
# BORRA las preferencias de Zas mientras corre: solo para un equipo descartable. Uso: fotos-tienda.ps1 -Exe zas.exe -Carpeta f
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Carpeta)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class F {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr tras, int x, int y, int w, int a, uint f);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
'@
[void][F]::SetProcessDPIAware()
$null = New-Item $Carpeta -ItemType Directory -Force; $Carpeta = (Resolve-Path $Carpeta).Path; $Exe = (Resolve-Path $Exe).Path; $raiz = Split-Path $PSScriptRoot
. $PSScriptRoot\probar-comun.ps1
$P = [Windows.Forms.Screen]::PrimaryScreen.Bounds; if ($P.Width -ne 1920 -or $P.Height -ne 1080) { throw "la pantalla mide $($P.Width) x $($P.Height)" }
$textos = Get-Content "$raiz\tienda\ficha\titulos.json" -Raw -Encoding utf8 | ConvertFrom-Json
$edge = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'; $clave = 'HKCU:\Software\Zas'
# Un escritorio inventado, para que se note lo que está detrás.
$fondoPropio = New-Object Drawing.Bitmap 1920, 1080; $g = [Drawing.Graphics]::FromImage($fondoPropio); $g.SmoothingMode = 'AntiAlias'
$pincel = New-Object Drawing.Drawing2D.LinearGradientBrush (New-Object Drawing.Point 0, 0), (New-Object Drawing.Point 1920, 1080), ([Drawing.Color]::FromArgb(255, 122, 89)), ([Drawing.Color]::FromArgb(86, 60, 170))
$g.FillRectangle($pincel, 0, 0, 1920, 1080)
foreach ($o in (-160, 420, 820, 60), (1180, -340, 900, 45), (1360, 520, 640, 60), (420, -300, 560, 35)) {
  $luz = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb($o[3], 255, 255, 255)); $g.FillEllipse($luz, $o[0], $o[1], $o[2], $o[2]); $luz.Dispose() }
$g.Dispose()
function Pref($n, $v) { Set-ItemProperty $clave $n $v -Type DWord }
function Tecla([byte]$k, $espera = 250) { [F]::keybd_event($k, 0, 0, 0); [F]::keybd_event($k, 0, 2, 0); Start-Sleep -Milliseconds $espera }
function Abre($archivo) {
  Toma-Frente; $null = Start-Process $Exe "`"$archivo`"" -PassThru; $t = "$(Split-Path $archivo -Leaf) - Zas"
  foreach ($i in 1..200) { $h = [F]::FindWindow('Zas', $t); if ($h -ne 0) { break }; Start-Sleep -Milliseconds 50 }
  if ($h -eq 0) { throw "no abrió $archivo" }
  Start-Sleep -Milliseconds 2500; $h }
function Foto($n) {
  $b = New-Object Drawing.Bitmap 1920, 1080; $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $g.Dispose()
  $b.Save("$Carpeta\$n.png", [Drawing.Imaging.ImageFormat]::Png); $b.Dispose() }
function Cierra { Get-Process zas -ErrorAction Ignore | Stop-Process -Force; Start-Sleep -Milliseconds 400 }

Pon-Fondo; Guarda-Preferencias
$script:fondo.f.Invoke([Action]{ $script:fondo.f.BackgroundImage = $fondoPropio })
$barra = [F]::FindWindow('Shell_TrayWnd', [NullString]::Value); [void][F]::ShowWindow($barra, 0)  # está en el idioma del equipo
try {
  Pref Presentado 1; [void][F]::SetCursorPos(1919, 540)
  foreach ($i in 'es', 'en') {
    # La primera se abre desde su vecina: así se ve el nombre y el lugar en la carpeta.
    if ($i -eq 'es') { $n = 'Atardecer', 'Bosque', 'Luna'; $vecina = 1; $hacia = 0x25; Pref Idioma 1 } else { $n = 'Sunset', 'Forest', 'Moon'; $vecina = 2; $hacia = 0x27; Pref Idioma 2 }
    $c = "$Carpeta\$i-fotos"; $null = New-Item $c -ItemType Directory -Force
    foreach ($k in 0..2) { Copy-Item "$raiz\tienda\paisajes\$(('atardecer', 'bosque', 'luna')[$k]).jpg" "$c\$($n[$k]).jpg" }
    Pref Transparencia 0; Pref ModoVentana 0
    $null = Abre "$c\$($n[$vecina]).jpg"; Tecla $hacia 900; Foto "$i-crudo-1"; Cierra
    Pref ModoVentana 1
    $h = Abre "$c\$($n[1]).jpg"; [void][F]::SetWindowPos($h, 0, 330, 90, 1260, 880, 4); Start-Sleep 1; Foto "$i-crudo-2"; Cierra
    Remove-ItemProperty $clave Ventana -ErrorAction Ignore
    Pref Transparencia 60; Pref ModoVentana 0
    $null = Abre "$c\$($n[2]).jpg"; Foto "$i-crudo-3"
    # El menú, con las opciones de transparencia a la vista.
    [void][F]::SetCursorPos(860, 330); Tecla 0x5D 700; foreach ($k in 1..5) { Tecla 0x28 }; Tecla 0x27 700; Foto "$i-crudo-4"
    [void][F]::SetCursorPos(1919, 540); Cierra
    Remove-Item $c -Recurse
  }
} finally { [void][F]::ShowWindow($barra, 5); Cierra; Devuelve-Preferencias; Quita-Fondo }

foreach ($i in 'es', 'en') {
  foreach ($n in 1..4) {
    $titulo, $renglon = $textos.$i[$n - 1]; $html = "$Carpeta\pagina.html"
    [IO.File]::WriteAllText($html, @"
<!DOCTYPE html><meta charset=utf-8><style>
body{margin:0;width:1920px;height:1080px;overflow:hidden;background:#0C0E11;color:#fff;font-family:'Segoe UI';display:flex;flex-direction:column;align-items:center}
h1{font-size:54px;font-weight:600;margin:38px 0 0;letter-spacing:-.5px}p{font-size:27px;color:#A9AEB8;margin:6px 0 32px}
main{width:1536px;height:864px;border-radius:16px;box-shadow:0 0 0 1px #343840;overflow:hidden}
/* El menú se muestra más de cerca. */
img{width:1536px}.n4{width:2560px;margin:-250px 0 0 -760px}
</style><h1>$titulo</h1><p>$renglon</p><main><img class=n$n src="$i-crudo-$n.png"></main>
"@)
    $foto = "$Carpeta\$i-$n.png"
    $e = Start-Process $edge "--headless=new --disable-gpu --hide-scrollbars --no-first-run --user-data-dir=`"$Carpeta\perfil`" --window-size=1920,1080 --screenshot=`"$foto`" `"file:///$($html.Replace('\', '/'))`"" -PassThru
    if (-not $e.WaitForExit(40000)) { $e.Kill(); throw "Edge no termina con $i-$n" }
    if (-not (Test-Path $foto)) { throw "falta $i-$n" }
  }
}
Remove-Item "$Carpeta\pagina.html", "$Carpeta\perfil", "$Carpeta\*-crudo-*.png" -Recurse -Force -ErrorAction Ignore
Get-ChildItem $Carpeta | Format-Table Name, Length
