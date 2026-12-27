//! La ventana de Windows: las pestanas ocupan el sitio de la barra de titulo, sin perder la sombra,
//! el ajuste a los lados ni los bordes para cambiar el tamano. Y arrastrar archivos desde y hacia otras apps.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering::Relaxed};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, TYMED_HGLOBAL};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_SHIFT, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{CLSID_DragDropHelper, DROPDESCRIPTION, DROPIMAGE_COPY, DROPIMAGE_INVALID, DROPIMAGE_MOVE, HDROP, IDropTargetHelper, SHDoDragDrop};
use windows::core::{Ref, implement};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromRect, MonitorFromWindow, RDW_INTERNALPAINT, RDW_UPDATENOW, RedrawWindow,
    ScreenToClient,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForMonitor, MDT_EFFECTIVE_DPI, GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static VENTANA: AtomicIsize = AtomicIsize::new(0);
/// Zona libre a la derecha de las pestanas, en pixeles: de ahi se arrastra la ventana.
pub static LIBRE_DESDE: AtomicI32 = AtomicI32::new(i32::MAX);
pub static LIBRE_HASTA: AtomicI32 = AtomicI32::new(0);
pub static BARRA_ALTO: AtomicI32 = AtomicI32::new(0);
/// Con un menu o una foto encima, la barra no se puede agarrar.
pub static TAPADA: AtomicBool = AtomicBool::new(false);

pub fn hwnd() -> HWND {
    VENTANA.load(Relaxed) as HWND
}

pub fn lista() -> bool {
    !hwnd().is_null()
}

/// Se llama antes de crear la ventana: se engancha a ella justo al nacer, para que nunca se vea la barra doble.
pub fn preparar() {
    unsafe { ENGANCHE.store(SetWindowsHookExW(WH_CBT, Some(al_nacer), std::ptr::null_mut(), GetCurrentThreadId()) as isize, Relaxed) };
}

static ENGANCHE: AtomicIsize = AtomicIsize::new(0);

unsafe extern "system" fn al_nacer(codigo: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if codigo == HCBT_CREATEWND as i32 && VENTANA.load(Relaxed) == 0 {
            let c = &*(*(l as *const CBT_CREATEWNDW)).lpcs;
            // La nuestra es la unica con barra de titulo y borde para cambiar el tamano.
            if c.style as u32 & (WS_CAPTION | WS_SIZEBOX) == WS_CAPTION | WS_SIZEBOX && c.hwndParent.is_null() {
                VENTANA.store(w as isize, Relaxed);
                SetWindowSubclass(w as HWND, Some(proceso), 1, 0);
                UnhookWindowsHookEx(ENGANCHE.load(Relaxed) as HHOOK);
            }
        }
        CallNextHookEx(std::ptr::null_mut(), codigo, w, l)
    }
}

