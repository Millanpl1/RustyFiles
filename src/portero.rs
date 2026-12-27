//! El portero: este mismo programa, sin ventana y casi sin memoria, esperando a que otra app abra la ventana de
//! «Abrir» o «Guardar» de Windows. Entonces sale la nuestra encima, y lo que se elija se escribe en la de Windows,
//! que es la que contesta a la otra app. No se mete dentro de ningun programa ni mira el teclado: Windows le avisa
//! de que ventana pasa delante, y nada mas. Si algo falla, la ventana de Windows sigue ahi para usarla.

use crate::App;
use crate::ayudante::ancho;
use crate::elegir::{Encargo, Que, Respuesta, tipos_de};
use crate::siempre::{borrar, escribir, leer};
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, IsWindowEnabled, SendInput};
use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_DISPLAYNAME, SHGetFileInfoW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASE: &str = "ExploradorPortero";
const ARRANQUE: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NOMBRE: &str = "Explorador";
/// Que version es la que espera.
const VERSION: u32 = WM_APP + 1;
/// La ventana que elige (lp) para ese dialogo (wp). Con cero, que no la ponga delante.
const ELIGE: u32 = WM_APP + 2;

/// De la caja de escribir.
const EM_SETSEL: u32 = 0xB1;
const EM_REPLACESEL: u32 = 0xC2;

fn w(t: &str) -> Vec<u16> { ancho(OsStr::new(t)) }

fn clase(v: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(v, b.as_mut_ptr(), b.len() as i32) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

/// Un mensaje a la ventana de otro programa, sin quedarse colgado si el no contesta.
fn mandar(v: HWND, m: u32, wp: usize, lp: isize) -> Option<usize> {
    let mut r = 0usize;
    (unsafe { SendMessageTimeoutW(v, m, wp, lp, SMTO_ABORTIFHUNG | SMTO_BLOCK, 1500, &mut r) } != 0).then_some(r)
}

fn texto(v: HWND) -> String {
    if v.is_null() { return String::new(); }
    let mut b = [0u16; 1024];
    let n = mandar(v, WM_GETTEXT, b.len(), b.as_mut_ptr() as isize).unwrap_or(0);
    String::from_utf16_lossy(&b[..n.min(b.len())])
}

fn proceso_de(v: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(v, &mut p) };
    p
}

// ---------- La ventana de Windows ----------

#[derive(Clone, Copy)]
pub struct Dialogo {
    v: HWND,
    que: Que,
    /// Donde se escribe el nombre.
    caja: HWND,
    boton: HWND,
    tipos: HWND,
    donde: HWND,
    lista: HWND,
}

/// `None` si no es una de esas, o si todavia se esta haciendo.
fn reconocer(v: HWND) -> Option<Dialogo> {
    unsafe extern "system" fn una(h: HWND, l: LPARAM) -> windows_sys::core::BOOL {
        unsafe { (*(l as *mut Vec<HWND>)).push(h) };
        1
    }
    if clase(v) != "#32770" { return None; }
    let mut hijas = Vec::<HWND>::new();
    let nada = std::ptr::null_mut();
    unsafe {
        let boton = GetDlgItem(v, IDOK);
        if boton.is_null() || IsWindowVisible(v) == 0 { return None; }
        EnumChildWindows(v, Some(una), &raw mut hijas as LPARAM);
        let mut d = Dialogo { v, que: Que::Abrir, caja: nada, boton, tipos: nada, donde: nada, lista: nada };
        let mut vale = 0;
        for h in hijas {
            let id = GetDlgCtrlID(h);
            match clase(h).as_str() {
                "SHELLDLL_DefView" => d.lista = h,
                "DUIViewWndClassName" if d.lista.is_null() => d.lista = h,
                "ComboBox" if id == 1136 => d.tipos = h,
                "ToolbarWindow32" if clase(GetParent(h)) == "Breadcrumb Parent" => d.donde = h,
                "Edit" if IsWindowVisible(h) != 0 => {
                    // La de guardar es la caja de un desplegable cualquiera: si hay otra mas clara, manda esa.
                    let (n, que) = match id { 1152 => (3, Que::Carpeta), 1148 => (2, Que::Abrir), 1001 => (1, Que::Guardar), _ => continue };
                    if n > vale { (vale, d.caja, d.que) = (n, h, que); }
                }
                _ => {}
            }
        }
        (!d.lista.is_null() && vale > 0).then_some(d)
    }
}

