//! ZIP y parientes (JAR, mcpack…): mirar dentro, comprimir y extraer.
//! Nunca pisa nada: siempre crea algo nuevo, y si no termina quita lo que llevaba hecho.

use crate::{archivos, tamano};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter, result::ZipError};

/// Las que estan a medias. Al cerrar se espera a que recojan lo suyo.
pub static A_MEDIAS: AtomicUsize = AtomicUsize::new(0);

struct Obra;
impl Obra {
    fn nueva() -> Self {
        A_MEDIAS.fetch_add(1, Relaxed);
        Obra
    }
}
impl Drop for Obra {
    fn drop(&mut self) {
        A_MEDIAS.fetch_sub(1, Relaxed);
    }
}

#[derive(Debug, PartialEq)]
pub enum Fallo {
    Cancelado,
    Mal(String),
}

impl From<io::Error> for Fallo {
    fn from(e: io::Error) -> Self {
        Fallo::Mal(if e.kind() == io::ErrorKind::InvalidData || e.kind() == io::ErrorKind::InvalidInput || e.kind() == io::ErrorKind::UnexpectedEof { "el archivo está dañado".into() } else { crate::explicar_cambio(&e) })
    }
}

impl From<ZipError> for Fallo {
    fn from(e: ZipError) -> Self {
        match e {
            ZipError::Io(e) => e.into(),
            ZipError::CompressionMethodNotSupported(_) => Fallo::Mal("usa un tipo de compresión que no conozco".into()),
            ZipError::InvalidPassword => Fallo::Mal("tiene contraseña".into()),
            ZipError::UnsupportedArchive(_) => Fallo::Mal("es de un tipo que no conozco".into()),
            _ => Fallo::Mal("el archivo está dañado".into()),
        }
    }
}

pub fn es_zip(ext: &str) -> bool {
    matches!(ext, "zip" | "jar" | "mcpack" | "mcaddon" | "mcworld" | "mctemplate" | "mrpack" | "cbz")
}

/// Mira el texto de un documento de Office o LibreOffice, parte por parte, hasta que `es` diga que si.
pub fn texto_de_office(f: File, es: impl Fn(&str) -> bool) -> bool {
    const PARTE: u64 = 32 << 20;
    let Ok(mut z) = ZipArchive::new(BufReader::new(f)) else { return false };
    let sirve = |n: &str| n == "word/document.xml" || n == "word/footnotes.xml" || n == "xl/sharedStrings.xml" || n == "content.xml" || n.starts_with("ppt/slides/slide") && n.ends_with(".xml");
    let partes: Vec<usize> = (0..z.len()).filter(|&i| z.name_for_index(i).is_some_and(|n| n.is_ok_and(|n| sirve(&n)))).collect();
    partes.into_iter().any(|i| {
        let mut x = String::new();
        z.by_index(i).is_ok_and(|p| p.take(PARTE).read_to_string(&mut x).is_ok()) && es(&sin_marcas(&x))
    })
}

/// El texto de un XML. Una palabra puede venir partida entre marcas; un parrafo que se acaba si separa.
fn sin_marcas(x: &str) -> String {
    let (mut t, mut resto) = (String::with_capacity(x.len() / 4), x);
    while let Some(i) = resto.find('<') {
        t += &resto[..i];
        let Some(f) = resto[i..].find('>') else { resto = ""; break };
        let marca = &resto[i..i + f + 1];
        if ["</w:p>", "</a:p>", "</si>", "</text:p>", "</text:h>"].contains(&marca) || marca.starts_with("<w:tab") || marca.starts_with("<w:br") { t.push(' '); }
        resto = &resto[i + f + 1..];
    }
    t += resto;
    for (de, a) in [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&amp;", "&")] { if t.contains(de) { t = t.replace(de, a); } }
    t
}

/// Lo que ya viene comprimido no se vuelve a comprimir: tardaria mucho para no ganar nada.
fn ya_comprimido(ext: &str) -> bool {
    es_zip(ext) || matches!(ext, "jpg" | "jpeg" | "png" | "webp" | "gif" | "mp4" | "mkv" | "mov" | "webm" | "avi" | "mp3" | "ogg" | "m4a" | "aac" | "flac" | "opus" | "7z" | "rar" | "gz" | "docx" | "xlsx" | "pptx")
}

fn cuando(m: &std::fs::Metadata) -> DateTime {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|d| crate::sistema::hora_local(d.as_secs() as i64))
        .and_then(|(a, me, d, h, mi)| DateTime::from_date_and_time(a as u16, me as u8, d as u8, h as u8, mi as u8, 0).ok())
        .unwrap_or_default()
}

