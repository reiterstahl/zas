# Usa Zas instalado desde su paquete de la Microsoft Store: lo que ahí cambia. Lo demás lo prueba probar-windows.ps1.
# BORRA las preferencias de Zas y desinstala el paquete: solo para un equipo descartable. Deja capturas en capturas/.
# Uso: probar-tienda.ps1 -Paquete Zas.msix
param([Parameter(Mandatory)][string]$Paquete)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Runtime.InteropServices; using System.Text;
public static class W {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint a, bool h, uint p);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern int GetPackageFamilyName(IntPtr p, ref uint n, StringBuilder s);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct SE { public int n; public uint mask; public IntPtr h;
    public string verb, file, args, dir; public int show; public IntPtr inst, idl; public string cls; public IntPtr key; public uint hot; public IntPtr icon, proc; }
  [DllImport("shell32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool ShellExecuteEx(ref SE e);
  // Abre con el tipo indicado, que es lo que Windows hace con el programa predeterminado.
  public static bool AbreComo(string tipo, string archivo) {
    var e = new SE { mask = 1, verb = "open", file = archivo, cls = tipo, show = 1 }; e.n = Marshal.SizeOf(e); return ShellExecuteEx(ref e); }
  public static string Titulo(IntPtr h) { var s = new StringBuilder(300); GetWindowText(h, s, 300); return s.ToString(); }
  public static string Familia(IntPtr h) {
    uint pid, n = 100; GetWindowThreadProcessId(h, out pid); var s = new StringBuilder(100); var p = OpenProcess(0x1000, false, pid);
    int r = GetPackageFamilyName(p, ref n, s); CloseHandle(p); return r == 0 ? s.ToString() : ""; }
  public static Bitmap Captura(int x, int y, int w, int h) {
    var b = new Bitmap(w, h); using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, b.Size); return b; }
}
'@
[void][W]::SetProcessDPIAware()
$raiz = Split-Path $PSScriptRoot; $cap = "$raiz\capturas"; New-Item $cap -ItemType Directory -Force | Out-Null
$nombre = (Get-Content "$raiz\tienda\identidad.json" -Raw -Encoding utf8 | ConvertFrom-Json).nombre
$familia = (Get-AppxPackage $nombre).PackageFamilyName; $datos = "$env:LOCALAPPDATA\Packages\$familia"; $clave = 'HKCU:\Software\Zas'
. $PSScriptRoot\probar-comun.ps1
$pantalla = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $mx = [int]($pantalla.Width / 2); $my = [int]($pantalla.Height / 2)
$fallas = 0
function Exige($cond, $t) { if ($cond) { Write-Host "ok: $t" } else { Write-Host "FALLA: $t"; $script:fallas++ } }
function Espera([scriptblock]$que, $segundos = 10) {
  $reloj = [Diagnostics.Stopwatch]::StartNew()
  while ($reloj.Elapsed.TotalSeconds -lt $segundos) { if (& $que) { return $true }; Start-Sleep -Milliseconds 50 }
  $false }
function Foto($n) { $b = [W]::Captura(0, 0, $pantalla.Width, $pantalla.Height); $b.Save("$cap\$n.png", [Drawing.Imaging.ImageFormat]::Png); $b.Dispose() }
function Punto($x, $y) { $b = [W]::Captura($x, $y, 1, 1); $c = $b.GetPixel(0, 0); $b.Dispose(); $c }
function Tecla([byte]$k) { [W]::keybd_event($k, 0, 0, 0); [W]::keybd_event($k, 0, 2, 0); Start-Sleep -Milliseconds 600 }
function Ventana { [W]::FindWindow('Zas', [NullString]::Value) }
function Completa { ([W]::GetWindowLong((Ventana), -16) -band 0x80000000) -ne 0 }
# Con qué tipo registró el paquete cada extensión.
function Clase($ext) {
  $k = "Registry::HKEY_CLASSES_ROOT\.$ext\OpenWithProgids"
  if (Test-Path $k) { (Get-Item $k).Property | Where-Object {
    (Get-ItemProperty "Registry::HKEY_CLASSES_ROOT\$_\Application" -ErrorAction Ignore).AppUserModelID -eq "$familia!Zas" } | Select-Object -First 1 } }
function Abre($archivo) {
  Toma-Frente; [void][W]::AbreComo((Clase ([IO.Path]::GetExtension($archivo).TrimStart('.'))), $archivo)
  $t = "$(Split-Path $archivo -Leaf) - Zas"
  $si = Espera { $h = Ventana; $h -ne 0 -and [W]::IsWindowVisible($h) -and [W]::Titulo($h) -eq $t }
  if (-not $si) { Write-Host "  hay «$([W]::Titulo((Ventana)))»" }
  Start-Sleep -Milliseconds 1500; $si }
function Cierra { Tecla 0x1B; Exige (Espera { -not (Get-Process zas -ErrorAction Ignore) }) 'Esc lo cierra' }

