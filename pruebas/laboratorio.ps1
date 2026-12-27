# Para averiguar como se porta Windows por dentro: «Mostrar en carpeta», muchas veces y de varias formas.
param([string]$Exe, [string]$Modo)
$ErrorActionPreference = 'Continue'
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class M {
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern IntPtr ILCreateFromPathW(string r);
  [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr c, uint n, IntPtr[] v, uint f);
  public static int Mostrar(string c, string a) { return SHOpenFolderAndSelectItems(ILCreateFromPathW(c), 1, new[] { ILCreateFromPathW(a) }, 0); }
  [DllImport("shell32.dll")] static extern int ILGetSize(IntPtr p);
  [ComImport, Guid("85CB6900-4D95-11CF-960C-0080C7F4EE85"), InterfaceType(ComInterfaceType.InterfaceIsDual)]
  public interface IShellWindows {
    int Count(); [return: MarshalAs(UnmanagedType.IDispatch)] object Item(object i); [return: MarshalAs(UnmanagedType.IUnknown)] object NewEnum();
    int Register([MarshalAs(UnmanagedType.IDispatch)] object d, int h, int c); int RegisterPending(int t, [In] ref object l, [In] ref object r, int c); void Revoke(int k);
    void OnNavigate(int k, [In] ref object l); void OnActivated(int k, [MarshalAs(UnmanagedType.VariantBool)] bool a);
    [PreserveSig] int FindWindowSW([In] ref object l, [In] ref object r, int c, out int h, int o, [MarshalAs(UnmanagedType.IDispatch)] out object d);
  }
  public static string Busca(string c, int clase, int como) {
    var w = (IShellWindows)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("9BA05972-F6A8-11CF-A442-00A0C90A8F39")));
    var p = ILCreateFromPathW(c); var b = new byte[ILGetSize(p)]; Marshal.Copy(p, b, 0, b.Length);
    object l = b, r = null, d; int h; int e = w.FindWindowSW(ref l, ref r, clase, out h, como, out d);
    return "clase " + clase + " como " + como + ": " + e.ToString("x") + " ventana " + h + " objeto " + (d != null) + " de " + w.Count();
  }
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
$env:EXPLORADOR_MODO = $Modo
Cierra
Prueba 1 'sin ventana' { & $una 1 }
Prueba 2 'con ella abierta' { & $una 2 }
Cierra
Start-Process $x "--abrir `"$(Join-Path $t 'c3')`""; Start-Sleep 3
foreach ($cl in 0, 1) { foreach ($op in 1, 3) { try { Di "    $([M]::Busca((Join-Path $t 'c3'), $cl, $op))" } catch { Di "    $_" } } }
Prueba 3 'cuando ya esta anotada' { & $una 3 }
Cierra
Prueba 4 'sin ventana' { & $una 4 }
Remove-Item -Recurse -Force 'HKCU:\Software\Classes\Folder\shell'
Write-Output "::notice title=mostrar ${Modo}::$($script:o -join '%0A')"
