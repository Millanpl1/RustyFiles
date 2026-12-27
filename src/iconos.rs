//! Iconos en SVG, dibujados una sola vez al tamano exacto de la pantalla.
//! Slint volveria a dibujar cada SVG en cada fotograma de una animacion.

use slint::{Image, SharedPixelBuffer};

/// Trazos blancos: la interfaz les pone color.
const TRAZOS: [&str; 23] = [
    r#"<path d="M12 4.8 6.8 10l5.2 5.2"/>"#,
    r#"<path d="M8 4.8 13.2 10 8 15.2"/>"#,
    r#"<path d="M10 15.6V4.8M5.2 9.2 10 4.4l4.8 4.8"/>"#,
    r#"<path d="M10 4.8v10.4M4.8 10h10.4"/>"#,
    r#"<path d="m5.4 5.4 9.2 9.2m0-9.2-9.2 9.2"/>"#,
    r#"<circle cx="8.8" cy="8.8" r="4.8"/><path d="m12.4 12.4 3.8 3.8"/>"#,
    r#"<path d="M2.6 10S5.2 5.2 10 5.2 17.4 10 17.4 10 14.8 14.8 10 14.8 2.6 10 2.6 10Z"/><circle cx="10" cy="10" r="2.2"/>"#,
    r#"<path d="M16 11.900A6.4 6.4 0 1 1 8.1 4a5.1 5.1 0 0 0 7.9 7.900Z"/>"#,
    r#"<circle cx="10" cy="10" r="3.3"/><path d="M10 2.800v1.600M10 15.600v1.600M2.8 10h1.600M15.6 10h1.600M4.9 4.9 6 6M14 14l1.1 1.100M4.9 15.1 6 14M14 6l1.1-1.1"/>"#,
    r#"<rect x="3" y="4" width="14" height="12" rx="2.4"/><path d="M11.8 4v12"/>"#,
    r#"<path d="M8.2 6 12.2 10 8.2 14"/>"#,
    r#"<circle cx="10" cy="10" r="7"/><path d="M10 6.400v4.200M10 13.400v.1"/>"#,
    r#"<path d="M2.8 6.400c0-.9.7-1.6 1.6-1.600h3l1.7 1.800h6.500c.9 0 1.6.7 1.6 1.600v6c0 .9-.7 1.6-1.6 1.600H4.400c-.9 0-1.6-.7-1.6-1.600Z"/><path d="M7.6 11.400h4.8"/>"#,
    // Lugares
    r#"<path d="M3.6 9 10 3.6 16.4 9v6.200c0 .7-.5 1.2-1.2 1.200H4.800c-.7 0-1.2-.5-1.2-1.200Z"/><path d="M8.2 16.200v-4.400h3.600v4.4"/>"#,
    r#"<rect x="2.8" y="4" width="14.4" height="9.4" rx="1.8"/><path d="M7.2 16.400h5.600M10 13.600v2.6"/>"#,
    r#"<path d="M10 3.600v8.600M6.4 8.8 10 12.400l3.6-3.600M4 15.800h12"/>"#,
    r#"<path d="M5.4 3.200h5.800l3.6 3.600v8.800c0 .7-.5 1.2-1.2 1.200H5.400c-.7 0-1.2-.5-1.2-1.200V4.400c0-.7.5-1.2 1.2-1.200Z"/><path d="M7 10h5.400M7 13h3.8"/>"#,
    r#"<rect x="3" y="4" width="14" height="12" rx="2"/><circle cx="7.2" cy="8.2" r="1.3"/><path d="m4 14.6 4-3.6 2.6 2.2 2.6-2.8 3.2 3"/>"#,
    r#"<circle cx="6.2" cy="14.2" r="2.2"/><circle cx="13.8" cy="12.6" r="2.2"/><path d="M8.4 14V5.400L16 4v8.4"/>"#,
    r#"<rect x="2.8" y="4.6" width="14.4" height="10.8" rx="2"/><path d="m8.6 7.8 3.8 2.2-3.8 2.200Z"/>"#,
    r#"<rect x="2.8" y="5.6" width="14.4" height="8.8" rx="2"/><path d="M5.8 11.600h4M14.2 11.600v.1"/>"#,
    r#"<rect x="6" y="8" width="8" height="8.8" rx="1.6"/><path d="M7.8 8V3.800h4.400V8"/>"#,
    r#"<circle cx="10" cy="10" r="6.8"/><path d="M3.4 10h13.200M10 3.200c4.2 4.4 4.2 9.2 0 13.600M10 3.200c-4.2 4.4-4.2 9.2 0 13.6"/>"#,
];

