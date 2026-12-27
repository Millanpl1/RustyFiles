//! Miniaturas de la cuadricula: se hacen solo las que se ven, en otros hilos, y se guardan hasta un tope.

use crate::previa::{self, Pixeles};
use slint::{Image, SharedPixelBuffer};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Mutex;

struct Mini {
    /// `None`: se intento y no hay.
    img: Option<Image>,
    lado: u32,
    fecha: i64,
    bytes: usize,
    uso: u64,
}

#[derive(Default)]
struct Guardadas {
    mapa: HashMap<PathBuf, Mini>,
    pedidas: HashSet<PathBuf>,
    /// En pixeles. 0: sin cuadricula, no se hace ninguna.
    lado: u32,
    tope: usize,
    ocupa: usize,
    reloj: u64,
}

thread_local! {
    static GUARDADAS: RefCell<Guardadas> = RefCell::default();
}

struct Trabajo {
    ruta: PathBuf,
    fecha: i64,
    lado: u32,
}

/// Primero lo ultimo que se pidio, que es lo que se esta viendo.
struct Cola {
    lista: Vec<Trabajo>,
    hilos: usize,
}

static PROPIAS: Mutex<Cola> = Mutex::new(Cola { lista: vec![], hilos: 0 });
/// Las que hace Windows: van de una en una.
static DEL_SISTEMA: Mutex<Cola> = Mutex::new(Cola { lista: vec![], hilos: 0 });

fn cola(c: &Mutex<Cola>) -> std::sync::MutexGuard<'_, Cola> {
    c.lock().unwrap_or_else(|e| e.into_inner())
}

/// `None` si ese tipo de archivo no tiene miniatura.
fn quien(nombre: &OsStr) -> Option<&'static Mutex<Cola>> {
    let e = crate::carpeta::extension(nombre);
    if previa::es_imagen(&e) {
        return Some(&PROPIAS);
    }
    let sistema = matches!(e.as_str(), "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "pdf" | "psd" | "svg" | "heic" | "avif" | "tif" | "tiff" | "ico" | "exe" | "lnk" | "msi");
    (cfg!(windows) && sistema).then_some(&DEL_SISTEMA)
}

/// Cambia el lado de las miniaturas. Con 0 se sueltan todas. Devuelve si cambio.
pub fn medida(lado: u32, tope: usize) -> bool {
    if GUARDADAS.with_borrow_mut(|g| { g.tope = tope; g.lado == lado }) {
        return false;
    }
    olvidar_pedidas();
    GUARDADAS.with_borrow_mut(|g| {
        if lado == 0 {
            *g = Guardadas::default();
        }
        (g.lado, g.tope) = (lado, tope);
    });
    true
}

/// Al cambiar de carpeta, lo que estaba en la cola ya no hace falta.
pub fn olvidar_pedidas() {
    for c in [&PROPIAS, &DEL_SISTEMA] {
        cola(c).lista.clear();
    }
    GUARDADAS.with_borrow_mut(|g| g.pedidas.clear());
}

/// La que haya, aunque sea de otra medida, y pide la buena si falta.
pub fn de(ruta: PathBuf, fecha: i64) -> Option<Image> {
    let quien = quien(ruta.as_os_str())?;
    GUARDADAS.with_borrow_mut(|g| {
        if g.lado == 0 {
            return None;
        }
        g.reloj += 1;
        let (lado, reloj) = (g.lado, g.reloj);
        let mut img = None;
        if let Some(m) = g.mapa.get_mut(&ruta) {
            m.uso = reloj;
            img = m.img.clone();
            if m.fecha == fecha && (m.lado == lado || m.img.is_none()) {
                return img;
            }
        }
        if g.pedidas.insert(ruta.clone()) {
            let mut c = cola(quien);
            c.lista.push(Trabajo { ruta, fecha, lado });
            let max = if std::ptr::eq(quien, &PROPIAS) { 3 } else { 1 };
            if c.hilos < max {
                c.hilos += 1;
                std::thread::spawn(move || trabajar(quien));
            }
        }
        img
    })
}

fn trabajar(quien: &'static Mutex<Cola>) {
    #[cfg(windows)]
    let mut windows = None;
    loop {
        let t = {
            let mut c = cola(quien);
            match c.lista.pop() {
                Some(t) => t,
                None => {
                    c.hilos -= 1;
                    return;
                }
            }
        };
        #[cfg(windows)]
        let r = if std::ptr::eq(quien, &DEL_SISTEMA) { del_sistema(&mut windows, &t) } else { previa::miniatura(&t.ruta, t.lado).map(|p| (p, false)) };
        #[cfg(not(windows))]
        let r = previa::miniatura(&t.ruta, t.lado).map(|p| (p, false));
        if slint::invoke_from_event_loop(move || guardar(t, r)).is_err() {
            cola(quien).hilos -= 1;
            return;
        }
    }
}

