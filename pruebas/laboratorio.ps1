# Para averiguar como se porta Windows por dentro. No prueba la app.
param([string]$Parte)
$ErrorActionPreference = 'Continue'
Add-Type -TypeDefinition @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class L {
  public delegate bool F(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(F f, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, F f, IntPtr p);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int i);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint q);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder b, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder b, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, StringBuilder l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, string l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern IntPtr PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll", SetLastError = true)] public static extern uint SendInput(uint n, long[] v, int t);
  // Una tecla: INPUT de 40 bytes, con type=1, wVk y dwFlags.
  public static uint Tecla(int vk, bool suelta) { return SendInput(1, new long[] { 1, (long)(uint)vk | (suelta ? 2L << 32 : 0L), 0, 0, 0 }, 40); }
  static string C(IntPtr h) { var c = new StringBuilder(200); GetClassNameW(h, c, 200); return c.ToString(); }
  static string T(IntPtr h) { var t = new StringBuilder(300); IntPtr r; SendMessageTimeoutW(h, 13, (IntPtr)300, t, 2, 500, out r); return t.ToString(); }
  public static bool Pon(IntPtr h, string t) { IntPtr r; return SendMessageTimeoutW(h, 12, IntPtr.Zero, t, 2, 3000, out r) != IntPtr.Zero; }
  public static bool Manda(IntPtr h, uint m, long w, long l) { IntPtr r; return SendMessageTimeoutW(h, m, (IntPtr)w, (IntPtr)l, 2, 3000, out r) != IntPtr.Zero; }
  public static bool Teclea(IntPtr h, string t) { IntPtr r; Manda(h, 0xB1, 0, -1); return SendMessageTimeoutW(h, 0xC2, (IntPtr)1, t, 2, 3000, out r) != IntPtr.Zero; }
  public static IntPtr Padre(IntPtr h) { return GetAncestor(h, 1); }
  public static string Lee(IntPtr h) { return T(h); }
  public static string Una(IntPtr h) { uint q; GetWindowThreadProcessId(h, out q); string p = "?"; try { p = System.Diagnostics.Process.GetProcessById((int)q).ProcessName; } catch { } var t = new StringBuilder(200); GetWindowTextW(h, t, 200); return h + "|" + C(h) + "|" + t + "|" + p + "|" + q; }
  public static string[] Ventanas() { var v = new List<string>(); EnumWindows((h, p) => { if (IsWindowVisible(h)) v.Add(Una(h)); return true; }, IntPtr.Zero); return v.ToArray(); }
  public static IntPtr Dialogo(int pid) { IntPtr d = IntPtr.Zero; EnumWindows((h, p) => { uint q; GetWindowThreadProcessId(h, out q); if (IsWindowVisible(h) && C(h) == "#32770" && (pid == 0 || q == pid)) { d = h; return false; } return true; }, IntPtr.Zero); return d; }
  public static string[] Hijas(IntPtr d) { var v = new List<string>(); EnumChildWindows(d, (h, p) => { int n = 0; var a = h; while (a != d && a != IntPtr.Zero && n < 20) { a = GetAncestor(a, 1); n++; } var c = C(h); if (c == "Edit" || c == "Button" || c == "ComboBox" || c == "ComboBoxEx32" || c == "ToolbarWindow32" || c == "DUIViewWndClassName" || c == "SHELLDLL_DefView") v.Add(n + " " + c + " " + GetDlgCtrlID(h) + (IsWindowVisible(h) ? "" : " oculta") + " en " + C(GetAncestor(h, 1)) + " «" + T(h) + "»"); return true; }, IntPtr.Zero); return v.ToArray(); }
  public static IntPtr Caja(IntPtr d, int id) { IntPtr r = IntPtr.Zero; EnumChildWindows(d, (h, p) => { if (C(h) == "Edit" && IsWindowVisible(h) && GetDlgCtrlID(h) == id) { r = h; return false; } return true; }, IntPtr.Zero); return r; }
}
'@
$script:o = @()
function Di($t) { $script:o += "$t"; Write-Host $t }
function Cuenta($n) { Write-Output "::notice title=${n}::$($script:o -join '%0A')"; $script:o = @() }
$t = Join-Path $env:RUNNER_TEMP "dialogos-$Parte"; New-Item -ItemType Directory -Force (Join-Path $t 'Ñu x') | Out-Null
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes -ErrorAction SilentlyContinue
$ok = { param($d) [void][L]::PostMessageW($d, 0x111, [IntPtr]1, [L]::GetDlgItem($d, 1)) }
$uia = { param($c, $x) $e = [System.Windows.Automation.AutomationElement]::FromHandle($c); $e.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($x) }
# Cada una: como se escribe y como se acepta.
$formas = [ordered]@{
  'WM_SETTEXT'          = { param($d, $c, $x) [void][L]::Pon($c, $x); & $ok $d }
  'EM_REPLACESEL'       = { param($d, $c, $x) [void][L]::Teclea($c, $x); & $ok $d }
  'EM_REPLACESEL, foco' = { param($d, $c, $x) [void][L]::Manda($d, 0x28, [int64]$c, 1); [void][L]::Teclea($c, $x); & $ok $d }
  'WM_SETTEXT, foco'    = { param($d, $c, $x) [void][L]::Manda($d, 0x28, [int64]$c, 1); [void][L]::Pon($c, $x); & $ok $d }
  'WM_SETTEXT, aviso'   = { param($d, $c, $x) [void][L]::Pon($c, $x); $k = [L]::Padre($c); [void][L]::Manda([L]::Padre($k), 0x111, 0x50000, [int64]$k); & $ok $d }
  'UIA'                 = { param($d, $c, $x) & $uia $c $x; & $ok $d }
  'WM_SETTEXT, Intro'   = { param($d, $c, $x) [void][L]::Pon($c, $x); [void][L]::PostMessageW($c, 0x100, [IntPtr]13, [IntPtr]0x1C0001) }
  'EM_REPLACESEL, clic' = { param($d, $c, $x) [void][L]::Teclea($c, $x); [void][L]::PostMessageW([L]::GetDlgItem($d, 1), 0xF5, 0, 0) }
}
$crea = if ($Parte -eq 'guardar') { "New-Object System.Windows.Forms.SaveFileDialog -Property @{ Filter = 'Texto|*.txt'; FileName = 'propuesto'; InitialDirectory = '$t' }" } else { "New-Object System.Windows.Forms.FolderBrowserDialog" }
$id = if ($Parte -eq 'guardar') { 1001 } else { 1152 }
$x = if ($Parte -eq 'guardar') { Join-Path $t 'Ñu x\nuevo.txt' } else { Join-Path $t 'Ñu x' }
$n = 0
foreach ($f in $formas.Keys) {
  $n++; $sale = Join-Path $t "$n.res"; $guion = Join-Path $t "$n.ps1"
  Set-Content $guion "Add-Type -AssemblyName System.Windows.Forms; `$d = $crea; `$r = `$d.ShowDialog(); `$v = if (`$d.SelectedPath) { `$d.SelectedPath } else { `$d.FileName }; Set-Content '$sale' (`"`$r `" + `$v)"
  $p = Start-Process pwsh "-STA -NoProfile -File `"$guion`"" -PassThru -WindowStyle Minimized
  $d = [IntPtr]::Zero; $c = $d; $fin = (Get-Date).AddSeconds(25)
  while ($c -eq [IntPtr]::Zero -and (Get-Date) -lt $fin) { Start-Sleep -Milliseconds 100; $d = [L]::Dialogo($p.Id); if ($d -ne [IntPtr]::Zero) { $c = [L]::Caja($d, $id) } }
  if ($c -eq [IntPtr]::Zero) { Di "${f}: no salio"; continue }
  Start-Sleep 1
  try { & $formas[$f] $d $c $x } catch { Di "${f}: $_" }
  $r = ''
  foreach ($vez in 1, 2) {
    $fin = (Get-Date).AddSeconds(2.5); while (-not (Test-Path $sale) -and (Get-Date) -lt $fin) { Start-Sleep -Milliseconds 50 }
    if (Test-Path $sale) { $r += " | sale: $(Get-Content $sale)"; break }
    $r += " | sigue abierta: caja «$([L]::Lee($c))», $([L]::Hijas($d) -match 'Breadcrumb Parent' -replace '.*Breadcrumb Parent ', '')"
    if ($vez -eq 1) { & $ok $d }
  }
  Di "$(if ($r -like "*OK $x") { 'VALE' } else { 'no  ' }) $f$r"
  Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
}
Cuenta "laboratorio $Parte"