/// Copia avisando del avance. `hecho` y `total` van en bytes.
fn copiar(de: &mut impl Read, a: &mut impl Write, tope: u64, hecho: &mut u64, total: u64, vigente: &dyn Fn() -> bool, avance: &dyn Fn(u8)) -> Result<(), Fallo> {
    let mut b = vec![0u8; 128 * 1024];
    let mut n = 0u64;
    loop {
        if !vigente() { return Err(Fallo::Cancelado); }
        let k = match de.read(&mut b) {
            Ok(0) => return Ok(()),
            Ok(k) => k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        n += k as u64;
        // Un archivo tramposo dice que ocupa poco y luego no termina nunca.
        if n > tope { return Err(Fallo::Mal("el archivo está dañado".into())); }
        a.write_all(&b[..k])?;
        *hecho += k as u64;
        avance((*hecho as f64 / total.max(1) as f64 * 100.0).min(99.0) as u8);
    }
}

/// Devuelve cuantos archivos no se pudieron leer.
pub fn comprimir(rutas: &[PathBuf], destino: &Path, vigente: &dyn Fn() -> bool, avance: &dyn Fn(u8)) -> Result<usize, Fallo> {
    let _obra = Obra::nueva();
    let (mut lista, mut total, mut omitidos) = (vec![], 0u64, 0);
    // En una busqueda puede haber dos con el mismo nombre, de carpetas distintas.
    let mut usados = std::collections::HashSet::new();
    let mut pila: Vec<(PathBuf, String)> = rutas.iter().filter_map(|r| {
        let n = Path::new(r.file_name()?);
        let (base, ext) = (n.file_stem()?.to_string_lossy(), n.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy())));
        let libre = (1..).map(|i| if i == 1 { n.to_string_lossy().into_owned() } else { format!("{base} ({i}){ext}") }).find(|n| usados.insert(n.to_lowercase()))?;
        Some((r.clone(), libre))
    }).collect();
    pila.reverse();
    while let Some((r, n)) = pila.pop() {
        if !vigente() { return Err(Fallo::Cancelado); }
        let Ok(m) = std::fs::symlink_metadata(&r) else { omitidos += 1; continue };
        // Los accesos no se siguen: podrian dar vueltas o llevar a otro sitio.
        if m.file_type().is_symlink() { omitidos += 1; continue; }
        if m.is_dir() {
            match std::fs::read_dir(&r) {
                Ok(d) => {
                    let mut hijos: Vec<_> = d.flatten().map(|e| (e.path(), format!("{n}/{}", e.file_name().to_string_lossy()))).collect();
                    hijos.sort_by(|a, b| b.1.cmp(&a.1));
                    pila.extend(hijos);
                }
                Err(_) => omitidos += 1,
            }
        } else {
            total += m.len();
        }
        lista.push((r, n, m));
    }
    #[cfg(test)]
    if !archivos::en_la_jaula(destino) { return Err(Fallo::Mal("fuera de la jaula".into())); }
    let parcial = destino.with_extension("zip.parcial");
    let f = std::fs::OpenOptions::new().write(true).create_new(true).open(&parcial)?;
    let hacer = || -> Result<usize, Fallo> {
        let mut z = ZipWriter::new(BufWriter::with_capacity(256 * 1024, f));
        let mut hecho = 0;
        for (r, n, m) in &lista {
            let o = SimpleFileOptions::default().last_modified_time(cuando(m)).large_file(m.len() >= u32::MAX as u64 / 2);
            if m.is_dir() {
                z.add_directory(format!("{n}/"), o)?;
                continue;
            }
            // Si otro programa lo tiene cerrado con llave, se sigue con los demas y se avisa.
            let Ok(mut f) = File::open(r) else { omitidos += 1; continue };
            let guardar = ya_comprimido(&crate::carpeta::extension(r.as_os_str()));
            z.start_file(n.as_str(), o.compression_method(if guardar { CompressionMethod::Stored } else { CompressionMethod::Deflated }))?;
            copiar(&mut f, &mut z, u64::MAX, &mut hecho, total, vigente, avance)?;
        }
        z.finish()?.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        archivos::renombrar(&parcial, destino)?;
        Ok(omitidos)
    };
    hacer().inspect_err(|_| { let _ = std::fs::remove_file(&parcial); })
}

