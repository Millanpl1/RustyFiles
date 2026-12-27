# Para averiguar como se porta Windows por dentro: «Mostrar en carpeta», muchas veces y de varias formas.
param([string]$Exe)
$ErrorActionPreference = 'Continue'
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class M {
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern IntPtr ILCreateFromPathW(string r);
  [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr c, uint n, IntPtr[] v, uint f);
  public static int Mostrar(string c, string a) { return SHOpenFolderAndSelectItems(ILCreateFromPathW(c), 1, new[] { ILCreateFromPathW(a) }, 0); }
  public static int Solo(string a) { return SHOpenFolderAndSelectItems(ILCreateFromPathW(a), 0, null, 0); }
}
'@
$script:o = @()
function Di($t) { $script:o += "$t"; Write-Host $t }
$t = Join-Path $env:RUNNER_TEMP 'mostrar'; $env:EXPLORADOR_TRAZA = Join-Path $t 'traza.txt'
1..14 | ForEach-Object { New-Item -ItemType Directory -Force (Join-Path $t "c$_") | Out-Null; Set-Content (Join-Path $t "c$_\uno.txt") 'x' }
$x = Join-Path $env:LOCALAPPDATA 'Programs\Explorador\Explorador.exe'
New-Item -ItemType Directory -Force (Split-Path $x) | Out-Null; Copy-Item $Exe $x -Force
$k = 'HKCU:\Software\Classes\Folder\shell\open\command'
New-Item -Force $k | Out-Null; Set-ItemProperty $k '(default)' "`"$x`" --abrir `"%1`""; Set-ItemProperty $k 'DelegateExecute' ''
function Cierra { Get-Process Explorador -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1 }
function Prueba($n, $que, [scriptblock]$b) {
  Remove-Item $env:EXPLORADOR_TRAZA -ErrorAction SilentlyContinue
  $cero = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); $r = & $b; $ms = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - $cero
  Start-Sleep -Milliseconds 700
  Di ("{0} c{1} {2}: {3:x} en {4} ms" -f $(if ($r) { 'MAL ' } else { 'bien' }), $n, $que, $r, $ms)
  if (Test-Path $env:EXPLORADOR_TRAZA) { Get-Content $env:EXPLORADOR_TRAZA | ForEach-Object { $m, $p, $l = $_ -split ' ', 3; Di "    +$([int64]$m - $cero) [$p] $l" } } else { Di '    sin traza' }
}
$una = { param($n) $c = Join-Path $t "c$n"; [M]::Mostrar($c, (Join-Path $c 'uno.txt')) }
Cierra
Prueba 1 'sin ventana' { & $una 1 }
Prueba 2 'con ella abierta' { & $una 2 }
Prueba 3 'con ella abierta' { & $una 3 }
Prueba 3 'la misma' { & $una 3 }
Start-Sleep 12
Prueba 4 'tras un rato' { & $una 4 }
Cierra
Start-Process (Join-Path $t 'c5'); Start-Sleep 2
Prueba 6 'recien abierta otra carpeta' { & $una 6 }
Cierra
Prueba 7 'sin ventana' { & $una 7 }
Start-Sleep 12; Cierra
Prueba 8 'sin ventana' { & $una 8 }
Prueba 9 'como los navegadores, solo el archivo' { [M]::Solo((Join-Path $t 'c9\uno.txt')) }
Prueba 10 'con ella abierta' { & $una 10 }
Cierra
Remove-Item -Recurse -Force 'HKCU:\Software\Classes\Folder\shell'
Write-Output "::notice title=mostrar::$($script:o -join '%0A')"
