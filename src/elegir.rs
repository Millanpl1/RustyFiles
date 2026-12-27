//! Cuando otra app pide un archivo («Abrir», «Guardar como», elegir una carpeta): la misma ventana, con una barra
//! abajo para darselo. Quien lo pide y como se le contesta esta en portero.rs.

use crate::acciones::avisar;
use crate::carpeta::{self, Entrada};
use crate::{App, Llegada, como_esta, con, entrada, entrar, filas, foco, mostrar, nombre_de};
use slint::ComponentHandle;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Que { Abrir = 1, Guardar = 2, Carpeta = 3 }

#[derive(Debug, PartialEq)]
pub enum Respuesta {
    Estas(Vec<PathBuf>),
    Nada,
    /// Que la elija en la ventana de Windows.
    EnWindows,
}

pub struct Encargo {
    pub que: Que,
    /// El nombre de la app que lo pide.
    pub para: String,
    /// El nombre que propone, al guardar.
    pub nombre: String,
    /// Las extensiones que acepta, en minusculas y sin punto. Vacio: todas.
    pub tipos: Vec<String>,
    /// Si solo se ven esas.
    pub solo: Cell<bool>,
    /// Si deja elegir mas de uno.
    pub varios: Cell<bool>,
    pub responder: Box<dyn Fn(&App, Respuesta)>,
}

impl Encargo {
    fn titulo(&self) -> String {
        let t = match self.que { Que::Abrir if self.varios.get() => "Elige archivos", Que::Abrir => "Elige un archivo", Que::Guardar => "Guardar", Que::Carpeta => "Elige una carpeta" };
        if self.para.is_empty() { t.into() } else { format!("{t} para {}", self.para) }
    }

    /// Lo que no sirve no se ensena, para no buscarlo entre lo demas.
    pub fn se_ve(&self, e: &Entrada) -> bool {
        e.dir || self.que != Que::Carpeta && (!self.solo.get() || self.tipos.is_empty() || self.tipos.contains(&carpeta::extension(&e.nombre)))
    }
}

/// "*.jpg;*.jpeg" o "Fotos (*.jpg, *.jpeg)": las extensiones que pone. Con "*.*", ninguna.
#[cfg(windows)]
pub fn tipos_de(t: &str) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for p in t.split(|c: char| c.is_whitespace() || ";,()".contains(c)) {
        let Some(e) = p.strip_prefix("*.") else { continue };
        if e.is_empty() || e.contains(['*', '?']) { return vec![]; }
        let e = e.to_lowercase();
        // De "tar.gz" se mira solo el final.
        let e = e.rsplit('.').next().unwrap_or(&e).to_owned();
        if !v.contains(&e) { v.push(e); }
    }
    v
}

pub fn eligiendo() -> bool {
    con(|s| s.encargo.is_some())
}

pub fn poner(app: &App, e: Encargo) {
    app.set_elige_titulo(e.titulo().into());
    app.set_elige_nombre(e.nombre.as_str().into());
    app.set_elige_solo(e.solo.get());
    let resto = e.tipos.len().saturating_sub(3);
    app.set_elige_tipos(match (e.que, e.tipos.is_empty()) {
        (Que::Abrir, false) => format!("Solo {}{}", e.tipos[..e.tipos.len() - resto].join(", "), if resto > 0 { "…" } else { "" }),
        _ => String::new(),
    }.into());
    app.set_elige(e.que as i32);
    con(|s| s.encargo = Some(Rc::new(e)));
    al_elegir(app);
}

/// Al guardar se empieza por el nombre, ya marcado hasta la extension para escribir encima.
#[cfg(any(windows, test))]
pub fn empezar(app: &App) {
    if con(|s| s.encargo.as_ref().is_none_or(|e| e.que != Que::Guardar)) { return; }
    let n = app.get_elige_nombre();
    app.invoke_elige_escribir(std::path::Path::new(n.as_str()).file_stem().map_or(0, |t| t.len()) as i32);
}

/// La otra app solo quiere uno.
#[cfg(any(windows, test))]
pub fn solo_uno(app: &App) {
    let Some(t) = con(|s| s.encargo.as_ref().map(|e| { e.varios.set(false); e.titulo() })) else { return };
    app.set_elige_titulo(t.into());
    al_elegir(app);
}

pub fn conectar(app: &App) {
    let con_app = |f: fn(&App)| { let d = app.as_weak(); move || if let Some(app) = d.upgrade() { f(&app) } };
    app.on_elige_aceptar(con_app(aceptar));
    app.on_elige_nombrado(con_app(al_elegir));
    app.on_elige_cancelar(con_app(|app| responder(app, Respuesta::Nada)));
    app.on_elige_windows(con_app(|app| responder(app, Respuesta::EnWindows)));
    app.on_elige_filtrar(con_app(|app| {
        let Some(solo) = con(|s| s.encargo.as_ref().map(|e| { e.solo.set(!e.solo.get()); e.solo.get() })) else { return };
        app.set_elige_solo(solo);
        let como = como_esta(app, Llegada { sentido: Some(0), ..Default::default() });
        mostrar(app, Llegada { pos: None, ..como });
    }));
}