/// `true` en el segundo si los colores ya vienen multiplicados por la transparencia.
fn guardar(t: Trabajo, r: Option<(Pixeles, bool)>) {
    let bytes = r.as_ref().map_or(64, |r| r.0.0.len());
    let img = r.map(|((px, w, h), mult)| if mult {
        Image::from_rgba8_premultiplied(SharedPixelBuffer::clone_from_slice(&px, w, h))
    } else {
        Image::from_rgba8(SharedPixelBuffer::clone_from_slice(&px, w, h))
    });
    let sirve = GUARDADAS.with_borrow_mut(|g| {
        g.pedidas.remove(&t.ruta);
        if g.lado == 0 {
            return false;
        }
        g.reloj += 1;
        let uso = g.reloj;
        if let Some(v) = g.mapa.insert(t.ruta.clone(), Mini { img, lado: t.lado, fecha: t.fecha, bytes, uso }) {
            g.ocupa -= v.bytes;
        }
        g.ocupa += bytes;
        if g.ocupa > g.tope {
            let mut v: Vec<(u64, PathBuf)> = g.mapa.iter().map(|(r, m)| (m.uso, r.clone())).collect();
            v.sort_unstable();
            for (_, r) in v {
                if g.ocupa <= g.tope / 4 * 3 {
                    break;
                }
                g.ocupa -= g.mapa.remove(&r).map_or(0, |m| m.bytes);
            }
        }
        true
    });
    if sirve {
        crate::repintar(&t.ruta);
    }
}

#[cfg(test)]
pub fn cuantas() -> (usize, usize) {
    GUARDADAS.with_borrow(|g| (g.mapa.values().filter(|m| m.img.is_some()).count(), g.ocupa))
}

/// Pide la miniatura al ayudante, que se queda abierto mientras haya trabajo.
#[cfg(windows)]
fn del_sistema(h: &mut Option<Ayudante>, t: &Trabajo) -> Option<(Pixeles, bool)> {
    use std::os::windows::ffi::OsStrExt;
    if std::fs::metadata(&t.ruta).is_ok_and(|m| crate::sistema::solo_en_la_nube(&m)) {
        return None;
    }
    if h.is_none() {
        *h = Ayudante::new();
    }
    let r = (|| {
        use std::io::{Read, Write};
        let a = h.as_mut()?;
        let n: Vec<u8> = t.ruta.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect();
        a.entra.write_all(&(n.len() as u32).to_le_bytes()).ok()?;
        a.entra.write_all(&t.lado.to_le_bytes()).ok()?;
        a.entra.write_all(&n).ok()?;
        a.entra.flush().ok()?;
        let mut b = [0u8; 8];
        a.sale.read_exact(&mut b).ok()?;
        let (w, h) = (u32::from_le_bytes([b[0], b[1], b[2], b[3]]), u32::from_le_bytes([b[4], b[5], b[6], b[7]]));
        let mut px = vec![0u8; (w.min(2048) * h.min(2048) * 4) as usize];
        a.sale.read_exact(&mut px).ok()?;
        Some((px, w, h))
    })();
    if r.is_none() {
        // El ayudante fallo con este archivo: el siguiente empieza con uno nuevo.
        *h = None;
    }
    r.filter(|r| r.1 > 0 && r.2 > 0).map(|r| (r, true))
}

#[cfg(windows)]
struct Ayudante {
    hijo: std::process::Child,
    entra: std::process::ChildStdin,
    sale: std::io::BufReader<std::process::ChildStdout>,
}

#[cfg(windows)]
impl Ayudante {
    fn new() -> Option<Self> {
        use std::process::{Command, Stdio};
        let mut hijo = Command::new(std::env::current_exe().ok()?).args(["--ayudante", "miniaturas"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let (entra, sale) = (hijo.stdin.take()?, std::io::BufReader::new(hijo.stdout.take()?));
        Some(Self { hijo, entra, sale })
    }
}

#[cfg(windows)]
impl Drop for Ayudante {
    fn drop(&mut self) {
        let _ = self.hijo.kill();
        let _ = self.hijo.wait();
    }
}
