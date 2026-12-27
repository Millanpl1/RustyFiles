//! Vista previa: imagenes pequenas, el principio de los textos y datos basicos.

use crate::{sistema, tamano, zips};
use image::{DynamicImage, metadata::Orientation};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::{Condvar, Mutex};

const TEXTO: u64 = 16 * 1024;
/// Lo maximo que puede ocupar una imagen mientras se abre. Alcanza para una de 8K.
const TOPE: usize = 128 * 1024 * 1024;

#[derive(Default)]
pub struct Previa {
    pub datos: String,
    pub texto: String,
    pub imagen: Option<(Vec<u8>, u32, u32)>,
}

/// Memoria que se esta usando para abrir imagenes. Las pequenas se abren a la vez; una grande espera a estar sola.
static EN_USO: Mutex<usize> = Mutex::new(0);
static LIBRE: Condvar = Condvar::new();
const PRESUPUESTO: usize = 64 * 1024 * 1024;

struct Reserva(usize);

fn reservar(bytes: usize) -> Reserva {
    let n = bytes.min(PRESUPUESTO);
    let u = EN_USO.lock().unwrap_or_else(|e| e.into_inner());
    *LIBRE.wait_while(u, |u| *u + n > PRESUPUESTO).unwrap_or_else(|e| e.into_inner()) += n;
    Reserva(n)
}

impl Drop for Reserva {
    fn drop(&mut self) {
        *EN_USO.lock().unwrap_or_else(|e| e.into_inner()) -= self.0;
        LIBRE.notify_all();
    }
}

/// `caja`: sitio disponible para la imagen, en pixeles de pantalla.
pub fn preparar(ruta: &Path, caja: (u32, u32), vigente: impl Fn() -> bool) -> Option<Previa> {
    let mut p = Previa::default();
    let m = match std::fs::metadata(ruta) {
        Ok(m) => m,
        Err(e) => {
            p.datos = crate::explicar(&e);
            return Some(p);
        }
    };
    if m.is_dir() {
        p.datos = match std::fs::read_dir(ruta) {
            Ok(d) => match d.take(10_001).count() {
                10_001 => "Más de 10 000 elementos".into(),
                1 => "1 elemento".into(),
                n => format!("{n} elementos"),
            },
            Err(e) => crate::explicar(&e),
        };
        return Some(p);
    }
    p.datos = tamano(m.len());
    if sistema::solo_en_la_nube(&m) {
        p.datos += "\nEstá solo en la nube. No lo abro para no descargarlo.";
        return Some(p);
    }
    if !m.is_file() {
        return Some(p);
    }
    let ext = ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if es_imagen(&ext) {
        if !vigente() {
            return None;
        }
        // Un archivo danado puede hacer fallar al decodificador: eso no debe cerrar el programa.
        match std::panic::catch_unwind(|| abrir_imagen(ruta, caja)) {
            Ok(Ok((ancho, alto, img))) => {
                p.datos += &format!("\n{ancho} × {alto} px");
                p.imagen = Some(img);
            }
            Ok(Err(Fallo::Grande)) => p.datos += "\nEs demasiado grande para verla aquí sin gastar mucha memoria.",
            _ => p.datos += "\nLa imagen está dañada o no es de un tipo que conozca.",
        }
        return Some(p);
    }
    if zips::es_zip(&ext) {
        if let Ok(Some((datos, texto))) = std::panic::catch_unwind(|| zips::dentro(ruta)) {
            p.datos += &format!("\n{datos}");
            p.texto = texto;
        } else {
            p.datos += "\nEstá dañado o no es un ZIP de verdad.";
        }
        return Some(p);
    }
    let mut b = Vec::new();
    match File::open(ruta).and_then(|f| f.take(TEXTO).read_to_end(&mut b)) {
        Ok(_) => p.texto = como_texto(&b).unwrap_or_default(),
        Err(e) => p.datos += &format!("\n{}", crate::explicar(&e)),
    }
    Some(p)
}

/// Las que abre la app por si misma.
pub fn es_imagen(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "jfif" | "gif" | "webp" | "bmp")
}

/// Para la cuadricula. `None` si no se puede.
pub fn miniatura(ruta: &Path, lado: u32) -> Option<Pixeles> {
    if std::fs::metadata(ruta).is_ok_and(|m| sistema::solo_en_la_nube(&m)) {
        return None;
    }
    std::panic::catch_unwind(|| abrir_imagen(ruta, (lado, lado)).ok()).ok().flatten().map(|r| r.2)
}

pub type Pixeles = (Vec<u8>, u32, u32);

