//! Ver una imagen en grande. Se dibuja aqui, y no en Slint, para que al alejarla no salga dentada
//! y al acercarla se vea suave, o con el pixel nitido si es mucho.

use crate::previa::{self, Fallo};
use image::{DynamicImage, metadata::Orientation};
use slint::{Rgb8Pixel, SharedPixelBuffer};
use std::path::Path;

/// Lo maximo que puede ocupar una imagen abierta aqui: unos 64 millones de puntos.
const TOPE: usize = 256 * 1024 * 1024;

struct Nivel {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

/// La imagen y sus copias a la mitad, un cuarto... Para verla pequena se parte de la mas cercana.
pub struct Foto {
    canales: usize,
    niveles: Vec<Nivel>,
    /// Tamano original, ya girada.
    pub w: u32,
    pub h: u32,
}

fn mitad(n: &Nivel, c: usize) -> Nivel {
    let (w, h) = (n.w.div_ceil(2), n.h.div_ceil(2));
    let mut px = Vec::with_capacity(w * h * c);
    for y in 0..h {
        let (a, b) = (y * 2, (y * 2 + 1).min(n.h - 1));
        for x in 0..w {
            let (l, r) = (x * 2, (x * 2 + 1).min(n.w - 1));
            for k in 0..c {
                let p = |x: usize, y: usize| n.px[(y * n.w + x) * c + k] as u16;
                px.push(((p(l, a) + p(r, a) + p(l, b) + p(r, b) + 2) / 4) as u8);
            }
        }
    }
    Nivel { w, h, px }
}

impl Foto {
    pub fn new(img: DynamicImage, w: u32, h: u32) -> Self {
        let (iw, ih) = (img.width() as usize, img.height() as usize);
        let canales = if img.color().has_alpha() { 4 } else { 3 };
        let px = if canales == 4 { img.into_rgba8().into_raw() } else { img.into_rgb8().into_raw() };
        let mut niveles = vec![Nivel { w: iw, h: ih, px }];
        while niveles.last().is_some_and(|n| n.w.max(n.h) > 512) {
            niveles.push(mitad(&niveles[niveles.len() - 1], canales));
        }
        Self { canales, niveles, w, h }
    }

    /// A ese zoom se notaria que se abrio reducida.
    pub fn falta_detalle(&self, z: f32) -> bool {
        let n = self.niveles[0].w as f32 / self.w as f32;
        n < 0.999 && z > n * 1.05
    }

    /// Un cuarto de vuelta hacia la derecha. Solo lo que se ve: el archivo no cambia.
    pub fn girar(&mut self) {
        let c = self.canales;
        for n in &mut self.niveles {
            let (w, h) = (n.h, n.w);
            let mut px = Vec::with_capacity(n.px.len());
            for y in 0..h {
                for x in 0..w {
                    let i = ((n.h - 1 - x) * n.w + y) * c;
                    px.extend_from_slice(&n.px[i..i + c]);
                }
            }
            *n = Nivel { w, h, px };
        }
        std::mem::swap(&mut self.w, &mut self.h);
    }

