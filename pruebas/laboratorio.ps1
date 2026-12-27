param([string]$Exe)
$ErrorActionPreference = 'Continue'
Add-Type -TypeDefinition @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class L {
  public delegate bool F(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(F f, IntPtr p);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder b, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder b, int n);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern IntPtr PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll", SetLastError = true)] public static extern bool RegisterHotKey(IntPtr h, int id, uint m, uint k);
  [DllImport("user32.dll")] public static extern bool UnregisterHotKey(IntPtr h, int id);
  public static string[] Ventanas() { var v = new List<string>(); EnumWindows((h, p) => { if (IsWindowVisible(h)) { var c = new StringBuilder(200); var t = new StringBuilder(200); GetClassNameW(h, c, 200); GetWindowTextW(h, t, 200); uint q; GetWindowThreadProcessId(h, out q); v.Add(h + "|" + c + "|" + t + "|" + q); } return true; }, IntPtr.Zero); return v.ToArray(); }
}
'@
$script:o = @()
function Di($t) { $script:o += "$t"; Write-Host $t }
function Ver($que) { Start-Sleep 5; Di "-- $que"; [L]::Ventanas() | Where-Object { $_ -match 'CabinetWClass|Explorador' } | ForEach-Object { $h, $c, $t, $q = $_ -split '\|'; Di "   $c «$t» $((Get-Process -Id $q).ProcessName)" }
  [L]::Ventanas() | Where-Object { $_ -match 'CabinetWClass' } | ForEach-Object { [void][L]::PostMessageW([IntPtr][int64]($_ -split '\|')[0], 0x10, 0, 0) }
  Get-Process Explorador -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1 }
function WinE { [L]::keybd_event(0x5B, 0, 0, 0); Start-Sleep -Milliseconds 60; [L]::keybd_event(0x45, 0, 0, 0); Start-Sleep -Milliseconds 60; [L]::keybd_event(0x45, 0, 2, 0); [L]::keybd_event(0x5B, 0, 2, 0) }
$cv = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
Di "$($cv.ProductName) $($cv.DisplayVersion) $($cv.CurrentBuild).$($cv.UBR); explorer: $(@(Get-Process explorer -ErrorAction SilentlyContinue).Count); sesion $((Get-Process -Id $PID).SessionId)"
$x = Join-Path $env:LOCALAPPDATA 'Programs\Explorador\Explorador.exe'
New-Item -ItemType Directory -Force (Split-Path $x) | Out-Null; Copy-Item $Exe $x -Force
WinE; Ver 'Win+E sin tocar nada'
Start-Process explorer.exe; Ver 'explorer.exe sin tocar nada'
$cl = 'HKCU:\Software\Classes'; $we = "$cl\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command"
foreach ($k in "$cl\Folder\shell\open\command", "$cl\Folder\shell\explore\command", $we) {
  New-Item -Force $k | Out-Null; Set-ItemProperty $k '(default)' "`"$x`" --abrir$(if ($k -ne $we) { ' "%1"' })"; Set-ItemProperty $k 'DelegateExecute' '' }
WinE; Ver 'Win+E con las claves'
Start-Process 'shell:::{52205fd8-5dfb-447d-801a-d0b52f2e83e1}'; Ver 'shell:::{52205fd8…}'
Start-Process explorer.exe; Ver 'explorer.exe a secas'
Start-Process explorer.exe 'C:\Windows'; Ver 'explorer.exe C:\Windows'
Start-Process 'C:\Windows'; Ver 'abrir C:\Windows'
Stop-Process -Name explorer -Force; Start-Sleep 6; if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep 6 }
[L]::Ventanas() | Where-Object { $_ -match 'CabinetWClass' } | ForEach-Object { [void][L]::PostMessageW([IntPtr][int64]($_ -split '\|')[0], 0x10, 0, 0) }
WinE; Ver 'Win+E con las claves y explorer reiniciado'
Di "RegisterHotKey Win+E: $([L]::RegisterHotKey(0, 7, 8, 0x45)) $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"; [void][L]::UnregisterHotKey(0, 7)
Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' DisabledHotkeys 'E'
Stop-Process -Name explorer -Force; Start-Sleep 6; if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep 6 }
Di "RegisterHotKey Win+E con DisabledHotkeys: $([L]::RegisterHotKey(0, 7, 8, 0x45)) $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
WinE; Ver 'Win+E con DisabledHotkeys'
Write-Output "::notice title=laboratorio::$($script:o -join '%0A')"
