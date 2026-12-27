# Maneja la app en un Windows de verdad, con raton y teclado. Lo corre GitHub: ver .github/workflows/pruebas.yml
# Ojo: cierra la app, cambia sus ajustes y toca el registro de quien lo corre. No es para el equipo de diario.
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Solo para las maquinas de GitHub' }
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class U {
  public struct P { public int X, Y; }
  public struct R { public int L, T, D, B; }
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, ref R r);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, ref R r);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int como);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string c, string t);
  // Lo que Windows dibuja junto al raton mientras lleva el los archivos.
  public static bool Lleva() { return IsWindowVisible(FindWindowW("SysDragImage", null)); }
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int a, bool r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr p);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool si);
  [DllImport("user32.dll")] static extern bool BringWindowToTop(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, System.Text.StringBuilder b, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, System.Text.StringBuilder b, int n);
  // Windows no deja que cualquiera se ponga delante: hay que parecer quien acaba de recibir una tecla.
  public static bool Frente(IntPtr h) {
    for (int i = 0; i < 5 && GetForegroundWindow() != h; i++) {
      mouse_event(1, 0, 0, 0, IntPtr.Zero); SetForegroundWindow(h);
      if (GetForegroundWindow() != h) { uint o = GetWindowThreadProcessId(GetForegroundWindow(), IntPtr.Zero), y = GetCurrentThreadId(); AttachThreadInput(y, o, true); BringWindowToTop(h); SetForegroundWindow(h); AttachThreadInput(y, o, false); }
      System.Threading.Thread.Sleep(200);
    }
    return GetForegroundWindow() == h;
  }
  public static string Titulo(IntPtr h) { var b = new System.Text.StringBuilder(200); GetWindowTextW(h, b, 200); return b.ToString(); }
  public static string Delante() { var h = GetForegroundWindow(); var a = new System.Text.StringBuilder(200); var b = new System.Text.StringBuilder(200); GetClassNameW(h, a, 200); GetWindowTextW(h, b, 200); return a + " «" + b + "»"; }
  [DllImport("user32.dll")] static extern bool GetCursorPos(out P p);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(P p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint q);
  // La ventana que hay debajo del raton.
  public static string Debajo() { P p; GetCursorPos(out p); var h = GetAncestor(WindowFromPoint(p), 2); var a = new System.Text.StringBuilder(200); GetClassNameW(h, a, 200); return a + " «" + Titulo(h) + "»"; }
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref P p);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern IntPtr ILCreateFromPathW(string r);
  [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr c, uint n, IntPtr[] v, uint f);
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHParseDisplayName(string r, IntPtr b, out IntPtr p, uint q, out uint s);
  static IntPtr Id(string r, bool nuevo) { IntPtr p; uint s; if (!nuevo) return ILCreateFromPathW(r); SHParseDisplayName(r, IntPtr.Zero, out p, 0, out s); return p; }
  // Lo mismo que hacen los navegadores con «Mostrar en carpeta». Windows tiene dos formas de nombrar una carpeta.
  public static int Mostrar(string c, string a, bool nuevo) { return SHOpenFolderAndSelectItems(Id(c, nuevo), 1, new[] { Id(a, nuevo) }, 0); }
}
'@
$script:lineas = @(); $script:mal = 0
function Di([bool]$ok, [string]$que) { if (-not $ok) { $que += " [delante: $([U]::Delante())]" }; $script:lineas += $(if ($ok) { 'bien  ' } else { $script:mal++; 'MAL   ' }) + $que; Write-Host $script:lineas[-1] }
function Espera([scriptblock]$si, [double]$seg = 15) { $f = (Get-Date).AddSeconds($seg); while ((Get-Date) -lt $f) { if (& $si) { return $true }; Start-Sleep -Milliseconds 150 }; [bool](& $si) }
function Ventana { Get-Process Explorador -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1 }
function Titulo { $v = Ventana; if ($v) { $v.MainWindowTitle } else { '' } }
function Cierra { Get-Process Explorador -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 700 }
function Despeja { Get-Process SystemPropertiesPerformance, UserOOBEBroker, CloudExperienceHostBroker, WWAHost, SearchHost, StartMenuExperienceHost -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue }
function Coloca { $h = (Ventana).MainWindowHandle; [void][U]::MoveWindow($h, 0, 0, 1000, 700, $true); if (-not [U]::Frente($h)) { Despeja; Start-Sleep 1; [void][U]::Frente($h) }; Start-Sleep -Milliseconds 600 }
# La maquina con ARM abre a ratos una consola suya que se queda con el teclado y el raton: esa, y solo esa, se cierra.
function Intrusa {
  if ([U]::Delante() -notlike 'CASCADIA_HOSTING_WINDOW_CLASS*wsl.exe*') { return }
  Get-Process WindowsTerminal, wsl -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  $script:lineas += 'nota  se cerro una consola de la maquina que estaba delante'; Start-Sleep -Milliseconds 500
  $v = Ventana; if ($v) { [void][U]::Frente($v.MainWindowHandle) }
}
# Con $x negativo se cuenta desde la derecha.
function Clic([int]$x, [int]$y) {
  Intrusa
  if ($x -lt 0) { $r = New-Object U+R; [void][U]::GetClientRect((Ventana).MainWindowHandle, [ref]$r); $x += $r.D }
  $p = New-Object U+P; $p.X = $x; $p.Y = $y; [void][U]::ClientToScreen((Ventana).MainWindowHandle, [ref]$p)
  [void][U]::SetCursorPos($p.X, $p.Y); Start-Sleep -Milliseconds 250; [U]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 40; [U]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds 500
}
function Teclas([string]$t) { Intrusa; [System.Windows.Forms.SendKeys]::SendWait($t); Start-Sleep -Milliseconds 350 }
# «Usar siempre esta app»: la antepenultima del menu «⋯», y una mas arriba si ya lo es.
function Siempre([int]$sube = 3) { Clic -28 68; 1..$sube | ForEach-Object { Teclas '{UP}' }; Teclas '{ENTER}' }
function Intenta([string]$que, [scriptblock]$b) { if ($env:LAB -and $que -notlike 'lab*') { return }; try { & $b } catch { Di $false "${que}: $_" } }