/// Un programa abierto como administrador no deja que le escriba otro que no lo este.
fn con_permiso(pid: u32) -> bool {
    !elevado(pid) || elevado(unsafe { GetCurrentProcessId() })
}

fn elevado(pid: u32) -> bool {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() { return true; }
        let mut t = std::ptr::null_mut();
        let (mut e, mut n) = (TOKEN_ELEVATION { TokenIsElevated: 1 }, 0);
        if OpenProcessToken(p, TOKEN_QUERY, &mut t) != 0 {
            GetTokenInformation(t, TokenElevation, (&raw mut e).cast(), size_of::<TOKEN_ELEVATION>() as u32, &mut n);
            CloseHandle(t);
        }
        CloseHandle(p);
        e.TokenIsElevated != 0
    }
}

fn programa(pid: u32) -> Option<PathBuf> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() { return None; }
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut n);
        CloseHandle(p);
        (ok != 0).then(|| OsString::from_wide(&b[..n as usize]).into())
    }
}

/// "brave.exe" se ensena como "Brave". Los de Windows que solo prestan la ventana, sin nombre.
fn nombre_bonito(exe: &Path) -> String {
    let n = exe.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match n.to_lowercase().as_str() {
        "msedge" => "Edge".into(),
        "pickerhost" | "explorer" | "applicationframehost" | "rundll32" | "dllhost" | "runtimebroker" | "javaw" => String::new(),
        _ => { let mut l = n.chars(); l.next().map_or(String::new(), |c| c.to_uppercase().chain(l).take(40).collect()) }
    }
}

/// "Direccion: D:\\Fotos", "Address: Downloads", "Este equipo > Disco (C:)"…
fn carpeta_escrita(t: &str, sitios: &[(String, PathBuf)]) -> Option<PathBuf> {
    let t = t.split_once(": ").map_or(t, |x| x.1).trim();
    let r = PathBuf::from(t);
    if r.is_absolute() { return Some(r); }
    if let Some(l) = t.strip_suffix(":)").and_then(|t| t.rsplit_once('(')).map(|x| x.1).filter(|l| l.len() == 1) { return Some(format!("{l}:\\").into()); }
    sitios.iter().find(|s| !t.is_empty() && s.0.to_lowercase() == t.to_lowercase()).map(|s| s.1.clone())
}

/// Como llama Windows a las carpetas de siempre, en su idioma.
fn sitios() -> Vec<(String, PathBuf)> {
    crate::sistema::sitios().into_iter().filter(|s| s.clase == crate::sistema::Clase::Carpeta).map(|s| {
        let mut i: SHFILEINFOW = unsafe { std::mem::zeroed() };
        unsafe { SHGetFileInfoW(ancho(s.ruta.as_os_str()).as_ptr(), 0, &mut i, size_of::<SHFILEINFOW>() as u32, SHGFI_DISPLAYNAME) };
        let n = i.szDisplayName.iter().position(|&c| c == 0).unwrap_or(0);
        (String::from_utf16_lossy(&i.szDisplayName[..n]), s.ruta)
    }).collect()
}

/// Los tipos que tiene puestos la ventana de Windows.
fn tipos(d: &Dialogo) -> Vec<String> {
    if d.tipos.is_null() { return vec![]; }
    let Some(i) = mandar(d.tipos, CB_GETCURSEL, 0, 0).filter(|&i| (i as i32) >= 0) else { return vec![] };
    let n = mandar(d.tipos, CB_GETLBTEXTLEN, i, 0).unwrap_or(0);
    if n == 0 || n > 60_000 { return vec![]; }
    let mut b = vec![0u16; n + 1];
    let n = mandar(d.tipos, CB_GETLBTEXT, i, b.as_mut_ptr() as isize).unwrap_or(0).min(n);
    tipos_de(&String::from_utf16_lossy(&b[..n]))
}