/// Lo que ocupa el borde invisible de arriba, a la escala de la pantalla.
unsafe fn borde(v: HWND) -> i32 {
    unsafe {
        let dpi = GetDpiForWindow(v).max(96);
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

unsafe extern "system" fn proceso(v: HWND, m: u32, w: WPARAM, l: LPARAM, _id: usize, _d: usize) -> LRESULT {
    if matches!(m, WM_ACTIVATE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE | WM_KEYDOWN | WM_KILLFOCUS | WM_SETFOCUS) {
        crate::diario(|| format!("aviso {m:04x} {w:x} {},{}", l as i16, (l >> 16) as i16));
    }
    unsafe {
        match m {
            // A pantalla completa no hay marco: no se toca nada.
            WM_NCCALCSIZE | WM_NCHITTEST if GetWindowLongPtrW(v, GWL_STYLE) as u32 & WS_SIZEBOX == 0 => DefSubclassProc(v, m, w, l),
            WM_NCCALCSIZE if w != 0 => {
                // Se deja el borde de siempre a los lados y abajo; arriba, nada.
                let p = l as *mut NCCALCSIZE_PARAMS;
                let arriba = (*p).rgrc[0].top;
                let r = DefSubclassProc(v, m, w, l);
                (*p).rgrc[0].top = arriba + if IsZoomed(v) != 0 { borde(v) } else { 0 };
                r
            }
            WM_NCHITTEST => {
                let r = DefSubclassProc(v, m, w, l);
                if r != HTCLIENT as LRESULT {
                    return r;
                }
                let mut p = POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
                let mut c = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                ScreenToClient(v, &mut p);
                GetClientRect(v, &mut c);
                let b = borde(v);
                if IsZoomed(v) == 0 && p.y < b * 3 / 4 {
                    return if p.x < b { HTTOPLEFT } else if p.x >= c.right - b { HTTOPRIGHT } else { HTTOP } as LRESULT;
                }
                // El borde de Windows casi no se ve ni se atina: por dentro tambien se agarra un poco.
                let (g, esquina) = (b * 5 / 8, b * 2);
                if IsZoomed(v) == 0 && (p.x < g || p.x >= c.right - g || p.y >= c.bottom - g) {
                    let (izq, der) = (p.x < esquina, p.x >= c.right - esquina);
                    return if p.y >= c.bottom - esquina && izq { HTBOTTOMLEFT }
                        else if p.y >= c.bottom - esquina && der { HTBOTTOMRIGHT }
                        else if p.y < esquina && izq { HTTOPLEFT }
                        else if p.y < esquina && der { HTTOPRIGHT }
                        else if p.y >= c.bottom - g { HTBOTTOM }
                        else if izq { HTLEFT } else { HTRIGHT } as LRESULT;
                }
                let libre = (LIBRE_DESDE.load(Relaxed)..LIBRE_HASTA.load(Relaxed)).contains(&p.x);
                if p.y < BARRA_ALTO.load(Relaxed) && libre && !TAPADA.load(Relaxed) { HTCAPTION as LRESULT } else { HTCLIENT as LRESULT }
            }
            WM_DPICHANGED => {
                // Al pasar a otra pantalla se cuenta una barra de titulo que no esta: se pone la medida que pide Windows.
                let s = *(l as *const RECT);
                let r = DefSubclassProc(v, m, w, l);
                SetWindowPos(v, std::ptr::null_mut(), s.left, s.top, s.right - s.left, s.bottom - s.top, SWP_NOZORDER | SWP_NOACTIVATE);
                r
            }
            SACAR => { sacar(v); 0 }
            // Maximizada nada mas salir, ya en su monitor.
            WM_SHOWWINDOW if w != 0 && MAXIMIZAR.swap(false, Relaxed) => {
                PostMessageW(v, WM_SYSCOMMAND, SC_MAXIMIZE as WPARAM, 0);
                DefSubclassProc(v, m, w, l)
            }
            WM_TIMER if w == LATIDO_ID => {
                let f = LATIDO.with_borrow(|f| f.clone());
                if let Some(f) = f { f(); }
                0
            }
            _ => DefSubclassProc(v, m, w, l),
        }
    }
}

/// Lo que mediria la barra de titulo de siempre. Al pedir una medida se suma sola, aunque aqui no este:
/// hay que descontarla de lo que se recuerda, o la ventana creceria en cada arranque.
pub fn barra_fantasma() -> f32 {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, GetDpiForWindow(hwnd()).max(96)) };
    -r.top as f32
}

// ---------- Donde se abre ----------

static MAXIMIZAR: AtomicBool = AtomicBool::new(false);

unsafe fn util(m: HMONITOR) -> Option<RECT> {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    (unsafe { GetMonitorInfoW(m, &mut i) } != 0).then_some(i.rcWork)
}