    /// La parte que se ve en una ventana de `vw` x `vh`, con el punto (cx, cy) de la imagen en el centro.
    /// `z`: pixeles de pantalla por cada punto de la imagen.
    pub fn pintar(&self, cx: f32, cy: f32, z: f32, vw: u32, vh: u32, fondo: [u8; 3]) -> SharedPixelBuffer<Rgb8Pixel> {
        let mut b = SharedPixelBuffer::<Rgb8Pixel>::new(vw.max(1), vh.max(1));
        let (vw, vh) = (b.width() as usize, b.height() as usize);
        let escala = |n: &Nivel| n.w as f32 / self.w as f32;
        let n = self.niveles.iter().rev().find(|n| escala(n) >= z * 0.99).unwrap_or(&self.niveles[0]);
        let nitido = z / escala(n) >= 3.0;
        // De cada columna y fila de la pantalla: entre que dos puntos cae, y cuanto pesa el segundo (de 0 a 256).
        let eje = |largo: usize, centro: f32, total: u32, m: usize| -> Vec<Option<(usize, usize, u32)>> {
            let e = m as f32 / total as f32;
            (0..largo).map(|s| {
                let p = centro + (s as f32 + 0.5 - largo as f32 / 2.0) / z;
                if p < 0.0 || p >= total as f32 {
                    return None;
                }
                if nitido {
                    let i = ((p * e) as usize).min(m - 1);
                    return Some((i, i, 0));
                }
                let u = (p * e - 0.5).max(0.0);
                let i = (u as usize).min(m - 1);
                Some((i, (i + 1).min(m - 1), ((u - i as f32) * 256.0) as u32))
            }).collect()
        };
        let (ex, ey) = (eje(vw, cx, self.w, n.w), eje(vh, cy, self.h, n.h));
        let c = self.canales;
        let hilos = if vw * vh < 200_000 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 6) };
        let alto = vh.div_ceil(hilos);
        let tira = |y0: usize, filas: &mut [Rgb8Pixel]| {
            for (y, fila) in filas.chunks_exact_mut(vw).enumerate() {
                let Some((a, b, fy)) = ey[y0 + y] else {
                    fila.fill(fondo.into());
                    continue;
                };
                let (ra, rb) = (&n.px[a * n.w * c..(a + 1) * n.w * c], &n.px[b * n.w * c..(b + 1) * n.w * c]);
                for (x, (p, e)) in fila.iter_mut().zip(&ex).enumerate() {
                    let Some((l, r, fx)) = *e else {
                        *p = fondo.into();
                        continue;
                    };
                    let v = |k: usize| {
                        let arriba = ra[l * c + k] as u32 * (256 - fx) + ra[r * c + k] as u32 * fx;
                        let abajo = rb[l * c + k] as u32 * (256 - fx) + rb[r * c + k] as u32 * fx;
                        (arriba * (256 - fy) + abajo * fy + 32768) >> 16
                    };
                    let mut q = [v(0), v(1), v(2)];
                    if c == 4 {
                        // Lo transparente se ve sobre cuadritos.
                        let t = if (x / 10 + (y0 + y) / 10) % 2 == 0 { 58 } else { 74 };
                        let al = v(3);
                        q = q.map(|k| (k * al + t * (255 - al)) / 255);
                    }
                    *p = Rgb8Pixel::new(q[0] as u8, q[1] as u8, q[2] as u8);
                }
            }
        };
        let px = b.make_mut_slice();
        if hilos == 1 {
            tira(0, px);
        } else {
            std::thread::scope(|s| {
                for (i, t) in px.chunks_mut(vw * alto).enumerate() {
                    let tira = &tira;
                    s.spawn(move || tira(i * alto, t));
                }
            });
        }
        b
    }
}

/// `caja`: basta con esa medida. Sin ella, con todo el detalle.
pub fn abrir(ruta: &Path, caja: Option<(u32, u32)>) -> Result<Foto, String> {
    let r = std::panic::catch_unwind(|| {
        let (w, h, giro, mut img) = previa::decodificar(ruta, caja, TOPE)?;
        if img.width() == 0 || img.height() == 0 {
            return Err(Fallo::Otro);
        }
        let (w, h) = if previa::de_lado(giro) { (h, w) } else { (w, h) };
        if giro != Orientation::NoTransforms {
            img.apply_orientation(giro);
        }
        Ok(Foto::new(img, w, h))
    });
    match r {
        Ok(Ok(f)) => Ok(f),
        Ok(Err(Fallo::Grande)) => Err("Es demasiado grande para verla aquí sin gastar mucha memoria".into()),
        _ => Err("La imagen está dañada o no es de un tipo que conozca".into()),
    }
}