/// Si la lista de la ventana de Windows deja elegir varios a la vez. No lo dice de otra forma que a los lectores
/// de pantalla.
fn deja_varios(lista: isize) -> Option<bool> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
    use windows::Win32::UI::Accessibility::*;
    let mirar = || unsafe {
        let u: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let c = u.CreatePropertyCondition(UIA_ClassNamePropertyId, &windows_core::BSTR::from("UIItemsView").into())?;
        let l = u.ElementFromHandle(windows::Win32::Foundation::HWND(lista as *mut _))?.FindFirst(TreeScope_Descendants, &c)?;
        l.GetCurrentPatternAs::<IUIAutomationSelectionPattern>(UIA_SelectionPatternId)?.CurrentCanSelectMultiple()
    };
    let ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let mut r: windows_core::Result<_> = mirar();
    // En un equipo lento o cargado, la lista puede tardar varios segundos en estar.
    for i in 0..30 {
        if r.is_ok() || unsafe { IsWindow(lista as HWND) } == 0 { break; }
        std::thread::sleep(Duration::from_millis(if i < 6 { 200 } else { 500 }));
        r = mirar();
    }
    if ok { unsafe { CoUninitialize() }; }
    r.ok().map(|b| b.as_bool())
}

// ---------- Esperar ----------

struct Atendido { v: HWND, pid: u32, elige: HWND }

thread_local! {
    static ATENDIDOS: RefCell<Vec<Atendido>> = const { RefCell::new(vec![]) };
    /// La que se esta haciendo, y cuantas veces se ha mirado.
    static MIRANDO: Cell<(HWND, u32)> = const { Cell::new((std::ptr::null_mut(), 0)) };
    static YO: Cell<HWND> = const { Cell::new(std::ptr::null_mut()) };
}

unsafe extern "system" fn al_pasar_delante(_: HWINEVENTHOOK, _: u32, v: HWND, objeto: i32, _: i32, _: u32, _: u32) {
    if v.is_null() || objeto != OBJID_WINDOW || clase(v) != "#32770" { return; }
    let pid = proceso_de(v);
    let ya = ATENDIDOS.with_borrow_mut(|a| {
        a.retain(|x| unsafe { IsWindow(x.v) } != 0 && proceso_de(x.v) == x.pid);
        a.iter().find(|x| x.v == v).map(|x| x.elige)
    });
    unsafe {
        match ya {
            Some(e) => if !e.is_null() && IsWindow(e) != 0 && IsWindowVisible(e) != 0 { al_frente(e); },
            None if pid != GetCurrentProcessId() => {
                MIRANDO.set((v, 0));
                SetTimer(YO.get(), 1, 15, None);
            }
            _ => {}
        }
    }
}

/// La ventana de Windows tarda un poco en tener todas sus piezas, y varios segundos si el equipo va cargado o acaba de
/// encenderse: primero se mira muy seguido y luego con calma, hasta unos quince segundos.
fn mirar_otra_vez() {
    let (v, veces) = MIRANDO.get();
    let parar = || unsafe { KillTimer(YO.get(), 1); };
    if unsafe { IsWindow(v) } == 0 || veces > 155 { return parar(); }
    if veces == 90 { unsafe { SetTimer(YO.get(), 1, 200, None); } }
    MIRANDO.set((v, veces + 1));
    if reconocer(v).is_none() { return; }
    parar();
    let pid = proceso_de(v);
    ATENDIDOS.with_borrow_mut(|a| a.push(Atendido { v, pid, elige: std::ptr::null_mut() }));
    if leer(crate::siempre::NUESTRA, "dialogos").as_deref() == Some("no") || !con_permiso(pid) { return; }
    if let Ok(yo) = std::env::current_exe() {
        let _ = std::process::Command::new(yo).arg("--elegir").arg((v as isize).to_string()).spawn();
    }
}

/// Windows solo deja ponerse delante a quien acaba de recibir algo del raton o del teclado: un movimiento de cero.
fn al_frente(v: HWND) {
    unsafe {
        if SetForegroundWindow(v) != 0 && GetForegroundWindow() == v { return; }
        let mut i: INPUT = std::mem::zeroed();
        i.r#type = INPUT_MOUSE;
        SendInput(1, &i, size_of::<INPUT>() as i32);
        if SetForegroundWindow(v) != 0 && GetForegroundWindow() == v { return; }
        let (yo, otro) = (GetCurrentThreadId(), GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut()));
        if otro != 0 && otro != yo && AttachThreadInput(yo, otro, 1) != 0 {
            BringWindowToTop(v);
            SetForegroundWindow(v);
            AttachThreadInput(yo, otro, 0);
        }
    }
}