pub enum Fallo {
    Grande,
    Otro,
}

impl From<image::ImageError> for Fallo {
    fn from(e: image::ImageError) -> Self {
        if matches!(e, image::ImageError::Limits(_)) { Fallo::Grande } else { Fallo::Otro }
    }
}

impl From<std::io::Error> for Fallo {
    fn from(_: std::io::Error) -> Self {
        Fallo::Otro
    }
}

/// Una imagen abierta, sin girar: tamano original, como hay que girarla y sus puntos.
/// Con `caja`, una foto JPEG puede venir ya reducida, sin bajar de esa medida.
pub fn decodificar(ruta: &Path, caja: Option<(u32, u32)>, tope: usize) -> Result<(u32, u32, Orientation, DynamicImage), Fallo> {
    use image::ImageDecoder;
    let mut l = image::ImageReader::open(ruta)?.with_guessed_format()?;
    if l.format() == Some(image::ImageFormat::Jpeg) {
        return abrir_jpeg(l.into_inner(), caja, tope);
    }
    let mut limite = image::Limits::default();
    limite.max_alloc = Some(tope as u64);
    l.limits(limite);
    let mut d = l.into_decoder()?;
    let (w, h) = d.dimensions();
    if d.total_bytes() > tope as u64 {
        return Err(Fallo::Grande);
    }
    let _r = reservar(d.total_bytes() as usize);
    let giro = d.orientation().unwrap_or(Orientation::NoTransforms);
    Ok((w, h, giro, DynamicImage::from_decoder(d)?))
}

pub fn de_lado(giro: Orientation) -> bool {
    matches!(giro, Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH)
}

/// Devuelve el tamano original y la imagen ya ajustada a `caja`.
fn abrir_imagen(ruta: &Path, caja: (u32, u32)) -> Result<(u32, u32, Pixeles), Fallo> {
    let (w, h, giro, mut img) = decodificar(ruta, Some(caja), TOPE)?;
    let de_lado = de_lado(giro);
    let (w, h) = if de_lado { (h, w) } else { (w, h) };
    if img.width() == 0 || img.height() == 0 {
        return Err(Fallo::Otro);
    }
    // Se reduce antes de girar, para girar poco.
    let (cw, ch) = if de_lado { (caja.1, caja.0) } else { caja };
    let (iw, ih) = (img.width(), img.height());
    let veces = (cw / iw).min(ch / ih).min(16);
    if iw > cw || ih > ch {
        img = img.thumbnail(cw, ch);
    } else if iw.max(ih) <= 64 && veces > 1 {
        // Iconos y texturas pequenas: ampliados con el pixel nitido.
        img = img.resize_exact(iw * veces, ih * veces, image::imageops::FilterType::Nearest);
    }
    img.apply_orientation(giro);
    let r = img.into_rgba8();
    let (rw, rh) = r.dimensions();
    Ok((w, h, (r.into_raw(), rw, rh)))
}

/// Una foto se abre ya reducida (hasta 8 veces por lado): gasta una fraccion de la memoria.
fn abrir_jpeg(r: impl Read, caja: Option<(u32, u32)>, tope: usize) -> Result<(u32, u32, Orientation, DynamicImage), Fallo> {
    use jpeg_decoder::{Decoder, PixelFormat};
    let mut d = Decoder::new(r);
    d.set_max_decoding_buffer_size(tope);
    let mal = |_| Fallo::Otro;
    d.read_info().map_err(mal)?;
    let i = d.info().ok_or(Fallo::Otro)?;
    // El limite de arriba no cuenta los datos intermedios, que son hasta tres bytes por punto.
    if i.width as usize * i.height as usize * 3 > 4 * tope {
        return Err(Fallo::Grande);
    }
    let _r = reservar(i.width as usize * i.height as usize * 2);
    let (mut w, mut h) = (i.width, i.height);
    if let Some(c) = caja {
        let lado = c.0.max(c.1).clamp(1, 4096) as u16;
        (w, h) = d.scale(lado, lado).map_err(mal)?;
    }
    let px = d.decode().map_err(mal)?;
    let giro = d.exif_data().and_then(Orientation::from_exif_chunk).unwrap_or(Orientation::NoTransforms);
    let (w, h) = (w as u32, h as u32);
    let img = match i.pixel_format {
        PixelFormat::L8 => image::GrayImage::from_raw(w, h, px).map(DynamicImage::from),
        PixelFormat::RGB24 => image::RgbImage::from_raw(w, h, px).map(DynamicImage::from),
        PixelFormat::L16 => {
            let alto = px.chunks_exact(2).map(|c| u16::from_ne_bytes([c[0], c[1]]).to_be_bytes()[0]).collect();
            image::GrayImage::from_raw(w, h, alto).map(DynamicImage::from)
        }
        // Las de imprenta: cuanta tinta lleva cada punto.
        PixelFormat::CMYK32 => {
            let rgb = px.chunks_exact(4).flat_map(|c| [0, 1, 2].map(|k| ((255 - c[k] as u16) * (255 - c[3] as u16) / 255) as u8)).collect();
            image::RgbImage::from_raw(w, h, rgb).map(DynamicImage::from)
        }
    };
    Ok((i.width.into(), i.height.into(), giro, img.ok_or(Fallo::Otro)?))
}