/// Un nombre de dentro del ZIP, hecho seguro para el disco. `None` si intenta salirse de la carpeta.
/// Se construye pieza a pieza: lo que salga de aqui nunca lleva "..", raiz ni letra de disco.
fn seguro(nombre: &str) -> Option<PathBuf> {
    let mut s = PathBuf::new();
    for n in nombre.split(['/', '\\']) {
        if n.is_empty() || n == "." { continue; }
        if n == ".." { return None; }
        // "a:b" en Windows no es un archivo aparte, sino algo escondido dentro de "a".
        let mut n: String = n.chars().map(|c| if c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c }).collect();
        if n.ends_with(['.', ' ']) { n.push('_'); }
        if archivos::valido(&n).is_err() { n.insert(0, '_'); }
        s.push(n);
    }
    (!s.as_os_str().is_empty()).then_some(s)
}

/// Si todo cuelga de una sola carpeta, esa: asi no queda "Mundo/Mundo/…".
fn raiz_comun<'a>(nombres: impl Iterator<Item = &'a PathBuf>) -> Option<PathBuf> {
    let (mut raiz, mut honda) = (None, false);
    for n in nombres {
        let mut c = n.components();
        let p = PathBuf::from(c.next()?.as_os_str());
        honda |= c.next().is_some();
        if raiz.get_or_insert_with(|| p.clone()) != &p { return None; }
    }
    raiz.filter(|_| honda)
}

fn abrir(ruta: &Path) -> Result<ZipArchive<BufReader<File>>, Fallo> {
    Ok(ZipArchive::new(BufReader::with_capacity(64 * 1024, File::open(ruta)?))?)
}