/// La esquina de la ventana en el escritorio, y si esta maximizada. `None` si ahora no se puede saber.
pub fn sitio() -> Option<((i32, i32), bool)> {
    let v = hwnd();
    unsafe {
        // A pantalla completa no hay marco, y no es donde se quiere tener.
        if v.is_null() || IsWindowVisible(v) == 0 || GetWindowLongPtrW(v, GWL_STYLE) as u32 & WS_SIZEBOX == 0 { return None; }
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        if GetWindowPlacement(v, &mut p) == 0 { return None; }
        let (grande, abajo) = (IsZoomed(v) != 0, IsIconic(v) != 0);
        let mut r = p.rcNormalPosition;
        if !grande && !abajo { GetWindowRect(v, &mut r); }
        // Maximizada en un monitor, puede tener su tamano normal guardado en otro: cuenta donde se ve.
        let m = MonitorFromWindow(v, MONITOR_DEFAULTTONEAREST);
        if grande && MonitorFromRect(&r, MONITOR_DEFAULTTONULL) != m { r = util(m)?; }
        Some(((r.left, r.top), grande || abajo && p.flags & WPF_RESTORETOMAXIMIZED != 0))
    }
}

/// Donde hay que abrir la ventana para que salga donde se dejo, entera a la vista. `None` si ese monitor ya no esta: que
/// la ponga Windows en el principal. `aparte`: si hay otra justo ahi, un poco mas abajo.
pub fn donde(a: &mut crate::ajustes::Ajustes, aparte: bool) -> Option<(i32, i32)> {
    MAXIMIZAR.store(a.maximizada, Relaxed);
    let (x, y) = a.sitio?;
    unsafe {
        let r = RECT { left: x, top: y, right: x.saturating_add(a.ancho as i32), bottom: y.saturating_add(a.alto as i32) };
        let m = MonitorFromRect(&r, MONITOR_DEFAULTTONULL);
        if m.is_null() { return None; }
        let t = util(m)?;
        let (mut dx, mut dy) = (96, 96);
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let e = dx.max(96) as f32 / 96.0;
        (a.ancho, a.alto) = (a.ancho.min(((t.right - t.left) as f32 / e) as u32).max(640), a.alto.min(((t.bottom - t.top) as f32 / e) as u32).max(380));
        // A los lados hay un borde que no se ve, y pegada a la orilla se sale por el.
        let b = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dx) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dx);
        let (an, al) = ((a.ancho as f32 * e) as i32, (a.alto as f32 * e) as i32);
        let (mut x, mut y) = encajar((x, y), (an + 2 * b, al + b), t, b);
        if aparte {
            let otras = nuestras();
            for _ in 0..12 {
                if !otras.contains(&(x, y)) { break; }
                let paso = (32.0 * e) as i32;
                let n = encajar((x + paso, y + paso), (an + 2 * b, al + b), t, b);
                // Contra la esquina ya no cabe mas: se empieza otra vez por arriba.
                (x, y) = if n == (x, y) { (t.left + paso, t.top + paso) } else { n };
            }
        }
        Some((x, y))
    }
}

/// El sitio mas cercano en el que la ventana se ve entera, contando el borde que no se ve.
fn encajar((x, y): (i32, i32), (an, al): (i32, i32), t: RECT, b: i32) -> (i32, i32) {
    (x.min(t.right + b - an).max(t.left - b), y.min(t.bottom + b - al).max(t.top))
}

/// Las esquinas de las otras ventanas de esta app.
fn nuestras() -> Vec<(i32, i32)> {
    unsafe extern "system" fn una(v: HWND, l: LPARAM) -> windows_sys::core::BOOL {
        unsafe {
            let mut b = [0u16; 512];
            let n = GetWindowTextW(v, b.as_mut_ptr(), b.len() as i32).max(0) as usize;
            let mut r = RECT::default();
            if IsWindowVisible(v) != 0 && String::from_utf16_lossy(&b[..n]).ends_with(" - Explorador") && GetWindowRect(v, &mut r) != 0 {
                (*(l as *mut Vec<(i32, i32)>)).push((r.left, r.top));
            }
        }
        1
    }
    let mut v = vec![];
    unsafe { EnumWindows(Some(una), &raw mut v as LPARAM) };
    v
}

/// De la ventana a la pantalla, para el menu de Windows.
pub fn a_pantalla(x: i32, y: i32) -> (i32, i32) {
    let mut p = POINT { x, y };
    unsafe { windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd(), &mut p) };
    (p.x, p.y)
}

// ---------- Arrastrar ----------