fn numero() -> usize {
    env!("CARGO_PKG_VERSION").split('.').fold(1, |a, n| a * 1000 + n.parse::<usize>().unwrap_or(0))
}

unsafe extern "system" fn al_llegar(v: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        VERSION => numero() as LRESULT,
        ELIGE => {
            ATENDIDOS.with_borrow_mut(|a| if let Some(x) = a.iter_mut().find(|x| x.v as usize == wp) { x.elige = lp as HWND; });
            1
        }
        WM_TIMER => { mirar_otra_vez(); 0 }
        WM_CLOSE => { unsafe { PostQuitMessage(0) }; 0 }
        _ => unsafe { DefWindowProcW(v, m, wp, lp) },
    }
}

/// La vida entera del portero.
pub fn principal() -> i32 {
    unsafe {
        let m = CreateMutexW(std::ptr::null(), 0, w("Local\\ExploradorPortero").as_ptr());
        // El de la version anterior puede estar terminando.
        if m.is_null() || !matches!(WaitForSingleObject(m, 3000), WAIT_OBJECT_0 | WAIT_ABANDONED) { return 0; }
        let n = w(CLASE);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(al_llegar), lpszClassName: n.as_ptr(), ..std::mem::zeroed() });
        let v = CreateWindowExW(0, n.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
        if v.is_null() { return 1; }
        YO.set(v);
        let g = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, std::ptr::null_mut(), Some(al_pasar_delante), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        if g.is_null() { return 1; }
        K32EmptyWorkingSet(GetCurrentProcess());
        let mut x: MSG = std::mem::zeroed();
        while GetMessageW(&mut x, std::ptr::null_mut(), 0, 0) > 0 { DispatchMessageW(&x); }
        UnhookWinEvent(g);
        DestroyWindow(v);
        ReleaseMutex(m);
    }
    0
}

fn buzon() -> HWND {
    unsafe { FindWindowExW(HWND_MESSAGE, std::ptr::null_mut(), w(CLASE).as_ptr(), std::ptr::null()) }
}

// ---------- Ponerlo y quitarlo ----------

pub fn activo() -> bool {
    leer(crate::siempre::NUESTRA, "dialogos").as_deref() != Some("no")
}

/// Que las ventanas de «Abrir» de otras apps salgan aqui o no.
pub fn alternar() -> bool {
    let si = !activo();
    if si { borrar(crate::siempre::NUESTRA, "dialogos"); } else { let _ = escribir(crate::siempre::NUESTRA, "dialogos", "no"); }
    si
}

/// Lo deja esperando ahora y cada vez que se encienda el equipo.
pub fn poner(exe: &Path) {
    let Some(t) = exe.to_str() else { return };
    let _ = escribir(ARRANQUE, NOMBRE, &format!("\"{t}\" --portero"));
    let v = buzon();
    if !v.is_null() {
        if mandar(v, VERSION, 0, 0) == Some(numero()) { return; }
        unsafe { PostMessageW(v, WM_CLOSE, 0, 0) };
    }
    let _ = std::process::Command::new(exe).arg("--portero").spawn();
}

pub fn quitar() {
    if leer(ARRANQUE, NOMBRE).is_some_and(|t| t.contains("--portero")) { borrar(ARRANQUE, NOMBRE); }
    let v = buzon();
    if !v.is_null() { unsafe { PostMessageW(v, WM_CLOSE, 0, 0) }; }
    borrar(crate::siempre::NUESTRA, "dialogos");
    crate::siempre::borrar_todo(RECUERDO);
}

// ---------- La ventana nuestra ----------

/// La ultima carpeta que se uso con cada app.
const RECUERDO: &str = r"Software\Explorador\Elegir";

