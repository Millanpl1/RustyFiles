//! Leer una carpeta, ordenarla y filtrarla. Solo lee.

use crate::sistema;
use std::cell::Cell;
use std::cmp::Ordering;
use std::ffi::OsStr;
use std::path::Path;
use std::time::UNIX_EPOCH;

#[derive(Clone)]
pub struct Entrada {
    /// En una busqueda es la ruta desde la carpeta donde se busca.
    pub nombre: Box<OsStr>,
    pub tam: Cell<u64>,
    /// El tamano de una carpeta no se sabe hasta medirla.
    pub medida: Cell<bool>,
    pub fecha: i64,
    pub creada: i64,
    pub dir: bool,
    pub oculto: bool,
    /// Los que son iguales entre si llevan el mismo numero. 0: no se ha mirado.
    pub grupo: u32,
    /// De donde era, si esta en la papelera.
    pub de: Option<Box<std::path::PathBuf>>,
}

impl Entrada {
    pub fn corto(&self) -> &OsStr {
        self.de.as_ref().map_or(Path::new(&*self.nombre), |d| d).file_name().unwrap_or(&self.nombre)
    }

    /// En que carpeta esta, si no es en la que se ve: en una busqueda, o en la papelera.
    pub fn dentro(&self) -> Option<&Path> {
        self.de.as_ref().map_or(Path::new(&*self.nombre), |d| d).parent().filter(|p| !p.as_os_str().is_empty())
    }

    /// `m` es la del propio archivo, sin seguir accesos.
    pub fn new(nombre: Box<OsStr>, ruta: &Path, mut m: std::fs::Metadata) -> Self {
        let oculto = sistema::es_oculto(Path::new(&*nombre).file_name().unwrap_or(&nombre), &m);
        if m.file_type().is_symlink() {
            if let Ok(destino) = std::fs::metadata(ruta) {
                m = destino;
            }
        }
        let segundos = |t: std::io::Result<std::time::SystemTime>| t.ok().map_or(0, |t| match t.duration_since(UNIX_EPOCH) {
            Ok(d) => d.as_secs() as i64,
            Err(d) => -(d.duration().as_secs() as i64),
        });
        let (fecha, creada) = (segundos(m.modified()), segundos(m.created()));
        Entrada {
            nombre,
            tam: Cell::new(if m.is_dir() { 0 } else { m.len() }),
            medida: Cell::new(!m.is_dir()),
            fecha,
            creada,
            dir: m.is_dir(),
            oculto,
            grupo: 0,
            de: None,
        }
    }
}

/// Deja de leer si `vigente` dice que ya no hace falta (te fuiste a otra carpeta).
pub fn leer(ruta: &Path, vigente: impl Fn() -> bool) -> std::io::Result<Vec<Entrada>> {
    let mut v = vec![];
    for (i, e) in std::fs::read_dir(ruta)?.enumerate() {
        if i % 256 == 255 && !vigente() {
            break;
        }
        let Ok(e) = e else { continue };
        let Ok(m) = e.metadata() else { continue };
        v.push(Entrada::new(e.file_name().into_boxed_os_str(), &e.path(), m));
    }
    v.shrink_to_fit();
    Ok(v)
}

/// Minusculas y sin tildes, para que "cancion" encuentre "Canción".
pub fn plano(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        c => c,
    }
}

/// Como `plano`, para un texto entero. Los archivos que vienen de un Mac traen la tilde suelta.
pub fn aplanar(t: &str) -> String {
    let mut r = String::with_capacity(t.len());
    for c in t.chars() {
        match c {
            '\u{303}' if r.ends_with('n') => {
                r.pop();
                r.push('ñ');
            }
            '\u{300}'..='\u{36F}' => {}
            c => r.push(plano(c)),
        }
    }
    r
}

/// Orden natural: "toma 2" va antes que "toma 10".
pub fn comparar(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a, b);
    loop {
        let (Some(p), Some(q)) = (x.chars().next(), y.chars().next()) else {
            return x.len().cmp(&y.len()).then_with(|| a.cmp(b));
        };
        let o = if p.is_ascii_digit() && q.is_ascii_digit() {
            let cifras = |t: &str| t.bytes().take_while(u8::is_ascii_digit).count();
            let ((m, resto_x), (n, resto_y)) = (x.split_at(cifras(x)), y.split_at(cifras(y)));
            (x, y) = (resto_x, resto_y);
            let (m, n) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
            m.len().cmp(&n.len()).then_with(|| m.cmp(n))
        } else {
            (x, y) = (&x[p.len_utf8()..], &y[q.len_utf8()..]);
            plano(p).cmp(&plano(q))
        };
        if o != Ordering::Equal {
            return o;
        }
    }
}

