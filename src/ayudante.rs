//! Lo que necesita las piezas pesadas de Windows se hace en otro proceso, que es este mismo programa
//! con `--ayudante`. Asi la ventana no se congela ni engorda, un fallo de una extension ajena no la
//! cierra, y una copia larga sigue aunque cierres la app.
//! Las rutas van por la entrada estandar, en UTF-16 y separadas por un cero.

use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{IBindCtx, IDataObject};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, IUnknown, Interface, PCSTR, PCWSTR, w};

pub fn ancho(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

/// Arranca el ayudante. Quien lo llama puede olvidarse de el o esperarlo.
pub fn lanzar(orden: &str, args: &[&OsStr]) -> Option<Child> {
    let mut h = Command::new(std::env::current_exe().ok()?).args(["--ayudante", orden])
        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?;
    // Para que sus ventanas salgan delante y no parpadeando en la barra de tareas.
    unsafe { let _ = AllowSetForegroundWindow(h.id()); }
    let b: Vec<u8> = args.iter().flat_map(|a| ancho(a)).flat_map(u16::to_le_bytes).collect();
    h.stdin.take()?.write_all(&b).ok()?;
    Some(h)
}

pub fn esperar(orden: &str, args: &[&OsStr]) -> Option<i32> {
    lanzar(orden, args)?.wait().ok()?.code()
}

/// La vida entera del ayudante. Devuelve 0 si salio bien, 2 si se cancelo.
pub fn principal(orden: &str) -> i32 {
    let mut b = vec![];
    if orden != "miniaturas" { let _ = std::io::stdin().read_to_end(&mut b); }
    let t: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    principal_con(orden, t.split(|&c| c == 0).filter(|a| !a.is_empty()).map(|a| OsString::from_wide(a).into()).collect())
}

pub fn principal_con(orden: &str, args: Vec<PathBuf>) -> i32 {
    unsafe { let _ = OleInitialize(None); }
    let r = if orden == "miniaturas" { miniaturas(); 0 } else {
        match (orden, args.as_slice()) {
            ("abrir", [r]) => ejecutar(r, PCWSTR::null(), 0),
            ("con", [r]) => abrir_con(r),
            ("propiedades", [r]) => con_hilos(|v| match unsafe { propiedades(v, r) } {
                Ok(()) => 0,
                Err(_) => ejecutar(r, w!("properties"), SEE_MASK_INVOKEIDLIST),
            }),
            ("menu", [x, y, carpeta, resto @ ..]) => {
                let n = |t: &PathBuf| t.to_string_lossy().parse().unwrap_or(0);
                con_hilos(|v| unsafe { menu(v, POINT { x: n(x), y: n(y) }, carpeta, resto) }.map_or(1, |_| 0))
            }
            ("recibir", [r]) => crate::siempre::recibir(r),
            ("enlace", [de, en]) => crate::siempre::enlace(de, en),
            ("bajar", [url, a, tope]) => crate::actualizar::bajar(&url.to_string_lossy(), a, tope.to_string_lossy().parse().unwrap_or(0)),
            ("administrador", [r]) => ejecutar(r, w!("runas"), 0),
            ("imprimir", [r]) => ejecutar(r, w!("print"), 0),
            ("expulsar", [r]) => con_hilos(|_| { let n = ejecutar(r, w!("eject"), SEE_MASK_INVOKEIDLIST); std::thread::sleep(std::time::Duration::from_secs(2)); n }),
            ("acceso", [r]) => crate::siempre::acceso(r),
            ("vaciar", _) => unsafe { SHEmptyRecycleBinW(None, PCWSTR::null(), 7) }.map_or(2, |_| 0),
            ("copiar" | "mover" | "borrar" | "borrar-ya", a) => operar(orden, a),
            _ => 1,
        }
    };
    unsafe { OleUninitialize() };
    r
}

fn ejecutar(r: &PathBuf, verbo: PCWSTR, mascara: u32) -> i32 {
    let (f, d) = (ancho(r.as_os_str()), r.parent().map(|p| ancho(p.as_os_str())));
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: mascara | SEE_MASK_NOASYNC,
        lpVerb: verbo,
        lpFile: PCWSTR(f.as_ptr()),
        lpDirectory: d.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut i) }.map_or(1, |_| 0)
}

