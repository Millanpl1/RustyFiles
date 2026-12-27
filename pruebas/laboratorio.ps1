# Para averiguar como se porta Windows por dentro: que ventanas encuentra cuando otra app pide «Mostrar en carpeta».
$ErrorActionPreference = 'Continue'
Add-Type -TypeDefinition @'
using System; using System.Text; using System.Runtime.InteropServices;
[ComVisible(true), ClassInterface(ClassInterfaceType.AutoDispatch)] public class Cosa { public int HWND { get; set; } }
public static class M {
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern IntPtr ILCreateFromPathW(string r);
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SHSimpleIDListFromPath(string r);
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHParseDisplayName(string r, IntPtr b, out IntPtr p, uint q, out uint s);
  [DllImport("shell32.dll")] static extern int ILGetSize(IntPtr p);
  [DllImport("kernel32.dll")] static extern int GetCurrentThreadId();
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr GetModuleHandleW(string n);
  [DllImport("kernel32.dll", CharSet = CharSet.Ansi)] static extern IntPtr GetProcAddress(IntPtr m, string n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateWindowExW(uint ex, string c, string n, uint s, int x, int y, int w, int h, IntPtr p, IntPtr m, IntPtr i, IntPtr l);
  [DllImport("user32.dll")] static extern bool DestroyWindow(IntPtr h);
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct C { public uint s; public IntPtr f; public int a, b; public IntPtr i, j, k, l; public string m, n; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern ushort RegisterClassW(ref C c);
  [ComImport, Guid("85CB6900-4D95-11CF-960C-0080C7F4EE85"), InterfaceType(ComInterfaceType.InterfaceIsDual)]
  public interface IShellWindows {
    int Count(); [return: MarshalAs(UnmanagedType.IDispatch)] object Item(object i); [return: MarshalAs(UnmanagedType.IUnknown)] object NewEnum();
    int Register([MarshalAs(UnmanagedType.IDispatch)] object d, int h, int c); int RegisterPending(int t, [In] ref object l, [In] ref object r, int c); void Revoke(int k);
    void OnNavigate(int k, [In] ref object l); void OnActivated(int k, [MarshalAs(UnmanagedType.VariantBool)] bool a);
    [PreserveSig] int FindWindowSW([In] ref object l, [In] ref object r, int c, out int h, int o, [MarshalAs(UnmanagedType.IDispatch)] out object d);
  }
  public static IShellWindows W() { return (IShellWindows)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("9BA05972-F6A8-11CF-A442-00A0C90A8F39"))); }
  public static byte[] Id(string c, int como) { IntPtr p; uint s; if (como == 1) SHParseDisplayName(c, IntPtr.Zero, out p, 0, out s); else if (como == 2) p = SHSimpleIDListFromPath(c); else p = ILCreateFromPathW(c); var b = new byte[ILGetSize(p)]; Marshal.Copy(p, b, 0, b.Length); return b; }
  public static string Hex(string c, int como) { return BitConverter.ToString(Id(c, como)).Replace("-", ""); }
  public static string Busca(string c) {
    var w = W(); var t = new StringBuilder();
    foreach (int o in new[] { 0, 1, 3 }) { object l = Id(c, 0), r = null, d; int h; int e = w.FindWindowSW(ref l, ref r, 1, out h, o, out d); t.Append(" [" + o + "] " + (e == 0 ? "SI " + h + (d != null ? " con objeto" : "") : "no " + e.ToString("x"))); }
    return t.ToString();
  }
  public static IntPtr Crea(int k) {
    var c = new C { f = GetProcAddress(GetModuleHandleW("user32.dll"), "DefWindowProcW"), n = "CabinetWClass" }; RegisterClassW(ref c);
    switch (k) {
      case 0: return CreateWindowExW(0x08000080, "STATIC", "x", 0x80000000, 0, 0, 0, 0, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
      case 1: return CreateWindowExW(0, "STATIC", "x", 0x10CF0000, 50, 50, 300, 200, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
      case 2: return CreateWindowExW(0, "STATIC", "x", 0x00CF0000, 50, 50, 300, 200, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
      case 3: return CreateWindowExW(0, "CabinetWClass", "x", 0x10CF0000, 50, 50, 300, 200, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
      case 4: return CreateWindowExW(0, "CabinetWClass", "x", 0x00CF0000, 50, 50, 300, 200, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
      default: return CreateWindowExW(0x08000080, "STATIC", "x", 0x90000000, -50, -50, 1, 1, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
    }
  }
  public static string Una(string c, int k, int id, bool pend, bool nav, bool activa, int espera) {
    var w = W(); var h = Crea(k); object l = Id(c, id), r = null; int g = 0, p = 0; string s = "";
    try {
      if (pend) p = w.RegisterPending(GetCurrentThreadId(), ref l, ref r, 1);
      g = w.Register(new Cosa { HWND = (int)h }, (int)h, 1);
      if (nav) w.OnNavigate(g, ref l);
      if (activa) w.OnActivated(g, true);
      if (espera > 0) System.Threading.Thread.CurrentThread.Join(espera);
      s = Busca(c) + "   de " + w.Count();
    } catch (Exception e) { s = e.Message; }
    try { w.Revoke(g); } catch { } try { if (pend && p != g) w.Revoke(p); } catch { } DestroyWindow(h);
    return s;
  }
}
'@
$script:informe = @()
function Di($t) { $script:informe += "$t"; Write-Host $t }
$cv = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'; Di "$($cv.DisplayVersion) $($cv.CurrentBuild).$($cv.UBR)"
$d = Join-Path $env:RUNNER_TEMP 'mostrar\c'; $c = 'C:\mostrar\c'; $u = Join-Path $env:USERPROFILE 'Downloads\c'
$d, $c, $u, 'C:\mostrar\real' | ForEach-Object { New-Item -ItemType Directory -Force $_ | Out-Null }
Di "actual, D:         $([M]::Una($d, 0, 1, $true, $true, $false, 0))"
Di "actual, C:         $([M]::Una($c, 0, 1, $true, $true, $false, 0))"
Di "actual, Descargas  $([M]::Una($u, 0, 1, $true, $true, $false, 0))"
Di "id ILCreate        $([M]::Una($d, 0, 0, $true, $true, $false, 0))"
Di "id simple          $([M]::Una($d, 0, 2, $true, $true, $false, 0))"
Di "sin pendiente      $([M]::Una($d, 0, 1, $false, $true, $false, 0))"
Di "sin navegar        $([M]::Una($d, 0, 1, $true, $false, $false, 0))"
Di "activada           $([M]::Una($d, 0, 1, $true, $true, $true, 0))"
Di "tras 1 s           $([M]::Una($d, 0, 1, $true, $true, $false, 1000))"
Di "normal visible     $([M]::Una($d, 1, 1, $true, $true, $false, 0))"
Di "normal oculta      $([M]::Una($d, 2, 1, $true, $true, $false, 0))"
Di "Cabinet visible    $([M]::Una($d, 3, 1, $true, $true, $false, 0))"
Di "Cabinet oculta     $([M]::Una($d, 4, 1, $true, $true, $false, 0))"
Di "Cabinet vis activa $([M]::Una($d, 3, 1, $true, $true, $true, 300))"
Di "fuera de pantalla  $([M]::Una($d, 5, 1, $true, $true, $false, 0))"
foreach ($i in 0, 1, 2) { Di "id $i $([M]::Hex($d, $i))" }
Start-Process explorer.exe 'C:\mostrar\real'; Start-Sleep 6
Di "una de verdad:     $([M]::Busca('C:\mostrar\real'))"
(New-Object -ComObject Shell.Application).Windows() | ForEach-Object { Di "  $($_.HWND) $($_.LocationURL) $($_.FullName)" }
Di "con esa abierta    $([M]::Una($d, 0, 1, $true, $true, $false, 0))"
Di "misma que la real  $([M]::Una('C:\mostrar\real', 0, 1, $true, $true, $false, 0))"
$f = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -ErrorAction SilentlyContinue; Di "SeparateProcess $($f.SeparateProcess)"
Write-Output "::notice title=ventanas::$($script:informe -join '%0A')"
