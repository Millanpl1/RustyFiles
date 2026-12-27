//! «Usar siempre esta app»: que las carpetas se abran aqui y no en el Explorador de Windows, las abra quien las abra
//! (el escritorio, Win+E, «Mostrar en carpeta» de un navegador). Se anota solo en la parte del registro de este
//! usuario, guardando lo que hubiera, y se puede deshacer.
//!
//! La forma de anotarse y de recibir el archivo que otra app quiere ver elegido es la misma que usa Files
//! (github.com/files-community/Files, licencia MIT).

use crate::ayudante::{self, Pidls, ancho};
use crate::portero;
use std::cell::RefCell;
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// ---------- Anotarse en Windows ----------

/// Donde mira Windows para abrir una carpeta, explorarla y para Win+E. El segundo dato: si recibe la carpeta.
const CLAVES: [(&str, bool); 3] = [
    (r"Software\Classes\Folder\shell\open\command", true),
    (r"Software\Classes\Folder\shell\explore\command", true),
    (r"Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command", false),
];
/// Aqui queda lo que habia antes, para poder devolverlo.
pub const NUESTRA: &str = r"Software\Explorador";
/// Con esto vacio, Windows usa la orden escrita y no su propio componente.
const DELEGADO: &str = "DelegateExecute";

fn w(t: &str) -> Vec<u16> {
    ancho(OsStr::new(t))
}

fn bien(r: u32) -> io::Result<()> {
    if r == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(r as i32)) }
}

pub fn leer(clave: &str, nombre: &str) -> Option<String> {
    let (c, n) = (w(clave), w(nombre));
    let mut b = vec![0u16; 2048];
    let mut largo = (b.len() * 2) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, c.as_ptr(), n.as_ptr(), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND, std::ptr::null_mut(), b.as_mut_ptr().cast(), &mut largo) };
    (r == 0).then(|| String::from_utf16_lossy(&b[..(largo as usize / 2).saturating_sub(1)]))
}

pub fn escribir(clave: &str, nombre: &str, valor: &str) -> io::Result<()> {
    let (c, n, v) = (w(clave), w(nombre), w(valor));
    let tipo = if valor.contains('%') && !valor.contains("%1") { REG_EXPAND_SZ } else { REG_SZ };
    bien(unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, c.as_ptr(), n.as_ptr(), tipo, v.as_ptr().cast(), (v.len() * 2) as u32) })
}

pub fn borrar(clave: &str, nombre: &str) {
    unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, w(clave).as_ptr(), w(nombre).as_ptr()); }
}

pub fn borrar_todo(clave: &str) {
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, w(clave).as_ptr()); }
}

/// Quita la clave y las de encima que se hayan quedado sin nada. Nunca una que tenga algo.
fn podar(clave: &str) {
    let mut c = clave;
    while !c.eq_ignore_ascii_case(r"Software\Classes") && !c.eq_ignore_ascii_case("Software") {
        unsafe {
            let (mut k, mut claves, mut valores) = (std::ptr::null_mut(), 1, 1);
            if RegOpenKeyExW(HKEY_CURRENT_USER, w(c).as_ptr(), 0, KEY_READ, &mut k) == 0 {
                let n = std::ptr::null_mut::<u32>();
                RegQueryInfoKeyW(k, std::ptr::null_mut(), n, n, &mut claves, n, n, &mut valores, n, n, n, std::ptr::null_mut());
                RegCloseKey(k);
                if claves + valores > 0 || RegDeleteKeyW(HKEY_CURRENT_USER, w(c).as_ptr()) != 0 { return; }
            }
        }
        let Some(i) = c.rfind('\\') else { return };
        c = &c[..i];
    }
}

fn nuestra(orden: &str) -> bool {
    orden.to_lowercase().contains("\\explorador.exe\" --abrir")
}

pub fn activo() -> bool {
    leer(CLAVES[0].0, "").is_some_and(|o| nuestra(&o))
}

/// La copia que usa Windows: en un sitio fijo, para que mover o borrar la descarga no deje sin abrir las carpetas.
fn instalada() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).filter(|b| b.is_absolute()).map(|b| b.join(r"Programs\Explorador\Explorador.exe"))
}

pub fn misma(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str()) || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn instalar(yo: &Path, destino: &Path) -> io::Result<()> {
    std::fs::create_dir_all(destino.parent().unwrap_or(destino))?;
    let (nueva, vieja) = (destino.with_extension("nuevo"), destino.with_extension("viejo"));
    std::fs::write(&nueva, std::fs::read(yo)?)?;
    let _ = std::fs::remove_file(&vieja);
    // Un programa abierto no se puede cambiar, pero si apartar.
    if destino.exists() { std::fs::rename(destino, &vieja)?; }
    if let Err(e) = std::fs::rename(&nueva, destino) {
        let _ = std::fs::rename(&vieja, destino);
        return Err(e);
    }
    let _ = std::fs::remove_file(&vieja);
    Ok(())
}

