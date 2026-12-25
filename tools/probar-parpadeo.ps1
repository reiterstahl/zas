# Mira la pantalla sin pausa mientras Zas abre una foto, y falla si algo parpadea.
# Pensado para GitHub Actions: cambia las preferencias del usuario que lo corre.
param([string]$Zas = "$(Split-Path $PSScriptRoot)\dist\zas.exe", [int]$Veces = 4)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing; using System.Runtime.InteropServices;
public static class M {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
  [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr h);
  [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr h, IntPtr o);
  [DllImport("gdi32.dll")] static extern bool BitBlt(IntPtr d, int x, int y, int w, int h, IntPtr s, int sx, int sy, uint r);
  [StructLayout(LayoutKind.Sequential)] struct BI { public int s, w, h; public short p, b; public int c, i, x, y, u, m; }
  [DllImport("gdi32.dll")] static extern IntPtr CreateDIBSection(IntPtr h, ref BI b, uint u, out IntPtr bits, IntPtr s, uint o);
  public static int Muestras;
  // Copia una fila de la pantalla una y otra vez. Devuelve cada cambio: milisegundo, fondo, borde y centro de la foto.
  public static List<string> Mirar(int ancho, int y, int ms, int xFondo, int xBorde, int xCentro) {
    var pantalla = GetDC(IntPtr.Zero); var dc = CreateCompatibleDC(pantalla); IntPtr bits;
    var bi = new BI { s = 40, w = ancho, h = -1, p = 1, b = 32 };
    SelectObject(dc, CreateDIBSection(dc, ref bi, 0, out bits, IntPtr.Zero, 0));
    var r = new List<string>(); string antes = ""; var t = Stopwatch.StartNew(); Muestras = 0;
    while (t.ElapsedMilliseconds < ms) {
      BitBlt(dc, 0, 0, ancho, 1, pantalla, 0, y, 0x00CC0020); Muestras++;
      Func<int, string> c = x => { int v = Marshal.ReadInt32(bits, x * 4); return ((v >> 16) & 255) + "," + ((v >> 8) & 255) + "," + (v & 255); };
      string e = c(xFondo) + " " + c(xBorde) + " " + c(xCentro);
      if (e != antes) { r.Add(t.ElapsedMilliseconds + " " + e); antes = e; } }
    return r; }
}
'@
[void][M]::SetProcessDPIAware()
$P = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $mx = [int]($P.Width / 2); $my = [int]($P.Height / 2)
$dir = Join-Path $env:TEMP 'parpadeo'; New-Item -ItemType Directory -Force $dir | Out-Null
$b = New-Object Drawing.Bitmap 1500, 1500; $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::Blue)
$g.FillRectangle([Drawing.Brushes]::Red, 600, 600, 300, 300); $g.Dispose(); $b.Save("$dir\a.png")
$b.Save("$dir\b.jpg", [Drawing.Imaging.ImageFormat]::Jpeg)
# Una que tarda en decodificarse: la ventana aparece antes que la foto.
$enorme = New-Object Drawing.Bitmap 8000, 8000; $g = [Drawing.Graphics]::FromImage($enorme); $g.InterpolationMode = 'NearestNeighbor'
$g.DrawImage($b, 0, 0, 8000, 8000); $g.Dispose(); $enorme.Save("$dir\c.png")
# Pesa lo suficiente para que se decodifique y se pinte por franjas, con la ventana tapada.
$enorme.Save("$dir\d.jpg", [Drawing.Imaging.ImageFormat]::Jpeg); $enorme.Dispose(); $b.Dispose()
$verde = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-Command', @'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$f = New-Object Windows.Forms.Form; $f.FormBorderStyle = 0; $f.WindowState = 2; $f.ShowInTaskbar = $false
$f.BackColor = [Drawing.Color]::FromArgb(0, 200, 0); [Windows.Forms.Application]::Run($f)
'@
Start-Sleep 4
if (-not (Test-Path HKCU:\Software\Zas)) { New-Item HKCU:\Software\Zas | Out-Null }
function Pref($n, $v) { Set-ItemProperty HKCU:\Software\Zas $n $v -Type DWord }
Pref Presentado 1; Pref AlAbrir 1; Pref ColorFondo 0xFF0000
$xBorde = $mx - [int]($P.Height * 0.4)
$script:fallas = 0
function Tecla([byte]$k) { [M]::keybd_event($k, 0, 0, 0); [M]::keybd_event($k, 0, 2, 0); Start-Sleep -Milliseconds 250 }
# Abre el menú en una esquina, lejos de la fila que se mira, y elige «Mucha (60 %)».
function Elegir-Transparencia {
  [void][M]::SetCursorPos($P.Width - 5, 5); [M]::mouse_event(8, 0, 0, 0, 0); [M]::mouse_event(16, 0, 0, 0, 0); Start-Sleep -Milliseconds 500
  foreach ($k in 0x28, 0x28, 0x28, 0x28, 0x27, 0x28, 0x28, 0x28) { Tecla $k }
  [M]::keybd_event(0x0D, 0, 0, 0); [M]::keybd_event(0x0D, 0, 2, 0) }