fn por_nombre(a: &Entrada, b: &Entrada) -> Ordering {
    comparar(&a.corto().to_string_lossy(), &b.corto().to_string_lossy()).then_with(|| a.nombre.cmp(&b.nombre))
}

/// Deja la lista ya en su orden normal; asi la ventana casi no trabaja al mostrarla.
pub fn ordenar(v: &mut [Entrada]) {
    v.sort_unstable_by(|a, b| b.dir.cmp(&a.dir).then_with(|| por_nombre(a, b)));
}

#[derive(Clone, Copy, PartialEq)]
pub struct Orden {
    /// 0 nombre, 1 fecha, 2 tipo, 3 tamano, 4 creada, -1 como se encontraron.
    pub columna: i32,
    pub baja: bool,
}

pub fn extension(nombre: &OsStr) -> String {
    Path::new(nombre).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn por_extension(a: &Entrada, b: &Entrada) -> Ordering {
    let e = |x: &'_ Entrada| Path::new(&*x.nombre).extension().map(|e| e.as_encoded_bytes().to_ascii_lowercase());
    if a.dir && b.dir { Ordering::Equal } else { e(a).cmp(&e(b)) }
}

/// Lo que se escribe en la caja de filtrar: palabras del nombre, y ademas `tipo:imagen`, `>100mb`, `<1mb`,
/// `fecha:semana` y `dentro:texto` (esto ultimo, hasta el final). Windows no deja usar `:`, `<` ni `>` en un nombre.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filtro {
    palabras: Vec<String>,
    clases: Vec<i32>,
    extensiones: Vec<String>,
    mas: Option<u64>,
    menos: Option<u64>,
    desde: Option<i64>,
    /// Lo que hay que encontrar dentro del archivo.
    pub dentro: String,
}

/// La clase que se pide con `tipo:`. Vale con el principio de la palabra.
fn clase_pedida(t: &str) -> Option<i32> {
    [("carpetas", 0), ("imagenes", 1), ("fotos", 1), ("videos", 2), ("musica", 3), ("audios", 3), ("documentos", 4), ("codigo", 5), ("comprimidos", 6), ("programas", 7)]
        .into_iter().find(|(n, _)| t.len() >= 3 && n.starts_with(t.trim_end_matches('s'))).map(|(_, c)| c)
}

fn bytes_pedidos(t: &str) -> Option<u64> {
    let i = t.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').unwrap_or(t.len());
    let n: f64 = t[..i].replace(',', ".").parse().ok()?;
    let por = match &t[i..] { "" | "m" | "mb" => 1u64 << 20, "k" | "kb" => 1 << 10, "g" | "gb" => 1 << 30, "t" | "tb" => 1 << 40, "b" => 1, _ => return None };
    Some((n * por as f64) as u64)
}

impl Filtro {
    /// `hoy`: cuando empezo el dia de hoy.
    pub fn new(t: &str, hoy: i64) -> Self {
        let mut f = Self::default();
        let bajo = t.to_lowercase();
        // Al pasar a minusculas alguna letra rara cambia de largo: se busca otra vez en el original.
        let corte = bajo.find("dentro:").filter(|&i| t.is_char_boundary(i) && (i == 0 || bajo[..i].ends_with(' ')) && t.get(i..i + 7).is_some_and(|x| x.eq_ignore_ascii_case("dentro:")));
        let (t, dentro) = corte.map_or((t, ""), |i| (&t[..i], &t[i + 7..]));
        // Con una letra saldria todo.
        f.dentro = Some(aplanar(dentro.trim())).filter(|d| d.chars().count() > 1).unwrap_or_default();
        for p in t.split_whitespace().map(aplanar) {
            if let Some(v) = p.strip_prefix("tipo:") {
                match clase_pedida(v) { Some(c) => f.clases.push(c), None if !v.is_empty() => f.extensiones.push(v.trim_start_matches('.').to_owned()), None => {} }
            } else if let Some(v) = p.strip_prefix('>') {
                f.mas = bytes_pedidos(v).or(f.mas);
            } else if let Some(v) = p.strip_prefix('<') {
                f.menos = bytes_pedidos(v).or(f.menos);
            } else if let Some(v) = p.strip_prefix("fecha:") {
                const DIA: i64 = 86400;
                f.desde = match v { "hoy" => Some(hoy), "ayer" => Some(hoy - DIA), "semana" => Some(hoy - 6 * DIA), "mes" => Some(hoy - 30 * DIA), "ano" | "año" => Some(hoy - 365 * DIA), _ => f.desde };
            } else {
                f.palabras.push(p);
            }
        }
        f
    }