/// Devuelve la copia instalada si esta que se ejecuta es otra.
pub fn poner() -> io::Result<Option<PathBuf>> {
    let destino = instalada().ok_or_else(|| io::Error::other("no encontré tu carpeta de programas"))?;
    let yo = std::env::current_exe()?;
    let otra = !misma(&yo, &destino);
    if otra { instalar(&yo, &destino)?; }
    let r = anotar(&destino);
    if r.is_err() { quitar(); }
    r?;
    ayudante::lanzar("acceso", &[destino.as_os_str()]);
    portero::poner(&destino);
    Ok(otra.then_some(destino))
}

fn anotar(exe: &Path) -> io::Result<()> {
    let exe = exe.to_str().ok_or_else(|| io::Error::other("la ruta tiene letras raras"))?;
    for (i, (clave, con)) in CLAVES.iter().enumerate() {
        for (j, nombre) in ["", DELEGADO].iter().enumerate() {
            if let Some(antes) = leer(clave, "").filter(|o| !nuestra(o)).and_then(|_| leer(clave, nombre)) {
                escribir(NUESTRA, &format!("antes{i}{j}"), &antes)?;
            }
        }
        escribir(clave, DELEGADO, "")?;
        escribir(clave, "", &format!("\"{exe}\" --abrir{}", if *con { " \"%1\"" } else { "" }))?;
    }
    escribir(NUESTRA, "version", env!("CARGO_PKG_VERSION"))?;
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) };
    Ok(())
}

/// Todo como estaba. Si despues de nosotros se anoto otra app, lo suyo no se toca.
pub fn quitar() {
    portero::quitar();
    for (i, (clave, _)) in CLAVES.iter().enumerate() {
        let es = leer(clave, "").is_none_or(|o| nuestra(&o));
        for (j, nombre) in ["", DELEGADO].iter().enumerate() {
            let guardado = format!("antes{i}{j}");
            if es {
                match leer(NUESTRA, &guardado) {
                    Some(v) => { let _ = escribir(clave, nombre, &v); }
                    None => borrar(clave, nombre),
                }
            }
            borrar(NUESTRA, &guardado);
        }
        podar(clave);
    }
    borrar(NUESTRA, "version");
    podar(NUESTRA);
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) };
}