/// Lo que pasa con archivos que vienen de fuera. Las coordenadas, en pixeles de la ventana.
/// `copiar`: si se pidio copiar (Control) o mover (Mayusculas) a proposito.
pub enum Visita {
    Entra(Vec<PathBuf>),
    Encima(i32, i32, Option<bool>),
    Fuera,
    Suelta { x: i32, y: i32, rutas: Vec<PathBuf>, copiar: Option<bool> },
}

#[implement(IDropTarget)]
struct Destino {
    /// Contesta si se copiaria o se moveria, y a donde.
    avisar: Box<dyn Fn(Visita) -> Option<(bool, String)>>,
    sirve: Cell<bool>,
    /// Dibuja encima de la ventana lo que se lleva el raton.
    dibujo: Option<IDropTargetHelper>,
    datos: RefCell<Option<IDataObject>>,
    /// Lo ultimo que se le dijo a Windows que escriba junto al raton.
    dicho: RefCell<Option<(bool, String)>>,
}

fn rutas_de(d: &IDataObject) -> Vec<PathBuf> {
    let f = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe {
        let Ok(mut m) = d.GetData(&f) else { return vec![] };
        let r = crate::sistema::rutas_de_hdrop(HDROP(m.u.hGlobal.0).0);
        ReleaseStgMedium(&mut m);
        r
    }
}

