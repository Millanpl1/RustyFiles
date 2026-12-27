//! Lo unico que cambia algo en el disco: copiar, mover, renombrar, crear y mandar a la papelera.
//! En Windows lo hace el propio Windows, con sus ventanas de avance y de «ya existe» (ver ayudante.rs).

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Que {
    Copiar,
    Mover,
    Borrar,
    /// Sin pasar por la papelera.
    BorrarYa,
}

#[derive(PartialEq, Debug)]
pub enum Fin {
    Bien,
    #[cfg_attr(not(windows), allow(dead_code))]
    Cancelado,
    Mal(String),
}

pub fn existe(r: &Path) -> bool {
    std::fs::symlink_metadata(r).is_ok()
}

/// "foto.png" -> ("foto", ".png"). Una carpeta no tiene extension.
fn partir(nombre: &OsStr, dir: bool) -> (String, String) {
    let t = nombre.to_string_lossy();
    match t.rfind('.') {
        Some(i) if i > 0 && !dir => (t[..i].into(), t[i..].into()),
        _ => (t.into(), String::new()),
    }
}

/// Un nombre que no este usado en `carpeta`: "x - copia.txt", "x - copia (2).txt"...
pub fn libre(carpeta: &Path, nombre: &OsStr, dir: bool, sufijo: &str) -> PathBuf {
    let (base, ext) = partir(nombre, dir);
    (1u32..).map(|i| match i {
        1 => carpeta.join(format!("{base}{sufijo}{ext}")),
        i => carpeta.join(format!("{base}{sufijo} ({i}){ext}")),
    }).find(|r| !existe(r)).unwrap_or_else(|| carpeta.join(nombre))
}

/// Las reglas de Windows, que son las mas estrictas: lo que vale ahi vale en todas partes.
pub fn valido(nombre: &str) -> Result<(), &'static str> {
    if nombre.trim().is_empty() || nombre.chars().all(|c| c == '.') {
        return Err("Escribe un nombre");
    }
    if nombre.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) || nombre.chars().any(char::is_control) {
        return Err("Un nombre no puede llevar \\ / : * ? \" < > |");
    }
    if nombre.ends_with(['.', ' ']) {
        return Err("Un nombre no puede terminar en punto ni en espacio");
    }
    if nombre.encode_utf16().count() > 240 {
        return Err("Ese nombre es demasiado largo");
    }
    let base = nombre.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let numerado = |p: &str| base.strip_prefix(p).is_some_and(|n| n.len() == 1 && n != "0" && n.as_bytes()[0].is_ascii_digit());
    if matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numerado("COM") || numerado("LPT") {
        return Err("Windows se reserva ese nombre");
    }
    Ok(())
}

/// Las pruebas aprietan teclas al azar: que nunca toquen nada fuera de su carpeta temporal.
#[cfg(test)]
pub fn en_la_jaula(r: &Path) -> bool {
    r.starts_with(std::env::temp_dir()) && r.to_string_lossy().contains("explorador-") && !r.to_string_lossy().contains("..")
}

/// Nunca pisa otro archivo.
pub fn renombrar(de: &Path, a: &Path) -> io::Result<()> {
    #[cfg(test)]
    if !en_la_jaula(de) || !en_la_jaula(a) { return Err(io::ErrorKind::PermissionDenied.into()); }
    crate::sistema::mover_sin_pisar(de, a)
}

pub fn nueva_carpeta(donde: &Path) -> io::Result<PathBuf> {
    #[cfg(test)]
    if !en_la_jaula(donde) { return Err(io::ErrorKind::PermissionDenied.into()); }
    let r = libre(donde, OsStr::new("Nueva carpeta"), true, "");
    std::fs::create_dir(&r).map(|_| r)
}

pub fn nuevo_archivo(donde: &Path) -> io::Result<PathBuf> {
    #[cfg(test)]
    if !en_la_jaula(donde) { return Err(io::ErrorKind::PermissionDenied.into()); }
    let r = libre(donde, OsStr::new("Nuevo archivo.txt"), false, "");
    std::fs::OpenOptions::new().write(true).create_new(true).open(&r).map(|_| r)
}

/// `true` si `dentro` es `fuera` o esta en alguna de sus subcarpetas.
pub fn contiene(fuera: &Path, dentro: &Path) -> bool {
    let igual = |p: &Path| if cfg!(windows) { PathBuf::from(p.to_string_lossy().to_lowercase()) } else { p.to_path_buf() };
    igual(dentro).starts_with(igual(fuera))
}

/// Como en Windows: arrastrar dentro del mismo disco mueve, y a otro disco copia.
pub fn misma_unidad(a: &Path, b: &Path) -> bool {
    let u = |p: &Path| p.components().next().map(|c| c.as_os_str().to_string_lossy().to_lowercase());
    u(a) == u(b)
}

/// Tarda: siempre desde otro hilo. Para borrar, el segundo de cada par no se usa.
pub fn hacer(que: Que, pares: &[(PathBuf, PathBuf)]) -> Fin {
    if pares.is_empty() {
        return Fin::Bien;
    }
    if matches!(que, Que::Copiar | Que::Mover) {
        if let Some((de, _)) = pares.iter().find(|(de, a)| a.parent().is_some_and(|d| contiene(de, d))) {
            return Fin::Mal(format!("«{}» no se puede poner dentro de sí misma", crate::nombre_de(de)));
        }
    }
    #[cfg(test)]
    if !pares.iter().all(|(de, a)| en_la_jaula(de) && (a.as_os_str().is_empty() || en_la_jaula(a))) {
        return Fin::Mal("fuera de la jaula".into());
    }
    imp::hacer(que, pares)
}

