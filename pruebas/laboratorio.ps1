# Para averiguar como se porta Windows por dentro. No prueba la app.
param([string]$Exe)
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
$cv = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
Di "$($cv.DisplayVersion) $($cv.CurrentBuild).$($cv.UBR)"
Di "delante: $([L]::Una([L]::GetForegroundWindow()))"
[L]::Ventanas() | ForEach-Object { Di "  $_" }

function WinE { $r = [L]::Tecla(0x5B, $false); Start-Sleep -Milliseconds 60; $r += [L]::Tecla(0x45, $false); Start-Sleep -Milliseconds 60; $r += [L]::Tecla(0x45, $true); $r += [L]::Tecla(0x5B, $true); $r }
function Ver($que) { Start-Sleep 5; $v = [L]::Ventanas() | Where-Object { $_ -match 'CabinetWClass|Explorador' }; Di "-- ${que}: $($v -join ' ; ')"
  $v | Where-Object { $_ -match 'CabinetWClass' } | ForEach-Object { [void][L]::PostMessageW([IntPtr][int64]($_ -split '\|')[0], 0x10, 0, 0) }
  Get-Process Explorador -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1 }
Di "SendInput: $(WinE)"; Ver 'Win+E'
$shell = New-Object -ComObject Shell.Application; $shell.MinimizeAll(); Start-Sleep 2
Di "delante tras minimizar: $([L]::Una([L]::GetForegroundWindow()))"; [void](WinE); Ver 'Win+E tras minimizar'
$x = Join-Path $env:LOCALAPPDATA 'Programs\Explorador\Explorador.exe'
New-Item -ItemType Directory -Force (Split-Path $x) | Out-Null; Copy-Item $Exe $x -Force
$cl = 'HKCU:\Software\Classes'; $we = "$cl\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command"
New-Item -Force $we | Out-Null; Set-ItemProperty $we '(default)' "`"$x`" --abrir"; Set-ItemProperty $we 'DelegateExecute' ''
[void](WinE); Ver 'Win+E con la clave'
Remove-Item -Recurse -Force "$cl\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}"
Cuenta 'win+e'

# Las ventanas de «Abrir», «Guardar» y elegir carpeta, por dentro.
$t = Join-Path $env:RUNNER_TEMP 'dialogos'; New-Item -ItemType Directory -Force (Join-Path $t 'Ñu x') | Out-Null
'uno', 'dos' | ForEach-Object { Set-Content (Join-Path $t "Ñu x\$_.txt") $_ }
$a = Join-Path $t 'Ñu x\uno.txt'; $b = Join-Path $t 'Ñu x\dos.txt'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes -ErrorAction SilentlyContinue
function Prueba($nombre, $crea, $id, $texto) {
  $sale = Join-Path $t "$nombre.res"; $guion = Join-Path $t "$nombre.ps1"
  Set-Content $guion "Add-Type -AssemblyName System.Windows.Forms; `$d = $crea; `$r = `$d.ShowDialog(); `$v = if (`$d.FileNames) { `$d.FileNames } elseif (`$d.SelectedPath) { `$d.SelectedPath } else { `$d.FileName }; Set-Content '$sale' (`"`$r `" + (`$v -join ' + '))"
  $p = Start-Process pwsh "-STA -NoProfile -File `"$guion`"" -PassThru -WindowStyle Minimized
  $d = [IntPtr]::Zero; $f = (Get-Date).AddSeconds(25); while ($d -eq [IntPtr]::Zero -and (Get-Date) -lt $f) { Start-Sleep -Milliseconds 100; $d = [L]::Dialogo($p.Id) }
  if ($d -eq [IntPtr]::Zero) { Di "== ${nombre}: no salio"; return }
  $m = [Diagnostics.Stopwatch]::StartNew(); while ([L]::Caja($d, $id) -eq [IntPtr]::Zero -and $m.ElapsedMilliseconds -lt 5000) { Start-Sleep -Milliseconds 10 }
  Di "== ${nombre}: caja lista en $($m.ElapsedMilliseconds) ms; delante: $([L]::GetForegroundWindow() -eq $d)"; Start-Sleep 2
  [L]::Hijas($d) | ForEach-Object { Di "  $_" }
  try {
    $e = [System.Windows.Automation.AutomationElement]::FromHandle($d)
    $c = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ClassNameProperty, 'UIItemsView')
    $l = $e.FindFirst('Descendants', $c); $s = $null
    Di "  varias: $(if ($l) { if ($l.TryGetCurrentPattern([System.Windows.Automation.SelectionPattern]::Pattern, [ref]$s)) { $s.Current.CanSelectMultiple } else { 'sin patron' } } else { 'sin lista' })"
  } catch { Di "  varias: $_" }
  Di "  escrito: $([L]::Pon([L]::Caja($d, $id), $texto))"
  [void][L]::PostMessageW($d, 0x111, [IntPtr]1, [L]::GetDlgItem($d, 1))
  $f = (Get-Date).AddSeconds(4); while (-not (Test-Path $sale) -and (Get-Date) -lt $f) { Start-Sleep -Milliseconds 50 }
  Di "  sale: $(if (Test-Path $sale) { Get-Content $sale } else { "nada; vive $([L]::IsWindow($d)) activa $([L]::IsWindowEnabled($d))" })"
  Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 300
}
$abrir = "New-Object System.Windows.Forms.OpenFileDialog -Property @{ Filter = 'Fotos (*.jpg;*.png)|*.jpg;*.png|Todo|*.*'; InitialDirectory = '$t' }"
Prueba 'abrir' $abrir 1148 $a
Prueba 'varios' ($abrir -replace '\}$', '; Multiselect = $true }') 1148 "`"$a`" `"$b`""
Cuenta 'dialogos'
Prueba 'guardar' "New-Object System.Windows.Forms.SaveFileDialog -Property @{ Filter = 'Texto|*.txt'; FileName = 'propuesto'; InitialDirectory = '$t' }" 1001 (Join-Path $t 'Ñu x\nuevo')
Prueba 'pisar' "New-Object System.Windows.Forms.SaveFileDialog -Property @{ Filter = 'Texto|*.txt'; FileName = 'propuesto' }" 1001 $a
Prueba 'carpeta' 'New-Object System.Windows.Forms.FolderBrowserDialog' 1152 (Join-Path $t 'Ñu x')
Cuenta 'dialogos2'