/// «Mover a Fotos» junto al raton. Sin nada, vuelve a lo que Windows ponga por su cuenta.
fn describir(d: &IDataObject, que: Option<&(bool, String)>) -> windows::core::Result<()> {
    let mut t = DROPDESCRIPTION { r#type: DROPIMAGE_INVALID, ..Default::default() };
    if let Some((copiar, n)) = que {
        t.r#type = if *copiar { DROPIMAGE_COPY } else { DROPIMAGE_MOVE };
        let mut m = [0u16; 260];
        for (a, b) in m.iter_mut().take(259).zip(if *copiar { "Copiar a %1" } else { "Mover a %1" }.encode_utf16()) { *a = b; }
        t.szMessage = m;
        let mut m = [0u16; 260];
        for (a, b) in m.iter_mut().take(259).zip(n.encode_utf16()) { *a = b; }
        t.szInsert = m;
    }
    unsafe {
        let n = windows_sys::Win32::System::DataExchange::RegisterClipboardFormatW(windows_sys::w!("DropDescription"));
        let f = FORMATETC { cfFormat: n as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let h = windows_sys::Win32::System::Memory::GlobalAlloc(windows_sys::Win32::System::Memory::GPTR, size_of::<DROPDESCRIPTION>());
        if h.is_null() { return Err(windows::core::Error::from_thread()); }
        // Memoria fija: el puntero es el propio identificador.
        (h as *mut DROPDESCRIPTION).write_unaligned(t);
        let mut m = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, ..Default::default() };
        m.u.hGlobal = windows::Win32::Foundation::HGLOBAL(h);
        // Si lo acepta, la memoria pasa a ser suya.
        d.SetData(&f, &m, true).inspect_err(|_| ReleaseStgMedium(&mut m))
    }
}

fn pedido(teclas: MODIFIERKEYS_FLAGS) -> Option<bool> {
    if teclas.contains(MK_CONTROL) { Some(true) } else if teclas.contains(MK_SHIFT) { Some(false) } else { None }
}

impl Destino_Impl {
    fn punto(p: &windows::Win32::Foundation::POINTL) -> (i32, i32) {
        let mut p = POINT { x: p.x, y: p.y };
        unsafe { ScreenToClient(hwnd(), &mut p) };
        (p.x, p.y)
    }

    fn encima(&self, teclas: MODIFIERKEYS_FLAGS, p: &windows::Win32::Foundation::POINTL, e: *mut DROPEFFECT) {
        let (x, y) = Self::punto(p);
        let mut que = if self.sirve.get() { (self.avisar)(Visita::Encima(x, y, pedido(teclas))) } else { None };
        unsafe {
            let deja = *e;
            *e = match &que {
                Some((false, _)) if deja.contains(DROPEFFECT_MOVE) => DROPEFFECT_MOVE,
                Some(_) => deja & DROPEFFECT_COPY,
                None => DROPEFFECT_NONE,
            };
            if *e == DROPEFFECT_NONE { que = None; } else if let Some(q) = &mut que { q.0 = *e == DROPEFFECT_COPY; }
        }
        if *self.dicho.borrow() != que {
            if let Some(d) = &*self.datos.borrow() { let _ = describir(d, que.as_ref()); }
            self.dicho.replace(que);
        }
    }

    fn acaba(&self) {
        if let (Some(d), Some(_)) = (self.datos.take(), self.dicho.take()) { let _ = describir(&d, None); }
    }
}

impl IDropTarget_Impl for Destino_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, teclas: MODIFIERKEYS_FLAGS, p: &windows::Win32::Foundation::POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        let rutas = d.as_ref().map(rutas_de).unwrap_or_default();
        self.sirve.set(!rutas.is_empty());
        if self.sirve.get() { (self.avisar)(Visita::Entra(rutas)); }
        self.datos.replace(d.cloned());
        self.encima(teclas, p, e);
        if let (Some(b), Some(d)) = (&self.dibujo, d.as_ref()) {
            unsafe { let _ = b.DragEnter(windows::Win32::Foundation::HWND(hwnd()), d, &windows::Win32::Foundation::POINT { x: p.x, y: p.y }, *e); }
        }
        Ok(())
    }

    fn DragOver(&self, teclas: MODIFIERKEYS_FLAGS, p: &windows::Win32::Foundation::POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        self.encima(teclas, p, e);
        if let Some(b) = &self.dibujo { unsafe { let _ = b.DragOver(&windows::Win32::Foundation::POINT { x: p.x, y: p.y }, *e); } }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        if let Some(b) = &self.dibujo { unsafe { let _ = b.DragLeave(); } }
        self.acaba();
        (self.avisar)(Visita::Fuera);
        Ok(())
    }

    fn Drop(&self, d: Ref<IDataObject>, teclas: MODIFIERKEYS_FLAGS, p: &windows::Win32::Foundation::POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        let rutas = d.as_ref().map(rutas_de).unwrap_or_default();
        // Se dice «copiado» aunque se vaya a mover: moverlo es cosa nuestra, y asi la otra app no borra nada.
        unsafe { *e = if rutas.is_empty() { DROPEFFECT_NONE } else { DROPEFFECT_COPY } };
        if let (Some(b), Some(d)) = (&self.dibujo, d.as_ref()) { unsafe { let _ = b.Drop(d, &windows::Win32::Foundation::POINT { x: p.x, y: p.y }, *e); } }
        self.acaba();
        let (x, y) = Self::punto(p);
        (self.avisar)(if rutas.is_empty() { Visita::Fuera } else { Visita::Suelta { x, y, rutas, copiar: pedido(teclas) } });
        Ok(())
    }
}

/// Acepta archivos que se sueltan desde otras apps. Con la ventana ya creada.
pub fn recibir(avisar: impl Fn(Visita) -> Option<(bool, String)> + 'static) {
    let v = windows::Win32::Foundation::HWND(hwnd());
    if hwnd().is_null() {
        return;
    }
    unsafe {
        let _ = OleInitialize(None);
        let dibujo = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
        let d: IDropTarget = Destino { avisar: Box::new(avisar), sirve: Cell::default(), dibujo, datos: RefCell::default(), dicho: RefCell::default() }.into();
        let _ = RevokeDragDrop(v);
        let _ = RegisterDragDrop(v, &d);
    }
}

/// El boton con el que se arrastra, que puede estar cambiado para zurdos.
pub fn boton_abajo() -> bool {
    unsafe { GetAsyncKeyState(if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON } as i32) < 0 }
}

/// Lo que hay debajo del raton, o delante, es de otra app.
pub fn ajena() -> bool {
    unsafe {
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p) != 0 && (GetAncestor(WindowFromPoint(p), GA_ROOT) != hwnd() || GetForegroundWindow() != hwnd())
    }
}