fn utf16(b: &[u8], f: fn([u8; 2]) -> u16) -> String {
    String::from_utf16_lossy(&b.chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>())
}

/// `None` si no parece texto.
fn como_texto(b: &[u8]) -> Option<String> {
    let t = if let Some(r) = b.strip_prefix(&[0xFF, 0xFE]) {
        utf16(r, u16::from_le_bytes)
    } else if let Some(r) = b.strip_prefix(&[0xFE, 0xFF]) {
        utf16(r, u16::from_be_bytes)
    } else {
        if b.is_empty() || b.contains(&0) {
            return None;
        }
        let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
        match std::str::from_utf8(b) {
            Ok(s) => s.to_owned(),
            // Cortado a mitad de una letra.
            Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned(),
            // Textos antiguos de Windows.
            Err(_) => b.iter().map(|&c| c as char).collect(),
        }
    };
    let raros = t.chars().filter(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')).count();
    if raros * 20 > t.chars().count() {
        return None;
    }
    // Lo que cabe en el panel; mas solo gastaria al dibujar.
    let mut r = String::new();
    for l in t.lines().take(60) {
        if r.len() > 5000 {
            break;
        }
        r.extend(l.chars().take(240).flat_map(|c| match c {
            '\t' => "    ".chars().collect::<Vec<_>>(),
            c if c.is_control() => vec![],
            c => vec![c],
        }));
        r.push('\n');
    }
    r.truncate(r.trim_end().len());
    Some(r)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn distingue_texto_de_binario() {
        assert_eq!(como_texto("hola\tñ\nfin".as_bytes()).unwrap(), "hola    ñ\nfin");
        assert_eq!(como_texto(b"a\xF1o").unwrap(), "año");
        assert_eq!(como_texto(&[0xFF, 0xFE, b'o', 0, b'k', 0]).unwrap(), "ok");
        assert_eq!(como_texto(&[0xFE, 0xFF, 0, b'o', 0, b'k']).unwrap(), "ok");
        assert_eq!(como_texto(&"ñ".as_bytes()[..1]).unwrap(), "");
        assert!(como_texto(&[1, 2, 0, 4]).is_none());
        assert!(como_texto(&[1, 2, 3, 4]).is_none());
        assert!(como_texto(b"").is_none());
    }

    /// Con EXPLORADOR_RAROS=carpeta pasa por todo lo que haya dentro: nada debe cerrar el programa.
    #[test]
    fn archivos_raros() {
        let Some(raiz) = std::env::var_os("EXPLORADOR_RAROS") else { return };
        let mut pila = vec![std::path::PathBuf::from(raiz)];
        let (mut n, mut fallos, mut lenta) = (0, vec![], (std::time::Duration::ZERO, String::new()));
        while let Some(d) = pila.pop() {
            for e in crate::carpeta::leer(&d, || true).unwrap_or_default() {
                let r = d.join(&*e.nombre);
                let t = std::time::Instant::now();
                match std::panic::catch_unwind(|| preparar(&r, (300, 340), || true)) {
                    Ok(Some(p)) => {
                        assert!(p.texto.len() < 8_000);
                        if let Some((px, w, h)) = p.imagen {
                            assert!(w <= 300 && h <= 340 && w > 0 && h > 0, "{r:?} {w}x{h}");
                            assert_eq!(px.len(), (w * h * 4) as usize);
                        }
                    }
                    _ => fallos.push(r.clone()),
                }
                if t.elapsed() > lenta.0 { lenta = (t.elapsed(), r.to_string_lossy().into_owned()); }
                n += 1;
                if e.dir && !r.is_symlink() { pila.push(r); }
            }
        }
        println!("{n} archivos, la mas lenta {lenta:?}");
        assert!(fallos.is_empty(), "se cayo con {fallos:#?}");
    }
}