/// Va dando los cuadros de un GIF, a su ritmo, hasta que `cuadro` diga que no.
pub fn animar(ruta: &Path, mut cuadro: impl FnMut(Foto) -> bool) {
    use image::AnimationDecoder;
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        loop {
            let Ok(f) = std::fs::File::open(ruta) else { return };
            let Ok(d) = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(f)) else { return };
            let mut n = 0;
            let mut t = std::time::Instant::now();
            for c in d.into_frames() {
                let Ok(c) = c else { break };
                let espera = std::time::Duration::from(c.delay());
                // Los navegadores tambien frenan los que piden ir demasiado rapido.
                let espera = if espera.as_millis() < 20 { std::time::Duration::from_millis(100) } else { espera };
                let b = c.into_buffer();
                let (w, h) = b.dimensions();
                if w as usize * h as usize * 4 > 40 << 20 || !cuadro(Foto::new(b.into(), w, h)) {
                    return;
                }
                n += 1;
                std::thread::sleep(espera.saturating_sub(t.elapsed()));
                t = std::time::Instant::now();
            }
            if n < 2 {
                return;
            }
        }
    }));
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use image::{Rgb, RgbImage};

    /// Roja a la izquierda, azul a la derecha, y una raya blanca arriba.
    fn foto(w: u32, h: u32) -> Foto {
        Foto::new(RgbImage::from_fn(w, h, |x, y| Rgb(if y < h / 4 { [255; 3] } else if x < w / 2 { [200, 0, 0] } else { [0, 0, 200] })).into(), w, h)
    }

    #[test]
    fn se_ve_lo_que_toca() {
        let f = foto(800, 400);
        assert_eq!(f.niveles.len(), 2);
        let p = |b: &SharedPixelBuffer<Rgb8Pixel>, x: u32, y: u32| { let c = b.as_slice()[(y * b.width() + x) as usize]; [c.r, c.g, c.b] };
        for z in [0.05, 0.25, 0.5, 0.77, 1.0, 2.5, 8.0] {
            let b = f.pintar(400.0, 200.0, z, 300, 200, [9; 3]);
            assert_eq!((p(&b, 147, 100), p(&b, 153, 100)), ([200, 0, 0], [0, 0, 200]), "{z}");
        }
        // Entera en 400 x 300: con fondo arriba y abajo.
        let b = f.pintar(400.0, 200.0, 0.5, 400, 300, [9; 3]);
        assert_eq!((p(&b, 5, 10), p(&b, 5, 60), p(&b, 5, 245), p(&b, 5, 255)), ([9; 3], [255; 3], [200, 0, 0], [9; 3]));
    }

    #[test]
    fn girar_cuatro_veces_la_deja_igual() {
        let mut f = foto(700, 300);
        let antes = f.niveles[0].px.clone();
        f.girar();
        assert_eq!((f.w, f.h, f.niveles[0].w), (300, 700, 300));
        // La raya de arriba pasa a la derecha.
        let i = (100 * 300 + 299) * 3;
        assert_eq!(f.niveles[0].px[i..i + 3], [255; 3]);
        for _ in 0..3 { f.girar(); }
        assert!(f.niveles[0].px == antes);
    }

    #[test]
    fn medidas_imposibles_no_fallan() {
        for (w, h) in [(1, 1), (1, 3000), (3000, 1), (513, 2)] {
            let f = foto(w, h);
            for z in [0.001, 0.3, 1.0, 40.0] {
                for (cx, cy) in [(0.0, 0.0), (w as f32, h as f32), (-1e6, 1e6), (f32::NAN, 0.0)] {
                    for (vw, vh) in [(0, 0), (1, 1), (700, 500)] {
                        f.pintar(cx, cy, z, vw, vh, [0; 3]);
                    }
                }
            }
        }
    }

    /// cargo test --profile rapido -- --nocapture ritmo
    #[test]
    fn ritmo() {
        let f = foto(4000, 3000);
        for (w, h) in [(1920, 1080), (2560, 1440)] {
            for z in [0.36, 0.7, 1.7, 6.0] {
                let t = std::time::Instant::now();
                for _ in 0..5 { f.pintar(2000.0, 1500.0, z, w, h, [0; 3]); }
                println!("{w}x{h} a {z}: {:?} por cuadro", t.elapsed() / 5);
            }
        }
    }
}