$t = Join-Path $env:RUNNER_TEMP 'banco'; $c = Join-Path $t 'Caja ñ'
New-Item -ItemType Directory -Force $c, (Join-Path $t 'Otra') | Out-Null
'uno', 'dos', 'tres' | ForEach-Object { Set-Content (Join-Path $c "$_.txt") $_ }
$orden = 'HKCU:\Software\Classes\Folder\shell\open\command'
$instalada = Join-Path $env:LOCALAPPDATA 'Programs\Explorador\Explorador.exe'

# Lo que trae abierto la maquina, que se queda con el teclado.
Despeja; Start-Sleep 2

Intenta 'abrir' {
  Start-Process $Exe "`"$c`""
  Di (Espera { (Titulo) -like 'Caja ñ*' }) "abre una carpeta: «$(Titulo)»"
  Coloca; Di ([U]::GetForegroundWindow() -eq (Ventana).MainWindowHandle) "esta delante: $([U]::Delante())"
  Start-Sleep 6; $a = (Ventana).TotalProcessorTime.TotalMilliseconds; Start-Sleep 8; $v = Ventana
  $u = ($v.TotalProcessorTime.TotalMilliseconds - $a) / 80
  Di ($u -lt 3) ("en reposo gasta {0:N1} % de un nucleo y {1:N0} MB propios" -f $u, ($v.PrivateMemorySize64 / 1MB))
}
Intenta 'papelera' {
  # Las ventanas propias de la maquina a veces se ponen delante y se quedan con la tecla.
  [void][U]::Frente((Ventana).MainWindowHandle); Start-Sleep -Milliseconds 500; Teclas '{DOWN}'; Teclas '{DEL}'
  Di (Espera { @(Get-ChildItem $c).Count -eq 2 }) 'Supr manda a la papelera'
  Teclas '^z'; Di (Espera { @(Get-ChildItem $c).Count -eq 3 }) 'Ctrl+Z lo saca de la papelera'
  Di (-not (Get-ChildItem $c | Where-Object { (Get-Content $_.FullName) -ne $_.BaseName })) 'vuelve con su contenido'
  Teclas '^y'; Di (Espera { @(Get-ChildItem $c).Count -eq 2 }) 'Ctrl+Y lo vuelve a borrar'
  Teclas '^z'; Di (Espera { @(Get-ChildItem $c).Count -eq 3 }) 'y vuelve otra vez'
}
Intenta 'siempre' {
  $n = 0; $ok = $false
  while (-not $ok -and $n -lt 3) { $n++; Coloca; Siempre; $ok = Espera { (Test-Path $orden) -and (Test-Path $instalada) } 15; if (-not $ok) { Write-Host "delante: $([U]::Delante())"; Coloca; Teclas '{ESC}' } }
  Di $ok "usar siempre esta app: queda anotada e instalada (a la $n, delante $([U]::Delante()))"
  Start-Sleep 3; Cierra
  Start-Process (Join-Path $t 'Otra')
  Di (Espera { (Titulo) -like 'Otra*' }) "Windows abre una carpeta con ella: «$(Titulo)»"
  $bajadas = Join-Path $env:USERPROFILE 'Downloads'; New-Item -ItemType Directory -Force $bajadas | Out-Null
  'cero', 'dos', 'mil' | ForEach-Object { Set-Content (Join-Path $bajadas "$_.txt") $_ }
  foreach ($d in $c, $bajadas) { foreach ($nuevo in $false, $true) { foreach ($n in 'dos', 'uno', 'mil') {
    $a = Join-Path $d "$n.txt"; if (-not (Test-Path $a)) { continue }
    $m = [Diagnostics.Stopwatch]::StartNew(); $r = [U]::Mostrar($d, $a, $nuevo); $ms = $m.ElapsedMilliseconds
    Start-Sleep 2; Coloca; Set-Clipboard 'nada'; Teclas '^+c'; [void](Espera { "$(Get-Clipboard)" -ne 'nada' } 5); $p = "$(Get-Clipboard)"
    Di (($r -eq 0) -and ($p -eq $a)) "mostrar en carpeta ($(if ($nuevo) { 'nuevo' } else { 'antiguo' })): elige «$p» en $ms ms ($r)"
  } } }
  Di (@(Get-Process Explorador | Where-Object { $_.MainWindowHandle -ne 0 }).Count -eq 1) 'todo en una sola ventana'
}
Intenta 'win+e' {
  Cierra; $antes = [U]::Delante()
  [U]::keybd_event(0x5B, 0, 0, 0); [U]::keybd_event(0x45, 0, 0, 0); [U]::keybd_event(0x45, 0, 2, 0); [U]::keybd_event(0x5B, 0, 2, 0)
  Di (Espera { Ventana } 12) "Win+E la abre: «$(Titulo)» (antes $antes, ahora $([U]::Delante()))"
}
Intenta 'papelera de windows' {
  Cierra; Start-Process 'shell:RecycleBinFolder'
  Di (Espera { (Titulo) -like 'Papelera*' }) "la Papelera de Windows tambien se abre aqui: «$(Titulo)»"
}
Intenta 'papelera propia' {
  Cierra; Start-Process $instalada "`"$c`""; [void](Espera { (Titulo) -like 'Caja ñ*' }); Start-Sleep 1; Coloca
  $habia = @(Get-ChildItem $c).Count; Teclas '{HOME}'; Teclas '{DEL}'; [void](Espera { @(Get-ChildItem $c).Count -eq $habia - 1 })
  $falta = 'dos', 'tres', 'uno' | Where-Object { -not (Test-Path (Join-Path $c "$_.txt")) }
  Cierra; Start-Process $instalada 'Papelera'
  Di (Espera { (Titulo) -like 'Papelera*' }) "se abre la papelera: «$(Titulo)»"
  Start-Sleep 1; Coloca; Teclas '{HOME}'; Teclas '^+c'; Start-Sleep 1; $p = "$(Get-Clipboard)"
  Di ($p -eq (Join-Path $c "$falta.txt")) "arriba esta lo ultimo que se borro: «$p»"
  Teclas '+{F10}'; Teclas '{DOWN}'; Teclas '{ENTER}'
  Di (Espera { (Test-Path (Join-Path $c "$falta.txt")) -and (Get-Content (Join-Path $c "$falta.txt")) -eq $falta }) 'Restaurar lo devuelve a su sitio con su contenido'
  # Otra vez, y ahora se vacia.
  Remove-Item (Join-Path $c 'sobra.txt') -ErrorAction SilentlyContinue; Set-Content (Join-Path $c 'sobra.txt') 'x'
  Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile((Join-Path $c 'sobra.txt'), 'OnlyErrorDialogs', 'SendToRecycleBin')
  $yo = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value; $cubo = Join-Path (Split-Path $c -Qualifier) "\`$Recycle.Bin\$yo"
  $hay = { @(Get-ChildItem $cubo -Force -ErrorAction SilentlyContinue | Where-Object Name -like '$R*').Count }
  $antes = & $hay; Start-Sleep 3; Teclas '{HOME}'; Teclas '{DEL}'; Teclas '{ENTER}'
  Di (Espera { (& $hay) -eq $antes - 1 }) "Supr en la papelera borra del todo: $antes -> $(& $hay)"
}
# Las ventanas de «Abrir» y «Guardar» de otras apps.
function Portero { @(Get-CimInstance Win32_Process -Filter "Name='Explorador.exe'" | Where-Object { $_.CommandLine -like '*--portero*' }) }
function Pide([string]$nombre, [string]$crea, [string]$teclas, [string]$titulo, [string]$espera) {
  $sale = Join-Path $t "$nombre.res"; $guion = Join-Path $t "$nombre.ps1"; Remove-Item $sale -ErrorAction SilentlyContinue
  Set-Content $guion "Add-Type -AssemblyName System.Windows.Forms; `$d = $crea; `$r = `$d.ShowDialog(); `$v = if (`$d.FileNames) { `$d.FileNames } elseif (`$d.SelectedPath) { `$d.SelectedPath } else { `$d.FileName }; Set-Content '$sale' (`"`$r `" + (`$v -join '+'))"
  $m = [Diagnostics.Stopwatch]::StartNew(); $p = Start-Process pwsh "-STA -NoProfile -File `"$guion`"" -PassThru
  $ok = Espera { (Titulo) -like $titulo } 20; Di $ok "${nombre}: sale la nuestra, «$(Titulo)», en $($m.ElapsedMilliseconds) ms"
  if ($ok) {
    Start-Sleep 2; Di ([U]::GetForegroundWindow() -eq (Ventana).MainWindowHandle) "${nombre}: esta delante: $([U]::Delante())"
    if ($nombre -eq 'abrir') { Di (Espera { (Titulo) -like 'Elige un archivo*' } 12) "${nombre}: sabe que solo quieren uno: «$(Titulo)»" }
    $teclas -split ' ' | ForEach-Object { Teclas $_ }
    [void](Espera { Test-Path $sale } 8)
  }
  $r = if (Test-Path $sale) { Get-Content $sale } else { 'nada' }; Di ($r -eq $espera) "${nombre}: la otra app recibe «$r»"
  Di (Espera { -not (Ventana) } 6) "${nombre}: y se cierra sola"
  Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; Get-Process Explorador -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Stop-Process -Force; Start-Sleep -Milliseconds 500
}
Intenta 'elegir' {
  Cierra; Start-Process $instalada '--portero'; Start-Sleep 3
  $x = Portero; Di ($x.Count -eq 1) "el portero espera ($($x.Count))"
  $u = Get-Process -Id $x[0].ProcessId; $tope = if ([System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq 'Arm64') { 16MB } else { 6MB } # en ARM va emulada
  Di ($u.PrivateMemorySize64 -lt $tope) ("y ocupa {0:N1} MB propios" -f ($u.PrivateMemorySize64 / 1MB))
  $abrir = "New-Object System.Windows.Forms.OpenFileDialog -Property @{ Filter = 'Textos|*.txt'; InitialDirectory = '$c' }"
  Pide 'abrir' $abrir '{HOME} {ENTER}' 'Elige*' "OK $(Join-Path $c 'dos.txt')"
  Pide 'varios' ($abrir -replace '\}$', '; Multiselect = $true }') '^a {ENTER}' 'Elige*' "OK $(('dos', 'tres', 'uno' | ForEach-Object { Join-Path $c "$_.txt" }) -join '+')"
  Pide 'cancelar' $abrir '{ESC}' 'Elige*' 'Cancel '
  Pide 'guardar' "New-Object System.Windows.Forms.SaveFileDialog -Property @{ Filter = 'Textos|*.txt'; FileName = 'propuesto'; InitialDirectory = '$c' }" 'otro {ENTER}' 'Guardar*' "OK $(Join-Path $c 'otro.txt')"
  $carpeta = "New-Object System.Windows.Forms.FolderBrowserDialog -Property @{ InitialDirectory = '$t' }"
  Pide 'carpeta' $carpeta '{HOME} ^{ENTER}' 'Elige una carpeta*' "OK $c"
  Pide 'esta misma carpeta' $carpeta '^{ENTER}' 'Elige una carpeta*' "OK $t"
}
Intenta 'navegador' {
  $w = Join-Path $t 'pagina.html'; Set-Content $w '<title>espera</title><input type=file autofocus onchange="document.title = this.files[0].name + this.files[0].size">'
  $edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
  Start-Process $edge "--no-first-run --no-default-browser-check --user-data-dir=`"$t\edge`" --new-window `"file:///$($w -replace '\\', '/')`""
  $e = { Get-Process msedge -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle } | Select-Object -First 1 }
  [void](Espera { (& $e).MainWindowTitle -like 'espera*' } 30); Start-Sleep 2; [void][U]::Frente((& $e).MainWindowHandle); Start-Sleep 1
  Teclas ' '
  $ok = Espera { (Titulo) -like 'Elige*' } 15; Di $ok "un navegador pide un archivo y sale la nuestra: «$(Titulo)» («$((& $e).MainWindowTitle)»)"
  if ($ok) { Start-Sleep 2; Teclas '^l'; Set-Clipboard $c; Teclas '^v'; Teclas '{ENTER}'; Start-Sleep 2; Teclas '{HOME}'; Teclas '{ENTER}' }
  Di (Espera { (& $e).MainWindowTitle -like 'dos.txt*' } 10) "y la pagina lo recibe: «$((& $e).MainWindowTitle)»"
  Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force
}
# Arrastrar con el raton de verdad. Los puntos, en pixeles de la ventana de la app. Mientras se arrastra, la app tiene
# otra ventana con el dibujo: por eso se pregunta a la suya y no a la primera que salga.
Add-Type -AssemblyName System.Drawing
function Punto([int]$x, [int]$y) { $p = New-Object U+P; $p.X = $x; $p.Y = $y; [void][U]::ClientToScreen($script:suya, [ref]$p); $p }
function Lleva([int]$x, [int]$y, [int]$pasos = 8) {
  $f = Punto $x $y; $o = [System.Windows.Forms.Cursor]::Position
  1..$pasos | ForEach-Object { [void][U]::SetCursorPos($o.X + ($f.X - $o.X) * $_ / $pasos, $o.Y + ($f.Y - $o.Y) * $_ / $pasos); [U]::mouse_event(1, 0, 0, 0, 0); Start-Sleep -Milliseconds 30 }
}
function Agarra([int]$x, [int]$y) { $p = Punto $x $y; [void][U]::SetCursorPos($p.X, $p.Y); Start-Sleep -Milliseconds 300; [U]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 150; Lleva ($x + 6) ($y - 14) 3 }
function Suelta { [U]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds 300 }
function Foto([int]$x, [int]$y, [int]$w, [int]$h) { $p = Punto $x $y; $b = New-Object System.Drawing.Bitmap $w, $h; $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($p.X, $p.Y, 0, 0, $b.Size); $g.Dispose(); $b }
function Cambia($a, $b) { $n = 0; $t = 0; for ($y = 0; $y -lt $a.Height; $y += 3) { for ($x = 0; $x -lt $a.Width; $x += 3) { $t++; if ($a.GetPixel($x, $y) -ne $b.GetPixel($x, $y)) { $n++ } } }; 100 * $n / $t }
Intenta 'arrastrar' {
  $d = Join-Path $t 'Arrastre'; New-Item -ItemType Directory -Force "$d\A", "$d\B\Dentro" | Out-Null; 'dos', 'uno' | ForEach-Object { Set-Content "$d\A\$_.txt" $_ }
  $w = Join-Path $t 'suelta.html'; Set-Content $w '<title>nada</title><body style="height:90vh" ondragover="event.preventDefault()" ondrop="event.preventDefault(); event.dataTransfer.files[0].text().then(t => document.title = `cae ${t.trim()}`)">'
  Start-Process "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe" "--no-first-run --no-default-browser-check --user-data-dir=`"$t\edge2`" --new-window `"file:///$($w -replace '\\', '/')`""
  $e = { Get-Process msedge -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle } | Select-Object -First 1 }
  [void](Espera { (& $e).MainWindowTitle -like 'nada*' } 30); Start-Sleep 2; $h = (& $e).MainWindowHandle; [void][U]::MoveWindow($h, 0, 0, 1000, 600, $true)
  Cierra; Start-Process $instalada "`"$d\A`""; [void](Espera { (Titulo) -like 'A - *' }); Start-Sleep 1; Coloca
  Teclas '^t'; Start-Sleep 1; Teclas '^l'; Set-Clipboard "$d\B"; Teclas '^v'; Teclas '{ENTER}'; [void](Espera { (Titulo) -like 'B - *' } 5); Clic 90 25
  $v = $script:suya = (Ventana).MainWindowHandle; [void][U]::MoveWindow($v, 0, 330, 1000, 420, $true); Start-Sleep 1
  try {
    Clic 400 140; $antes = Foto 330 2 300 70
    # La primera vez es la mas lenta: Windows carga lo suyo. Se mide desde que el raton sale.
    Agarra 400 140; Lleva 420 20; $m = [Diagnostics.Stopwatch]::StartNew(); Lleva 420 -20 2; Lleva 420 -110 3; $limpia = $llega = 0; $peor = 0
    while ($m.ElapsedMilliseconds -lt 10000 -and -not ($limpia -and $llega)) {
      if (-not $limpia) { $n = Cambia $antes (Foto 330 2 300 70); $peor = [Math]::Max($peor, $n); if ($n -lt 3) { $limpia = $m.ElapsedMilliseconds } }
      if (-not $llega -and [U]::Lleva()) { $llega = $m.ElapsedMilliseconds }
      [U]::mouse_event(1, 1, 0, 0, 0); Start-Sleep -Milliseconds 20; [U]::mouse_event(1, -1, 0, 0, 0)
    }
    Di ($limpia -gt 0 -and $limpia -lt 700) ("arrastrar: al salir por arriba no queda nada pegado en el borde (limpio a los $limpia ms; lo peor, {0:N1} % distinto)" -f $peor)
    Di ($llega -gt 0 -and $llega -lt 3000) "arrastrar: y Windows lo lleva a los $llega ms"
    Suelta; Di (Espera { (& $e).MainWindowTitle -like 'cae dos*' } 8) "arrastrar: la pagina recibe el archivo: «$((& $e).MainWindowTitle)»"
    [void][U]::Frente($v); Start-Sleep -Milliseconds 500
    Agarra 400 140; Lleva 300 25; $ok = Espera { ([U]::Titulo($v)) -like 'B - *' } 4; Di $ok "arrastrar: parado en una pestaña, se abre: «$([U]::Titulo($v))»"
    Lleva 400 140; $ok = Espera { ([U]::Titulo($v)) -like 'Dentro - *' } 4; Di $ok "arrastrar: y parado en una carpeta, tambien: «$([U]::Titulo($v))»"
    Suelta; Di (Espera { (Test-Path "$d\B\Dentro\dos.txt") -and -not (Test-Path "$d\A\dos.txt") } 8) 'arrastrar: suelto ahi, queda ahi'
    Start-Sleep 1; Agarra 400 140; Lleva 420 -20; Lleva 420 -110; Start-Sleep -Milliseconds 500; $uno = Foto 0 2 600 300; Lleva 90 25; Start-Sleep -Milliseconds 250; $dos = Foto 0 2 600 300; $ok = Espera { ([U]::Titulo($v)) -like 'A - *' } 4
    Di $ok ("arrastrar: sale, vuelve a entrar y la pestaña se abre igual: «$([U]::Titulo($v))» ({0:N1} % distinto al entrar, {1:N1} % luego)" -f (Cambia $uno $dos), (Cambia $dos (Foto 0 2 600 300)))
    Lleva 400 260; Suelta; Di (Espera { Test-Path "$d\A\dos.txt" } 8) 'arrastrar: y lo suelta ahi'
    Start-Sleep 1; Agarra 400 172; Lleva 420 60; [void][U]::Frente($h); Lleva 420 80; Lleva 420 100; Start-Sleep -Milliseconds 500; Suelta
    Di (Espera { (& $e).MainWindowTitle -like 'cae uno*' } 8) "arrastrar: si otra ventana se pone encima, cae en ella: «$((& $e).MainWindowTitle)»"
  } finally { Suelta; Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force }
}
Intenta 'sitio' {
  function Donde([IntPtr]$h) { $r = New-Object U+R; [void][U]::GetWindowRect($h, [ref]$r); @($r.L, $r.T, ($r.D - $r.L), ($r.B - $r.T)) }
  function Igual($a, $b) { $a[0] -eq $b[0] -and $a[1] -eq $b[1] -and [Math]::Abs($a[2] - $b[2]) -le 2 -and [Math]::Abs($a[3] - $b[3]) -le 2 }
  function Abre { Start-Process $instalada "`"$c`""; [void](Espera { (Titulo) -like 'Caja ñ*' }); Start-Sleep 1; (Ventana).MainWindowHandle }
  function Fuera { [void](Ventana).CloseMainWindow(); [void](Espera { -not (Ventana) } 8) }
  Cierra; $h = Abre; [void][U]::MoveWindow($h, 130, 90, 860, 540, $true); Start-Sleep 1; $a = Donde $h; Fuera
  $h = Abre; $b = Donde $h; Di ((Igual $a $b) -and $b[0] -eq 130) "sitio: se abre donde se dejo: $a -> $b"
  [void][U]::MoveWindow($h, 60, 40, 800, 500, $true); Start-Sleep 5; $a = Donde $h; Cierra
  $h = Abre; $b = Donde $h; Di (Igual $a $b) "sitio: tambien si se cierra a lo bruto: $a -> $b"
  Start-Process $instalada "`"$t`""; [void](Espera { @(Get-Process Explorador | Where-Object MainWindowTitle).Count -eq 2 }); Start-Sleep 1
  $dos = @(Get-Process Explorador | Where-Object MainWindowTitle | ForEach-Object { (Donde $_.MainWindowHandle)[0..1] -join ',' }); Di ($dos.Count -eq 2 -and $dos[0] -ne $dos[1]) "sitio: dos ventanas no se tapan del todo: $($dos -join ' y ')"
  Cierra; $h = Abre; [void][U]::ShowWindow($h, 3); Start-Sleep 1; Fuera
  $h = Abre; Di ([U]::IsZoomed($h)) "sitio: si estaba maximizada, vuelve maximizada: $(Donde $h)"
  [void][U]::ShowWindow($h, 9); Start-Sleep 1; $b = Donde $h; Di ($b[2] -le 870) "sitio: y al restaurarla tiene su tamaño: $b"; Fuera
  $f = Join-Path $env:APPDATA 'Explorador\ajustes.txt'; Set-Content $f ((Get-Content $f -Encoding utf8) -replace '^sitio=.*', 'sitio=9000,300') -Encoding utf8NoBOM
  $h = Abre; $b = Donde $h; $w = [System.Windows.Forms.SystemInformation]::VirtualScreen; Di ($b[0] -ge -10 -and $b[0] -lt $w.Width - 200 -and $b[1] -ge 0 -and $b[1] -lt $w.Height - 200) "sitio: si ese monitor ya no esta, sale en el que hay: $b en $($w.Width)x$($w.Height)"
  Fuera
}
$diario = Join-Path ([IO.Path]::GetTempPath()) 'explorador-diario.txt'
function Cuenta([string]$que) { $script:n++; if ($script:n -le 9) { Write-Output "::notice title=diario::$que%0A$((Get-Content $diario -ErrorAction SilentlyContinue | Select-Object -Last 60) -join '%0A')" | Out-Host } }
Intenta 'lab deshacer' {
  $script:n = 0
  1..4 | ForEach-Object {
    Cierra; 'uno', 'dos', 'tres' | ForEach-Object { Set-Content (Join-Path $c "$_.txt") $_ }; Remove-Item $diario -ErrorAction SilentlyContinue
    Start-Process $Exe "`"$c`""; [void](Espera { (Titulo) -like 'Caja ñ*' }); Coloca; $q = @([U]::Delante())
    Teclas '{DOWN}'; Teclas '{DEL}'; $a = Espera { @(Get-ChildItem $c).Count -eq 2 }; $q += [U]::Delante(); Teclas '^z'; $q += [U]::Delante(); $b = Espera { @(Get-ChildItem $c).Count -eq 3 }; $q += [U]::Delante()
    Di ($a -and $b) "lab deshacer $($_): borra $a, vuelve $b"; if (-not ($a -and $b)) { Cuenta "deshacer $($_): $($q -join ' > ')" }
  }
}
Intenta 'lab arrastrar' {
  $script:n = 0; $d = Join-Path $t 'Arrastre'; New-Item -ItemType Directory -Force "$d\A" | Out-Null; 'dos', 'uno' | ForEach-Object { Set-Content "$d\A\$_.txt" $_ }
  $w = Join-Path $t 'suelta.html'; Set-Content $w '<title>nada</title><body style="height:90vh" ondragover="event.preventDefault()" ondrop="event.preventDefault(); window.n = (window.n || 0) + 1; event.dataTransfer.files[0].text().then(t => document.title = `cae ${t.trim()} ${window.n}.`)">'
  Start-Process "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe" "--no-first-run --no-default-browser-check --user-data-dir=`"$t\edge2`" --new-window `"file:///$($w -replace '\\', '/')`""
  $e = { Get-Process msedge -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle } | Select-Object -First 1 }
  [void](Espera { (& $e).MainWindowTitle -like 'nada*' } 30); Start-Sleep 2; $h = (& $e).MainWindowHandle; [void][U]::MoveWindow($h, 0, 0, 1000, 600, $true); $van = 0
  1..16 | ForEach-Object {
    Cierra; Remove-Item $diario -ErrorAction SilentlyContinue; [void][U]::Frente($h); Start-Process $Exe "`"$d\A`""; [void](Espera { (Titulo) -like 'A - *' }); Coloca
    $v = $script:suya = (Ventana).MainWindowHandle; [void][U]::MoveWindow($v, 0, 330, 1000, 420, $true); Start-Sleep 1
    Clic 400 140; $antes = Foto 330 2 300 70; $q = @([U]::Debajo())
    Agarra 400 140; $q += [U]::Debajo(); Lleva 420 20; $m = [Diagnostics.Stopwatch]::StartNew(); Lleva 420 -20 2; Lleva 420 -110 3; $limpia = $llega = 0; $peor = 0; $q += [U]::Debajo()
    while ($m.ElapsedMilliseconds -lt 4000 -and -not ($limpia -and $llega)) {
      if (-not $limpia) { $n = Cambia $antes (Foto 330 2 300 70); $peor = [Math]::Max($peor, $n); if ($n -lt 3) { $limpia = $m.ElapsedMilliseconds } }
      if (-not $llega -and [U]::Lleva()) { $llega = $m.ElapsedMilliseconds }
      [U]::mouse_event(1, 1, 0, 0, 0); Start-Sleep -Milliseconds 20; [U]::mouse_event(1, -1, 0, 0, 0)
    }
    $q += [U]::Debajo(); Suelta; $cae = Espera { (& $e).MainWindowTitle -like "cae dos $($van + 1).*" } 5; if ($cae) { $van++ }
    Di ($cae -and $limpia) "lab arrastrar $($_): limpia $limpia, lleva $llega, peor $([int]$peor), cae $cae, soltado sobre $($q[-1])"; if (-not ($cae -and $limpia)) { Cuenta "arrastrar $($_): $($q -join ' > ')" }
  }
  Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force
}
Intenta 'quitar' {
  Cierra; Start-Process $instalada; [void](Espera { Ventana }); Start-Sleep 2; Coloca
  Siempre 4
  Di (Espera { -not (Test-Path $orden) }) 'al desactivarla, el registro queda como estaba'
}
Cierra
# GitHub corta los avisos largos: van por trozos, y lo que salio mal, primero.
$todas = @($script:lineas | Where-Object { $_ -like 'MAL*' }) + @($script:lineas | Where-Object { $_ -notlike 'MAL*' })
for ($i = 0; $i -lt $todas.Count; $i += 22) { Write-Output "::$(if ($script:mal) { 'error' } else { 'notice' }) title=ventana $($i / 22)::$($todas[$i..($i + 21)] -join '%0A')" }
exit $(if ($script:mal) { 1 } else { 0 })
