# Lo que comparten las pruebas que miran la pantalla. Se carga con un punto adelante.
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Frente {
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr tras, int x, int y, int w, int a, uint f);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool AllowSetForegroundWindow(int p);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  public static int Quien() { uint p; GetWindowThreadProcessId(GetForegroundWindow(), out p); return (int)p; }
  // Tapa todo con la ventana de fondo y le hace clic donde ya está el mouse. Con ese clic, Windows deja
  // que el programa que abra esta prueba quede al frente, haya lo que haya abierto.
  public static bool Tomar(IntPtr fondo) {
    SetWindowPos(fondo, new IntPtr(-1), 0, 0, 0, 0, 3); Thread.Sleep(60);
    mouse_event(2, 0, 0, 0, IntPtr.Zero); mouse_event(4, 0, 0, 0, IntPtr.Zero); Thread.Sleep(120);
    bool si = GetForegroundWindow() == fondo && AllowSetForegroundWindow(-1);
    SetWindowPos(fondo, new IntPtr(-2), 0, 0, 0, 0, 3); Thread.Sleep(60); return si; }
}
'@
# Una ventana verde a pantalla completa, en este mismo proceso y con su propio hilo.
function Pon-Fondo {
  $script:fondo = [hashtable]::Synchronized(@{ h = [IntPtr]::Zero })
  $r = [RunspaceFactory]::CreateRunspace(); $r.ApartmentState = 'STA'; $r.ThreadOptions = 'ReuseThread'; $r.Open()
  $r.SessionStateProxy.SetVariable('s', $script:fondo)
  $script:hiloFondo = [PowerShell]::Create(); $script:hiloFondo.Runspace = $r
  [void]$script:hiloFondo.AddScript({
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $f = New-Object Windows.Forms.Form; $f.FormBorderStyle = 0; $f.ShowInTaskbar = $false; $f.StartPosition = 'Manual'
    $f.Bounds = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $f.BackColor = [Drawing.Color]::FromArgb(0, 200, 0)
    $s.f = $f; $s.h = $f.Handle; [Windows.Forms.Application]::Run($f) })
  $script:finFondo = $script:hiloFondo.BeginInvoke()
  foreach ($i in 1..100) { if ($script:fondo.h -ne [IntPtr]::Zero) { break }; Start-Sleep -Milliseconds 100 }
  if ($script:fondo.h -eq [IntPtr]::Zero) { throw 'no se pudo abrir la ventana de fondo' }
  Start-Sleep 1 }
# Sin cerrarla, PowerShell no termina nunca.
function Quita-Fondo {
  [void][Frente]::PostMessage($script:fondo.h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
  if ($script:finFondo.AsyncWaitHandle.WaitOne(5000)) { $script:hiloFondo.Runspace.Dispose() } }
function Toma-Frente {
  foreach ($i in 1..8) {
    if ([Frente]::Tomar($script:fondo.h)) { return }
    Write-Host "aviso: $((Get-Process -Id ([Frente]::Quien()) -ErrorAction SilentlyContinue).ProcessName) no suelta el frente; se insiste"
    Start-Sleep -Milliseconds (300 * $i) }
  throw 'no se pudo tapar lo que hay abierto' }
# Las pruebas cambian las preferencias de Zas: se guardan las del usuario y al final vuelven.
$script:copiaPref = Join-Path $env:TEMP 'zas-preferencias.reg'
function Guarda-Preferencias {
  # Si quedó una copia de una prueba cortada, esa es la buena.
  if (-not (Test-Path $script:copiaPref)) {
    if (Test-Path HKCU:\Software\Zas) { & reg.exe export 'HKCU\Software\Zas' $script:copiaPref /y | Out-Null }
    else { Set-Content $script:copiaPref 'nada' -Encoding ascii } }
  Remove-Item HKCU:\Software\Zas -Recurse -ErrorAction SilentlyContinue; New-Item HKCU:\Software\Zas | Out-Null }
function Devuelve-Preferencias {
  Remove-Item HKCU:\Software\Zas -Recurse -ErrorAction SilentlyContinue
  if ((Get-Content $script:copiaPref -TotalCount 1) -ne 'nada') { Start-Process reg.exe -ArgumentList "import `"$($script:copiaPref)`"" -WindowStyle Hidden -Wait }
  Remove-Item $script:copiaPref }