/// Lo que pide esa ventana, y en que carpeta empezar.
pub fn encargo(v: &str) -> Option<(Dialogo, Encargo, PathBuf)> {
    let v = v.parse::<isize>().ok()? as HWND;
    let d = reconocer(v)?;
    // La carpeta sale escrita un instante despues que lo demas.
    let t = Instant::now();
    let mut donde = texto(d.donde);
    while donde.trim().is_empty() && !d.donde.is_null() && t.elapsed() < Duration::from_millis(250) {
        std::thread::sleep(Duration::from_millis(15));
        donde = texto(d.donde);
    }
    let para = programa(proceso_de(v)).map(|p| nombre_bonito(&p)).unwrap_or_default();
    let carpeta = carpeta_escrita(&donde, &sitios()).filter(|r| r.is_dir())
        .or_else(|| leer(RECUERDO, &para).map(PathBuf::from).filter(|r| r.is_absolute() && r.is_dir()))
        .or_else(crate::sistema::descargas).filter(|r| r.is_dir()).unwrap_or_else(crate::sistema::inicio);
    let nombre = if d.que == Que::Guardar { texto(d.caja) } else { String::new() };
    let nombre = Path::new(&nombre).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tipos = if d.que == Que::Abrir { tipos(&d) } else { vec![] };
    let quien = para.clone();
    Some((d, Encargo { que: d.que, para, nombre, solo: Cell::new(!tipos.is_empty()), tipos, varios: Cell::new(d.que == Que::Abrir), responder: Box::new(move |app, r| contestar(app, d, &quien, r)) }, carpeta))
}

/// Justo encima de la de Windows, sin salirse de la pantalla.
pub fn colocar(app: &App, d: &Dialogo) {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
        if GetWindowRect(d.v, &mut r) == 0 || GetMonitorInfoW(MonitorFromWindow(d.v, MONITOR_DEFAULTTONEAREST), &mut m) == 0 { return; }
        let e = GetDpiForWindow(d.v).max(96) as f32 / 96.0;
        let t = m.rcWork;
        let an = (r.right - r.left).max((980.0 * e) as i32).min(t.right - t.left);
        let al = (r.bottom - r.top).max((620.0 * e) as i32).min(t.bottom - t.top);
        let x = ((r.left + r.right - an) / 2).clamp(t.left, t.right - an);
        let y = ((r.top + r.bottom - al) / 2).clamp(t.top, t.bottom - al);
        app.window().set_size(slint::PhysicalSize::new(an as u32, al as u32));
        app.window().set_position(slint::PhysicalPosition::new(x, y));
    }
}

thread_local! {
    static VIGILA: Timer = Timer::default();
    static ENVIA: Timer = Timer::default();
}

fn contar(d: &Dialogo, v: HWND) {
    let b = buzon();
    if !b.is_null() { mandar(b, ELIGE, d.v as usize, v as isize); }
}

/// Con la ventana ya en marcha.
pub fn empezar(app: &App, d: Dialogo) {
    let yo = crate::ventana::hwnd();
    contar(&d, yo);
    al_frente(yo);
    crate::elegir::empezar(app);
    if d.que == Que::Abrir {
        let (a, l) = (app.as_weak(), d.lista as isize);
        let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || if deja_varios(l) == Some(false) { crate::en_ventana(&a, |app| crate::elegir::solo_uno(&app)); });
    }
    let a = app.as_weak();
    // Si la otra app se arrepiente, o se cierra, aqui no queda nada que hacer.
    VIGILA.with(|t| t.start(TimerMode::Repeated, Duration::from_millis(250), move || {
        if unsafe { IsWindow(d.v) } == 0 && let Some(app) = a.upgrade() { let _ = app.hide(); }
    }));
}

/// Como si se escribiera a mano: con WM_SETTEXT, la de guardar se queda con el nombre que tenia.
fn anotar(d: &Dialogo, t: &[u16]) {
    if d.que == Que::Abrir { mandar(d.caja, WM_SETTEXT, 0, t.as_ptr() as isize); return; }
    mandar(d.caja, EM_SETSEL, 0, -1);
    mandar(d.caja, EM_REPLACESEL, 1, t.as_ptr() as isize);
}

fn boton(d: &Dialogo, id: i32) {
    unsafe {
        // La de elegir carpeta, con la orden a secas, entra en la carpeta en vez de darla.
        if id == IDOK && d.que != Que::Abrir { PostMessageW(d.boton, BM_CLICK, 0, 0); return; }
        PostMessageW(d.v, WM_COMMAND, id as usize, if id == IDOK { d.boton as isize } else { 0 });
    }
}