fn version(t: &str) -> Vec<u32> {
    t.split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

/// Al abrir: si falta la copia, o esta es mas nueva, se pone esta.
pub fn revisar() {
    let (true, Some(destino), Ok(yo)) = (activo(), instalada(), std::env::current_exe()) else { return };
    let _ = std::fs::remove_file(destino.with_extension("viejo"));
    let nueva = version(env!("CARGO_PKG_VERSION")) > version(&leer(NUESTRA, "version").unwrap_or_default());
    if nueva && misma(&yo, &destino) { let _ = escribir(NUESTRA, "version", env!("CARGO_PKG_VERSION")); }
    if !misma(&yo, &destino) && (nueva || !destino.exists()) && instalar(&yo, &destino).is_ok() {
        let _ = escribir(NUESTRA, "version", env!("CARGO_PKG_VERSION"));
    }
    if destino.exists() { portero::poner(&destino); }
}

// ---------- Cuando Windows pide abrir algo ----------

#[derive(Debug, PartialEq)]
enum Destino {
    Carpeta(PathBuf),
    /// Win+E.
    Inicio,
    /// Una pagina de la app: «Este equipo» o la papelera.
    Pagina(&'static str),
    /// El panel de control y demas cosas que no son carpetas del disco.
    DeWindows(OsString),
}

fn destino(pedido: Option<OsString>) -> Destino {
    let Some(p) = pedido.filter(|p| !p.is_empty()) else { return Destino::Inicio };
    // "D:\" entre comillas llega como D:" porque la barra protege a la comilla.
    let letras: Vec<u16> = p.encode_wide().collect();
    let p = if letras.last() == Some(&34) { OsString::from_wide(&[&letras[..letras.len() - 1], &[92]].concat()) } else { p };
    let t = p.to_string_lossy().to_lowercase();
    match t.trim_start_matches("shell:") {
        "::{20d04fe0-3aea-1069-a2d8-08002b30309d}" | "mycomputerfolder" => return Destino::Pagina(crate::sistema::EQUIPO),
        "::{645ff040-5081-101b-9f08-00aa002f954e}" | "recyclebinfolder" => return Destino::Pagina(crate::papelera::PAPELERA),
        _ => {}
    }
    // Inicio y Acceso rapido.
    if ["::{f874310e-b6b7-47dc-bc84-b9e6b38f5903}", "::{679f85cb-0220-4080-b29b-5540cc05aab6}"].contains(&t.trim_start_matches("shell:")) {
        return Destino::Inicio;
    }
    let r = PathBuf::from(&p);
    if r.is_absolute() && r.is_dir() { Destino::Carpeta(r) } else { Destino::DeWindows(p) }
}

/// Le pasa a Windows lo que aqui no se puede ver. Si nos lo devuelve, se deja estar: si no, no acabaria nunca.
fn a_windows(que: &OsStr) {
    use std::os::windows::process::CommandExt;
    let clave: u64 = que.encode_wide().fold(5381, |a, c| a.wrapping_mul(33) ^ c as u64);
    unsafe {
        let m = CreateMutexW(std::ptr::null(), 0, w(&format!("Local\\ExploradorPaso{clave:x}")).as_ptr());
        if m.is_null() || GetLastError() == ERROR_ALREADY_EXISTS { return; }
    }
    let mut a = OsString::from(if que.to_string_lossy().starts_with("::") { "\"shell:" } else { "\"" });
    a.push(que);
    a.push("\"");
    let _ = std::process::Command::new("explorer.exe").raw_arg(a).spawn();
    std::thread::sleep(Duration::from_secs(4));
}

/// Solo uno a la vez busca la ventana o la crea, para que dos carpetas a la vez no abran dos ventanas.
static TURNO: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub fn soltar_turno() {
    let m = TURNO.swap(0, std::sync::atomic::Ordering::Relaxed);
    if m != 0 { unsafe { ReleaseMutex(m as _); } }
}

/// `None`: ya esta hecho. Si no, la carpeta con la que abrir la ventana aqui mismo.
pub fn atender(pedido: Option<OsString>) -> Option<PathBuf> {
    falsa::traza(&format!("abrir {pedido:?}"));
    let (r, elegir) = match destino(pedido) {
        Destino::DeWindows(q) => { a_windows(&q); return None }
        Destino::Inicio => (crate::sistema::inicio(), false),
        Destino::Pagina(p) => (p.into(), false),
        Destino::Carpeta(r) => (r, true),
    };
    unsafe {
        let m = CreateMutexW(std::ptr::null(), 0, w("Local\\ExploradorTurno").as_ptr());
        if !m.is_null() {
            WaitForSingleObject(m, 4000);
            TURNO.store(m as isize, std::sync::atomic::Ordering::Relaxed);
        }
        let v = buzon();
        if !v.is_null() {
            let mut pid = 0;
            GetWindowThreadProcessId(v, &mut pid);
            AllowSetForegroundWindow(pid);
            if let Some(ventana) = enviar(v, ABRE, &r) {
                soltar_turno();
                // Este proceso lo acaba de abrir quien tiene el foco, asi que puede ponerla delante.
                SetForegroundWindow(ventana);
                if elegir { ayudante::principal_con("recibir", vec![r]); }
                return None;
            }
        }
    }
    if elegir { ayudante::lanzar("recibir", &[r.as_os_str()]); }
    Some(r)
}

// ---------- Recados de un proceso a la ventana que ya esta abierta ----------

const ABRE: usize = 0x4558_0001;
const ELIGE: usize = 0x4558_0002;
const SUMA: usize = 0x4558_0003;

pub enum Recado {
    Abre(PathBuf),
    /// El segundo dato: junto a los que ya se pidieron.
    Elige(PathBuf, bool),
}

const BUZON: &str = "ExploradorBuzon";

fn buzon() -> HWND {
    unsafe { FindWindowExW(HWND_MESSAGE, std::ptr::null_mut(), w(BUZON).as_ptr(), std::ptr::null()) }
}

fn enviar(v: HWND, que: usize, r: &Path) -> Option<HWND> {
    let b: Vec<u16> = r.as_os_str().encode_wide().collect();
    let d = COPYDATASTRUCT { dwData: que, cbData: (b.len() * 2) as u32, lpData: b.as_ptr() as *mut _ };
    let mut hecho = 0usize;
    let ok = unsafe { SendMessageTimeoutW(v, WM_COPYDATA, 0, &raw const d as LPARAM, SMTO_ABORTIFHUNG, 4000, &mut hecho) };
    (ok != 0 && hecho != 0).then_some(hecho as HWND)
}

type Avisar = Box<dyn Fn(Recado)>;
thread_local! {
    static AVISAR: RefCell<Option<Avisar>> = const { RefCell::new(None) };
}

unsafe extern "system" fn al_llegar(v: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if m != WM_COPYDATA { return DefWindowProcW(v, m, wp, lp); }
        let d = &*(lp as *const COPYDATASTRUCT);
        if !(ABRE..=SUMA).contains(&d.dwData) || d.lpData.is_null() || d.cbData > 70_000 { return 0; }
        let b: Vec<u16> = std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize & !1).chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let r = PathBuf::from(OsString::from_wide(&b));
        if !r.is_absolute() { return 0; }
        let ventana = crate::ventana::hwnd();
        if !ventana.is_null() && IsIconic(ventana) != 0 { ShowWindowAsync(ventana, SW_RESTORE); }
        if d.dwData == ABRE && !ventana.is_null() { SetForegroundWindow(ventana); }
        AVISAR.with_borrow(|f| if let Some(f) = f {
            f(if d.dwData == ABRE { Recado::Abre(r) } else { Recado::Elige(r, d.dwData == SUMA) });
        });
        // Aunque la ventana aun no exista, el recado ya esta dado.
        if ventana.is_null() { v as LRESULT } else { ventana as LRESULT }
    }
}

