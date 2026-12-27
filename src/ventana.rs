//! La ventana de Windows: las pestanas ocupan el sitio de la barra de titulo, sin perder la sombra,
//! el ajuste a los lados ni los bordes para cambiar el tamano. Y arrastrar archivos desde y hacia otras apps.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering::Relaxed};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_SHIFT, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{HDROP, SHDoDragDrop};
use windows::core::{Ref, implement};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi};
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

/// De la ventana a la pantalla, para el menu de Windows.
pub fn a_pantalla(x: i32, y: i32) -> (i32, i32) {
    let mut p = POINT { x, y };
    unsafe { windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd(), &mut p) };
    (p.x, p.y)
}

// ---------- Arrastrar ----------

/// Lo que pasa con archivos que vienen de fuera. Las coordenadas, en pixeles de la ventana.
pub enum Visita {
    Encima(i32, i32),
    Fuera,
    /// Si se pidio copiar (Control) o mover (Mayusculas) a proposito.
    Suelta { x: i32, y: i32, rutas: Vec<PathBuf>, copiar: Option<bool> },
}

#[implement(IDropTarget)]
struct Destino {
    avisar: Box<dyn Fn(Visita)>,
    sirve: std::cell::Cell<bool>,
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

fn pedido(teclas: MODIFIERKEYS_FLAGS) -> Option<bool> {
    if teclas.contains(MK_CONTROL) { Some(true) } else if teclas.contains(MK_SHIFT) { Some(false) } else { None }
}

impl Destino_Impl {
    fn punto(p: &windows::Win32::Foundation::POINTL) -> (i32, i32) {
        let mut p = POINT { x: p.x, y: p.y };
        unsafe { ScreenToClient(hwnd(), &mut p) };
        (p.x, p.y)
    }

    fn efecto(&self, teclas: MODIFIERKEYS_FLAGS, e: *mut DROPEFFECT) {
        let quiere = if !self.sirve.get() { DROPEFFECT_NONE } else if pedido(teclas) == Some(true) { DROPEFFECT_COPY } else { DROPEFFECT_MOVE };
        unsafe {
            let deja = *e;
            *e = if deja.contains(quiere) { quiere } else if self.sirve.get() { deja & DROPEFFECT_COPY } else { DROPEFFECT_NONE };
        }
    }
}

impl IDropTarget_Impl for Destino_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, teclas: MODIFIERKEYS_FLAGS, p: &windows::Win32::Foundation::POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        self.sirve.set(d.as_ref().is_some_and(|d| !rutas_de(d).is_empty()));
        self.DragOver(teclas, p, e)
    }

    fn DragOver(&self, teclas: MODIFIERKEYS_FLAGS, p: &windows::Win32::Foundation::POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        self.efecto(teclas, e);
        if self.sirve.get() {
            let (x, y) = Self::punto(p);
            (self.avisar)(Visita::Encima(x, y));
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        (self.avisar)(Visita::Fuera);
        Ok(())
    }

    fn Drop(&self, d: Ref<IDataObject>, teclas: MODIFIERKEYS_FLAGS, p: &windows::Win32::Foundation::POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        let rutas = d.as_ref().map(rutas_de).unwrap_or_default();
        // Se dice «copiado» aunque se vaya a mover: moverlo es cosa nuestra, y asi la otra app no borra nada.
        unsafe { *e = if rutas.is_empty() { DROPEFFECT_NONE } else { DROPEFFECT_COPY } };
        let (x, y) = Self::punto(p);
        (self.avisar)(if rutas.is_empty() { Visita::Fuera } else { Visita::Suelta { x, y, rutas, copiar: pedido(teclas) } });
        Ok(())
    }
}

/// Acepta archivos que se sueltan desde otras apps. Con la ventana ya creada.
pub fn recibir(avisar: impl Fn(Visita) + 'static) {
    let v = windows::Win32::Foundation::HWND(hwnd());
    if hwnd().is_null() {
        return;
    }
    let d: IDropTarget = Destino { avisar: Box::new(avisar), sirve: false.into() }.into();
    unsafe {
        let _ = OleInitialize(None);
        let _ = RevokeDragDrop(v);
        let _ = RegisterDragDrop(v, &d);
    }
}

/// Lleva archivos a otra app. No vuelve hasta que se sueltan.
pub fn arrastrar_fuera(rutas: &[PathBuf]) {
    let r = crate::ayudante::Pidls::new(rutas).and_then(|p| p.datos());
    if let Ok(d) = r {
        let v = windows::Win32::Foundation::HWND(hwnd());
        unsafe { let _ = SHDoDragDrop(Some(v), &d, None::<&IDropSource>, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK); }
    }
}