#[cfg(not(windows))]
pub use imp::papelera;

#[cfg(windows)]
mod imp {
    use super::{Fin, Que};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;

    pub fn hacer(que: Que, pares: &[(PathBuf, PathBuf)]) -> Fin {
        let con_destino = matches!(que, Que::Copiar | Que::Mover);
        // El limite de siempre de Windows para estas operaciones.
        let largo = |p: &PathBuf| p.as_os_str().encode_wide().count() >= 259;
        if pares.iter().any(|(de, a)| largo(de) || con_destino && largo(a)) {
            return Fin::Mal("La ruta es demasiado larga para Windows".into());
        }
        let mut args: Vec<&OsStr> = pares.iter().map(|p| p.0.as_os_str()).collect();
        if con_destino {
            args.extend(pares.iter().map(|p| p.1.as_os_str()));
        }
        let orden = match que { Que::Copiar => "copiar", Que::Mover => "mover", Que::Borrar => "borrar", Que::BorrarYa => "borrar-ya" };
        match crate::ayudante::esperar(orden, &args) {
            Some(0) => Fin::Bien,
            Some(2) => Fin::Cancelado,
            _ => Fin::Mal("Windows no pudo terminarlo".into()),
        }
    }
}

/// Para probar en Linux. Aqui un choque de nombres se resuelve poniendo un numero.
#[cfg(not(windows))]
mod imp {
    use super::{Fin, Que, existe, libre};
    use std::io;
    use std::path::{Path, PathBuf};

    fn copiar(de: &Path, a: &Path) -> io::Result<()> {
        let m = std::fs::symlink_metadata(de)?;
        if m.file_type().is_symlink() {
            return std::os::unix::fs::symlink(std::fs::read_link(de)?, a);
        }
        if !m.is_dir() {
            return std::fs::copy(de, a).map(|_| ());
        }
        std::fs::create_dir(a)?;
        std::fs::read_dir(de)?.try_for_each(|e| { let e = e?; copiar(&e.path(), &a.join(e.file_name())) })
    }

    fn quitar(r: &Path) -> io::Result<()> {
        if std::fs::symlink_metadata(r)?.is_dir() { std::fs::remove_dir_all(r) } else { std::fs::remove_file(r) }
    }

    fn mover(de: &Path, a: &Path) -> io::Result<()> {
        match std::fs::rename(de, a) {
            Err(e) if e.kind() == io::ErrorKind::CrossesDevices => copiar(de, a).and_then(|_| quitar(de)),
            r => r,
        }
    }

    pub fn papelera() -> PathBuf {
        #[cfg(test)]
        return std::env::temp_dir().join(format!("explorador-papelera-{}", std::process::id()));
        #[cfg(not(test))]
        crate::sistema::inicio().join(".local/share/Trash/files")
    }

    pub fn hacer(que: Que, pares: &[(PathBuf, PathBuf)]) -> Fin {
        let uno = |de: &Path, a: &Path| -> io::Result<()> {
            let sin_choque = |a: &Path| if existe(a) { libre(a.parent().unwrap_or(a), a.file_name().unwrap_or_default(), de.is_dir(), "") } else { a.to_path_buf() };
            match que {
                Que::Copiar => copiar(de, &sin_choque(a)),
                Que::Mover => mover(de, &sin_choque(a)),
                Que::Borrar => {
                    std::fs::create_dir_all(papelera())?;
                    mover(de, &sin_choque(&papelera().join(de.file_name().unwrap_or_default())))
                }
                Que::BorrarYa => quitar(de),
            }
        };
        match pares.iter().try_for_each(|(de, a)| uno(de, a)) {
            Ok(()) => Fin::Bien,
            Err(e) => Fin::Mal(crate::explicar_cambio(&e)),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn nombres_validos() {
        for n in ["a", "foto (1).png", ".gitignore", "ñandú 🦤", "COM10", "comida", "nulo.txt", "COM0"] {
            assert_eq!(valido(n), Ok(()), "{n}");
        }
        for n in ["", " ", "..", "a/b", "a\\b", "a:b", "x?", "fin.", "fin ", "con", "NUL.txt", "lpt1", "Com9.log", "a\nb", &"x".repeat(241)] {
            assert!(valido(n).is_err(), "{n}");
        }
    }

    #[test]
    fn dentro_de_si_misma() {
        let c = |a: &str, b: &str| contiene(Path::new(a), Path::new(b));
        assert!(c("/a", "/a") && c("/a", "/a/b/c") && !c("/a", "/ab") && !c("/a/b", "/a"));
        assert!(matches!(hacer(Que::Mover, &[("/a".into(), "/a/b/a".into())]), Fin::Mal(_)));
        assert!(matches!(hacer(Que::Copiar, &[("/a".into(), "/a/a".into())]), Fin::Mal(_)));
    }

    #[test]
    fn nombres_libres() {
        let d = std::env::temp_dir().join(format!("explorador-libre-{}", std::process::id()));
        std::fs::create_dir_all(d.join("x.d")).unwrap();
        let l = |n: &str, dir, s| libre(&d, OsStr::new(n), dir, s).file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(l("a.txt", false, " - copia"), "a - copia.txt");
        std::fs::write(d.join("a - copia.txt"), "").unwrap();
        assert_eq!(l("a.txt", false, " - copia"), "a - copia (2).txt");
        assert_eq!(l("x.d", true, ""), "x.d (2)");
        assert_eq!(l(".oculto", false, ""), ".oculto");
        std::fs::remove_dir_all(d).unwrap();
    }
}