# El fondo es rojo puro: opaco se ve 255,0,0 y al 60 % sobre el verde, 102,120,0. Negro no tiene que haber nunca.
function Prueba($nombre, $transparencia, $opciones, $fotos = @('a.png', 'b.jpg'), [switch]$PorMenu) {
  Pref Transparencia $transparencia; $malas = 0; $ejemplo = $null; $muestras = 0
  foreach ($i in 1..$Veces) {
    $foto = $fotos[$i % $fotos.Count]
    $v = Start-Process $Zas -ArgumentList "$opciones `"$dir\$foto`"" -PassThru
    if ($PorMenu) { Start-Sleep -Milliseconds 2200; Elegir-Transparencia }
    $cambios = [M]::Mirar($P.Width, $my, 2200, 12, $xBorde, $mx); $muestras += [M]::Muestras
    $v.Kill(); $v.WaitForExit(); Start-Sleep -Milliseconds 500
    $motivos = @(); $habia = $false; $verdeAntes = 256; $rojoAntes = -1
    foreach ($linea in $cambios) {
      $ms, $uno, $dos, $tres = $linea -split ' '
      $fo = [int[]]($uno -split ','); $bo = [int[]]($dos -split ','); $ce = [int[]]($tres -split ',')
      if ($fo[0] -lt 40 -and $fo[1] -lt 60) { $motivos += "negro en $ms" }
      if ($fo[1] -gt $verdeAntes + 4 -or $fo[0] -lt $rojoAntes - 4) { $motivos += "el fondo retrocede en $ms" }
      $verdeAntes = $fo[1]; $rojoAntes = $fo[0]
      $esta = $ce[0] -gt 225 -and $ce[1] -lt 25 -and $ce[2] -lt 25 -and $bo[2] -gt 225 -and $bo[0] -lt 25
      if ($habia -and -not $esta) { $motivos += "la foto desaparece en $ms" }
      if ($esta) { $habia = $true } }
    if ($PorMenu) { $motivos = @($motivos | Where-Object { $_ -notmatch 'retrocede' }); if ((Get-ItemProperty HKCU:\Software\Zas).Transparencia -ne 60) { $motivos += 'el menú no cambió la transparencia' } }
    if (-not $habia) { $motivos += 'la foto no llegó' }
    if ($motivos) { $malas++; if (-not $ejemplo) { $ejemplo = "$($motivos -join '; ')`n    " + (($cambios | Select-Object -Last 14) -join "`n    ") } } }
  if ($malas) { Write-Host "FALLA: $nombre`: $malas de $Veces parpadean ($([int]($muestras / $Veces)) muestras por apertura)`n  $ejemplo"; $script:fallas++ }
  else { Write-Host "ok: $nombre`: $Veces aperturas sin parpadeo ($([int]($muestras / $Veces)) muestras por apertura)" } }
Prueba 'traslúcida' 60 '--efecto 0'
Prueba 'traslúcida, con efecto' 60 '--efecto 220'
Prueba 'traslúcida, gráfica lenta' 60 '--efecto 0 --demora-gpu 400'
Prueba 'traslúcida, con efecto y gráfica lenta' 60 '--efecto 220 --demora-gpu 400'
Prueba 'traslúcida, foto pesada' 60 '--efecto 0' @('c.png')
Prueba 'traslúcida, foto pesada y gráfica lenta' 60 '--efecto 0 --demora-gpu 400' @('c.png')
Prueba 'de opaca a traslúcida desde el menú' 0 '--efecto 0 --demora-gpu 300' -PorMenu
Prueba 'opaca' 0 '--efecto 0'
Prueba 'opaca, pintada por franjas' 0 '--efecto 0' @('d.jpg')
Prueba 'opaca, foto pesada' 0 '--efecto 0' @('c.png')
Prueba 'opaca, con efecto' 0 '--efecto 220'
Prueba 'efecto corto, foto pesada' 0 '--efecto 20' @('d.jpg')
Stop-Process $verde -ErrorAction SilentlyContinue
Write-Host "Fallas: $script:fallas"; exit [Math]::Min($script:fallas, 1)
