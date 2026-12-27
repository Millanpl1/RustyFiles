//! Sacar de la papelera de Windows lo que se acaba de borrar, para que «Deshacer» sirva tambien ahi.
//! Cada cosa borrada son dos: `$Rxxxx.ext`, que es el archivo, y `$Ixxxx.ext`, que dice de donde era y cuando se borro.
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::{Path, PathBuf};

/// (cuando se borro, de donde era).
fn ficha(b: &[u8]) -> Option<(u64, PathBuf)> {
    let n = |i: usize| Some(u64::from_le_bytes(b.get(i..i + 8)?.try_into().ok()?));
    let cuando = n(16)?;
    let texto = match n(0)? {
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
    Some((cuando, t.into()))
}

fn igual(a: &Path, b: &Path) -> bool {
    a == b || a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Devuelve a su sitio lo ultimo que se borro de cada ruta. `cubo`: la papelera de ese disco. Nunca pisa nada.
fn restaurar_de(cubo: &Path, rutas: &[PathBuf], mover: impl Fn(&Path, &Path) -> std::io::Result<()>) -> Vec<PathBuf> {
    let mut fichas = vec![];
    // Una carpeta por cada usuario del equipo; las ajenas no se dejan leer.
    for d in std::fs::read_dir(cubo).into_iter().flatten().flatten() {
        for f in std::fs::read_dir(d.path()).into_iter().flatten().flatten() {
            let n = f.file_name();
            let Some(resto) = n.to_str().and_then(|n| n.strip_prefix("$I")) else { continue };
            // Una ficha mide menos de 1 KB: no se lee nada raro.
            if f.metadata().map_or(true, |m| m.len() > 70_000) { continue; }
            let Some((cuando, de)) = std::fs::read(f.path()).ok().and_then(|b| ficha(&b)) else { continue };
            fichas.push((cuando, de, f.path(), f.path().with_file_name(format!("$R{resto}"))));
        }
    }
    fichas.sort_by_key(|f| std::cmp::Reverse(f.0));
    rutas.iter().filter(|r| {
        if crate::archivos::existe(r) { return false; }
        let Some((_, _, i, cosa)) = fichas.iter().find(|f| igual(&f.1, r) && crate::archivos::existe(&f.3)) else { return false };
        if let Some(p) = r.parent() { let _ = std::fs::create_dir_all(p); }
        let bien = mover(cosa, r).is_ok();
        if bien { let _ = std::fs::remove_file(i); }
        bien
    }).cloned().collect()
}

/// Las que han vuelto a su sitio.
#[cfg(windows)]
pub fn restaurar(rutas: &[PathBuf]) -> Vec<PathBuf> {
    use std::collections::HashMap;
    let mut por: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
    for r in rutas {
        if let Some(raiz) = r.ancestors().last().filter(|a| a.parent().is_none()) { por.entry(raiz.join("$Recycle.Bin")).or_default().push(r.clone()); }
    }
    let v: Vec<PathBuf> = por.iter().flat_map(|(cubo, v)| restaurar_de(cubo, v, crate::sistema::mover_sin_pisar)).collect();
    // Para que el dibujo de la papelera del escritorio se entere.
    if !v.is_empty() {
        use windows_sys::Win32::UI::Shell::{SHCNE_UPDATEIMAGE, SHCNF_DWORD, SHChangeNotify};
        unsafe { SHChangeNotify(SHCNE_UPDATEIMAGE as i32, SHCNF_DWORD, std::ptr::null(), std::ptr::null()) };
    }
    v
}

#[cfg(not(windows))]
pub fn restaurar(rutas: &[PathBuf]) -> Vec<PathBuf> {
    // Para probar en Linux: la papelera de la app es una carpeta sin fichas.
    let cubo = crate::archivos::papelera();
    rutas.iter().filter(|r| r.file_name().is_some_and(|n| crate::archivos::renombrar(&cubo.join(n), r).is_ok())).cloned().collect()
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