$c = 'C:\fotos'; New-Item $c -ItemType Directory -Force | Out-Null
$b = New-Object Drawing.Bitmap 900, 900; $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::Red); $g.Dispose()
$f = [Drawing.Imaging.ImageFormat]
foreach ($x in @{ 'jpg' = $f::Jpeg; 'jpeg' = $f::Jpeg; 'jpe' = $f::Jpeg; 'jfif' = $f::Jpeg; 'png' = $f::Png; 'gif' = $f::Gif; 'bmp' = $f::Bmp }.GetEnumerator()) {
  $b.Save("$c\foto ñandú.$($x.Key)", $x.Value) }
$b.Dispose()
Pon-Fondo; Guarda-Preferencias
try {
  # Como quedan si ya se usaba el del instalador: en ventana y en inglés.
  Set-ItemProperty $clave Presentado 1 -Type DWord; Set-ItemProperty $clave ModoVentana 1 -Type DWord; Set-ItemProperty $clave Idioma 2 -Type DWord

  Write-Host '== cómo lo conoce Windows'
  $inicio = @(Get-StartApps | Where-Object AppID -eq "$familia!Zas").Name; Exige ($inicio -eq 'Zas') "en el menú Inicio se llama «$inicio»"
  $todas = 'jpg', 'jpeg', 'jpe', 'jfif', 'png', 'webp', 'gif', 'bmp', 'heic', 'heif', 'hif', 'avif', 'svg'
  $faltan = $todas | Where-Object { -not (Clase $_) }; Exige (-not $faltan) "está en «Abrir con» de los 13 tipos: $faltan"

  Write-Host '== abrir con doble clic'
  foreach ($e in 'jpg', 'jpeg', 'jpe', 'jfif', 'png', 'gif', 'bmp') {
    $a = "$c\foto ñandú.$e"; $si = Abre $a; $p = Punto $mx $my
    Exige ($si -and $p.R -gt 245 -and $p.G -lt 12 -and $p.B -lt 12) "se ve el .$e`: $p"
    if ($e -eq 'jpg') {
      Exige ([W]::Familia((Ventana)) -eq $familia) "corre dentro del paquete: $([W]::Familia((Ventana)))"
      Exige (-not (Completa)) 'trae las opciones del otro Zas'; Foto tienda-1-en-ventana }
    Cierra }
  # Los códecs de HEIC y AVIF son de otros paquetes.
  foreach ($m in 'mueve.webp', 'zas.svg', 'girada.avif') {
    $si = Abre "$PSScriptRoot\muestras\$m"; Foto "tienda-2-$m"
    Exige $si "abre $m"; if ($m -eq 'girada.avif') { $p = Punto ($mx - 60) ($my - 60); Exige ($p.R -gt 235 -and $p.G -lt 20 -and $p.B -lt 20) "y se ve: $p" }
    Cierra }

  Write-Host '== lo que recuerda'
  Exige (Abre "$c\foto ñandú.png") 'abre'; Tecla 0x46; Exige (Completa) 'F pasa a pantalla completa'; Cierra
  Exige (Abre "$c\foto ñandú.png") 'abre'; Exige (Completa) 'y así queda la próxima vez'
  Exige ((Get-ItemProperty $clave).ModoVentana -eq 1) 'sin tocar las opciones del otro Zas'

  Write-Host '== ver si hay una nueva'
  $antes = @(Get-Process msedge, chrome, firefox -ErrorAction Ignore).Count
  Tecla 0x5D; Foto tienda-3-menu; Tecla 0x26; Tecla 0x0D; Start-Sleep 5; Foto tienda-4-la-store
  Exige (@(Get-Process msedge, chrome, firefox -ErrorAction Ignore).Count -eq $antes) 'no abre el navegador'
  # Un Windows Server no trae la Store: ahí, Windows pregunta con qué abrir la dirección.
  $hay = Get-Process WinStore.App, OpenWith -ErrorAction Ignore; Exige $hay "le pide la Store a Windows: $($hay.Name)"
  $hay | Stop-Process -Force -ErrorAction Ignore; Get-Process zas -ErrorAction Ignore | Stop-Process -Force

  Write-Host '== desinstalarlo, con Zas abierto'
  Exige (Abre "$c\foto ñandú.png") 'abre'
  Get-AppxPackage $nombre | Remove-AppxPackage
  Exige (Espera { -not (Get-Process zas -ErrorAction Ignore) -and -not (Test-Path $datos) } 20) 'se cierra y no queda nada suyo'
  Exige (-not (Clase png)) 'ni en «Abrir con»'
  Remove-Item $clave -Recurse; Add-AppxPackage $Paquete
  Exige (Abre "$c\foto ñandú.png") 'se vuelve a instalar y abre'; Exige (Completa) 'de cero, a pantalla completa'; Cierra
  Exige (-not (Test-Path $clave)) 'lo que anota no sale del paquete'
} finally {
  Get-Process zas -ErrorAction Ignore | Stop-Process -Force -ErrorAction Ignore
  Devuelve-Preferencias; Quita-Fondo; Remove-Item $c -Recurse -Force -ErrorAction Ignore }
Write-Host "Fallas: $fallas"; exit [Math]::Min($fallas, 1)