/// Mandos nuevos, detras de las clases de archivo. Mismo orden que `Iconos` en ui/tema.slint.
const MANDOS: [&str; 39] = [
    r#"<path d="M5 10h10"/>"#,
    r#"<rect x="5.2" y="5.2" width="9.6" height="9.6" rx="1.8"/>"#,
    r#"<rect x="4.4" y="7.2" width="8.4" height="8.4" rx="1.6"/><path d="M7.4 4.6h6.200c1 0 1.800.8 1.800 1.800v6.200"/>"#,
    r#"<rect x="3.6" y="3.6" width="5.2" height="5.2" rx="1.3"/><rect x="11.2" y="3.6" width="5.2" height="5.2" rx="1.3"/><rect x="3.6" y="11.2" width="5.2" height="5.2" rx="1.3"/><rect x="11.2" y="11.2" width="5.2" height="5.2" rx="1.3"/>"#,
    r#"<path d="M7.6 5.4h8.800M7.6 10h8.800M7.6 14.600h8.800M3.900 5.400v.01M3.900 10v.01M3.900 14.600v.01"/>"#,
    r#"<path d="M3.600 5h12.800M3.600 10h8.400M3.600 15h4.400"/>"#,
    r#"<path d="M4.600 10v.01M10 10v.01M15.400 10v.01" stroke-width="2.2"/>"#,
    r#"<rect x="7" y="7" width="9.4" height="9.4" rx="1.9"/><path d="M13 4.700c0-.7-.6-1.300-1.300-1.300H5.200c-1 0-1.800.8-1.800 1.800v6.500c0 .7.6 1.300 1.300 1.300"/>"#,
    r#"<circle cx="5.8" cy="14.2" r="2"/><circle cx="14.2" cy="14.2" r="2"/><path d="M7 12.600 13.400 4M13 12.600 6.600 4"/>"#,
    r#"<rect x="4.4" y="4.6" width="11.2" height="12" rx="1.9"/><path d="M7.800 3.200h4.400v2.800H7.800Z"/>"#,
    r#"<path d="m4 16 .8-3.400 8.300-8.300a1.700 1.700 0 0 1 2.600 2.600L7.400 15.200Z"/>"#,
    r#"<path d="M4 6h12M8 5.800V3.800h4v2M5.600 6.200l.7 9.200c.1.7.6 1.200 1.300 1.200h4.800c.7 0 1.200-.5 1.300-1.200l.7-9.200M8.700 9.200v4.400M11.300 9.200v4.400"/>"#,
    r#"<path d="M2.800 6.400c0-.9.7-1.600 1.600-1.600h3l1.700 1.800h6.500c.9 0 1.600.7 1.600 1.600v6c0 .9-.7 1.600-1.600 1.600H4.400c-.9 0-1.600-.7-1.600-1.600Z"/><path d="M10 9v4.400M7.800 11.200h4.400"/>"#,
    r#"<path d="M5.400 3.200h5.800l3.600 3.600v8.800c0 .7-.5 1.200-1.200 1.200H5.400c-.7 0-1.200-.5-1.200-1.200V4.400c0-.7.5-1.200 1.200-1.200Z"/><path d="M9.500 8.600V13M7.300 10.800h4.400"/>"#,
    r#"<path d="M11.600 3.800h4.600v4.600M16 4l-6.800 6.800M13.800 11.600v3c0 .9-.7 1.600-1.600 1.600H5.400c-.9 0-1.600-.7-1.600-1.600V7.800c0-.9.7-1.600 1.600-1.600h3"/>"#,
    r#"<path d="m12 3.400 4.600 4.600-2.200.6-2.600 2.600-.4 3.200-5.800-5.800 3.200-.4 2.600-2.600ZM8.400 11.600 4 16"/>"#,
    r#"<rect x="3" y="4" width="14" height="12" rx="2"/><path d="m6.200 8 2.200 2-2.200 2M10.400 12.400h3.400"/>"#,
    r#"<circle cx="10" cy="10" r="7"/><path d="M10 9.400v4M10 6.600v.01"/>"#,
    r#"<path d="M15.900 10a5.900 5.900 0 1 1-1.900-4.300M14.400 2.800v3.200h-3.200"/>"#,
    r#"<path d="M3.800 7.800V5.400c0-.9.7-1.600 1.600-1.600h2.400M12.200 3.800h2.400c.9 0 1.600.7 1.600 1.600v2.400M16.200 12.200v2.400c0 .9-.7 1.600-1.600 1.600h-2.400M7.800 16.200H5.400c-.9 0-1.600-.7-1.600-1.600v-2.400"/>"#,
    r#"<path d="M7.400 4.400 3.800 8l3.600 3.600M4.200 8h7.400a4 4 0 0 1 0 8H8.400"/>"#,
    r#"<path d="M4.200 3.600v8.600c0 1 .8 1.800 1.800 1.800h3M4.200 7.400H9"/><rect x="10" y="5" width="6.6" height="4.6" rx="1.2"/><rect x="10" y="11.8" width="6.6" height="4.6" rx="1.2"/>"#,
    r#"<rect x="3" y="4" width="14" height="12" rx="2"/><path d="M3.200 8h13.600"/>"#,
    r#"<path d="m5 10.400 3.200 3.200L15 6.800"/>"#,
    r#"<path d="M15.800 9.200a6 6 0 1 0-.4 3.200M16.200 5v4.200H12"/>"#,
    r#"<path d="M11.400 4H16v4.600M16 4l-4.800 4.800M8.600 16H4v-4.600M4 16l4.800-4.800"/>"#,
    r#"<circle cx="8.8" cy="8.8" r="4.8"/><path d="m12.4 12.4 3.800 3.800M8.800 7v3.600M7 8.800h3.600"/>"#,
    r#"<rect x="3.6" y="3.4" width="12.8" height="13.2" rx="2"/><path d="M10 3.6v1.600M10 7v1.600M10 10.400v3"/>"#,
    r#"<path d="M4 9.600v5c0 .9.700 1.600 1.600 1.600h8.800c.9 0 1.600-.7 1.600-1.600v-5M10 12V3.600M6.800 6.800 10 3.600l3.200 3.200"/>"#,
    r#"<rect x="3.4" y="3.6" width="13.2" height="7" rx="1.6"/><path d="M3.8 13.600h8M3.800 16.400h4"/>"#,
    r#"<rect x="3.4" y="3.4" width="8.600" height="8.600" rx="1.700"/><rect x="8" y="8" width="8.600" height="8.600" rx="1.700"/>"#,
    r#"<rect x="2.6" y="5" width="14.800" height="10" rx="2"/><path d="M5.600 8.200v.01M8.500 8.200v.01M11.500 8.200v.01M14.400 8.200v.01M7 11.800h6"/>"#,
    // 64: usar siempre
    r#"<path d="M10 2.900l2.200 4.500 5 .7-3.600 3.500.85 5-4.450-2.350-4.450 2.350.85-5L2.800 8.100l5-.7Z"/>"#,
    // 65 en adelante: reloj, rehacer, escudo, embudo y punta hacia abajo
    r#"<circle cx="10" cy="10" r="7"/><path d="M10 5.800V10l2.800 1.800"/>"#,
    r#"<path d="M12.600 4.400 16.200 8l-3.600 3.600M15.800 8H8.400a4 4 0 0 0 0 8h3.200"/>"#,
    r#"<path d="M10 2.800c1.800 1.400 3.700 2 6 2.100 0 5.700-1.800 9.700-6 12.300-4.200-2.600-6-6.600-6-12.300 2.300-.1 4.200-.7 6-2.100Z"/>"#,
    r#"<path d="M3.400 4.400h13.200l-5.100 6.100v5.100l-3-1.700v-3.400Z"/>"#,
    r#"<path d="M6 8.200l4 4 4-4"/>"#,
    // 70: este equipo
    r#"<rect x="4.2" y="4" width="11.600" height="8.800" rx="1.500"/><path d="M2.600 15.800h14.800"/>"#,
];

