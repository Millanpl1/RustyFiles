//! Versiones nuevas: se mira de vez en cuando si hay una publicada, y si la hay sale «Actualizar» arriba a la derecha.
//! Se baja solo cuando se pide, se comprueba que llego entera y se cambia por la que esta en marcha.
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::{Path, PathBuf};

/// Donde se publican las versiones: `dueno/repositorio` de GitHub. Al compilar se puede poner otro.
const REPO: &str = match option_env!("EXPLORADOR_REPO") { Some(r) => r, None => "Millanpl1/RustyFiles" };
/// Para las pruebas: otra direccion, y solo si es de este mismo equipo.
const PRUEBAS: Option<&str> = option_env!("EXPLORADOR_PRUEBAS");
/// Una version de mas de esto no es nuestra.
const TOPE: u64 = 60 << 20;

/// Lo que se publica junto al programa, en `version.txt`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Aviso {
    pub version: String,
    pub archivo: String,
    pub tam: u64,
    pub sha256: String,
    pub novedades: Vec<String>,
}

pub fn base() -> Option<String> {
    if let Some(p) = PRUEBAS.filter(|p| p.starts_with("http://127.0.0.1:")) { return Some(p.trim_end_matches('/').into()); }
    let r = REPO;
    let letra = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    let (a, b) = r.split_once('/')?;
    (!a.is_empty() && !b.is_empty() && a.chars().all(letra) && b.chars().all(letra)).then(|| format!("https://github.com/{r}/releases/latest/download"))
}

fn numeros(v: &str) -> Option<[u32; 3]> {
    let mut n = v.trim().split('.').map(|n| n.parse().ok());
    let r = [n.next()??, n.next()??, n.next()??];
    n.next().is_none().then_some(r)
}

pub fn mas_nueva(a: &str, que: &str) -> bool {
    matches!((numeros(a), numeros(que)), (Some(a), Some(b)) if a > b)
}

pub fn leer(t: &str) -> Option<Aviso> {
    let mut a = Aviso::default();
    for (k, v) in t.lines().filter_map(|l| l.trim().split_once('=')) {
        let v = v.trim();
        match k.trim() {
            "version" => a.version = v.into(),
            "archivo" => a.archivo = v.into(),
            "tam" => a.tam = v.parse().ok()?,
            "sha256" => a.sha256 = v.to_lowercase(),
            "nuevo" if a.novedades.len() < 8 => a.novedades.push(v.chars().take(90).collect()),
            _ => {}
        }
    }
    let nombre = |n: &str| n.ends_with(".exe") && n.len() < 60 && n.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (numeros(&a.version).is_some() && nombre(&a.archivo) && (1..=TOPE).contains(&a.tam) && a.sha256.len() == 64 && a.sha256.chars().all(|c| c.is_ascii_hexdigit())).then_some(a)
}