fn abrir_con(r: &PathBuf) -> i32 {
    let f = ancho(r.as_os_str());
    let i = OPENASINFO { pcszFile: PCWSTR(f.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC };
    unsafe { SHOpenWithDialog(None, &i) }.map_or(2, |_| 0)
}

fn operar(orden: &str, args: &[PathBuf]) -> i32 {
    let lista = |v: &[PathBuf]| -> Vec<u16> { v.iter().flat_map(|r| ancho(r.as_os_str())).chain(Some(0)).collect() };
    let destinos = matches!(orden, "copiar" | "mover");
    if args.is_empty() || destinos && args.len() % 2 != 0 {
        return 1;
    }
    let (de, a) = args.split_at(if destinos { args.len() / 2 } else { args.len() });
    let (de, a) = (lista(de), lista(a));
    let (wfunc, marcas) = match orden {
        "copiar" => (FO_COPY, FOF_MULTIDESTFILES | FOF_NOCONFIRMMKDIR),
        "mover" => (FO_MOVE, FOF_MULTIDESTFILES | FOF_NOCONFIRMMKDIR),
        // Sin preguntar, pero avisa si algo no cabe en la papelera y se perderia.
        "borrar" => (FO_DELETE, FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING),
        // La pregunta ya la hizo la app.
        _ => (FO_DELETE, FOF_NOCONFIRMATION),
    };
    let mut o = SHFILEOPSTRUCTW {
        wFunc: wfunc,
        pFrom: PCWSTR(de.as_ptr()),
        pTo: if destinos { PCWSTR(a.as_ptr()) } else { PCWSTR::null() },
        fFlags: marcas.0 as u16,
        ..Default::default()
    };
    const CANCELADO: i32 = 1223;
    const CANCELADO_ANTES: i32 = 0x75;
    match unsafe { SHFileOperationW(&mut o) } {
        0 if o.fAnyOperationsAborted.as_bool() => 2,
        0 => 0,
        CANCELADO | CANCELADO_ANTES => 2,
        _ => 1,
    }
}

// ---------- El menu del clic derecho de Windows ----------

thread_local! {
    static MENU: std::cell::RefCell<Option<IContextMenu>> = const { std::cell::RefCell::new(None) };
}

/// Los submenus de Windows («Enviar a», «Abrir con») se llenan al abrirlos, con estos mensajes.
unsafe extern "system" fn ventana(v: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if matches!(m, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        let c = MENU.with_borrow(|c| c.clone());
        if let Some(c) = c {
            unsafe {
                if let Ok(c) = c.cast::<IContextMenu3>() {
                    let mut r = LRESULT(0);
                    if c.HandleMenuMsg2(m, wp, lp, Some(&mut r)).is_ok() {
                        return r;
                    }
                } else if let Ok(c) = c.cast::<IContextMenu2>() {
                    if c.HandleMenuMsg(m, wp, lp).is_ok() {
                        return LRESULT(if m == WM_INITMENUPOPUP { 0 } else { 1 });
                    }
                }
            }
        }
    }
    unsafe { DefWindowProcW(v, m, wp, lp) }
}

pub fn ventana_oculta() -> Option<HWND> {
    unsafe {
        let clase = WNDCLASSW { lpfnWndProc: Some(ventana), lpszClassName: w!("ExploradorAyudante"), ..Default::default() };
        RegisterClassW(&clase);
        CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("ExploradorAyudante"), w!("Explorador"), WS_POPUP, 0, 0, 0, 0, None, None, None, None).ok()
    }
}