struct Salida {
    rutas: Vec<PathBuf>,
    latido: Rc<dyn Fn()>,
    fin: Box<dyn FnOnce()>,
}

thread_local! {
    static SALIDA: RefCell<Option<Salida>> = const { RefCell::new(None) };
    static LATIDO: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

const SACAR: u32 = WM_APP + 0x45;
const LATIDO_ID: usize = 0x4558;

/// La primera vez, Windows carga muchas cosas para preparar unos archivos, y en un equipo lento son segundos. Se hace en
/// otro hilo nada mas cogerlos, por si acaban saliendo de la ventana.
pub fn calentar(rutas: &[PathBuf]) {
    static UNA: std::sync::Once = std::sync::Once::new();
    let Some(r) = rutas.first().cloned() else { return };
    UNA.call_once(|| {
        let _ = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || unsafe {
            if OleInitialize(None).is_ok() {
                let d = crate::ayudante::Pidls::new(&[r]).and_then(|p| p.datos());
                crate::diario(|| format!("calentar: {:?}", d.as_ref().map(|_| ())));
                drop(d);
                OleUninitialize();
            }
        });
    });
}

/// Lleva archivos a otra app, y al terminar llama a `fin`. Mientras tanto manda Windows y el bucle de siempre esta parado:
/// `latido` se llama muchas veces por segundo para que la ventana siga viva. Por eso tampoco se puede empezar aqui, a
/// mitad de un aviso de la ventana, que ya no recibiria ningun otro: se deja pedido.
pub fn arrastrar_fuera(rutas: Vec<PathBuf>, latido: impl Fn() + 'static, fin: impl FnOnce() + 'static) {
    SALIDA.set(Some(Salida { rutas, latido: Rc::new(latido), fin: Box::new(fin) }));
    unsafe { PostMessageW(hwnd(), SACAR, 0, 0) };
}

unsafe fn sacar(v: HWND) {
    let Some(s) = SALIDA.take() else { return };
    unsafe {
        // Desde ahora el boton lo escucha Windows: para la ventana, ya se solto.
        SendMessageW(v, WM_LBUTTONUP, 0, 0);
        (s.latido)();
        LATIDO.set(Some(s.latido));
        SetTimer(v, LATIDO_ID, 10, None);
        // Lo que sigue puede tardar, y hasta entonces se queda en pantalla lo ultimo que se pinto: que sea sin el dibujo.
        RedrawWindow(v, std::ptr::null(), std::ptr::null_mut(), RDW_INTERNALPAINT | RDW_UPDATENOW);
        crate::diario(|| format!("sacar: pintado, boton {}", boton_abajo()));
        let datos = crate::ayudante::Pidls::new(&s.rutas).and_then(|p| p.datos());
        crate::diario(|| format!("sacar: datos {:?}, boton {}", datos.as_ref().map(|_| ()), boton_abajo()));
        // Preparar los datos puede tardar. Si ya se solto, no se deja caer donde este ahora el raton.
        if let (Ok(d), true) = (datos, boton_abajo()) {
            let r = SHDoDragDrop(Some(windows::Win32::Foundation::HWND(v)), &d, None::<&IDropSource>, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK);
            crate::diario(|| format!("sacar: fin {r:?}"));
        }
        KillTimer(v, LATIDO_ID);
    }
    LATIDO.set(None);
    (s.fin)();
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn siempre_a_la_vista() {
        // El segundo monitor, a la izquierda del principal.
        let t = RECT { left: -1920, top: 0, right: 0, bottom: 1040 };
        let e = |x, y| encajar((x, y), (1176, 728), t, 8);
        assert_eq!(e(-1500, 200), (-1500, 200));
        // Pegada a las orillas se deja como estaba.
        assert_eq!((e(-1928, 0), e(-1168, 320)), ((-1928, 0), (-1168, 320)));
        // Medio fuera, entra.
        assert_eq!((e(-300, 900), e(-2500, -50)), ((-1168, 320), (-1928, 0)));
        // Si no cabe, manda la esquina de arriba.
        assert_eq!(encajar((-900, 300), (3000, 2000), t, 8), (-1928, 0));
    }
}