    /// Todo lo que se puede saber sin abrir el archivo.
    pub fn deja(&self, e: &Entrada) -> bool {
        if !self.palabras.is_empty() {
            let n = aplanar(&e.corto().to_string_lossy());
            if !self.palabras.iter().all(|p| n.contains(p.as_str())) { return false; }
        }
        if !self.clases.is_empty() || !self.extensiones.is_empty() {
            let c = clase(e.corto(), e.dir).0;
            if !self.clases.contains(&c) && (e.dir || !self.extensiones.contains(&extension(e.corto()))) { return false; }
        }
        if (self.mas.is_some() || self.menos.is_some()) && !e.medida.get() { return false; }
        self.mas.is_none_or(|m| e.tam.get() > m) && self.menos.is_none_or(|m| e.tam.get() < m)
            && self.desde.is_none_or(|d| e.fecha >= d) && (self.dentro.is_empty() || !e.dir)
    }
}

/// El titulo del grupo de una fila, segun por que columna esta ordenada la lista.
pub fn grupo(e: &Entrada, columna: i32, hoy: i64) -> String {
    const DIA: i64 = 86400;
    if e.dir && columna != 1 && columna != 4 && !e.medida.get() { return "Carpetas".into(); }
    match columna {
        1 | 4 => {
            let f = if columna == 1 { e.fecha } else { e.creada };
            match hoy - f {
                d if d <= 0 => "Hoy",
                d if d <= DIA => "Ayer",
                d if d <= 6 * DIA => "Esta semana",
                d if d <= 30 * DIA => "Este mes",
                d if d <= 365 * DIA => "Este año",
                _ => "Hace más de un año",
            }.into()
        }
        2 => clase(e.corto(), e.dir).1,
        3 => match e.tam.get() {
            t if t >= 1 << 30 => "Más de 1 GB",
            t if t >= 100 << 20 => "Más de 100 MB",
            t if t >= 10 << 20 => "Más de 10 MB",
            t if t >= 1 << 20 => "Más de 1 MB",
            _ => "Menos de 1 MB",
        }.into(),
        0 => match e.corto().to_string_lossy().chars().next() {
            Some(c) if c.is_alphabetic() => plano(c).to_uppercase().collect(),
            Some(c) if c.is_numeric() => "0-9".into(),
            _ => "Símbolos".into(),
        },
        _ => String::new(),
    }
}

/// Indices de lo que se ve, ya filtrado y ordenado. Las carpetas van primero, salvo con `mezcla`.
pub fn vista(v: &[Entrada], filtro: &Filtro, ocultos: bool, orden: Orden, mezcla: bool) -> Vec<u32> {
    let mut r: Vec<u32> = (0..v.len() as u32)
        .filter(|&i| {
            let e = &v[i as usize];
            if e.oculto && !ocultos {
                return false;
            }
            filtro.deja(e)
        })
        .collect();
    if orden.columna < 0 {
        return r;
    }
    r.sort_unstable_by(|&a, &b| {
        let (a, b) = (&v[a as usize], &v[b as usize]);
        let o = match orden.columna {
            1 => a.fecha.cmp(&b.fecha),
            2 => por_extension(a, b),
            3 => a.tam.get().cmp(&b.tam.get()),
            4 => a.creada.cmp(&b.creada),
            _ => por_nombre(a, b),
        };
        let o = if orden.baja { o.reverse() } else { o };
        // Por fecha, lo mas nuevo va arriba sea carpeta o archivo: si no, lo recien descargado queda debajo de todas las carpetas.
        if mezcla || matches!(orden.columna, 1 | 4) { o } else { b.dir.cmp(&a.dir).then(o) }.then_with(|| por_nombre(a, b))
    });
    r.shrink_to_fit();
    r
}