/// Extrae en una carpeta nueva dentro de `donde`. Devuelve cual y cuantos se saltaron por no ser de fiar.
pub fn extraer(ruta: &Path, donde: &Path, vigente: &dyn Fn() -> bool, avance: &dyn Fn(u8)) -> Result<(PathBuf, usize), Fallo> {
    #[cfg(test)]
    if !archivos::en_la_jaula(&donde.join("x")) { return Err(Fallo::Mal("fuera de la jaula".into())); }
    let _obra = Obra::nueva();
    let mut z = abrir(ruta)?;
    let (mut lista, mut total, mut omitidos) = (vec![], 0u64, 0);
    for i in 0..z.len() {
        let e = z.by_index_data(i)?;
        if e.encrypted() { return Err(Fallo::Mal("tiene contraseña".into())); }
        match e.name().ok().and_then(|n| seguro(&n)).filter(|_| !e.is_symlink()) {
            Some(n) => {
                total = total.saturating_add(e.size());
                lista.push((i, n, e.is_dir(), e.size()));
            }
            None => omitidos += 1,
        }
    }
    if let Some(libre) = crate::sistema::espacio_libre(donde).filter(|&l| total > l) {
        return Err(Fallo::Mal(format!("ocuparía {} y quedan {} libres", tamano(total), tamano(libre))));
    }
    let comun = raiz_comun(lista.iter().map(|l| &l.1));
    let nombre = comun.clone().unwrap_or_else(|| ruta.file_stem().unwrap_or(OsStr::new("Extraído")).into());
    let destino = archivos::libre(donde, nombre.as_os_str(), true, "");
    std::fs::create_dir(&destino)?;
    let mut hacer = || -> Result<(), Fallo> {
        let mut hecho = 0;
        for (i, n, dir, tam) in &lista {
            if !vigente() { return Err(Fallo::Cancelado); }
            let a = destino.join(comun.as_ref().map_or(n.as_path(), |c| n.strip_prefix(c).unwrap_or(n)));
            if *dir {
                std::fs::create_dir_all(&a)?;
                continue;
            }
            if let Some(p) = a.parent() { std::fs::create_dir_all(p)?; }
            let nuevo = |r: &Path| std::fs::OpenOptions::new().write(true).create_new(true).open(r);
            // Dos nombres que solo cambian en las mayusculas son el mismo archivo en Windows.
            let f = nuevo(&a).or_else(|e| if e.kind() == io::ErrorKind::AlreadyExists { nuevo(&archivos::libre(a.parent().unwrap_or(&destino), a.file_name().unwrap_or(OsStr::new("_")), false, "")) } else { Err(e) })?;
            let mut f = BufWriter::with_capacity(256 * 1024, f);
            copiar(&mut z.by_index(*i)?, &mut f, *tam, &mut hecho, total, vigente, avance)?;
            f.flush()?;
        }
        Ok(())
    };
    match hacer() {
        Ok(()) => Ok((destino, omitidos)),
        Err(e) => {
            // La carpeta la acabamos de crear nosotros: no hay nada de nadie dentro.
            let _ = std::fs::remove_dir_all(&destino);
            Err(e)
        }
    }
}

/// Cuantos archivos dice que tiene, mirando solo el final.
fn cuantos(ruta: &Path) -> Option<usize> {
    let mut f = File::open(ruta).ok()?;
    let n = f.metadata().ok()?.len();
    let k = n.min(66_000);
    f.seek(SeekFrom::Start(n - k)).ok()?;
    let mut b = vec![];
    f.take(k).read_to_end(&mut b).ok()?;
    let i = b.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    Some(u16::from_le_bytes([*b.get(i + 10)?, *b.get(i + 11)?]) as usize)
}

/// Lo que se ve en la vista previa: un resumen y lo que hay en el primer nivel.
pub fn dentro(ruta: &Path) -> Option<(String, String)> {
    let n = cuantos(ruta)?;
    if n > 20_000 { return Some((if n == 0xFFFF { "Más de 65 000 archivos dentro".into() } else { format!("{n} archivos dentro") }, String::new())); }
    let mut z = abrir(ruta).ok()?;
    let mod_ = ficha_de_mod(&mut z);
    let (mut suma, mut n, mut clave) = (0u64, 0, false);
    let mut nivel: Vec<(String, bool, usize, u64)> = vec![];
    let mut donde = std::collections::HashMap::new();
    for i in 0..z.len() {
        let Ok(e) = z.by_index_data(i) else { continue };
        clave |= e.encrypted();
        if !e.is_dir() { n += 1; suma = suma.saturating_add(e.size()); }
        let Ok(nombre) = e.name() else { continue };
        let nombre = nombre.replace('\\', "/");
        let (p, dir) = match nombre.split_once('/') { Some((p, _)) => (p, true), None => (nombre.as_str(), false) };
        if p.is_empty() { continue; }
        let k = *donde.entry(p.to_owned()).or_insert_with(|| { nivel.push((p.to_owned(), dir, 0, 0)); nivel.len() - 1 });
        if !e.is_dir() { nivel[k].2 += 1; nivel[k].3 = nivel[k].3.saturating_add(e.size()); }
    }
    nivel.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| crate::carpeta::comparar(&a.0, &b.0)));
    let mut t = mod_.map_or(String::new(), |m| m + "\n\n");
    for (p, dir, k, s) in nivel.iter().take(40) {
        let p: String = p.chars().filter(|c| !c.is_control()).take(80).collect();
        t += &if *dir { format!("{p}/  ({k})\n") } else { format!("{p}  {}\n", tamano(*s)) };
    }
    if nivel.len() > 40 { t += &format!("… y {} más", nivel.len() - 40); }
    let datos = format!("{} dentro · {} al extraer{}", if n == 1 { "1 archivo".into() } else { format!("{n} archivos") }, tamano(suma), if clave { "\nTiene contraseña" } else { "" });
    Some((datos, t.trim_end().to_owned()))
}