/// Atiende lo que Windows tenga pendiente para este proceso.
pub fn bombear() {
    unsafe {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

/// Crea una ventana invisible para `f` y espera a que se cierren las que `f` haya abierto.
fn con_hilos(f: impl FnOnce(HWND) -> i32) -> i32 {
    unsafe {
        let Some(v) = ventana_oculta() else { return 1 };
        // Windows cuenta aqui las tareas que siguen en marcha, como comprimir un ZIP.
        let mut tareas = 0i32;
        let mut cuenta: Option<IUnknown> = None;
        if SHCreateThreadRef(&mut tareas, &mut cuenta).is_ok() {
            let _ = SHSetThreadRef(cuenta.as_ref());
            SHSetInstanceExplorer(cuenta.as_ref());
        }
        let r = f(v);
        drop(cuenta);
        let t = std::time::Instant::now();
        loop {
            bombear();
            let quedan = std::ptr::read_volatile(&tareas) > 1 || ventanas_abiertas();
            if !quedan && t.elapsed().as_millis() > if r == 0 { 1500 } else { 0 } {
                return r;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    }
}

fn ventanas_abiertas() -> bool {
    unsafe extern "system" fn una(v: HWND, si: LPARAM) -> BOOL {
        unsafe {
            let mut p = 0;
            GetWindowThreadProcessId(v, Some(&mut p));
            if p == std::process::id() && IsWindowVisible(v).as_bool() {
                *(si.0 as *mut bool) = true;
                return false.into();
            }
        }
        true.into()
    }
    let mut si = false;
    unsafe { let _ = EnumWindows(Some(una), LPARAM(&raw mut si as isize)); }
    si
}

/// Las rutas como las entiende el escritorio de Windows. Se liberan solas.
pub struct Pidls(pub Vec<*mut ITEMIDLIST>);

impl Pidls {
    pub fn new(rutas: &[PathBuf]) -> windows::core::Result<Self> {
        let mut v = Self(vec![]);
        for r in rutas {
            let mut p = std::ptr::null_mut();
            unsafe { SHParseDisplayName(PCWSTR(ancho(r.as_os_str()).as_ptr()), None::<&IBindCtx>, &mut p, 0, None)? };
            v.0.push(p);
        }
        Ok(v)
    }

    /// La misma ruta por el camino antiguo. En Descargas, o en un disco que se pueda quitar, sale otro identificador
    /// distinto, y Windows no los da por iguales.
    pub fn antiguo(ruta: &std::path::Path) -> Option<Self> {
        let p = unsafe { ILCreateFromPathW(PCWSTR(ancho(ruta.as_os_str()).as_ptr())) };
        (!p.is_null()).then(|| Self(vec![p]))
    }

    pub fn bytes(&self, i: usize) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.0[i].cast(), ILGetSize(Some(self.0[i])) as usize) }
    }

    pub fn datos(&self) -> windows::core::Result<IDataObject> {
        let v: Vec<*const ITEMIDLIST> = self.0.iter().map(|p| p.cast_const()).collect();
        unsafe { SHCreateShellItemArrayFromIDLists(&v)?.BindToHandler(None::<&IBindCtx>, &BHID_DataObject) }
    }
}

impl Drop for Pidls {
    fn drop(&mut self) {
        for p in &self.0 {
            unsafe { ILFree(Some(*p)) };
        }
    }
}

/// El menu que Windows tiene para esas rutas, o para el fondo de la carpeta si no hay ninguna.
unsafe fn contextual(v: HWND, carpeta: &PathBuf, rutas: &[PathBuf]) -> windows::core::Result<IContextMenu> {
    unsafe {
        if rutas.is_empty() {
            let id = Pidls::new(std::slice::from_ref(carpeta))?;
            let f: IShellFolder = SHBindToObject(None::<&IShellFolder>, id.0[0], None::<&IBindCtx>)?;
            f.CreateViewObject(v)
        } else {
            let ids = Pidls::new(rutas)?;
            let mut hijos = vec![];
            let mut f: Option<IShellFolder> = None;
            for id in &ids.0 {
                let mut hijo = std::ptr::null_mut();
                f = Some(SHBindToParent(*id, Some(&mut hijo))?);
                hijos.push(hijo.cast_const());
            }
            f.ok_or_else(windows::core::Error::empty)?.GetUIObjectOf(v, &hijos, None)
        }
    }
}

/// Las propiedades se piden como si se eligieran en ese menu.
unsafe fn propiedades(v: HWND, r: &PathBuf) -> windows::core::Result<()> {
    unsafe {
        let c = contextual(v, r, std::slice::from_ref(r))?;
        let m = CreatePopupMenu()?;
        let hecho = c.QueryContextMenu(m, 0, 1, 0x7fff, CMF_NORMAL).ok().and_then(|_| {
            let i = CMINVOKECOMMANDINFO {
                cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                hwnd: v,
                lpVerb: windows::core::s!("properties"),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            c.InvokeCommand(&i)
        });
        let _ = DestroyMenu(m);
        hecho
    }
}

/// Sin `rutas`, el menu de la carpeta misma.
unsafe fn menu(v: HWND, p: POINT, carpeta: &PathBuf, rutas: &[PathBuf]) -> windows::core::Result<()> {
    unsafe {
        let c = contextual(v, carpeta, rutas)?;
        let m = CreatePopupMenu()?;
        c.QueryContextMenu(m, 0, 1, 0x7fff, CMF_NORMAL).ok()?;
        MENU.set(Some(c.clone()));
        let _ = SetForegroundWindow(v);
        let cual = TrackPopupMenuEx(m, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, p.x, p.y, v, None).0;
        MENU.set(None);
        if cual > 0 {
            let d = ancho(carpeta.as_os_str());
            let n = (cual - 1) as usize;
            let i = CMINVOKECOMMANDINFOEX {
                cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: 0x4000 | CMIC_MASK_PTINVOKE,
                hwnd: v,
                // Un numero en vez de un texto: la orden elegida.
                lpVerb: PCSTR(n as *const u8),
                lpVerbW: PCWSTR(n as *const u16),
                lpDirectoryW: PCWSTR(d.as_ptr()),
                nShow: SW_SHOWNORMAL.0,
                ptInvoke: p,
                ..Default::default()
            };
            c.InvokeCommand((&raw const i).cast())?;
        }
        let _ = DestroyMenu(m);
        Ok(())
    }
}

// ---------- Miniaturas que hace Windows: videos, PDF, programas... ----------

/// Atiende peticiones hasta que se cierra la entrada: cuantas letras, la ruta y el lado en pixeles.
/// Contesta ancho, alto y los puntos en RGBA; ancho 0 si no hay.
fn miniaturas() {
    let (mut e, mut s) = (std::io::stdin().lock(), std::io::stdout().lock());
    let mut n = [0u8; 8];
    while e.read_exact(&mut n).is_ok() {
        let largo = u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize;
        let lado = u32::from_le_bytes([n[4], n[5], n[6], n[7]]).min(1024);
        let mut b = vec![0u8; largo.min(70_000)];
        if e.read_exact(&mut b).is_err() {
            return;
        }
        let r = OsString::from_wide(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
        let (px, w, h) = unsafe { miniatura(&r, lado as i32) }.unwrap_or_default();
        let ok = s.write_all(&w.to_le_bytes()).and_then(|_| s.write_all(&h.to_le_bytes())).and_then(|_| s.write_all(&px)).and_then(|_| s.flush());
        if ok.is_err() {
            return;
        }
    }
}

unsafe fn miniatura(r: &OsStr, lado: i32) -> Option<(Vec<u8>, u32, u32)> {
    let nombre = r.to_string_lossy().to_lowercase();
    // De un programa interesa su icono; del resto, solo una miniatura de verdad.
    let icono = [".exe", ".lnk", ".msi", ".ico"].iter().any(|e| nombre.ends_with(e));
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(ancho(r).as_ptr()), None::<&IBindCtx>).ok()?;
        let mapa = f.GetImage(SIZE { cx: lado, cy: lado }, if icono { SIIGBF_ICONONLY } else { SIIGBF_THUMBNAILONLY }).ok()?;
        let mut d = BITMAP::default();
        let hay = GetObjectW(mapa.into(), size_of::<BITMAP>() as i32, Some((&raw mut d).cast())) != 0;
        let (w, h) = (d.bmWidth, d.bmHeight.abs());
        let mut px = vec![0u8; (w.max(0) * h * 4) as usize];
        let mut i = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(None);
        let filas = if hay && !px.is_empty() { GetDIBits(dc, mapa, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut i, DIB_RGB_COLORS) } else { 0 };
        let _ = DeleteDC(dc);
        let _ = DeleteObject(mapa.into());
        if filas != h {
            return None;
        }
        let opaca = px.chunks_exact(4).all(|p| p[3] == 0);
        for p in px.chunks_exact_mut(4) {
            p.swap(0, 2);
            if opaca { p[3] = 255; }
        }
        Some((px, w as u32, h as u32))
    }
}
