//! La papelera de Windows, leida directamente: que hay, de donde era cada cosa, devolverla a su sitio o borrarla del todo.
//! Cada cosa borrada son dos: `$Rxxxx.ext`, que es el archivo, y `$Ixxxx.ext`, que dice de donde era y cuando se borro.
#![cfg_attr(not(windows), allow(dead_code))]

use crate::carpeta::Entrada;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// La pagina de la papelera. No es una carpeta: junta las de todos los discos.
pub const PAPELERA: &str = "Papelera";

pub fn es(r: &Path) -> bool {
    r.as_os_str() == PAPELERA
}

struct Ficha {
    /// En pasos de 100 ns desde 1601, como los da Windows.
    cuando: u64,
    tam: u64,
    /// Donde estaba.
    de: PathBuf,
}

impl Ficha {
    fn leer(b: &[u8]) -> Option<Self> {
        let n = |i: usize| Some(u64::from_le_bytes(b.get(i..i + 8)?.try_into().ok()?));
        let (version, tam, cuando) = (n(0)?, n(8)?, n(16)?);
        let texto = match version {
            // Windows 7 y 8: 260 letras justas. Desde Windows 10, primero cuantas son.
            1 => b.get(24..)?,
            2 => {
                let letras = u32::from_le_bytes(b.get(24..28)?.try_into().ok()?) as usize;
                b.get(28..)?.get(..letras.checked_mul(2)?)?
            }
            _ => return None,
        };
        let t: Vec<u16> = texto.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
        let t = String::from_utf16(&t).ok().filter(|t| !t.is_empty())?;
        Some(Self { cuando, tam, de: t.into() })
    }

    fn de_archivo(r: &Path) -> Option<Self> {
        // Una ficha mide menos de 1 KB: no se lee nada raro.
        if std::fs::metadata(r).map_or(true, |m| m.len() > 70_000) { return None; }
        Self::leer(&std::fs::read(r).ok()?)
    }
}

/// `$Rxxxx.ext` de `$Ixxxx.ext`, o al reves.
fn pareja(r: &Path, de: &str, a: &str) -> Option<PathBuf> {
    Some(r.with_file_name(format!("{a}{}", r.file_name()?.to_str()?.strip_prefix(de)?)))
}

/// (la ficha, donde esta la ficha, donde esta la cosa) de todo lo que hay en la papelera de un usuario.
fn fichas(carpeta: &Path) -> impl Iterator<Item = (Ficha, PathBuf, PathBuf)> + use<> {
    std::fs::read_dir(carpeta).into_iter().flatten().flatten().filter_map(|f| {
        let i = f.path();
        let cosa = pareja(&i, "$I", "$R")?;
        Some((Ficha::de_archivo(&i)?, i, cosa))
    })
}

fn igual(a: &Path, b: &Path) -> bool {
    a == b || a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Devuelve a su sitio lo ultimo que se borro de cada ruta. `cubo`: la papelera de ese disco. Nunca pisa nada.
fn restaurar_de(cubo: &Path, rutas: &[PathBuf], mover: impl Fn(&Path, &Path) -> io::Result<()>) -> Vec<PathBuf> {
    // Una carpeta por cada usuario del equipo; las ajenas no se dejan leer.
    let mut fichas: Vec<_> = std::fs::read_dir(cubo).into_iter().flatten().flatten().flat_map(|d| fichas(&d.path())).collect();
    fichas.sort_by_key(|f| std::cmp::Reverse(f.0.cuando));
    rutas.iter().filter(|r| {
        if crate::archivos::existe(r) { return false; }
        let Some((_, i, cosa)) = fichas.iter().find(|f| igual(&f.0.de, r) && crate::archivos::existe(&f.2)) else { return false };
        if let Some(p) = r.parent() { let _ = std::fs::create_dir_all(p); }
        let bien = mover(cosa, r).is_ok();
        if bien { let _ = std::fs::remove_file(i); }
        bien
    }).cloned().collect()
}

/// Las que han vuelto a su sitio.
pub fn restaurar(rutas: &[PathBuf]) -> Vec<PathBuf> {
    #[cfg(windows)]
    let v: Vec<PathBuf> = {
        use std::collections::HashMap;
        let mut por: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
        for r in rutas {
            if let Some(raiz) = r.ancestors().last().filter(|a| a.parent().is_none()) { por.entry(raiz.join("$Recycle.Bin")).or_default().push(r.clone()); }
        }
        por.iter().flat_map(|(cubo, v)| restaurar_de(cubo, v, crate::sistema::mover_sin_pisar)).collect()
    };
    #[cfg(not(windows))]
    let v = crate::archivos::papelera().parent().map_or_else(Vec::new, |c| restaurar_de(c, rutas, crate::sistema::mover_sin_pisar));
    if !v.is_empty() { cambio(); }
    v
}

/// Las carpetas de la papelera de este usuario, una por disco.
#[cfg(windows)]
fn cubos() -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    static YO: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let Some(yo) = YO.get_or_init(usuario) else { return vec![] };
    let discos = unsafe { GetLogicalDrives() };
    // 3: fijo. Los demas no tienen papelera.
    (0..26u8).filter(|i| discos >> i & 1 == 1).map(|i| [b'A' as u16 + i as u16, b':' as u16, b'\\' as u16, 0])
        .filter(|r| unsafe { GetDriveTypeW(r.as_ptr()) } == 3)
        .map(|r| PathBuf::from(String::from_utf16_lossy(&r[..3])).join("$Recycle.Bin").join(yo)).collect()
}