pub fn responder(app: &App, r: Respuesta) {
    // Fuera de `con`: quien responde puede volver a mirar el estado.
    if let Some(e) = con(|s| s.encargo.clone()) { (e.responder)(app, r); }
}

/// Lo elegido que vale para lo que se pide.
fn elegidos(app: &App) -> Vec<PathBuf> {
    let Some((que, varios)) = con(|s| s.encargo.as_ref().map(|e| (e.que, e.varios.get()))) else { return vec![] };
    let mut v: Vec<(usize, PathBuf)> = filas().elegidas().into_iter()
        .filter_map(|i| entrada(i as i32).filter(|p| (p.clase == 0) == (que == Que::Carpeta)).map(|p| (i, p.ruta))).collect();
    if v.len() > 1 && !(varios && que == Que::Abrir) {
        // Solo cabe uno: el ultimo que se toco.
        let f = foco(app);
        v.retain(|x| Some(x.0) == f);
    }
    v.into_iter().map(|x| x.1).collect()
}

fn aqui() -> PathBuf {
    con(|s| s.leida.clone())
}

/// Cambio lo elegido, o el nombre escrito.
pub fn al_elegir(app: &App) {
    let Some(que) = con(|s| s.encargo.as_ref().map(|e| e.que)) else { return };
    let v = elegidos(app);
    let (t, puede) = match (que, v.as_slice()) {
        (Que::Guardar, _) => (String::new(), !app.get_elige_nombre().trim().is_empty()),
        (Que::Carpeta, [r]) => (nombre_de(r), true),
        (Que::Carpeta, _) => { let r = aqui(); (if r.as_os_str().is_empty() { String::new() } else { nombre_de(&r) }, r.is_absolute()) }
        (_, []) => (if con(|s| s.encargo.as_ref().is_some_and(|e| e.varios.get())) { "Elige uno o varios archivos" } else { "Elige un archivo" }.into(), false),
        (_, [r]) => (nombre_de(r), true),
        (_, v) => (format!("{} archivos", v.len()), true),
    };
    app.set_elige_cual(t.into());
    app.set_elige_puede(puede);
}

/// Al guardar, pulsar un archivo es querer llamarlo igual.
pub fn copiar_nombre(app: &App, i: usize) {
    if con(|s| s.encargo.as_ref().is_some_and(|e| e.que == Que::Guardar))
        && let Some(p) = entrada(i as i32).filter(|p| p.clase != 0)
        && let Some(n) = p.ruta.file_name().and_then(|n| n.to_str()) {
        app.set_elige_nombre(n.into());
        al_elegir(app);
    }
}

/// Doble clic o Intro. `false`: no hay encargo, y se abre como siempre.
pub fn abrir(app: &App, i: usize) -> bool {
    if !eligiendo() { return false; }
    let Some(p) = entrada(i as i32) else { return true };
    if p.clase == 0 { entrar(app, p.ruta); } else {
        // Solo la que se pulso, aunque hubiera mas elegidas.
        filas().marcar_solo(Some(i));
        crate::eleccion_cambiada(app);
        aceptar(app);
    }
    true
}

pub fn aceptar(app: &App) {
    let Some(que) = con(|s| s.encargo.as_ref().map(|e| e.que)) else { return };
    if con(|s| s.error.is_some()) { return; }
    let v = elegidos(app);
    match que {
        Que::Abrir if v.is_empty() => {
            // Con una carpeta elegida, «Abrir» entra en ella.
            if let [i] = filas().elegidas()[..] && let Some(p) = entrada(i as i32).filter(|p| p.clase == 0) { entrar(app, p.ruta); }
        }
        Que::Carpeta if v.is_empty() => responder(app, Respuesta::Estas(vec![aqui()])),
        Que::Abrir | Que::Carpeta => responder(app, Respuesta::Estas(v)),
        Que::Guardar => {
            let n = app.get_elige_nombre().trim().trim_matches('"').to_owned();
            if n.is_empty() { return; }
            let entera = PathBuf::from(&n);
            let r = if entera.is_absolute() { entera } else if n.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) || n == "." || n == ".." {
                return avisar(app, "Un nombre no puede llevar \\ / : * ? \" < > |");
            } else { aqui().join(&n) };
            if r.is_dir() { app.set_elige_nombre("".into()); al_elegir(app); return entrar(app, r); }
            if !r.is_absolute() { return avisar(app, "Entra antes en un disco o una carpeta"); }
            responder(app, Respuesta::Estas(vec![r]));
        }
    }
}
