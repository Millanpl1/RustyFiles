//! Recorrer subcarpetas: cuanto ocupa cada una y buscar por nombre. Solo lee.

use crate::carpeta::{Entrada, Filtro};
use std::collections::VecDeque;
use std::hash::Hasher;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

/// Bytes de todo lo que hay dentro. Los accesos a otras carpetas no se siguen, para no contar dos veces.
fn peso(raiz: &Path, vigente: &(impl Fn() -> bool + Sync)) -> u64 {
    let (mut pila, mut suma) = (vec![raiz.to_path_buf()], 0u64);
    while let Some(d) = pila.pop() {
        if !vigente() {
            break;
        }
        let Ok(dentro) = std::fs::read_dir(&d) else { continue };
        for e in dentro.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                pila.push(e.path());
            } else if !m.file_type().is_symlink() && !crate::sistema::solo_en_la_nube(&m) {
                suma = suma.saturating_add(m.len());
            }
        }
    }
    suma
}

/// Mide varias carpetas a la vez y va contando lo que termina, en tandas.
pub fn medir(carpetas: Vec<(u32, PathBuf)>, vigente: impl Fn() -> bool + Sync, mut contar: impl FnMut(Vec<(u32, u64)>)) {
    let hilos = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 4).min(carpetas.len());
    let (tx, rx) = mpsc::channel();
    let sigue = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..hilos {
            let (tx, sigue, carpetas, vigente) = (tx.clone(), &sigue, &carpetas, &vigente);
            s.spawn(move || {
                while let Some((i, r)) = carpetas.get(sigue.fetch_add(1, Relaxed)) {
                    let n = peso(r, vigente);
                    if !vigente() || tx.send((*i, n)).is_err() {
                        return;
                    }
                }
            });
        }
        drop(tx);
        por_tandas(rx, &mut contar);
    });
}

/// Junta lo que llega para no molestar a la ventana mas de ocho veces por segundo.
fn por_tandas<T>(rx: mpsc::Receiver<T>, contar: &mut impl FnMut(Vec<T>)) {
    let (mut v, mut t) = (vec![], Instant::now());
    const PAUSA: Duration = Duration::from_millis(120);
    loop {
        match rx.recv_timeout(PAUSA) {
            Ok(x) => v.push(x),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if !v.is_empty() && t.elapsed() >= PAUSA {
            contar(std::mem::take(&mut v));
            t = Instant::now();
        }
    }
    if !v.is_empty() {
        contar(v);
    }
}

pub const MAX_HALLADOS: usize = 5000;

/// Busca hacia dentro, primero lo mas cercano. Devuelve si se corto por haber demasiados.
pub fn buscar(raiz: &Path, filtro: &Filtro, ocultos: bool, vigente: impl Fn() -> bool, mut contar: impl FnMut(Vec<Entrada>)) -> bool {
    let mut cola = VecDeque::from([PathBuf::new()]);
    let (mut v, mut t, mut n) = (vec![], Instant::now(), 0);
    while let Some(d) = cola.pop_front() {
        if !vigente() {
            return false;
        }
        let Ok(dentro) = std::fs::read_dir(raiz.join(&d)) else { continue };
        for e in dentro.flatten() {
            let Ok(m) = e.metadata() else { continue };
            let nombre = e.file_name();
            let dir = m.is_dir();
            let relativa = d.join(&nombre);
            let x = Entrada::new(relativa.clone().into_os_string().into_boxed_os_str(), &e.path(), m.clone());
            if filtro.deja(&x) {
                if (ocultos || !x.oculto) && (filtro.dentro.is_empty() || !crate::sistema::solo_en_la_nube(&m) && contiene(&e.path(), x.tam.get(), &filtro.dentro, &vigente)) {
                    v.push(x);
                    n += 1;
                }
                if n >= MAX_HALLADOS {
                    contar(v);
                    return true;
                }
            }
            if dir && (ocultos || !crate::sistema::es_oculto(&nombre, &m)) {
                cola.push_back(relativa);
            }
        }
        if !v.is_empty() && t.elapsed() >= Duration::from_millis(150) {
            contar(std::mem::take(&mut v));
            t = Instant::now();
        }
    }
    contar(v);
    false
}

// ---------- Lo mas grande y lo repetido ----------

fn hilos() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 4)
}