/// El numero con el que Windows conoce a este usuario.
#[cfg(windows)]
fn usuario() -> Option<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree};
    use windows_sys::Win32::Security::{Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut ficha = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut ficha) == 0 { return None; }
        // De ocho en ocho para que quede alineado.
        let (mut b, mut n) = ([0u64; 32], 0);
        let bien = GetTokenInformation(ficha, TokenUser, b.as_mut_ptr().cast(), size_of_val(&b) as u32, &mut n) != 0;
        CloseHandle(ficha);
        let mut t = std::ptr::null_mut();
        if !bien || ConvertSidToStringSidW((*b.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut t) == 0 { return None; }
        let largo = (0..).take_while(|&i| *t.add(i) != 0).count();
        let r = String::from_utf16(std::slice::from_raw_parts(t, largo)).ok();
        LocalFree(t.cast());
        r
    }
}

#[cfg(not(windows))]
fn cubos() -> Vec<PathBuf> {
    vec![crate::archivos::papelera()]
}

/// Para que el dibujo de la papelera del escritorio se entere.
fn cambio() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::{SHCNE_UPDATEIMAGE, SHCNF_DWORD, SHChangeNotify};
        unsafe { SHChangeNotify(SHCNE_UPDATEIMAGE as i32, SHCNF_DWORD, std::ptr::null(), std::ptr::null()) };
    }
}

/// Cuando cambio algo por ultima vez.
pub fn fecha() -> Option<SystemTime> {
    cubos().iter().filter_map(|c| std::fs::metadata(c).and_then(|m| m.modified()).ok()).max()
}

/// Todo lo que hay. Cada entrada lleva la ruta de la cosa, y aparte de donde era.
pub fn listar(vigente: impl Fn() -> bool) -> Vec<Entrada> {
    cubos().iter().flat_map(|c| fichas(c)).take_while(|_| vigente()).filter_map(|(f, _, cosa)| {
        let dir = std::fs::symlink_metadata(&cosa).ok()?.is_dir();
        Some(Entrada {
            nombre: cosa.into_os_string().into_boxed_os_str(), tam: f.tam.into(), medida: true.into(),
            fecha: (f.cuando / 10_000_000) as i64 - 11_644_473_600, creada: 0, dir, oculto: false, grupo: 0, de: Some(Box::new(f.de)),
        })
    }).collect()
}

/// Si es algo de la papelera de este usuario. Nada mas se mueve ni se borra desde aqui.
fn propia(cosa: &Path, cubos: &[PathBuf]) -> bool {
    cosa.parent().is_some_and(|p| cubos.iter().any(|c| c == p)) && cosa.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("$R") && n.len() > 2)
}

/// Devuelve cada cosa a su sitio. Si alli ya hay otra con ese nombre, la deja al lado con un numero.
/// Da donde han quedado, cuantas con otro nombre, y el primer fallo.
pub fn devolver(cosas: &[PathBuf]) -> (Vec<PathBuf>, usize, Option<io::Error>) {
    let (cubos, mut quedan, mut otras, mut mal) = (cubos(), vec![], 0, None);
    for cosa in cosas {
        let r = (|| {
            let i = pareja(cosa, "$R", "$I").filter(|_| propia(cosa, &cubos)).ok_or(io::ErrorKind::InvalidInput)?;
            let f = Ficha::de_archivo(&i).ok_or(io::ErrorKind::NotFound)?;
            let (Some(p), Some(n)) = (f.de.parent(), f.de.file_name()) else { return Err(io::ErrorKind::InvalidInput.into()) };
            std::fs::create_dir_all(p)?;
            let a = crate::archivos::libre(p, n, cosa.is_dir(), "");
            crate::archivos::renombrar(cosa, &a)?;
            let _ = std::fs::remove_file(i);
            if a != f.de { otras += 1; }
            Ok(a)
        })();
        match r { Ok(a) => quedan.push(a), Err(e) => mal = mal.or(Some(e)) }
    }
    cambio();
    (quedan, otras, mal)
}

/// Borra del todo. Da cuantas, y el primer fallo.
pub fn tirar(cosas: &[PathBuf]) -> (usize, Option<io::Error>) {
    let (cubos, mut n, mut mal) = (cubos(), 0, None);
    for cosa in cosas {
        let r = (|| {
            let i = pareja(cosa, "$R", "$I").filter(|_| propia(cosa, &cubos)).ok_or(io::ErrorKind::InvalidInput)?;
            // Un acceso a otra carpeta se quita sin tocar lo que hay al otro lado.
            if std::fs::symlink_metadata(cosa)?.is_dir() { std::fs::remove_dir_all(cosa)?; }
            else { std::fs::remove_file(cosa).or_else(|_| std::fs::remove_dir(cosa))?; }
            std::fs::remove_file(i)
        })();
        match r { Ok(()) => n += 1, Err(e) => mal = mal.or(Some(e)) }
    }
    cambio();
    (n, mal)
}