/// Los pasos de «Recargar» dando la vuelta: girar un dibujo en cada fotograma costaria mas.
const VUELTAS: usize = 12;

/// Carpeta y clases de archivo, en el mismo orden que `carpeta::clase`.
const COLORES: [(&str, &str); 8] = [
    ("#2fc08f", r##"<path d="m6.4 14.2 2.4-2.8 1.6 1.6 1.6-2 1.8 3.200Z" fill="#fff"/>"##),
    ("#e2609f", r##"<path d="m8.4 9.8 4 2.3-4 2.300Z" fill="#fff"/>"##),
    ("#9b73f2", r##"<path d="M8.8 14V9.900l3.6-.8v4" fill="none" stroke="#fff" stroke-width="1.1"/><circle cx="8" cy="14" r="1.1" fill="#fff"/><circle cx="11.6" cy="13.2" r="1.1" fill="#fff"/>"##),
    ("#4a90f5", r##"<path d="M7.2 10.400h5.600M7.2 12.400h5.600M7.2 14.400h3.4" stroke="#fff" stroke-width="1.1" stroke-linecap="round"/>"##),
    ("#21aabf", r##"<path d="m8.6 10.2-1.9 2 1.9 2M11.4 10.200l1.9 2-1.9 2" fill="none" stroke="#fff" stroke-width="1.1" stroke-linecap="round" stroke-linejoin="round"/>"##),
    ("#d2923a", r##"<path d="M10 9v1M10 11v1M10 13v2" stroke="#fff" stroke-width="1.5"/>"##),
    ("#e76f58", r##"<path d="M6.8 9.800h6.400v5H6.800ZM6.8 11.200h6.4" fill="none" stroke="#fff" stroke-width="1"/>"##),
    ("#8a93a6", r##"<path d="M7.2 12.400h5.6" stroke="#fff" stroke-width="1.1" stroke-linecap="round"/>"##),
];

fn dibujar(cuerpo: &str, trazo: bool, px: u32) -> Image {
    let estilo = if trazo { r##"fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round""## } else { "" };
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{px}" height="{px}" viewBox="0 0 20 20"><g {estilo}>{cuerpo}</g></svg>"#);
    Image::load_from_svg_data(svg.as_bytes()).ok().and_then(|i| i.to_rgba8_premultiplied())
        .map(|b: SharedPixelBuffer<_>| Image::from_rgba8_premultiplied(b)).unwrap_or_default()
}

/// Carpeta y clases de archivo a color.
fn clases(px: u32) -> impl Iterator<Item = Image> {
    let carpeta = dibujar(
        r##"<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffd272"/><stop offset="1" stop-color="#f3ab35"/></linearGradient></defs>
        <path d="M1.6 5.200c0-1 .8-1.8 1.8-1.800h3.500c.5 0 1 .2 1.3.6l1.1 1.200h7.300c1 0 1.800.8 1.800 1.800v2H1.600Z" fill="#d98f25"/>
        <rect x="1.6" y="6.6" width="16.8" height="10.2" rx="1.9" fill="url(#g)"/><path d="M3.4 7.400h13.2" stroke="#fff" stroke-opacity=".45" stroke-width=".7" stroke-linecap="round"/>"##,
        false, px);
    std::iter::once(carpeta).chain(COLORES.iter().map(move |(color, dibujo)| {
        let hoja = format!(
            r##"<path d="M5.2 1.600h6.400l4.8 4.800v10.400c0 .9-.7 1.600-1.600 1.600H5.200c-.9 0-1.600-.7-1.600-1.600V3.200c0-.9.7-1.600 1.600-1.600Z" fill="{color}"/><path d="M11.6 1.600v3.200c0 .9.7 1.600 1.600 1.600h3.200Z" fill="#fff" fill-opacity=".45"/>{dibujo}"##);
        dibujar(&hoja, false, px)
    }))
}

pub fn todos(escala: f32) -> Vec<Image> {
    let px = (20.0 * escala).round().clamp(16.0, 100.0) as u32;
    let trazo = |t: &&str| dibujar(t, true, px);
    TRAZOS.iter().map(trazo).chain(clases(px)).chain(MANDOS.iter().map(trazo))
        .chain((0..VUELTAS).map(|i| dibujar(&format!(r#"<g transform="rotate({} 10 10)">{}</g>"#, i * 360 / VUELTAS, MANDOS[24]), true, px))).collect()
}

/// Los de la cuadricula.
pub fn grandes(escala: f32) -> Vec<Image> {
    clases((64.0 * escala).round().clamp(48.0, 256.0) as u32).collect()
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn todos_se_dibujan() {
        for escala in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let v = super::todos(escala);
            assert_eq!(v.len(), 23 + 9 + 39 + super::VUELTAS);
            for (i, img) in v.iter().enumerate() {
                let b = img.to_rgba8().unwrap_or_else(|| panic!("icono {i}"));
                assert_eq!(b.width(), (20.0 * escala).round() as u32);
                assert!(b.as_slice().iter().any(|p| p.a > 100), "icono {i} vacio");
            }
        }
    }
}
