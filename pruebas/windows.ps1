# Maneja la app en un Windows de verdad, con raton y teclado. Lo corre GitHub: ver .github/workflows/pruebas.yml
# Ojo: cierra la app, cambia sus ajustes y toca el registro de quien lo corre. No es para el equipo de diario.
param([Parameter(Mandatory)][string]$Exe, [string]$Publicada, [string]$Vieja)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Solo para las maquinas de GitHub' }
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class U {
  public struct P { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int a, bool r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref P p);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern IntPtr ILCreateFromPathW(string r);
  [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr c, uint n, IntPtr[] v, uint f);
  // Lo mismo que hacen los navegadores con «Mostrar en carpeta».
  public static int Mostrar(string c, string a) { return SHOpenFolderAndSelectItems(ILCreateFromPathW(c), 1, new[] { ILCreateFromPathW(a) }, 0); }
}
'@
$script:lineas = @(); $script:mal = 0
function Di([bool]$ok, [string]$que) { $script:lineas += $(if ($ok) { 'bien  ' } else { $script:mal++; 'MAL   ' }) + $que; Write-Host $script:lineas[-1] }
function Espera([scriptblock]$si, [double]$seg = 15) { $f = (Get-Date).AddSeconds($seg); while ((Get-Date) -lt $f) { if (& $si) { return $true }; Start-Sleep -Milliseconds 150 }; [bool](& $si) }
function Ventana { Get-Process Explorador -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1 }
function Titulo { $v = Ventana; if ($v) { $v.MainWindowTitle } else { '' } }
function Cierra { Get-Process Explorador -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 700 }
function Coloca { $h = (Ventana).MainWindowHandle; [void][U]::MoveWindow($h, 0, 0, 1000, 700, $true); [void][U]::SetForegroundWindow($h); Start-Sleep -Milliseconds 600 }
function Clic([int]$x, [int]$y) {
  $p = New-Object U+P; $p.X = $x; $p.Y = $y; [void][U]::ClientToScreen((Ventana).MainWindowHandle, [ref]$p)
  [void][U]::SetCursorPos($p.X, $p.Y); Start-Sleep -Milliseconds 250; [U]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 40; [U]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds 500
}
function Teclas([string]$t) { [System.Windows.Forms.SendKeys]::SendWait($t); Start-Sleep -Milliseconds 350 }
function Intenta([string]$que, [scriptblock]$b) { try { & $b } catch { Di $false "${que}: $_" } }

$t = Join-Path $env:RUNNER_TEMP 'banco'; $c = Join-Path $t 'Caja ñ'
New-Item -ItemType Directory -Force $c, (Join-Path $t 'Otra') | Out-Null
'uno', 'dos', 'tres' | ForEach-Object { Set-Content (Join-Path $c "$_.txt") $_ }
$orden = 'HKCU:\Software\Classes\Folder\shell\open\command'
$instalada = Join-Path $env:LOCALAPPDATA 'Programs\Explorador\Explorador.exe'

