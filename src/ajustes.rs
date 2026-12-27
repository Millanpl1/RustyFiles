//! Lo que la app recuerda de una vez a otra: un texto pequeno en la carpeta de datos del usuario.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Como se ve una carpeta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vista {
    pub cuadricula: bool,
    pub mosaico: i32,
    pub columna: i32,
    pub baja: bool,
}

/// Anchos elegidos arrastrando, en este orden: izquierda, vista previa (0: automatico), pestana, y las columnas
/// modificado, tipo, tamano y creado. Con su nombre en el archivo, lo normal, lo minimo y lo maximo.
pub const ANCHOS: [(&str, i32, i32, i32); 7] = [
    ("a-izquierda", 204, 140, 420), ("a-previa", 0, 0, 1200), ("a-pestana", 210, 90, 420),
    ("a-fecha", 122, 60, 320), ("a-tipo", 72, 44, 320), ("a-tam", 78, 56, 240), ("a-creado", 122, 60, 320),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Ajustes {
    /// `None`: como el sistema.
    pub oscuro: Option<bool>,
    pub cuadricula: bool,
    pub mosaico: i32,
    pub ocultos: bool,
    pub panel: bool,
    pub columna: i32,
    pub baja: bool,
    pub ancho: u32,
    pub alto: u32,
    /// La esquina de la ventana, en pixeles de todo el escritorio: asi se sabe tambien en que monitor estaba.
    pub sitio: Option<(i32, i32)>,
    pub maximizada: bool,
    pub fijados: Vec<PathBuf>,
    pub pestanas: Vec<PathBuf>,
    pub activa: usize,
    pub anchos: [i32; 7],
    /// La barra de la izquierda.
    pub lateral: bool,
    /// Que columnas se ven: modificado, tipo, tamano y creado.
    pub columnas: [bool; 4],
    pub extensiones: bool,
    pub grupos: bool,
    /// Carpetas que se ven a su manera.
    pub vistas: Vec<(PathBuf, Vista)>,
}

const COLUMNAS: [&str; 4] = ["ver-fecha", "ver-tipo", "ver-tam", "ver-creado"];

impl Default for Ajustes {
    fn default() -> Self {
        Self { oscuro: None, cuadricula: false, mosaico: 1, ocultos: false, panel: true, columna: 0, baja: false, ancho: 1160, alto: 720, sitio: None, maximizada: false, fijados: vec![], pestanas: vec![], activa: 0,
            anchos: ANCHOS.map(|a| a.1), lateral: true, columnas: [true, true, true, false], extensiones: true, grupos: false, vistas: vec![] }
    }
}

fn archivo() -> Option<PathBuf> {
    let base = if cfg!(windows) { std::env::var_os("APPDATA").map(PathBuf::from) }
        else { std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config"))) };
    base.filter(|b| b.is_absolute()).map(|b| b.join("Explorador").join("ajustes.txt"))
}

impl Ajustes {
    pub fn leer() -> Self {
        archivo().and_then(|a| std::fs::read_to_string(a).ok()).map(|t| Self::de_texto(&t)).unwrap_or_default()
    }

    /// Se escribe aparte y se cambia de golpe: si se va la luz no queda a medias.
    pub fn guardar(&self) {
        static ULTIMO: Mutex<String> = Mutex::new(String::new());
        let Some(a) = archivo() else { return };
        let texto = self.a_texto();
        // Sin cambios no se gasta el disco.
        let mut ultimo = ULTIMO.lock().unwrap_or_else(|e| e.into_inner());
        if *ultimo == texto { return; }
        let nuevo = a.with_extension("nuevo");
        let r = std::fs::create_dir_all(a.parent().unwrap_or(Path::new(".")))
            .and_then(|_| std::fs::write(&nuevo, &texto))
            .and_then(|_| std::fs::rename(&nuevo, &a));
        if r.is_ok() { *ultimo = texto; }
    }

    /// Quita las pestanas de discos que ahora no estan puestos.
    pub fn pestanas_que_estan(&mut self) {
        let era = self.pestanas.get(self.activa).cloned();
        self.pestanas.retain(|r| crate::sistema::especial(r) || crate::sistema::puede_estar(r));
        self.activa = self.pestanas.iter().position(|r| Some(r) == era.as_ref()).unwrap_or(0);
    }

    fn a_texto(&self) -> String {
        let b = |x: bool| if x { "si" } else { "no" };
        let mut t = format!(
            "tema={}\ncuadricula={}\nmosaico={}\nocultos={}\npanel={}\ncolumna={}\nbaja={}\nancho={}\nalto={}\n",
            match self.oscuro { None => "sistema", Some(true) => "oscuro", _ => "claro" },
            b(self.cuadricula), self.mosaico, b(self.ocultos), b(self.panel), self.columna, b(self.baja), self.ancho, self.alto);
        if let Some((x, y)) = self.sitio { t += &format!("sitio={x},{y}\n"); }
        t += &format!("maximizada={}\n", b(self.maximizada));
        for (k, v) in [("fijado", &self.fijados), ("pestana", &self.pestanas)] {
            for f in v {
                // Una ruta con letras imposibles no se podria volver a leer: mejor no guardarla.
                if let Some(f) = f.to_str().filter(|f| !f.contains(['\n', '\r'])) {
                    t += &format!("{k}={f}\n");
                }
            }
        }
        t += &format!("activa={}\nlateral={}\nextensiones={}\ngrupos={}\n", self.activa, b(self.lateral), b(self.extensiones), b(self.grupos));
        for (a, n) in ANCHOS.iter().zip(self.anchos) { t += &format!("{}={n}\n", a.0); }
        for (c, v) in COLUMNAS.iter().zip(self.columnas) { t += &format!("{c}={}\n", b(v)); }
        for (r, v) in &self.vistas {
            if let Some(r) = r.to_str().filter(|f| !f.contains(['\n', '\r'])) {
                t += &format!("vista={}|{}|{}|{}|{r}\n", b(v.cuadricula), v.mosaico, v.columna, b(v.baja));
            }
        }
        t
    }

    fn de_texto(t: &str) -> Self {
        let mut a = Self::default();
        for (k, v) in t.lines().filter_map(|l| l.trim_end_matches('\r').split_once('=')) {
            let si = v == "si";
            let n = v.parse::<i32>().ok();
            match k {
                "tema" => a.oscuro = match v { "oscuro" => Some(true), "claro" => Some(false), _ => None },
                "cuadricula" => a.cuadricula = si,
                "mosaico" => a.mosaico = n.unwrap_or(1).clamp(0, 3),
                "ocultos" => a.ocultos = si,
                "panel" => a.panel = si,
                "columna" => a.columna = n.unwrap_or(0).clamp(0, 4),
                "baja" => a.baja = si,
                "ancho" => a.ancho = n.unwrap_or(1160).clamp(640, 8000) as u32,
                "alto" => a.alto = n.unwrap_or(720).clamp(380, 8000) as u32,
                "sitio" => a.sitio = v.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))),
                "maximizada" => a.maximizada = si,
                "fijado" if a.fijados.len() < 40 && Path::new(v).is_absolute() => a.fijados.push(v.into()),
                "pestana" if a.pestanas.len() < crate::MAX_PESTANAS && (Path::new(v).is_absolute() || crate::sistema::especial(Path::new(v))) => a.pestanas.push(v.into()),
                "activa" => a.activa = n.unwrap_or(0).max(0) as usize,
                "lateral" => a.lateral = si,
                "extensiones" => a.extensiones = si,
                "grupos" => a.grupos = si,
                "vista" if a.vistas.len() < 300 => {
                    let p: Vec<&str> = v.splitn(5, '|').collect();
                    if let [c, m, o, b, r] = p[..] && (Path::new(r).is_absolute() || crate::sistema::especial(Path::new(r))) {
                        let n = |t: &str, hasta| t.parse().unwrap_or(0).clamp(0, hasta);
                        a.vistas.push((r.into(), Vista { cuadricula: c == "si", mosaico: n(m, 3), columna: n(o, 4), baja: b == "si" }));
                    }
                }
                k => {
                    if let Some(i) = ANCHOS.iter().position(|x| x.0 == k) { a.anchos[i] = n.unwrap_or(ANCHOS[i].1).clamp(ANCHOS[i].2, ANCHOS[i].3); }
                    if let Some(i) = COLUMNAS.iter().position(|x| *x == k) { a.columnas[i] = si; }
                }
            }
        }
        if a.activa >= a.pestanas.len() { a.activa = 0; }
        a
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn van_y_vuelven() {
        // En Windows una ruta entera empieza por el disco.
        let r = |t: &str| PathBuf::from(if cfg!(windows) { format!("C:{t}") } else { t.to_owned() });
        let a = Ajustes { oscuro: Some(true), cuadricula: true, mosaico: 3, columna: 2, baja: true, ancho: 900, sitio: Some((-1920, 45)), maximizada: true, fijados: vec![r("/a=b/ñ c"), r("/z")], pestanas: vec![r("/uno"), r("/dos tres")], activa: 1,
            anchos: [300, 0, 100, 61, 62, 63, 64], lateral: false, columnas: [false, true, false, true], extensiones: false, grupos: true,
            vistas: vec![(r("/x|y z"), Vista { cuadricula: true, mosaico: 2, columna: 4, baja: true })], ..Default::default() };
        assert_eq!(Ajustes::de_texto(&a.a_texto()), a);
        assert_eq!(Ajustes::de_texto(&a.a_texto().replace('\n', "\r\n")), a);
        assert_eq!(Ajustes::de_texto(""), Ajustes::default());
        let malo = Ajustes::de_texto(&"ancho=-5\nmosaico=99\n=\ncolumna=x\nfijado=relativa\npestana=relativa\nactiva=7\nsitio=12\nbasura\na-tipo=9999\na-tam=x\nvista=si|1\nvista=si|99|-4|no|/ok".replace("/ok", r("/ok").to_str().unwrap()));
        assert_eq!((malo.sitio, Ajustes::de_texto("sitio=1,99999999999").sitio, Ajustes::de_texto("sitio=x,2").sitio), (None, None, None));
        assert_eq!((malo.anchos[4], malo.anchos[5]), (320, 78));
        assert_eq!(malo.vistas, [(r("/ok"), Vista { cuadricula: true, mosaico: 3, columna: 0, baja: false })]);
        assert_eq!((malo.ancho, malo.mosaico, malo.columna, malo.fijados.len() + malo.pestanas.len() + malo.activa), (640, 3, 0, 0));
    }
}