/// Desde ahora, lo que se pida abrir llega a esta ventana.
pub fn escuchar(avisar: impl Fn(Recado) + 'static) {
    AVISAR.set(Some(Box::new(avisar)));
    unsafe {
        let n = w(BUZON);
        let c = WNDCLASSW { lpfnWndProc: Some(al_llegar), lpszClassName: n.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&c);
        CreateWindowExW(0, n.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
    }
    soltar_turno();
}

// ---------- El archivo que otra app quiere ver elegido ----------

/// «Mostrar en carpeta» abre la carpeta y luego busca una ventana de Windows que la tenga, para decirle que archivo
/// elegir. Esta se hace pasar por ella unos segundos, y lo cuenta a la app.
pub fn recibir(carpeta: &Path) -> i32 {
    falsa::esperar(carpeta).map_or(1, |_| 0)
}

mod falsa {
    use super::*;

    // TEMPORAL: para ver en que orden pregunta Windows.
    pub fn traza(t: &str) {
        use std::io::Write;
        let Some(r) = std::env::var_os("EXPLORADOR_TRAZA") else { return };
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(r) { let _ = f.write_all(format!("{ms} {} {t}\n", std::process::id()).as_bytes()); }
    }
    use windows::Win32::Foundation::{E_FAIL, E_NOTIMPL, E_POINTER, HWND, LPARAM, RECT, SHANDLE_PTR, VARIANT_BOOL};
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Ole::{IOleWindow_Impl, SafeArrayAccessData, SafeArrayCreateVector, SafeArrayUnaccessData};
    use windows::Win32::System::Variant::{VARENUM, VARIANT, VT_ARRAY, VT_UI1};
    use windows::Win32::UI::Controls::LPFNSVADDPROPSHEETPAGE;
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::*;
    use windows::Win32::UI::WindowsAndMessaging::{MSG, SHOW_WINDOW_CMD};
    use windows::core::{BOOL, BSTR, GUID, HRESULT, IUnknownImpl, Interface, PCWSTR, Ref, Result, implement};

    // Todo pasa en el hilo que la crea: no se puede usar desde otros sin que Windows lo traduzca.
    #[implement(IWebBrowserApp, IServiceProvider, IShellView, Agile = false)]
    struct Ventana {
        v: HWND,
        carpeta: Rc<Pidls>,
        /// Lo que han ido pidiendo elegir.
        pedidas: Rc<RefCell<Vec<PathBuf>>>,
    }

    fn no<T>() -> Result<T> { Err(E_NOTIMPL.into()) }
    fn falso() -> Result<VARIANT_BOOL> { Ok(VARIANT_BOOL(0)) }

    impl Ventana_Impl {
        fn yo(&self) -> Result<IDispatch> { self.to_interface::<IWebBrowserApp>().cast() }
    }

    impl IDispatch_Impl for Ventana_Impl {
        fn GetTypeInfoCount(&self) -> Result<u32> { Ok(0) }
        fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> { no() }
        fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> { Err(windows::Win32::Foundation::DISP_E_UNKNOWNNAME.into()) }
        fn Invoke(&self, _: i32, _: *const GUID, _: u32, _: DISPATCH_FLAGS, _: *const DISPPARAMS, _: *mut VARIANT, _: *mut EXCEPINFO, _: *mut u32) -> Result<()> { Err(windows::Win32::Foundation::DISP_E_MEMBERNOTFOUND.into()) }
    }

    impl IWebBrowser_Impl for Ventana_Impl {
        fn GoBack(&self) -> Result<()> { no() }
        fn GoForward(&self) -> Result<()> { no() }
        fn GoHome(&self) -> Result<()> { no() }
        fn GoSearch(&self) -> Result<()> { no() }
        fn Navigate(&self, _: &BSTR, _: *const VARIANT, _: *const VARIANT, _: *const VARIANT, _: *const VARIANT) -> Result<()> { no() }
        fn Refresh(&self) -> Result<()> { Ok(()) }
        fn Refresh2(&self, _: *const VARIANT) -> Result<()> { Ok(()) }
        fn Stop(&self) -> Result<()> { Ok(()) }
        fn Application(&self) -> Result<IDispatch> { self.yo() }
        fn Parent(&self) -> Result<IDispatch> { self.yo() }
        fn Container(&self) -> Result<IDispatch> { self.yo() }
        fn Document(&self) -> Result<IDispatch> { traza("Document"); self.yo() }
        fn TopLevelContainer(&self) -> Result<VARIANT_BOOL> { Ok(VARIANT_BOOL(-1)) }
        fn Type(&self) -> Result<BSTR> { Ok("Explorador".into()) }
        fn Left(&self) -> Result<i32> { Ok(0) }
        fn SetLeft(&self, _: i32) -> Result<()> { no() }
        fn Top(&self) -> Result<i32> { Ok(0) }
        fn SetTop(&self, _: i32) -> Result<()> { no() }
        fn Width(&self) -> Result<i32> { Ok(0) }
        fn SetWidth(&self, _: i32) -> Result<()> { no() }
        fn Height(&self) -> Result<i32> { Ok(0) }
        fn SetHeight(&self, _: i32) -> Result<()> { no() }
        fn LocationName(&self) -> Result<BSTR> { Ok(BSTR::new()) }
        fn LocationURL(&self) -> Result<BSTR> { Ok(BSTR::new()) }
        fn Busy(&self) -> Result<VARIANT_BOOL> { traza("Busy"); falso() }
    }

    impl IWebBrowserApp_Impl for Ventana_Impl {
        fn Quit(&self) -> Result<()> { Ok(()) }
        fn ClientToWindow(&self, _: *mut i32, _: *mut i32) -> Result<()> { Ok(()) }
        fn PutProperty(&self, _: &BSTR, _: &VARIANT) -> Result<()> { no() }
        fn GetProperty(&self, _: &BSTR) -> Result<VARIANT> { no() }
        fn Name(&self) -> Result<BSTR> { self.Type() }
        fn HWND(&self) -> Result<SHANDLE_PTR> { traza("HWND"); Ok(SHANDLE_PTR(self.v.0 as isize)) }
        fn FullName(&self) -> Result<BSTR> { Ok(std::env::current_exe().unwrap_or_default().to_string_lossy().as_ref().into()) }
        fn Path(&self) -> Result<BSTR> { self.FullName() }
        fn Visible(&self) -> Result<VARIANT_BOOL> { falso() }
        fn SetVisible(&self, _: VARIANT_BOOL) -> Result<()> { no() }
        fn StatusBar(&self) -> Result<VARIANT_BOOL> { falso() }
        fn SetStatusBar(&self, _: VARIANT_BOOL) -> Result<()> { no() }
        fn StatusText(&self) -> Result<BSTR> { Ok(BSTR::new()) }
        fn SetStatusText(&self, _: &BSTR) -> Result<()> { no() }
        fn ToolBar(&self) -> Result<i32> { Ok(0) }
        fn SetToolBar(&self, _: i32) -> Result<()> { no() }
        fn MenuBar(&self) -> Result<VARIANT_BOOL> { falso() }
        fn SetMenuBar(&self, _: VARIANT_BOOL) -> Result<()> { no() }
        fn FullScreen(&self) -> Result<VARIANT_BOOL> { falso() }
        fn SetFullScreen(&self, _: VARIANT_BOOL) -> Result<()> { no() }
    }

    impl IServiceProvider_Impl for Ventana_Impl {
        /// Se pida lo que se pida, responde ella misma si sabe hacerlo.
        fn QueryService(&self, _: *const GUID, riid: *const GUID, sale: *mut *mut core::ffi::c_void) -> Result<()> {
            if riid.is_null() || sale.is_null() { return Err(E_POINTER.into()); }
            traza(&format!("QueryService {:?}", unsafe { *riid }));
            unsafe { self.to_interface::<IServiceProvider>().query(riid, sale).ok() }
        }
    }

    impl IOleWindow_Impl for Ventana_Impl {
        fn GetWindow(&self) -> Result<HWND> { traza("GetWindow"); Ok(self.v) }
        fn ContextSensitiveHelp(&self, _: BOOL) -> Result<()> { no() }
    }

    impl IShellView_Impl for Ventana_Impl {
        fn TranslateAccelerator(&self, _: *const MSG) -> HRESULT { E_NOTIMPL }
        fn EnableModeless(&self, _: BOOL) -> Result<()> { Ok(()) }
        fn UIActivate(&self, _: u32) -> Result<()> { traza("UIActivate"); Ok(()) }
        fn Refresh(&self) -> Result<()> { Ok(()) }
        fn CreateViewWindow(&self, _: Ref<IShellView>, _: *const FOLDERSETTINGS, _: Ref<IShellBrowser>, _: *const RECT) -> Result<HWND> { no() }
        fn DestroyViewWindow(&self) -> Result<()> { Ok(()) }
        fn GetCurrentInfo(&self) -> Result<FOLDERSETTINGS> { traza("GetCurrentInfo"); Ok(FOLDERSETTINGS::default()) }
        fn AddPropertySheetPages(&self, _: u32, _: LPFNSVADDPROPSHEETPAGE, _: LPARAM) -> Result<()> { no() }
        fn SaveViewState(&self) -> Result<()> { Ok(()) }
        fn SelectItem(&self, hijo: *const ITEMIDLIST, como: u32) -> Result<()> {
            traza(&format!("SelectItem {como:#x}"));
            // Sin archivo, o solo para quitar la eleccion: nada que hacer.
            const ALGO: u32 = (SVSI_SELECT.0 | SVSI_FOCUSED.0 | SVSI_ENSUREVISIBLE.0 | SVSI_EDIT.0) as u32;
            if hijo.is_null() || como & ALGO == 0 { return Ok(()); }
            unsafe {
                let id = ILCombine(Some(self.carpeta.0[0]), Some(hijo));
                if id.is_null() { return Err(E_FAIL.into()); }
                let n = SHGetNameFromIDList(id, SIGDN_FILESYSPATH);
                ILFree(Some(id));
                let n = n?;
                self.pedidas.borrow_mut().push(OsString::from_wide(n.as_wide()).into());
                CoTaskMemFree(Some(n.0.cast()));
            }
            Ok(())
        }
        fn GetItemObject(&self, _: &_SVGIO, _: *const GUID, sale: *mut *mut core::ffi::c_void) -> Result<()> {
            if !sale.is_null() { unsafe { *sale = std::ptr::null_mut() } }
            Err(windows::Win32::Foundation::E_NOINTERFACE.into())
        }
    }

    /// El identificador de la carpeta metido en una lista de letras, como lo piden.
    unsafe fn en_lista(id: *const ITEMIDLIST) -> Result<VARIANT> {
        unsafe {
            let n = ILGetSize(Some(id));
            let a = SafeArrayCreateVector(VT_UI1, 0, n);
            if a.is_null() { return Err(E_FAIL.into()); }
            let mut p = std::ptr::null_mut();
            SafeArrayAccessData(a, &mut p)?;
            std::ptr::copy_nonoverlapping(id.cast::<u8>(), p.cast(), n as usize);
            SafeArrayUnaccessData(a)?;
            let mut v = VARIANT::default();
            let d = &mut *v.Anonymous.Anonymous;
            d.vt = VARENUM(VT_ARRAY.0 | VT_UI1.0);
            d.Anonymous.parray = a;
            Ok(v)
        }
    }

    pub fn esperar(carpeta: &Path) -> Result<()> {
        traza(&format!("empieza {}", carpeta.display()));
        unsafe {
            let ids = Rc::new(Pidls::new(&[carpeta.to_path_buf()])?);
            let lista: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
            let v = ayudante::ventana_oculta().ok_or(E_FAIL)?;
            let pedidas = Rc::<RefCell<Vec<PathBuf>>>::default();
            let ventana: IWebBrowserApp = Ventana { v, carpeta: ids.clone(), pedidas: pedidas.clone() }.into();
            let (donde, nada) = (en_lista(ids.0[0])?, VARIANT::default());
            let hilo = windows::Win32::System::Threading::GetCurrentThreadId();
            let modo = std::env::var("EXPLORADOR_MODO").unwrap_or_default();
            let modo = modo.as_str();
            let que = if modo == "f" { SWC_EXPLORER } else { SWC_BROWSER };
            let previa = if modo == "c" { Err(E_FAIL.into()) } else { lista.RegisterPending(hilo as i32, &donde, &nada, que) };
            if modo == "d" && let Ok(p) = previa { traza(&format!("antes {:?}", lista.OnNavigate(p, &donde))); }
            let galleta = lista.Register(&ventana.cast::<IDispatch>()?, v.0 as isize as i32, que)?;
            let nav = lista.OnNavigate(galleta, &donde);
            if modo == "g" { traza(&format!("creada {:?}", lista.OnCreated(galleta, &ventana.cast::<windows::core::IUnknown>()?))); }
            if modo == "h" { traza(&format!("activa {:?}", lista.OnActivated(galleta, VARIANT_BOOL(-1)))); }
            let v2 = ayudante::ventana_oculta().ok_or(E_FAIL)?;
            let otra: IWebBrowserApp = Ventana { v: v2, carpeta: ids.clone(), pedidas: pedidas.clone() }.into();
            let mut vez = Instant::now();
            traza(&format!("anotada pendiente {previa:?} galleta {galleta} navega {nav:?}"));

            let (mut desde, mut espera, mut suma) = (Instant::now(), Duration::from_secs(10), false);
            while desde.elapsed() < espera {
                ayudante::bombear();
                if modo == "b" && vez.elapsed() > Duration::from_millis(200) {
                    vez = Instant::now();
                    if let Ok(g) = lista.Register(&otra.cast::<IDispatch>()?, v2.0 as isize as i32, que) { let _ = lista.Revoke(g); }
                }
                if modo == "e" && vez.elapsed() > Duration::from_millis(200) {
                    vez = Instant::now();
                    let _ = lista.OnNavigate(galleta, &donde);
                }
                // Quien llama se queda libre enseguida; a la app se le cuenta desde aqui.
                let nuevas = std::mem::take(&mut *pedidas.borrow_mut());
                for r in nuevas {
                    let t = Instant::now();
                    // Si la ventana se esta abriendo ahora mismo, se le da tiempo.
                    while buzon().is_null() && t.elapsed() < Duration::from_secs(6) { std::thread::sleep(Duration::from_millis(30)); }
                    enviar(buzon(), if suma { SUMA } else { ELIGE }, &r);
                    (desde, espera, suma) = (Instant::now(), Duration::from_millis(900), true);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            traza("se retira");
            let _ = lista.Revoke(galleta);
            if let Some(p) = previa.ok().filter(|p| *p != galleta) { let _ = lista.Revoke(p); }
        }
        Ok(())
    }

    /// Hace de otro programa: pide elegir desde otro hilo, con las mismas llamadas que hace Windows.
    #[cfg(test)]
    pub fn probar(carpeta: &Path, pedir: &[PathBuf]) -> Result<Vec<PathBuf>> {
        use windows::Win32::System::Com::{Marshal::CoMarshalInterThreadInterfaceInStream, StructuredStorage::CoGetInterfaceAndReleaseStream};
        struct Pasa(*mut core::ffi::c_void);
        unsafe impl Send for Pasa {}
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let ids = Rc::new(Pidls::new(&[carpeta.to_path_buf()])?);
            let v = ayudante::ventana_oculta().ok_or(E_FAIL)?;
            let pedidas = Rc::<RefCell<Vec<PathBuf>>>::default();
            let ventana: IWebBrowserApp = Ventana { v, carpeta: ids.clone(), pedidas: pedidas.clone() }.into();
            let d = en_lista(ids.0[0])?;
            assert_eq!(d.Anonymous.Anonymous.vt.0, 0x2011);
            let paso = Pasa(CoMarshalInterThreadInterfaceInStream(&IDispatch::IID, &ventana.cast::<IDispatch>()?)?.into_raw());
            let hilo = std::thread::spawn(move || -> Result<()> {
                let paso = paso;
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
                let d: IDispatch = CoGetInterfaceAndReleaseStream(&IStream::from_raw(paso.0))?;
                let vista: IShellView = d.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
                assert!(d.cast::<IWebBrowserApp>()?.HWND()?.0 != 0);
                assert!(!vista.GetWindow()?.is_invalid());
                Ok(())
            });
            let t = Instant::now();
            while !hilo.is_finished() && t.elapsed() < Duration::from_secs(10) { ayudante::bombear(); std::thread::sleep(Duration::from_millis(5)); }
            hilo.join().unwrap()?;
            // Wine no sabe pasar el nombre del archivo de un hilo a otro: eso se pide desde aqui.
            let vista: IShellView = ventana.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
            for (i, id) in Pidls::new(pedir)?.0.iter().enumerate() {
                vista.SelectItem(ILFindLastID(*id), if i == 0 { (SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_FOCUSED.0 | SVSI_ENSUREVISIBLE.0) as u32 } else { SVSI_SELECT.0 as u32 })?;
            }
            Ok(pedidas.take())
        }
    }

    /// Un acceso directo a `de` guardado en `en`.
    pub fn enlace(de: &Path, en: &Path) -> Result<()> {
        unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_ALL)?;
            l.SetPath(PCWSTR(ancho(de.as_os_str()).as_ptr()))?;
            if let Some(d) = de.parent().filter(|_| !de.is_dir()) { l.SetWorkingDirectory(PCWSTR(ancho(d.as_os_str()).as_ptr()))?; }
            l.SetShowCmd(SHOW_WINDOW_CMD(1))?;
            l.cast::<IPersistFile>()?.Save(PCWSTR(ancho(en.as_os_str()).as_ptr()), true)
        }
    }

    /// En el menu Inicio, para encontrar la app sin buscar donde quedo.
    pub fn acceso(exe: &Path) -> Result<()> {
        let menu = unsafe {
            let m = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_CREATE, None)?;
            let r = PathBuf::from(OsString::from_wide(m.as_wide()));
            CoTaskMemFree(Some(m.0.cast()));
            r
        };
        enlace(exe, &menu.join("Explorador ligero.lnk"))
    }
}