/// Si es un mod de Minecraft, como se llama y para que es.
fn ficha_de_mod(z: &mut ZipArchive<BufReader<File>>) -> Option<String> {
    let mut leer = |n: &str| {
        let mut t = String::new();
        z.by_name(n).ok()?.take(128 * 1024).read_to_string(&mut t).ok()?;
        Some(t)
    };
    let (t, para, json) = leer("META-INF/neoforge.mods.toml").map(|t| (t, "NeoForge", false))
        .or_else(|| leer("fabric.mod.json").map(|t| (t, "Fabric", true)))
        .or_else(|| leer("quilt.mod.json").map(|t| (t, "Quilt", true)))
        .or_else(|| leer("META-INF/mods.toml").map(|t| (t, "Forge", false)))?;
    // Basta con el primer valor de cada clave; no hace falta entender el formato entero.
    let valor = |k: &str| {
        let busca = if json { format!("\"{k}\"") } else { k.to_owned() };
        t.lines().find_map(|l| {
            let l = if json { &l[l.find(&busca)? + busca.len()..] } else { l.trim_start().strip_prefix(&busca)? };
            let l = l.trim_start().strip_prefix(if json { ':' } else { '=' })?.trim_start();
            let c = l.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            Some(l[1..].split(c).next()?.chars().filter(|c| !c.is_control()).take(60).collect::<String>()).filter(|v| !v.is_empty() && !v.contains("${"))
        })
    };
    let nombre = valor(if json { "name" } else { "displayName" }).or_else(|| valor(if json { "id" } else { "modId" }))?;
    Some(format!("Mod de {para}: {nombre}{}", valor("version").map_or(String::new(), |v| format!(" {v}"))))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::cell::Cell;

    struct Temporal(PathBuf);
    impl Temporal {
        fn new(n: &str) -> Self {
            let r = std::env::temp_dir().join(format!("explorador-zip-{n}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&r);
            std::fs::create_dir_all(&r).unwrap();
            Self(r)
        }
        fn zip(&self, n: &str, dentro: &[(&str, &[u8])]) -> PathBuf {
            let mut z = ZipWriter::new(File::create(self.0.join(n)).unwrap());
            for (n, b) in dentro {
                z.start_file(*n, SimpleFileOptions::default()).unwrap();
                z.write_all(b).unwrap();
            }
            z.finish().unwrap();
            self.0.join(n)
        }
        fn hay(&self) -> Vec<String> {
            let mut v: Vec<String> = std::fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            v.sort();
            v
        }
    }
    impl Drop for Temporal {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }
    const SI: &dyn Fn() -> bool = &|| true;
    const NADA: &dyn Fn(u8) = &|_| ();

    #[test]
    fn va_y_vuelve() {
        let t = Temporal::new("ida");
        let raro: Vec<u8> = (0..700_000u32).map(|i| (i * i >> 7) as u8).collect();
        std::fs::create_dir_all(t.0.join("Mundo ñ/dentro/vacia")).unwrap();
        std::fs::write(t.0.join("Mundo ñ/dentro/datos.bin"), &raro).unwrap();
        std::fs::write(t.0.join("Mundo ñ/leeme.txt"), "hola").unwrap();
        std::fs::write(t.0.join("suelta.png"), &raro[..9]).unwrap();
        let ultimo = Cell::new(0);
        let z = t.0.join("Todo.zip");
        assert_eq!(comprimir(&[t.0.join("Mundo ñ"), t.0.join("suelta.png")], &z, SI, &|p| { assert!(p >= ultimo.get()); ultimo.set(p); }), Ok(0));
        assert_eq!((ultimo.get(), std::fs::metadata(&z).unwrap().len() < 700_000), (99, true));
        assert_eq!(t.hay(), ["Mundo ñ", "Todo.zip", "suelta.png"]);
        let (d, n) = extraer(&z, &t.0, SI, NADA).unwrap();
        assert_eq!((d.clone(), n), (t.0.join("Todo"), 0));
        assert_eq!(std::fs::read(d.join("Mundo ñ/dentro/datos.bin")).unwrap(), raro);
        assert!(d.join("Mundo ñ/dentro/vacia").is_dir() && d.join("suelta.png").exists());
        // Otra vez: en otra carpeta, sin tocar la primera.
        assert_eq!(extraer(&z, &t.0, SI, NADA).unwrap().0, t.0.join("Todo (2)"));
        // Con una sola carpeta dentro no se anida.
        let z = t.0.join("uno.zip");
        comprimir(&[t.0.join("Mundo ñ")], &z, SI, NADA).unwrap();
        let d = extraer(&z, &t.0, SI, NADA).unwrap().0;
        assert_eq!(d, t.0.join("Mundo ñ (2)"));
        assert_eq!(std::fs::read(d.join("leeme.txt")).unwrap(), b"hola");
        // Dos con el mismo nombre, de carpetas distintas.
        std::fs::write(t.0.join("leeme.txt"), "otro").unwrap();
        comprimir(&[t.0.join("leeme.txt"), t.0.join("Mundo ñ/leeme.txt")], &t.0.join("dos.zip"), SI, NADA).unwrap();
        assert_eq!(dentro(&t.0.join("dos.zip")).unwrap().1, "leeme (2).txt  4 B\nleeme.txt  4 B");
        // No se pisa un ZIP que ya estaba.
        assert!(comprimir(&[t.0.join("suelta.png")], &z, SI, NADA).is_err());
        assert!(!t.hay().iter().any(|n| n.contains("parcial")));
        let (datos, texto) = dentro(&t.0.join("Todo.zip")).unwrap();
        assert!(datos.starts_with("3 archivos dentro · 684 KB"), "{datos}");
        assert_eq!(texto, "Mundo ñ/  (2)\nsuelta.png  9 B");
    }

    #[test]
    fn cancelar_no_deja_restos() {
        let t = Temporal::new("cancela");
        std::fs::write(t.0.join("a.bin"), vec![7u8; 900_000]).unwrap();
        let veces = Cell::new(0);
        let pocas = || { veces.set(veces.get() + 1); veces.get() < 5 };
        assert_eq!(comprimir(&[t.0.join("a.bin")], &t.0.join("a.zip"), &pocas, NADA), Err(Fallo::Cancelado));
        assert_eq!(t.hay(), ["a.bin"]);
        comprimir(&[t.0.join("a.bin")], &t.0.join("a.zip"), SI, NADA).unwrap();
        veces.set(0);
        assert_eq!(extraer(&t.0.join("a.zip"), &t.0, &pocas, NADA), Err(Fallo::Cancelado));
        assert_eq!(t.hay(), ["a.bin", "a.zip"]);
    }

    #[test]
    fn tramposos() {
        let t = Temporal::new("malos");
        let z = t.zip("malo.zip", &[("../fuera.txt", b"x"), ("/raiz.txt", b"x"), ("bien/../../fuera2.txt", b"x"), ("bien/a:b.txt", b"dos"), ("CON", b"1"), ("ok.txt", b"ok")]);
        let (d, n) = extraer(&z, &t.0, SI, NADA).unwrap();
        assert_eq!((d.clone(), n), (t.0.join("malo"), 2));
        // Lo de dentro se queda dentro, con nombres que valen en Windows.
        assert_eq!(t.hay(), ["malo", "malo.zip"]);
        assert!(!t.0.parent().unwrap().join("fuera.txt").exists() && !Path::new("/raiz.txt").exists());
        assert_eq!(std::fs::read(d.join("bien/a_b.txt")).unwrap(), b"dos");
        assert!(d.join("_CON").exists() && d.join("ok.txt").exists() && d.join("raiz.txt").exists());
        // Cortado por la mitad, vacio o que no es un ZIP.
        let b = std::fs::read(&z).unwrap();
        for (n, b) in [("corto.zip", &b[..b.len() / 2]), ("vacio.zip", b""), ("texto.zip", b"hola, no soy un zip")] {
            std::fs::write(t.0.join(n), b).unwrap();
            assert!(matches!(extraer(&t.0.join(n), &t.0, SI, NADA), Err(Fallo::Mal(_))), "{n}");
            assert!(dentro(&t.0.join(n)).is_none());
        }
        // Con el contenido cambiado se nota, y no queda nada a medias.
        let mut c = std::fs::read(t.zip("roto.zip", &[("a.txt", &[b'a'; 5000])])).unwrap();
        c[40] ^= 0x55;
        std::fs::write(t.0.join("roto.zip"), c).unwrap();
        assert!(extraer(&t.0.join("roto.zip"), &t.0, SI, NADA).is_err());
        assert!(!t.0.join("roto").exists());
    }

    #[test]
    fn nombres_seguros() {
        let n = |t: &str| seguro(t).map(|r| r.to_string_lossy().replace('\\', "/"));
        assert_eq!(n("a/b.txt").as_deref(), Some("a/b.txt"));
        assert_eq!(n("a\\b.txt").as_deref(), Some("a/b.txt"));
        assert_eq!(n("C:\\Windows\\x").as_deref(), Some("C_/Windows/x"));
        assert_eq!(n("//servidor/x").as_deref(), Some("servidor/x"));
        assert_eq!(n("./a/./b. ").as_deref(), Some("a/b. _"));
        assert_eq!(n("nul.txt").as_deref(), Some("_nul.txt"));
        for malo in ["..", "../a", "a/../b", "a\\..\\..\\b", "", "/", "."] { assert_eq!(n(malo), None, "{malo}"); }
    }

    #[test]
    fn reconoce_un_mod() {
        let t = Temporal::new("mods");
        let ficha = |n: &str, r: &str, b: &str| dentro(&t.zip(n, &[(r, b.as_bytes()), ("x.class", b"1")])).unwrap().1.lines().next().unwrap().to_owned();
        assert_eq!(ficha("a.jar", "META-INF/neoforge.mods.toml", "modLoader = \"javafml\"\n[[mods]]\nmodId=\"clara\"\nversion = \"1.2.0\"\ndisplayName='Mi mod'\n"), "Mod de NeoForge: Mi mod 1.2.0");
        assert_eq!(ficha("b.jar", "META-INF/mods.toml", "[[mods]]\nmodId=\"solo\"\nversion=\"${file.jarVersion}\""), "Mod de Forge: solo");
        assert_eq!(ficha("c.jar", "fabric.mod.json", "{\n \"id\": \"m\",\n \"version\": \"3\",\n \"name\": \"Otro\"\n}"), "Mod de Fabric: Otro 3");
        assert_eq!(ficha("d.jar", "META-INF/mods.toml", "displayName=\"ñ"), "Mod de Forge: ñ");
    }

    #[test]
    fn texto_de_un_documento() {
        assert_eq!(sin_marcas("<w:p><w:t>Ho</w:t><w:t>la &amp; a&lt;b</w:t></w:p><w:p>dos</w:p"), "Hola & a<b dos");
        let r = std::env::temp_dir().join(format!("explorador-doc-{}.docx", std::process::id()));
        let mut z = ZipWriter::new(File::create(&r).unwrap());
        for (n, t) in [("[Content_Types].xml", "secreto"), ("word/document.xml", "<w:p><w:r>con</w:r><w:r>trato</w:r></w:p>")] {
            z.start_file(n, SimpleFileOptions::default()).unwrap();
            z.write_all(t.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        let hay = |q: &str| texto_de_office(File::open(&r).unwrap(), |t| t.contains(q));
        assert!(hay("contrato") && !hay("secreto"));
        std::fs::write(&r, "no es un zip").unwrap();
        assert!(!hay("contrato"));
        std::fs::remove_file(r).unwrap();
    }
}