/// (clase para el icono, texto de la columna Tipo)
pub fn clase(nombre: &OsStr, dir: bool) -> (i32, String) {
    if dir {
        return (0, "Carpeta".into());
    }
    let e = extension(nombre);
    let c = match e.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" | "psd" | "heic" | "avif" => 1,
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" => 2,
        "mp3" | "flac" | "ogg" | "wav" | "m4a" | "aac" | "opus" => 3,
        "pdf" | "doc" | "docx" | "txt" | "md" | "xls" | "xlsx" | "ppt" | "pptx" | "csv" => 4,
        "rs" | "java" | "js" | "ts" | "py" | "json" | "toml" | "html" | "css" | "xml" | "c" | "cpp" | "slint" | "gradle" => 5,
        "zip" | "rar" | "7z" | "tar" | "gz" | "jar" | "mcpack" | "mcaddon" | "mcworld" | "mctemplate" | "mrpack" | "cbz" => 6,
        "exe" | "msi" | "bat" | "cmd" | "ps1" | "lnk" | "dll" => 7,
        _ => 8,
    };
    (c, if e.is_empty() { "Archivo".into() } else { e.to_uppercase() })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn e(n: &str, tam: u64, dir: bool, oculto: bool) -> Entrada {
        Entrada { nombre: OsStr::new(n).into(), tam: Cell::new(tam), medida: Cell::new(!dir), fecha: tam as i64, creada: -(tam as i64), dir, oculto, grupo: 0, de: None }
    }
    fn nombres(v: &[Entrada], r: Vec<u32>) -> Vec<String> {
        r.into_iter().map(|i| v[i as usize].nombre.to_string_lossy().into_owned()).collect()
    }
    const NOMBRE: Orden = Orden { columna: 0, baja: false };

    #[test]
    fn numeros_en_orden_natural() {
        let v = [e("toma 10.mp4", 1, false, false), e("Toma 2.mp4", 2, false, false), e("toma 010.mp4", 3, false, false), e("zeta", 0, true, false)];
        assert_eq!(nombres(&v, vista(&v, &Filtro::new("", 0), false, NOMBRE, false)), ["zeta", "Toma 2.mp4", "toma 010.mp4", "toma 10.mp4"]);
    }

    #[test]
    fn filtro_sin_tildes_ni_mayusculas() {
        let v = [e("Canción Final.mp3", 1, false, false), e("otra.mp3", 2, false, false)];
        assert_eq!(nombres(&v, vista(&v, &Filtro::new("final CANCION", 0), false, NOMBRE, false)), ["Canción Final.mp3"]);
        assert!(vista(&v, &Filtro::new("nada", 0), false, NOMBRE, false).is_empty());
        let mac = [e("An\u{303}o cancio\u{301}n.txt", 1, false, false)];
        assert_eq!(vista(&mac, &Filtro::new("año canción", 0), false, NOMBRE, false).len(), 1);
    }

    #[test]
    fn ocultos_solo_si_se_piden() {
        let v = [e("a", 1, false, true), e("b", 2, false, false)];
        assert_eq!(vista(&v, &Filtro::new("", 0), false, NOMBRE, false).len(), 1);
        assert_eq!(vista(&v, &Filtro::new("", 0), true, NOMBRE, false).len(), 2);
    }

    #[test]
    fn por_tamano_con_carpetas_primero() {
        let v = [e("a", 5, false, false), e("b", 9, false, false), e("c", 0, true, false)];
        assert_eq!(nombres(&v, vista(&v, &Filtro::new("", 0), false, Orden { columna: 3, baja: true }, false)), ["c", "b", "a"]);
    }

    #[test]
    fn lo_que_mas_ocupa_mezcla_carpetas_y_archivos() {
        let v = [e("a", 5, false, false), e("b", 9, false, false), e("c", 7, true, false)];
        assert_eq!(nombres(&v, vista(&v, &Filtro::new("", 0), false, Orden { columna: 3, baja: true }, true)), ["b", "c", "a"]);
        assert_eq!(nombres(&v, vista(&v, &Filtro::new("", 0), false, Orden { columna: -1, baja: false }, false)), ["a", "b", "c"]);
    }

    #[test]
    fn comparar_es_un_orden_total() {
        let n = ["a1", "a01", "A1", "a", "a10", "a2", "á2", "b", "", "1", "01", "a1b", "a01a"];
        for x in n {
            for y in n {
                assert_eq!(comparar(x, y), comparar(y, x).reverse(), "{x} {y}");
                for z in n {
                    if comparar(x, y).is_le() && comparar(y, z).is_le() {
                        assert!(comparar(x, z).is_le(), "{x} {y} {z}");
                    }
                }
            }
        }
    }

    /// Cuanto tarda en ordenar y filtrar carpetas enormes (cargo test --profile rapido -- --nocapture tiempos).
    #[test]
    fn tiempos() {
        let n = if cfg!(debug_assertions) { 2_000 } else { 200_000 };
        let mut v: Vec<_> = (0..n).map(|i| e(&format!("Archivo número {} parte {}.txt", (i * 7919) % n, i % 13), i as u64, i % 50 == 0, false)).collect();
        let t = std::time::Instant::now();
        ordenar(&mut v);
        println!("orden inicial (en segundo plano): {:?}", t.elapsed());
        for (que, filtro, columna) in [("nombre", "", 0), ("fecha", "", 1), ("tipo", "", 2), ("filtro", "numero 77", 0)] {
            let t = std::time::Instant::now();
            let r = vista(&v, &Filtro::new(filtro, 0), false, Orden { columna, baja: false }, false);
            println!("{que}: {} filas en {:?}", r.len(), t.elapsed());
        }
    }

    #[test]
    fn filtros_especiales() {
        const MB: u64 = 1 << 20;
        let v = [e("Fotos", 0, true, false), e("playa.JPG", 3 * MB, false, false), e("cine.mkv", 900 * MB, false, false), e("tesis.docx", 40, false, false), e("mapa.blend", 2 * MB, false, false)];
        let ver = |f: &str| nombres(&v, vista(&v, &Filtro::new(f, 0), false, NOMBRE, false));
        assert_eq!(ver("tipo:imagen"), ["playa.JPG"]);
        assert_eq!(ver("Tipo:Imágenes"), ["playa.JPG"]);
        assert_eq!(ver("tipo:vídeo"), ["cine.mkv"]);
        assert_eq!(ver("tipo:carpeta"), ["Fotos"]);
        assert_eq!(ver("tipo:foto tipo:doc"), ["playa.JPG", "tesis.docx"]);
        assert_eq!(ver("tipo:blend"), ["mapa.blend"]);
        assert_eq!(ver("tipo:.jpg play"), ["playa.JPG"]);
        assert_eq!(ver(">100mb"), ["cine.mkv"]);
        assert_eq!(ver(">1mb <1gb a"), ["mapa.blend", "playa.JPG"]);
        assert_eq!(ver("<1kb"), ["tesis.docx"]);
        assert_eq!(ver(">2,5"), ["cine.mkv", "playa.JPG"]);
        // A medio escribir no esconde nada.
        for f in ["tipo:", ">", "<", "fecha:", "fecha:se", ">x"] { assert_eq!(ver(f).len(), 5, "{f}"); }
        assert_eq!(nombres(&v, vista(&v, &Filtro::new("fecha:hoy", 50), false, NOMBRE, false)), ["cine.mkv", "mapa.blend", "playa.JPG"]);
        let f = Filtro::new("tesis DENTRO: Año dos ", 0);
        assert_eq!((f.dentro.as_str(), f.palabras.as_slice()), ("año dos", ["tesis".to_string()].as_slice()));
        assert_eq!(Filtro::new("adentro:x", 0).dentro, "");
        for raro in ["İİİ dentro:x", "ẞdentro:", "dentro:dentro:ñ", "> < : tipo::"] { Filtro::new(raro, 0); }
    }

    #[test]
    fn grupos_y_creada() {
        let dia = 86400;
        let con = |fecha: i64| Entrada { fecha, creada: fecha, ..e("x.txt", 5, false, false) };
        let g = |f: i64| grupo(&con(f), 1, 1000 * dia);
        assert_eq!([g(1000 * dia + 5), g(1000 * dia - 5), g(995 * dia), g(980 * dia), g(700 * dia), g(0)], ["Hoy", "Ayer", "Esta semana", "Este mes", "Este año", "Hace más de un año"]);
        assert_eq!(grupo(&e("Ángel", 0, false, false), 0, 0), "A");
        assert_eq!(grupo(&e("x", 0, true, false), 3, 0), "Carpetas");
        let v = [e("viejo", 9, false, false), e("nuevo", 1, false, false)];
        assert_eq!(nombres(&v, vista(&v, &Filtro::default(), false, Orden { columna: 4, baja: true }, false)), ["nuevo", "viejo"]);
    }
}