fn contestar(app: &App, d: Dialogo, para: &str, r: Respuesta) {
    if ENVIA.with(Timer::running) { return; }
    let yo = crate::ventana::hwnd();
    contar(&d, std::ptr::null_mut());
    let rutas = match r {
        Respuesta::Estas(v) => v,
        r => unsafe {
            SetForegroundWindow(d.v);
            if r == Respuesta::Nada { boton(&d, IDCANCEL); }
            let _ = app.hide();
            return;
        },
    };
    if let Some(c) = rutas.first().and_then(|r| if d.que == Que::Carpeta { Some(r.as_path()) } else { r.parent() }).and_then(Path::to_str) { let _ = escribir(RECUERDO, para, c); }
    let mut t = OsString::new();
    for r in &rutas {
        if rutas.len() == 1 { t.push(r); } else { t.push(if t.is_empty() { "\"" } else { " \"" }); t.push(r); t.push("\""); }
    }
    let t = ancho(&t);
    let quedar = move |sobre: HWND, mas: u32| unsafe { SetWindowPos(yo, sobre, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | mas) };
    unsafe {
        // La nuestra tapa a la otra mientras contesta.
        quedar(HWND_TOPMOST, 0);
        SetForegroundWindow(d.v);
    }
    anotar(&d, &t);
    boton(&d, IDOK);
    let (a, desde, pregunto, otra) = (app.as_weak(), Instant::now(), Cell::new(None::<Instant>), Cell::new(d.que == Que::Carpeta));
    ENVIA.with(|t| t.start(TimerMode::Repeated, Duration::from_millis(30), move || {
        let Some(app) = a.upgrade() else { return };
        let parar = || ENVIA.with(Timer::stop);
        unsafe {
            if IsWindow(d.v) == 0 || IsWindowVisible(d.v) == 0 {
                parar();
                let _ = app.hide();
            } else if IsWindowEnabled(d.v) == 0 {
                // Pregunta algo, como si se cambia el que ya hay: que se vea.
                if pregunto.get().is_none() { quedar(HWND_NOTOPMOST, SWP_HIDEWINDOW); }
                pregunto.set(Some(Instant::now()));
            } else if let Some(p) = pregunto.get() {
                // Dijeron que no: se sigue eligiendo aqui.
                if p.elapsed() > Duration::from_millis(400) {
                    parar();
                    quedar(HWND_NOTOPMOST, SWP_SHOWWINDOW);
                    contar(&d, yo);
                    al_frente(yo);
                }
            } else if otra.get() && desde.elapsed() > Duration::from_millis(1200) {
                // Se quedo dentro de la carpeta: ahora si.
                otra.set(false);
                boton(&d, IDOK);
            } else if desde.elapsed() > Duration::from_secs(4) {
                // No la quiso: que se vea lo que dice.
                parar();
                let _ = app.hide();
            }
        }
    }));
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn donde_esta() {
        let s = [("Descargas".to_owned(), PathBuf::from(r"D:\Descargas")), ("Downloads".into(), r"C:\x\Downloads".into())];
        for (t, r) in [(r"Dirección: C:\Mis cosas: no", Some(r"C:\Mis cosas: no")), ("Dirección: Descargas", Some(r"D:\Descargas")), ("Address: downloads", Some(r"C:\x\Downloads")),
            ("Address: Local Disk (E:)", Some(r"E:\")), ("Dirección: Inicio", None), ("", None), ("Address: ", None)] {
            assert_eq!(carpeta_escrita(t, &s), r.map(PathBuf::from), "{t}");
        }
        for (t, r) in [("Fotos (*.jpg;*.PNG)", &["jpg", "png"][..]), ("*.tar.gz;*.gz", &["gz"]), ("Todo (*.*)", &[]), ("Todos los archivos", &[])] { assert_eq!(tipos_de(t), r, "{t}"); }
        assert_eq!(nombre_bonito(Path::new(r"C:\a\brave.exe")), "Brave");
        assert_eq!(nombre_bonito(Path::new(r"C:\a\PickerHost.exe")), "");
    }
}