/// La vacia entera. Tarda lo que tarde en borrarse.
pub fn vaciar() -> Option<io::Error> {
    // Con lo suyo, Windows se lleva tambien lo que se haya quedado a medias.
    #[cfg(windows)]
    crate::sistema::vaciar_papelera();
    let quedan: Vec<PathBuf> = listar(|| true).into_iter().map(|e| PathBuf::from(&*e.nombre)).collect();
    tirar(&quedan).1
}

/// Para probar en Linux: borrar igual que lo hace Windows.
#[cfg(not(windows))]
pub fn echar(de: &Path, mover: impl Fn(&Path, &Path) -> io::Result<()>) -> io::Result<()> {
    static CUENTA: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let cubo = crate::archivos::papelera();
    std::fs::create_dir_all(&cubo)?;
    let ext = de.extension().filter(|_| !de.is_dir()).map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
    let (ya, n) = (SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default(), CUENTA.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let id = format!("{:x}{n:03x}{ext}", ya.as_secs());
    let t: Vec<u16> = de.to_string_lossy().encode_utf16().chain([0]).collect();
    let mut b: Vec<u8> = [2, std::fs::metadata(de).map_or(0, |m| m.len()), (ya.as_nanos() / 100) as u64 + 11_644_473_600 * 10_000_000].iter().flat_map(|n| n.to_le_bytes()).collect();
    b.extend((t.len() as u32).to_le_bytes());
    b.extend(t.iter().flat_map(|c| c.to_le_bytes()));
    std::fs::write(cubo.join(format!("$I{id}")), b)?;
    mover(de, &cubo.join(format!("$R{id}")))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ficha_de(version: u64, cuando: u64, r: &str) -> Vec<u8> {
        let mut t: Vec<u16> = r.encode_utf16().chain([0]).collect();
        let mut b: Vec<u8> = [version, 5, cuando].iter().flat_map(|n| n.to_le_bytes()).collect();
        if version == 1 { t.resize(260, 0); } else { b.extend((t.len() as u32).to_le_bytes()); }
        b.extend(t.iter().flat_map(|c| c.to_le_bytes()));
        b
    }

    #[test]
    fn fichas() {
        let ficha = |b: &[u8]| Ficha::leer(b).map(|f| { assert_eq!(f.tam, 5); (f.cuando, f.de) });
        assert_eq!(ficha(&ficha_de(1, 7, r"C:\a\ñ.txt")), Some((7, r"C:\a\ñ.txt".into())));
        assert_eq!(ficha(&ficha_de(2, 8, r"D:\x y")), Some((8, r"D:\x y".into())));
        let b = ficha_de(2, 8, r"D:\x y");
        for n in 0..b.len() { ficha(&b[..n]); }
        assert_eq!(ficha(&ficha_de(3, 8, "x")), None);
        assert_eq!(ficha(&[255; 64]), None);
    }

    #[test]
    fn vuelve_lo_ultimo() {
        let t = std::env::temp_dir().join(format!("explorador-cubo-{}", std::process::id()));
        let (cubo, casa) = (t.join("bin/S-1"), t.join("casa"));
        std::fs::create_dir_all(&cubo).unwrap();
        std::fs::create_dir_all(&casa).unwrap();
        let (a, b) = (casa.join("a.txt"), casa.join("sub/b"));
        let poner = |id: &str, cuando, r: &Path, que: Option<&str>| {
            std::fs::write(cubo.join(format!("$I{id}")), ficha_de(2, cuando, r.to_str().unwrap())).unwrap();
            if let Some(q) = que { std::fs::write(cubo.join(format!("$R{id}")), q).unwrap(); }
        };
        poner("AAA.txt", 1, &a, Some("viejo"));
        poner("BBB.txt", 3, &a, Some("nuevo"));
        poner("CCC.txt", 9, &a, None);
        poner("DDD", 2, &b, Some("b"));
        std::fs::write(cubo.join("desktop.ini"), "").unwrap();
        let mover = |de: &Path, a: &Path| std::fs::rename(de, a);
        assert_eq!(restaurar_de(&t.join("bin"), &[a.clone(), b.clone(), casa.join("no")], mover), [a.clone(), b.clone()]);
        assert_eq!((std::fs::read_to_string(&a).unwrap(), std::fs::read_to_string(&b).unwrap()), ("nuevo".into(), "b".into()));
        assert!(!cubo.join("$IBBB.txt").exists() && cubo.join("$RAAA.txt").exists());
        // Si el sitio esta ocupado, no se toca.
        assert!(restaurar_de(&t.join("bin"), &[a], mover).is_empty() && cubo.join("$RAAA.txt").exists());
        std::fs::remove_dir_all(t).unwrap();
    }
}