/// Huella SHA-256 de un archivo. `None` si no se pudo leer o se dejo a medias.
pub fn huella(r: &Path, vigente: &dyn Fn() -> bool, avance: &dyn Fn(u8)) -> Option<String> {
    use sha2::Digest;
    use std::io::Read;
    let mut f = std::fs::File::open(r).ok()?;
    let total = f.metadata().ok()?.len().max(1);
    let (mut h, mut b, mut n) = (sha2::Sha256::new(), vec![0u8; 256 * 1024], 0u64);
    loop {
        if !vigente() { return None; }
        match f.read(&mut b) {
            Ok(0) => break,
            Ok(k) => {
                h.update(&b[..k]);
                n += k as u64;
                avance((n as f64 / total as f64 * 100.0).min(99.0) as u8);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Si es justo el archivo que se anuncio.
pub fn entero(r: &Path, a: &Aviso) -> bool {
    std::fs::metadata(r).is_ok_and(|m| m.len() == a.tam) && huella(r, &|| true, &|_| {}).as_deref() == Some(a.sha256.as_str())
}

/// Pone `nueva` en el sitio de `destino`. Un programa abierto no se puede cambiar, pero si apartar.
pub fn cambiar(nueva: &Path, destino: &Path) -> std::io::Result<()> {
    let vieja = destino.with_extension("viejo");
    let _ = std::fs::remove_file(&vieja);
    std::fs::rename(destino, &vieja)?;
    std::fs::rename(nueva, destino).inspect_err(|_| { let _ = std::fs::rename(&vieja, destino); })
}

/// Aqui se baja: junto al programa, para que el cambio sea solo de nombre y no una copia a medias.
pub fn bajada(exe: &Path) -> PathBuf {
    exe.with_extension("bajada")
}

/// Pide `url` con las piezas de red de Windows y lo guarda en `a`. En el ayudante, para que la ventana no engorde.
#[cfg(windows)]
pub fn bajar(url: &str, a: &Path, tope: u64) -> i32 {
    pedir(url, a, tope).map_or(1, |_| 0)
}

#[cfg(windows)]
fn pedir(url: &str, a: &Path, tope: u64) -> Option<()> {
    use crate::ayudante::ancho;
    use std::ffi::{OsStr, c_void};
    use std::io::Write;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Networking::WinHttp::*;
    struct Asa(*mut c_void);
    impl Drop for Asa { fn drop(&mut self) { unsafe { WinHttpCloseHandle(self.0) }; } }
    let asa = |h: *mut c_void| (!h.is_null()).then_some(Asa(h));
    let w = |t: &str| ancho(OsStr::new(t));
    let segura = url.starts_with("https://");
    let (donde, camino) = url.split_once("://")?.1.split_once('/')?;
    let (equipo, puerto) = match donde.split_once(':') { Some((e, p)) => (e, p.parse().ok()?), None => (donde, if segura { 443u16 } else { 80 }) };
    if !segura && equipo != "127.0.0.1" { return None; }
    unsafe {
        let s = asa(WinHttpOpen(w(concat!("Explorador/", env!("CARGO_PKG_VERSION"))).as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
        WinHttpSetTimeouts(s.0, 8000, 8000, 15000, 15000);
        let c = asa(WinHttpConnect(s.0, w(equipo).as_ptr(), puerto, 0))?;
        let p = asa(WinHttpOpenRequest(c.0, null(), w(&format!("/{camino}")).as_ptr(), null(), null(), null(), if segura { WINHTTP_FLAG_SECURE } else { 0 }))?;
        // GitHub manda a otra direccion suya; de una segura a una que no lo es, Windows se niega.
        if WinHttpSendRequest(p.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(p.0, null_mut()) == 0 { return None; }
        let (mut estado, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(p.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), (&raw mut estado).cast(), &mut n, null_mut());
        if estado != 200 { return None; }
        let mut f = std::fs::File::create(a).ok()?;
        let (mut b, mut hecho) = (vec![0u8; 64 * 1024], 0u64);
        loop {
            let mut k = 0u32;
            if WinHttpReadData(p.0, b.as_mut_ptr().cast(), b.len() as u32, &mut k) == 0 { return None; }
            if k == 0 { break; }
            hecho += k as u64;
            if hecho > tope { return None; }
            f.write_all(&b[..k as usize]).ok()?;
        }
        f.sync_all().ok()
    }
}

/// Lo que hay publicado, si es mas nuevo que esto. Tarda: en otro hilo.
#[cfg(windows)]
pub fn mirar() -> Option<Aviso> {
    let r = std::env::temp_dir().join(format!("explorador-version-{}.txt", std::process::id()));
    let bien = crate::ayudante::esperar("bajar", &[format!("{}/version.txt", base()?).as_ref(), r.as_os_str(), "65536".as_ref()]) == Some(0);
    let t = std::fs::read_to_string(&r).ok();
    let _ = std::fs::remove_file(&r);
    leer(&t.filter(|_| bien)?).filter(|a| mas_nueva(&a.version, env!("CARGO_PKG_VERSION")))
}

/// Baja la version nueva y la deja lista. `avance` recibe de 0 a 100.
#[cfg(windows)]
pub fn traer(a: &Aviso, avance: impl Fn(u8)) -> Result<PathBuf, &'static str> {
    let exe = std::env::current_exe().map_err(|_| "no sé dónde está la app")?;
    let r = bajada(&exe);
    if entero(&r, a) { return Ok(r); }
    if std::fs::File::create(&r).is_err() { return Err("no me deja escribir en la carpeta de la app"); }
    // De la version anunciada y no de «la ultima»: si justo entonces sale otra, no se mezclan.
    let url = base().ok_or("no hay dirección")?.replace("/latest/download", &format!("/download/v{}", a.version));
    let mut h = crate::ayudante::lanzar("bajar", &[format!("{url}/{}", a.archivo).as_ref(), r.as_os_str(), a.tam.to_string().as_ref()]).ok_or("no pude empezar")?;
    let fin = loop {
        match h.try_wait() {
            Ok(Some(e)) => break e.success(),
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(120)),
            Err(_) => break false,
        }
        avance((std::fs::metadata(&r).map_or(0, |m| m.len()) * 100 / a.tam).min(99) as u8);
    };
    if fin && entero(&r, a) { return Ok(r); }
    let _ = std::fs::remove_file(&r);
    Err(if fin { "llegó dañada; prueba otra vez" } else { "no hay conexión, o se cortó" })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn avisos() {
        let h = "a".repeat(64);
        let t = format!("version=0.4.1\r\narchivo=Explorador.exe\r\ntam=5000000\r\nsha256={}\r\nnuevo=Más rápido\r\nnuevo=x=y\r\nraro\r\n", h.to_uppercase());
        let a = leer(&t).unwrap();
        assert_eq!((a.version.as_str(), a.tam, a.sha256.as_str(), a.novedades.as_slice()), ("0.4.1", 5_000_000, h.as_str(), ["Más rápido".to_string(), "x=y".into()].as_slice()));
        for (de, por) in [("0.4.1", "0.4"), ("0.4.1", "../../x"), ("Explorador.exe", "..\\x.exe"), ("Explorador.exe", "x.bat"), ("5000000", "0"), ("5000000", "99999999999"), ("5000000", "x"), ("sha256=A", "sha256=Z"), ("sha256=A", "sha256=")] {
            assert_eq!(leer(&t.replacen(de, por, 1)), None, "{por}");
        }
        assert_eq!(leer("<html>404</html>"), None);
        assert!(mas_nueva("0.10.0", "0.9.9") && mas_nueva("1.0.0", "0.99.99") && !mas_nueva("0.4.0", "0.4.0") && !mas_nueva("0.3.9", "0.4.0") && !mas_nueva("", "0.4.0") && !mas_nueva("9.9.9.9", "0.4.0"));
        if PRUEBAS.is_none() { assert_eq!(base().unwrap(), format!("https://github.com/{REPO}/releases/latest/download")); }
    }

    #[test]
    fn se_cambia_entero_o_nada() {
        let t = std::env::temp_dir().join(format!("explorador-actualizar-{}", std::process::id()));
        std::fs::create_dir_all(&t).unwrap();
        let (exe, nueva) = (t.join("Explorador.exe"), t.join("Explorador.bajada"));
        assert_eq!(bajada(&exe), nueva);
        std::fs::write(&exe, "vieja").unwrap();
        std::fs::write(&nueva, "abc").unwrap();
        let mut a = Aviso { tam: 3, sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(), ..Default::default() };
        assert!(entero(&nueva, &a));
        a.tam = 4;
        assert!(!entero(&nueva, &a) && !entero(&t.join("no"), &a));
        a.tam = 3;
        a.sha256.replace_range(0..1, "c");
        assert!(!entero(&nueva, &a));
        cambiar(&nueva, &exe).unwrap();
        assert_eq!((std::fs::read_to_string(&exe).unwrap(), std::fs::read_to_string(t.join("Explorador.viejo")).unwrap()), ("abc".into(), "vieja".into()));
        // Sin la nueva, todo se queda como estaba.
        assert!(cambiar(&nueva, &exe).is_err());
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "abc");
        std::fs::remove_dir_all(t).unwrap();
    }
}