/// Pasa por todos los archivos de dentro con varios hilos. `cada` recibe la ruta desde `raiz`.
/// Mientras tanto, llama a `pausa` cada poco en este hilo.
fn recorrer(raiz: &Path, vigente: &(impl Fn() -> bool + Sync), entra: &(impl Fn(&Path, &std::fs::DirEntry, &std::fs::Metadata) -> bool + Sync),
    cada: &(impl Fn(PathBuf, &std::fs::DirEntry, std::fs::Metadata) + Sync), mut pausa: impl FnMut()) {
    // Carpetas por mirar, y cuantos hilos estan mirando una: si no queda ninguna y nadie mira, se acabo.
    let cola = Mutex::new((vec![PathBuf::new()], 0usize));
    let avisa = Condvar::new();
    let (tx, rx) = mpsc::channel::<()>();
    std::thread::scope(|s| {
        for _ in 0..hilos() {
            let (tx, cola, avisa) = (tx.clone(), &cola, &avisa);
            s.spawn(move || {
                let _tx = tx;
                let mut nuevas = vec![];
                loop {
                    let d = {
                        let mut c = cola.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if !vigente() { c.0.clear(); }
                            if let Some(d) = c.0.pop() { c.1 += 1; break d; }
                            if c.1 == 0 { avisa.notify_all(); return; }
                            c = avisa.wait(c).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    for e in std::fs::read_dir(raiz.join(&d)).into_iter().flatten().flatten() {
                        let Ok(m) = e.metadata() else { continue };
                        let r = d.join(e.file_name());
                        if m.is_dir() {
                            if entra(&raiz.join(&r), &e, &m) { nuevas.push(r); }
                        } else if m.is_file() && !crate::sistema::solo_en_la_nube(&m) {
                            cada(r, &e, m);
                        }
                    }
                    let mut c = cola.lock().unwrap_or_else(|e| e.into_inner());
                    c.0.append(&mut nuevas);
                    c.1 -= 1;
                    avisa.notify_all();
                }
            });
        }
        drop(tx);
        while let Err(mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(Duration::from_millis(300)) { pausa(); }
    });
}

/// Si el archivo tiene ese texto (ya en minusculas y sin tildes). Vale para texto normal y para documentos de Office.
fn contiene(r: &Path, tam: u64, aguja: &str, vigente: &impl Fn() -> bool) -> bool {
    use std::io::{BufRead, Read};
    const TOPE: u64 = 64 << 20;
    if tam == 0 || tam > TOPE { return false; }
    let Ok(mut f) = std::fs::File::open(r) else { return false };
    let ext = crate::carpeta::extension(r.as_os_str());
    if matches!(ext.as_str(), "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp") {
        return crate::zips::texto_de_office(f, |t| crate::carpeta::aplanar(t).contains(aguja));
    }
    let mut cabeza = [0u8; 4096];
    let n = f.read(&mut cabeza).unwrap_or(0);
    let cabeza = &cabeza[..n];
    if cabeza.starts_with(&[0xFF, 0xFE]) {
        // El Bloc de notas antiguo guarda asi: dos bytes por letra.
        let mut b = cabeza[2..].to_vec();
        if f.take(TOPE).read_to_end(&mut b).is_err() { return false; }
        let t: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return crate::carpeta::aplanar(&String::from_utf16_lossy(&t)).contains(aguja);
    }
    // Una foto o un programa: no es texto.
    if cabeza.contains(&0) { return false; }
    let mut l = std::io::BufReader::new(cabeza.chain(f));
    let mut linea = vec![];
    for i in 0.. {
        if i % 4096 == 4095 && !vigente() { return false; }
        linea.clear();
        // Una linea enorme se mira a trozos.
        match l.by_ref().take(1 << 20).read_until(b'\n', &mut linea) { Ok(0) | Err(_) => return false, Ok(_) => {} }
        if crate::carpeta::aplanar(&String::from_utf8_lossy(&linea)).contains(aguja) { return true; }
    }
    false
}

pub const GRANDES: usize = 200;

/// Los archivos que mas ocupan de todo lo de dentro. `contar` recibe los de hasta ahora y cuantos se han visto.
pub fn grandes(raiz: &Path, vigente: impl Fn() -> bool + Sync, contar: impl FnMut(Vec<Entrada>, usize)) {
    mejores(raiz, vigente, |_, _, _| true, |m| m.len(), |e| e.tam.get(), contar);
}

/// Los ultimos que cambiaron, sin lo oculto ni lo que fabrican los programas.
pub fn recientes(raiz: &Path, vigente: impl Fn() -> bool + Sync, contar: impl FnMut(Vec<Entrada>, usize)) {
    let propio = |n: &std::ffi::OsStr, m: &std::fs::Metadata| !crate::sistema::es_oculto(n, m) && !n.as_encoded_bytes().starts_with(b".");
    let fecha = |m: &std::fs::Metadata| m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    mejores(raiz, vigente, |_, e, m| { let n = e.file_name(); propio(&n, m) && n != "node_modules" }, |m| if propio(std::ffi::OsStr::new(""), m) { fecha(m) } else { 0 }, |e| e.fecha.max(0) as u64, contar);
}

fn mejores(raiz: &Path, vigente: impl Fn() -> bool + Sync, entra: impl Fn(&Path, &std::fs::DirEntry, &std::fs::Metadata) -> bool + Sync,
    valor: impl Fn(&std::fs::Metadata) -> u64 + Sync, clave: impl Fn(&Entrada) -> u64 + Sync, mut contar: impl FnMut(Vec<Entrada>, usize)) {
    let mejores = Mutex::new(Vec::<Entrada>::new());
    // Desde que tamano entra en la lista.
    let (minimo, vistos) = (AtomicU64::new(0), AtomicUsize::new(0));
    let recortar = |v: &mut Vec<Entrada>| {
        v.sort_unstable_by_key(|e| std::cmp::Reverse(clave(e)));
        if v.len() > GRANDES {
            v.truncate(GRANDES);
            minimo.store(clave(&v[GRANDES - 1]), Relaxed);
        }
    };
    let foto = || {
        let mut v = mejores.lock().unwrap_or_else(|e| e.into_inner());
        recortar(&mut v);
        (v.clone(), vistos.load(Relaxed))
    };
    recorrer(raiz, &vigente, &entra, &|r, e, m| {
        vistos.fetch_add(1, Relaxed);
        let n = valor(&m);
        if n == 0 || n <= minimo.load(Relaxed) { return; }
        let x = Entrada::new(r.into_os_string().into_boxed_os_str(), &e.path(), m);
        let mut v = mejores.lock().unwrap_or_else(|e| e.into_inner());
        v.push(x);
        if v.len() >= GRANDES * 4 { recortar(&mut v); }
    }, || { let (v, n) = foto(); contar(v, n); });
    if vigente() { let (v, n) = foto(); contar(v, n); }
}

/// Menos de esto no se mira: son miles, y juntos casi no ocupan.
pub const REPETIDO_MINIMO: u64 = 1024 * 1024;

pub enum Paso {
    Mirando(usize),
    /// Cuantos se han comparado, de cuantos, y los repetidos de hasta ahora.
    Comparando(usize, usize, Vec<Entrada>),
}

/// Huella de 128 bits. `solo_puntas`: el principio y el final, para descartar rapido.
fn huella(r: &Path, tam: u64, solo_puntas: bool, b: &mut [u8], vigente: &impl Fn() -> bool) -> Option<(u64, u64)> {
    let mut f = std::fs::File::open(r).ok()?;
    let mut h = (std::hash::DefaultHasher::new(), std::hash::DefaultHasher::new());
    h.1.write_u8(0xA5);
    let (mut leidos, corte) = (0u64, b.len() as u64);
    if solo_puntas && tam > corte * 2 {
        f.read_exact(b).ok()?;
        h.0.write(b);
        f.seek(SeekFrom::End(-(corte as i64))).ok()?;
        f.read_exact(b).ok()?;
        h.0.write(b);
        return Some((h.0.finish(), 0));
    }
    loop {
        if !vigente() { return None; }
        let n = f.read(b).ok()?;
        if n == 0 { break; }
        leidos += n as u64;
        h.0.write(&b[..n]);
        h.1.write(&b[..n]);
    }
    // Si cambio mientras se leia, no se puede decir nada de el.
    (leidos == tam).then(|| (h.0.finish(), h.1.finish()))
}

/// Archivos con exactamente lo mismo dentro, en grupos: primero el que mas sobra. En cada grupo, el mas antiguo va delante.
/// No entra en lo oculto ni en lo de Windows y los programas: ahi lo repetido suele hacer falta.
pub fn repetidos(raiz: &Path, vigente: impl Fn() -> bool + Sync, mut contar: impl FnMut(Paso)) {
    let (todos, vistos) = (Mutex::new(Vec::<Entrada>::new()), AtomicUsize::new(0));
    let ajenas = crate::sistema::carpetas_del_sistema();
    recorrer(raiz, &vigente, &|r, e, m| !crate::sistema::es_oculto(&e.file_name(), m) && !ajenas.iter().any(|a| crate::archivos::contiene(a, r)), &|r, e, m| {
        vistos.fetch_add(1, Relaxed);
        if m.len() < REPETIDO_MINIMO || crate::sistema::es_oculto(&e.file_name(), &m) { return; }
        let x = Entrada::new(r.into_os_string().into_boxed_os_str(), &e.path(), m);
        todos.lock().unwrap_or_else(|e| e.into_inner()).push(x);
    }, || contar(Paso::Mirando(vistos.load(Relaxed))));
    let mut v = todos.into_inner().unwrap_or_else(|e| e.into_inner());
    v.sort_unstable_by(|a, b| b.tam.get().cmp(&a.tam.get()).then(a.fecha.cmp(&b.fecha)).then_with(|| a.nombre.len().cmp(&b.nombre.len())).then_with(|| a.nombre.cmp(&b.nombre)));
    let grupos: Vec<&[Entrada]> = v.chunk_by(|a, b| a.tam.get() == b.tam.get()).filter(|g| g.len() > 1).collect();
    let total: usize = grupos.iter().map(|g| g.len()).sum();
    let (mut b, mut hechos, mut t) = (vec![0u8; 256 * 1024], 0, Instant::now());
    let mut iguales: Vec<Vec<Entrada>> = vec![];
    // Separa un grupo por huella, sin cambiar el orden.
    let separar = |g: Vec<Entrada>, puntas: bool, b: &mut [u8]| {
        let mut s: Vec<((u64, u64), Vec<Entrada>)> = vec![];
        for e in g {
            let Some(h) = huella(&raiz.join(&*e.nombre), e.tam.get(), puntas, b, &vigente) else { continue };
            match s.iter_mut().find(|x| x.0 == h) { Some(x) => x.1.push(e), None => s.push((h, vec![e])) }
        }
        s.into_iter().map(|x| x.1).filter(|g| g.len() > 1).collect::<Vec<_>>()
    };
    let lista = |iguales: &mut Vec<Vec<Entrada>>| {
        iguales.sort_by_key(|g| std::cmp::Reverse(g[0].tam.get() * (g.len() as u64 - 1)));
        iguales.iter().enumerate().flat_map(|(i, g)| g.iter().cloned().map(move |e| Entrada { grupo: i as u32 + 1, ..e })).collect::<Vec<_>>()
    };
    for g in grupos {
        for c in separar(g.to_vec(), true, &mut b) { iguales.extend(separar(c, false, &mut b)); }
        if !vigente() { return; }
        hechos += g.len();
        if t.elapsed() > Duration::from_millis(400) {
            contar(Paso::Comparando(hechos, total, lista(&mut iguales)));
            t = Instant::now();
        }
    }
    if vigente() { contar(Paso::Comparando(total, total, lista(&mut iguales))); }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn grandes_y_repetidos() {
        let t = std::env::temp_dir().join(format!("explorador-medir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let pon = |r: &str, b: Vec<u8>, dia: u64| {
            let r = t.join(r);
            std::fs::create_dir_all(r.parent().unwrap()).unwrap();
            std::fs::write(&r, b).unwrap();
            std::fs::File::options().write(true).open(&r).unwrap().set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + dia * 86_400)).unwrap();
        };
        let mb = |n: usize, s: u8| (0..n * 1024 * 1024).map(|i| (i / 911) as u8 ^ s).collect::<Vec<u8>>();
        for i in 0..260 { pon(&format!("muchos/{}/m{i}", i % 7), vec![1; 100 + i], 0); }
        pon("a/video.mp4", mb(3, 1), 5);
        pon("b/c/copia de video.mp4", mb(3, 1), 9);
        pon("primero.mp4", mb(3, 1), 2);
        // Igual de grande y con las puntas iguales, pero distinto por dentro.
        let mut casi = mb(3, 1);
        casi[1_500_000] ^= 1;
        pon("casi.mp4", casi, 1);
        pon("x/uno.zip", mb(5, 2), 3);
        pon("y/dos.zip", mb(5, 2), 3);
        pon(".oculta/uno.zip", mb(5, 2), 1);
        // En Windows lo oculto lo dice una marca y no el punto.
        #[cfg(windows)]
        unsafe { windows_sys::Win32::Storage::FileSystem::SetFileAttributesW(crate::ayudante::ancho(t.join(".oculta").as_os_str()).as_ptr(), 2) };
        pon("chico1", vec![3; 5000], 1);
        pon("chico2", vec![3; 5000], 1);

        let mut r = vec![];
        let mut vistos = 0;
        grandes(&t, || true, |v, n| (r, vistos) = (v, n));
        assert_eq!((r.len(), vistos), (GRANDES, 269));
        assert!(r.windows(2).all(|p| p[0].tam.get() >= p[1].tam.get()));
        assert_eq!(r[0].tam.get(), 5 * 1024 * 1024);
        assert_eq!(r[7].tam.get(), 5000);
        assert_eq!(r[GRANDES - 1].tam.get(), 100 + 259 - (GRANDES as u64 - 1 - 9));

        let mut r = vec![];
        repetidos(&t, || true, |p| if let Paso::Comparando(_, _, v) = p { r = v });
        let r: Vec<(u32, String)> = r.iter().map(|e| (e.grupo, e.nombre.to_string_lossy().replace('\\', "/"))).collect();
        let e = |g: u32, n: &str| (g, n.to_string());
        assert_eq!(r, [e(1, "primero.mp4"), e(1, "a/video.mp4"), e(1, "b/c/copia de video.mp4"), e(2, "x/uno.zip"), e(2, "y/dos.zip")]);

        // Si se pide parar, para y no cuenta nada mas.
        let mut n = 0;
        repetidos(&t, || false, |_| n += 1);
        grandes(&t, || false, |_, _| n += 1);
        assert_eq!(n, 0);
        std::fs::remove_dir_all(&t).unwrap();
    }
}