Intenta 'abrir' {
  Start-Process $Exe "`"$c`""
  Di (Espera { (Titulo) -like 'Caja ñ*' }) "abre una carpeta: «$(Titulo)»"
  Coloca; Di ([U]::GetForegroundWindow() -eq (Ventana).MainWindowHandle) 'esta delante'
  Start-Sleep 6; $a = (Ventana).TotalProcessorTime.TotalMilliseconds; Start-Sleep 8; $v = Ventana
  $u = ($v.TotalProcessorTime.TotalMilliseconds - $a) / 80
  Di ($u -lt 3) ("en reposo gasta {0:N1} % de un nucleo y {1:N0} MB propios" -f $u, ($v.PrivateMemorySize64 / 1MB))
}
Intenta 'papelera' {
  Teclas '{DOWN}'; Teclas '{DEL}'
  Di (Espera { @(Get-ChildItem $c).Count -eq 2 }) 'Supr manda a la papelera'
  Teclas '^z'; Di (Espera { @(Get-ChildItem $c).Count -eq 3 }) 'Ctrl+Z lo saca de la papelera'
  Di (-not (Get-ChildItem $c | Where-Object { (Get-Content $_.FullName) -ne $_.BaseName })) 'vuelve con su contenido'
  Teclas '^y'; Di (Espera { @(Get-ChildItem $c).Count -eq 2 }) 'Ctrl+Y lo vuelve a borrar'
  Teclas '^z'; Di (Espera { @(Get-ChildItem $c).Count -eq 3 }) 'y vuelve otra vez'
}
Intenta 'siempre' {
  Clic 972 68; Teclas '{UP}'; Teclas '{UP}'; Teclas '{ENTER}'
  Di (Espera { (Test-Path $orden) -and (Test-Path $instalada) }) 'usar siempre esta app: queda anotada e instalada'
  Start-Sleep 3; Cierra
  Start-Process (Join-Path $t 'Otra')
  Di (Espera { (Titulo) -like 'Otra*' }) "Windows abre una carpeta con ella: «$(Titulo)»"
  $r = [U]::Mostrar($c, (Join-Path $c 'dos.txt'))
  Di (($r -eq 0) -and (Espera { (Titulo) -like 'Caja ñ*' })) "mostrar en carpeta: «$(Titulo)» ($r)"
  Start-Sleep 3; Coloca; Set-Clipboard 'nada'; Teclas '^+c'; Start-Sleep 1
  $p = "$(Get-Clipboard)"; Di ($p -like '*dos.txt*') "deja elegido el archivo: «$p»"
  Di (@(Get-Process Explorador | Where-Object { $_.MainWindowHandle -ne 0 }).Count -eq 1) 'todo en una sola ventana'
}
Intenta 'win+e' {
  Cierra
  [U]::keybd_event(0x5B, 0, 0, 0); [U]::keybd_event(0x45, 0, 0, 0); [U]::keybd_event(0x45, 0, 2, 0); [U]::keybd_event(0x5B, 0, 2, 0)
  Di (Espera { Ventana } 12) "Win+E la abre: «$(Titulo)»"
}
Intenta 'papelera de windows' {
  Cierra; Start-Process 'shell:RecycleBinFolder'; Start-Sleep 8
  Di (@(Get-Process Explorador -ErrorAction SilentlyContinue).Count -eq 0) 'la Papelera se queda en el de Windows, sin dar vueltas'
}
Intenta 'quitar' {
  Cierra; Start-Process $instalada; [void](Espera { Ventana }); Start-Sleep 2; Coloca
  Clic 972 68; Teclas '{UP}'; Teclas '{UP}'; Teclas '{ENTER}'
  Di (Espera { -not (Test-Path $orden) }) 'al desactivarla, el registro queda como estaba'
}
if (Test-Path $Publicada) { Intenta 'actualizar' {
  Cierra; $d = Join-Path $env:RUNNER_TEMP 'vieja'; New-Item -ItemType Directory -Force $d | Out-Null
  $x = Join-Path $d 'Explorador.exe'; Copy-Item $Vieja $x; $buena = (Get-FileHash $Publicada).Hash
  Start-Process $x "`"$c`""; [void](Espera { Ventana }); Coloca; Start-Sleep 14
  Clic 792 20; $ok = Espera { try { (Get-FileHash $x).Hash -eq $buena } catch { $false } } 60
  Di $ok "se actualiza sola desde GitHub: $((Get-Item $x).VersionInfo.FileVersion)"
  Di (Espera { ((Ventana).Path -eq $x) -and ((Titulo) -like 'Caja ñ*') }) "y se vuelve a abrir donde estaba: «$(Titulo)»"
  Di (Espera { -not (Test-Path (Join-Path $d 'Explorador.viejo')) }) 'sin dejar restos'
} }
Cierra
Write-Output "::$(if ($script:mal) { 'error' } else { 'notice' }) title=ventana::$($script:lineas -join '%0A')"
exit $(if ($script:mal) { 1 } else { 0 })