pub fn enlace(de: &Path, en: &Path) -> i32 {
    falsa::enlace(de, en).map_or(1, |_| 0)
}

pub fn acceso(exe: &Path) -> i32 {
    falsa::acceso(exe).map_or(1, |_| 0)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn temporal(n: &str) -> PathBuf {
        let r = std::env::temp_dir().join(format!("explorador-siempre-{n}-{}", std::process::id()));
        std::fs::create_dir_all(&r).unwrap();
        // Sin nombres cortos («RUNNER~1»): Windows contesta con los largos.
        let l = r.canonicalize().unwrap();
        l.to_str().and_then(|l| l.strip_prefix(r"\\?\")).map_or(l.clone(), PathBuf::from)
    }

    #[test]
    fn que_se_pide() {
        let d = |t: &str| destino(Some(t.into()));
        let t = temporal("pide ñ");
        std::fs::write(t.join("a.zip"), "").unwrap();
        assert_eq!(d(t.to_str().unwrap()), Destino::Carpeta(t.clone()));
        assert_eq!(d("C:\""), Destino::Carpeta(r"C:\".into()));
        assert_eq!(d(r"C:\"), Destino::Carpeta(r"C:\".into()));
        for i in ["", "shell:::{F874310E-B6B7-47DC-BC84-B9E6B38F5903}", "::{679f85cb-0220-4080-b29b-5540cc05aab6}"] { assert_eq!(d(i), Destino::Inicio, "{i}"); }
        assert_eq!(destino(None), Destino::Inicio);
        let zip = t.join("a.zip");
        assert_eq!(d("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"), Destino::Pagina("Este equipo"));
        for i in ["::{645FF040-5081-101B-9F08-00AA002F954E}", "shell:RecycleBinFolder"] { assert_eq!(d(i), Destino::Pagina("Papelera"), "{i}"); }
        for w in ["::{26EE0668-A00A-44D7-9371-BEB064C98683}", r"C:\no\existe", "relativa", zip.to_str().unwrap()] { assert_eq!(d(w), Destino::DeWindows(w.into()), "{w}"); }
        std::fs::remove_dir_all(t).unwrap();
    }

    #[test]
    fn versiones() {
        assert!(version("0.10.0") > version("0.9.9") && version("0.4.0") > version("") && version("1.0.0") == version("1.0.0"));
        assert!(nuestra(r#""C:\a b\Explorador.exe" --abrir "%1""#) && !nuestra(r#""C:\Files.exe" "%1""#) && !nuestra(""));
    }

    /// Cambia el registro del usuario que la ejecuta: solo a proposito.
    #[test]
    #[ignore]
    fn anotarse_y_deshacerlo() {
        let todo = || CLAVES.map(|(c, _)| (leer(c, ""), leer(c, DELEGADO)));
        quitar();
        assert!(!activo() && todo() == [(None, None), (None, None), (None, None)]);
        // Otra app estaba antes en una de ellas.
        escribir(CLAVES[0].0, "", r#""%ProgramFiles%\Otra.exe""#).unwrap();
        escribir(CLAVES[0].0, DELEGADO, "{11dbb47c-a525-400b-9e80-a54615a090c0}").unwrap();
        escribir(r"Software\Classes\Folder\shell\otra", "dato", "suyo").unwrap();
        let antes = todo();
        let exe = Path::new(r"C:\Mis cosas ñ\Explorador\Explorador.exe");
        // Dos veces: la segunda no debe guardar lo nuestro como si fuera de otra.
        anotar(exe).unwrap();
        anotar(exe).unwrap();
        assert!(activo());
        assert_eq!(leer(CLAVES[0].0, "").unwrap(), r#""C:\Mis cosas ñ\Explorador\Explorador.exe" --abrir "%1""#);
        assert_eq!((leer(CLAVES[2].0, "").unwrap(), leer(CLAVES[2].0, DELEGADO).unwrap()), (r#""C:\Mis cosas ñ\Explorador\Explorador.exe" --abrir"#.into(), String::new()));
        quitar();
        assert!(!activo() && todo() == antes, "{:?}", todo());
        assert_eq!(leer(r"Software\Classes\Folder\shell\otra", "dato").unwrap(), "suyo");
        // Si otra app se anota despues, se queda la suya.
        anotar(exe).unwrap();
        escribir(CLAVES[1].0, "", "nueva.exe").unwrap();
        quitar();
        assert_eq!((leer(CLAVES[1].0, "").as_deref(), leer(CLAVES[0].0, "")), (Some("nueva.exe"), antes[0].0.clone()));
        for (c, _) in CLAVES { borrar(c, ""); borrar(c, DELEGADO); podar(c); }
        borrar(r"Software\Classes\Folder\shell\otra", "dato");
        podar(r"Software\Classes\Folder\shell\otra");
        assert_eq!(todo(), [(None, None), (None, None), (None, None)]);
    }

    #[test]
    fn instalar_encima() {
        let t = temporal("instalar");
        let (a, d) = (t.join("bajada.exe"), t.join(r"Programs\Explorador\Explorador.exe"));
        for v in ["uno", "dos"] {
            std::fs::write(&a, v).unwrap();
            instalar(&a, &d).unwrap();
            assert_eq!(std::fs::read_to_string(&d).unwrap(), v);
            assert_eq!(std::fs::read_dir(d.parent().unwrap()).unwrap().count(), 1);
        }
        // Si no se puede leer la nueva, la que habia sigue ahi.
        assert!(instalar(&t.join("no-hay"), &d).is_err());
        assert_eq!(std::fs::read_to_string(&d).unwrap(), "dos");
        std::fs::remove_dir_all(t).unwrap();
    }

    #[test]
    fn elegir_desde_otra_app() {
        let t = temporal("elegir ñ");
        for n in ["uno.txt", "dós.txt"] { std::fs::write(t.join(n), "").unwrap(); }
        assert_eq!(falsa::probar(&t, &[t.join("uno.txt"), t.join("dós.txt")]).unwrap(), [t.join("uno.txt"), t.join("dós.txt")]);
        std::fs::remove_dir_all(t).unwrap();
    }
}
