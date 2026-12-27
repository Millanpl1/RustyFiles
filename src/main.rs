//! Explorador de archivos ligero.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod acciones;
mod actualizar;
mod ajustes;
mod archivos;
#[cfg(windows)]
mod ayudante;
mod carpeta;
mod elegir;
mod foto;
mod iconos;
mod medir;
mod minis;
mod papelera;
#[cfg(windows)]
mod portero;
mod previa;
#[cfg(all(test, not(windows)))]
mod pruebas;
#[cfg(windows)]
mod siempre;
mod sistema;
#[cfg(windows)]
mod ventana;
mod visor;
mod zips;

use ajustes::{Ajustes, Vista};
use carpeta::{Entrada, Orden};
use slint::{Color, ComponentHandle, Image, Model, ModelNotify, ModelRc, ModelTracker, SharedString, Timer, TimerMode, VecModel, Weak};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime};

slint::include_modules!();

const MAX_PESTANAS: usize = 24;
/// Dos clics en lo mismo antes de esto lo abren.
const DOBLE: Duration = Duration::from_millis(500);

pub fn tamano(b: u64) -> String {
    if b < 1024 {
        return format!("{b} B");
    }
    let (mut n, mut u) = (b as f64, 0);
    // 999,5 para que nunca salga "1024 KB".
    while n >= 1023.5 && u < 6 {
        n /= 1024.0;
        u += 1;
    }
    let u = ["B", "KB", "MB", "GB", "TB", "PB", "EB"][u];
    if n < 9.95 { format!("{n:.1} {u}").replace('.', ",") } else { format!("{n:.0} {u}") }
}

/// 12345 → "12 345", con espacios que no se parten.
pub fn cuenta(n: usize) -> String {
    let t = n.to_string();
    let mut r = String::new();
    for (i, c) in t.chars().enumerate() {
        if i > 0 && (t.len() - i) % 3 == 0 { r.push('\u{A0}'); }
        r.push(c);
    }
    r
}

pub fn explicar(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        PermissionDenied => "El sistema no da permiso para verlo.".into(),
        NotFound => "No existe. Puede que se haya movido, borrado o desconectado.".into(),
        NotADirectory => "Es un archivo, no una carpeta.".into(),
        _ => format!("No se pudo leer: {e}"),
    }
}

/// Lo mismo, cuando lo que fallo fue un cambio.
pub fn explicar_cambio(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        AlreadyExists => "ya hay algo con ese nombre".into(),
        PermissionDenied => "el sistema no da permiso, o está abierto en otro programa".into(),
        NotFound => "ya no está ahí".into(),
        StorageFull => "no queda espacio".into(),
        ReadOnlyFilesystem => "ese disco es de solo lectura".into(),
        _ => e.to_string(),
    }
}

fn fecha(unix: i64) -> String {
    sistema::hora_local(unix).filter(|_| unix != 0)
        .map_or_else(String::new, |(a, m, d, h, n)| format!("{d:02}/{m:02}/{a} {h:02}:{n:02}"))
}

/// Un nombre para la pantalla: sin saltos de linea ni marcas que lo den vuelta ("foto_gpj.exe").
fn visible(n: &OsStr) -> String {
    n.to_string_lossy().chars()
        .map(|c| if c.is_control() || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}') { '\u{FFFD}' } else { c })
        .collect()
}

type Lista = Rc<RefCell<Vec<Entrada>>>;

/// Lo que ve la lista. Cada fila se escribe solo cuando aparece en pantalla.
struct Filas {
    carpeta: PathBuf,
    todo: Lista,
    /// Lo que se ve, ya en orden: posiciones de `todo`.
    vista: RefCell<Vec<u32>>,
    /// Una por cada fila de `vista`.
    marcadas: RefCell<Vec<bool>>,
    cortadas: Rc<HashSet<PathBuf>>,
    con_minis: bool,
    con_pesos: bool,
    /// Si el nombre se ve con su extension.
    con_ext: bool,
    /// La columna por la que se separa en grupos, y cuando empezo el dia de hoy.
    grupos: Option<(i32, i64)>,
    /// Lo mas grande que se ha medido, para el largo de las barras.
    mayor: Cell<u64>,
    aviso: ModelNotify,
}

impl Filas {
    fn vacia() -> Self {
        Self {
            carpeta: PathBuf::new(), todo: Lista::default(), vista: RefCell::default(), marcadas: RefCell::default(), cortadas: Rc::default(),
            con_minis: false, con_pesos: false, con_ext: true, grupos: None, mayor: Cell::new(0), aviso: ModelNotify::default(),
        }
    }

    fn con_entrada<R>(&self, i: usize, f: impl FnOnce(&Entrada) -> R) -> Option<R> {
        let j = *self.vista.borrow().get(i)? as usize;
        self.todo.borrow().get(j).map(f)
    }

    fn ruta(&self, i: usize) -> Option<PathBuf> {
        self.con_entrada(i, |e| self.carpeta.join(&*e.nombre))
    }

    fn nombre(&self, i: usize) -> Option<OsString> {
        self.con_entrada(i, |e| e.nombre.to_os_string())
    }

    /// El titulo del grupo que empieza en esta fila, si empieza uno.
    fn titulo(&self, i: usize) -> Option<String> {
        let (columna, hoy) = self.grupos?;
        let g = |i| self.con_entrada(i, |e| carpeta::grupo(e, columna, hoy));
        let este = g(i)?;
        (i == 0 || g(i - 1).as_ref() != Some(&este)).then_some(este)
    }

    fn buscar(&self, r: &Path) -> Option<usize> {
        // Lo de la papelera lleva la ruta entera.
        let n = r.strip_prefix(&self.carpeta).unwrap_or(r).as_os_str();
        let todo = self.todo.borrow();
        self.vista.borrow().iter().position(|&j| *todo[j as usize].nombre == *n)
    }

    fn elegidas(&self) -> Vec<usize> {
        self.marcadas.borrow().iter().enumerate().filter(|(_, m)| **m).map(|(i, _)| i).collect()
    }

    fn marcar(&self, nuevas: Vec<bool>) {
        let viejas = self.marcadas.replace(nuevas);
        let cambian: Vec<usize> = self.marcadas.borrow().iter().zip(&viejas).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
        cambian.into_iter().for_each(|i| self.aviso.row_changed(i));
    }

    fn marcar_solo(&self, i: Option<usize>) {
        let mut v = vec![false; self.vista.borrow().len()];
        if let Some(m) = i.and_then(|i| v.get_mut(i)) { *m = true; }
        self.marcar(v);
    }
}

impl Model for Filas {
    type Data = Fila;
    fn row_count(&self) -> usize {
        self.vista.borrow().len()
    }
    fn row_data(&self, i: usize) -> Option<Fila> {
        let titulo = self.titulo(i).unwrap_or_default();
        self.con_entrada(i, |e| {
            let corto = e.corto();
            let (clase, tipo) = carpeta::clase(corto, e.dir);
            let dentro = e.dentro();
            let ruta = (self.con_minis && !e.dir || !self.cortadas.is_empty()).then(|| self.carpeta.join(&*e.nombre));
            let cortada = ruta.as_ref().is_some_and(|r| self.cortadas.contains(r));
            let mini = ruta.filter(|_| self.con_minis && !e.dir).and_then(|r| minis::de(r, e.fecha));
            let nombre = if self.con_ext || e.dir { corto } else { Path::new(corto).file_stem().unwrap_or(corto) };
            Fila {
                nombre: visible(nombre).into(),
                titulo: titulo.into(),
                creada: fecha(e.creada).into(),
                carpeta: dentro.map_or_else(SharedString::new, |p| visible(p.as_os_str()).into()),
                fecha: fecha(e.fecha).into(),
                tipo: tipo.into(),
                tam: if e.medida.get() { tamano(e.tam.get()).into() } else if self.con_pesos { "…".into() } else { SharedString::new() },
                clase,
                oculto: e.oculto,
                elegida: self.marcadas.borrow().get(i).is_some_and(|m| *m),
                cortada,
                hay_mini: mini.is_some(),
                mini: mini.unwrap_or_default(),
                banda: e.grupo % 2 == 1,
                peso: if self.con_pesos { (e.tam.get() as f64 / self.mayor.get().max(1) as f64) as f32 } else { 0.0 },
            }
        })
    }
    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.aviso
    }
}

/// Una pestana que no se ve solo guarda rutas y donde estabas, no su lista de archivos.
#[derive(Default)]
struct Pestana {
    ruta: PathBuf,
    atras: Vec<PathBuf>,
    adelante: Vec<PathBuf>,
    filtro: SharedString,
    foco: Option<OsString>,
    elegidas: Vec<OsString>,
    pos: f32,
}

/// Una lista sacada de todo lo que hay dentro, y no solo de la carpeta.
#[derive(Clone, Copy, PartialEq)]
enum Mirada {
    Grandes,
    Repetidos,
    Recientes,
}

struct Estado {
    pestanas: Vec<Pestana>,
    activa: usize,
    /// Las ultimas cerradas, para poder volver a abrirlas.
    cerradas: Vec<PathBuf>,
    /// Si las pestanas de esta ventana son las que se guardan para la proxima vez.
    recordar: bool,
    /// Carpeta de la que salio `todo`. Mientras carga otra, no es la de la pestana.
    leida: PathBuf,
    todo: Lista,
    /// Lo encontrado en las subcarpetas, si se esta buscando.
    hallados: Option<Lista>,
    /// De donde salen los hallados cuando no son de una busqueda.
    mirada: Option<Mirada>,
    /// Cuantos archivos se han visto, y cuantos comparado de cuantos.
    mirados: (usize, Option<(usize, usize)>),
    repaso: u32,
    cortado: bool,
    error: Option<String>,
    filas: Rc<Filas>,
    orden: Orden,
    orden_hallados: Orden,
    ajustes: Ajustes,
    /// Como se ven las demas carpetas, mientras se esta en una que se ve a su manera.
    general: Option<Vista>,
    /// Lo que se va proponiendo con Tab al escribir la ruta, y por cual va.
    propuestas: (Vec<String>, usize),
    /// Otra app espera que se le elija algo.
    encargo: Option<Rc<elegir::Encargo>>,
    /// La carpeta de Descargas, cuando ya se ha preguntado por ella.
    descargas: Option<Option<PathBuf>>,
    /// La lectura que esta en camino: de que carpeta y que hacer cuando llegue.
    pendiente: Option<(PathBuf, Llegada)>,
    hondo: bool,
    /// «Que ocupa mas»: el orden que habia antes de activarlo.
    pesos: Option<Orden>,
    midiendo: Option<(usize, usize)>,
    medidas: HashMap<PathBuf, u64>,
    sitios: Vec<sistema::Sitio>,
    /// Lo que se ve o se esta preparando en la vista previa.
    previa: Option<Pedido>,
    espera: Timer,
    espera_busca: Timer,
    espera_guardar: Timer,
    /// Desde donde se amplia con Mayusculas.
    ancla: Option<usize>,
    ultimo_clic: Option<(PathBuf, Instant)>,
    /// Al soltar el boton sin haber arrastrado, queda solo esta.
    al_soltar: Option<usize>,
    /// Lo que ya estaba elegido al empezar un marco con Control.
    base: Vec<bool>,
    acciones: acciones::Estado,
    m_pestanas: Rc<VecModel<SharedString>>,
    m_migas: Rc<VecModel<SharedString>>,
    m_lugares: Rc<VecModel<Lugar>>,
    m_rotulos: Rc<VecModel<Rotulo>>,
    m_discos: Rc<VecModel<Disco>>,
    /// La lista de lo ultimo que cambio se pidio desde la barra de la izquierda.
    recientes: bool,
}

#[derive(Clone, PartialEq)]
struct Pedido {
    ruta: PathBuf,
    nombre: String,
    fecha: i64,
    tam: u64,
    clase: i32,
    caja: (u32, u32),
}

/// Como mostrar la carpeta cuando termine de leerse.
#[derive(Clone, Default)]
struct Llegada {
    foco: Option<OsString>,
    elegidas: Vec<OsString>,
    pos: Option<f32>,
    /// 1 si se entra, -1 si se vuelve, 0 si aparece en el sitio. `None`: sin animacion.
    sentido: Option<i32>,
    /// Es la misma carpeta otra vez: todo se queda donde estaba.
    igual: bool,
    /// Tras un cambio nuestro: hay que mirar tambien las subcarpetas si se estaba buscando.
    rebuscar: bool,
    renombrar: bool,
    /// Algo del menu que hay que hacer al llegar.
    despues: Option<i32>,
}

impl Llegada {
    fn a(n: Option<OsString>, sentido: i32) -> Self {
        Self { elegidas: n.iter().cloned().collect(), foco: n, sentido: Some(sentido), ..Default::default() }
    }

    /// Se vuelve a leer la misma carpeta sin que haya llegado lo de antes: lo que aquello iba a hacer sigue pendiente.
    fn con_lo_de(self, antes: Self) -> Self {
        let mia = !self.elegidas.is_empty() || self.foco.is_some();
        let (elegidas, foco, renombrar) = if mia { (self.elegidas, self.foco, self.renombrar) } else { (antes.elegidas, antes.foco, antes.renombrar) };
        Self {
            elegidas, foco, renombrar, igual: antes.igual, rebuscar: self.rebuscar || antes.rebuscar,
            pos: self.pos.or(antes.pos), sentido: self.sentido.or(antes.sentido), despues: self.despues.or(antes.despues),
        }
    }
}

thread_local! {
    static ESTADO: RefCell<Option<Estado>> = const { RefCell::new(None) };
}
/// Cambian con cada carpeta, archivo elegido, medida o busqueda, para descartar respuestas viejas.
static CARPETA: AtomicU64 = AtomicU64::new(0);
static PREVIA: AtomicU64 = AtomicU64::new(0);
static MEDIDA: AtomicU64 = AtomicU64::new(0);
static BUSCA: AtomicU64 = AtomicU64::new(0);
/// Carpeta en pantalla y su ultima fecha, para notar cambios hechos desde fuera.
static VIGILADA: Mutex<Option<(PathBuf, Option<SystemTime>)>> = Mutex::new(None);
/// Milisegundos que tardo en leerse la carpeta.
static TARDANZA: AtomicU64 = AtomicU64::new(0);

fn con<R>(f: impl FnOnce(&mut Estado) -> R) -> R {
    ESTADO.with_borrow_mut(|e| f(e.as_mut().expect("estado sin iniciar")))
}

fn filas() -> Rc<Filas> {
    con(|s| s.filas.clone())
}

fn vigilar(v: Option<(PathBuf, Option<SystemTime>)>) {
    *VIGILADA.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

fn fecha_de(r: &Path) -> Option<SystemTime> {
    if papelera::es(r) { return papelera::fecha(); }
    std::fs::metadata(r).and_then(|m| m.modified()).ok()
}

pub fn nombre_de(r: &Path) -> String {
    r.file_name().map_or_else(|| r.to_string_lossy().trim_end_matches('\\').to_owned(), visible)
}

/// Cuando empezo el dia de hoy, a la hora de aqui.
fn hoy() -> i64 {
    let ya = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    sistema::hora_local(ya).map_or(ya, |(.., h, m)| ya - h as i64 * 3600 - m as i64 * 60 - ya % 60)
}

/// Si lo escrito en la caja obliga a mirar en las subcarpetas.
fn hay_que_buscar(s: &Estado, filtro: &str) -> bool {
    s.error.is_none() && !sistema::especial(&s.leida) && !filtro.trim().is_empty() && (s.hondo || !carpeta::Filtro::new(filtro, 0).dentro.is_empty())
}

// ---------- Carpetas que se ven a su manera ----------

fn vista_de(s: &Estado) -> Vista {
    let o = s.pesos.unwrap_or(s.orden);
    Vista { cuadricula: s.ajustes.cuadricula, mosaico: s.ajustes.mosaico, columna: o.columna, baja: o.baja }
}

fn poner_vista(s: &mut Estado, v: Vista) {
    (s.ajustes.cuadricula, s.ajustes.mosaico) = (v.cuadricula, v.mosaico);
    let o = Orden { columna: v.columna, baja: v.baja };
    if let Some(p) = &mut s.pesos { *p = o } else { s.orden = o }
}

fn es_descargas(s: &mut Estado) -> bool {
    s.descargas.get_or_insert_with(sistema::descargas).as_ref() == Some(&s.leida)
}

/// Al llegar a una carpeta: la suya si la tiene, y si no la de todas.
fn su_vista(s: &mut Estado) {
    let suya = s.ajustes.vistas.iter().find(|v| v.0 == s.leida).map(|v| v.1)
        // En Descargas se va a buscar lo que se acaba de bajar, y en la papelera lo que se acaba de borrar.
        .or_else(|| (es_descargas(s) || papelera::es(&s.leida)).then(|| Vista { columna: 1, baja: true, ..s.general.unwrap_or_else(|| vista_de(s)) }));
    match (suya, s.general) {
        (Some(v), g) => {
            if g.is_none() { s.general = Some(vista_de(s)); }
            poner_vista(s, v);
        }
        (None, Some(g)) => {
            s.general = None;
            poner_vista(s, g);
        }
        _ => {}
    }
}

/// Se cambio el orden o la forma de ver: si la carpeta es de las que se recuerdan, se apunta para ella sola.
fn anotar_vista(s: &mut Estado) {
    if s.general.is_none() { return; }
    let v = vista_de(s);
    if let Some(x) = s.ajustes.vistas.iter_mut().find(|x| x.0 == s.leida) { x.1 = v; }
    else if es_descargas(s) || papelera::es(&s.leida) { let r = s.leida.clone(); s.ajustes.vistas.push((r, v)); }
}

fn recordar_vista(app: &App) {
    let ya = con(|s| {
        let ya = s.ajustes.vistas.iter().position(|v| v.0 == s.leida);
        match ya {
            Some(i) => { s.ajustes.vistas.remove(i); }
            None => { let v = (s.leida.clone(), vista_de(s)); s.ajustes.vistas.push(v); }
        }
        su_vista(s);
        ya.is_some()
    });
    acciones::avisar(app, if ya { "Esta carpeta vuelve a verse como las demás" } else { "Esta carpeta se verá siempre así, y las demás a su manera" });
    let como = como_esta(app, Llegada { sentido: Some(0), ..Default::default() });
    mostrar(app, como);
    guardar_ajustes(app);
}

/// Hace algo en la ventana desde otro hilo.
fn en_ventana(d: &Weak<App>, f: impl FnOnce(App) + Send + 'static) {
    let _ = d.upgrade_in_event_loop(f);
}

/// La miniatura de este archivo ya esta lista.
fn repintar(r: &Path) {
    let f = filas();
    if let Some(i) = f.buscar(r) { f.aviso.row_changed(i); }
}

/// Cambia solo las filas distintas, para que en pantalla se mueva solo lo nuevo.
fn igualar<T: Clone + PartialEq + 'static>(m: &VecModel<T>, v: Vec<T>) {
    while m.row_count() > v.len() {
        m.remove(m.row_count() - 1);
    }
    for (i, x) in v.into_iter().enumerate() {
        match m.row_data(i) {
            None => m.push(x),
            Some(y) if y != x => m.set_row_data(i, x),
            _ => {}
        }
    }
}

/// Las carpetas de la ruta, de la raiz a la actual. Si son muchas, las ultimas.
fn migas(ruta: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = ruta.ancestors().take(10).filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).collect();
    v.reverse();
    v
}

/// El lugar de la barra lateral que contiene la ruta, el mas cercano.
fn lugar_de<'a>(sitios: impl Iterator<Item = &'a Path>, ruta: &Path) -> Option<usize> {
    let igual = |p: &Path| PathBuf::from(if cfg!(windows) { p.to_string_lossy().to_lowercase().into() } else { p.as_os_str().to_owned() });
    let ruta = igual(ruta);
    sitios.enumerate().filter(|(_, s)| !s.as_os_str().is_empty() && ruta.starts_with(igual(s))).max_by_key(|(_, s)| s.components().count()).map(|(i, _)| i)
}

/// Pestanas, ruta y botones.
fn pintar(app: &App) {
    con(|s| {
        igualar(&s.m_pestanas, s.pestanas.iter().map(|p| nombre_de(&p.ruta).into()).collect());
        let p = &s.pestanas[s.activa];
        let m = migas(&p.ruta);
        let corta = m.first().is_some_and(|r| r.parent().is_some_and(|p| !p.as_os_str().is_empty()));
        igualar(&s.m_migas, m.iter().enumerate().map(|(i, r)| {
            let n = nombre_de(r);
            if corta && i == 0 { "…".into() }
            else if n.chars().count() > 42 { format!("{}…", n.chars().take(40).collect::<String>()).into() }
            else { n.into() }
        }).collect());
        app.set_titulo(nombre_de(&p.ruta).into());
        app.set_pestana(s.activa as i32);
        app.set_ruta(p.ruta.to_string_lossy().as_ref().into());
        app.set_puede_atras(!p.atras.is_empty());
        app.set_puede_adelante(!p.adelante.is_empty());
        app.set_puede_subir(!sistema::es_equipo(&p.ruta));
        // Lo pedido desde «Recientes» se marca ahi desde el principio, aunque por dentro sea la carpeta de inicio.
        let pedidos = s.pendiente.as_ref().is_some_and(|(r, c)| *r == p.ruta && c.despues == Some(acciones::RECIENTES));
        let recientes = pedidos || s.recientes && s.mirada == Some(Mirada::Recientes);
        let i = if recientes { s.sitios.iter().position(|l| l.clase == sistema::Clase::Recientes) } else { None };
        app.set_lugar(i.or_else(|| lugar_de(s.sitios.iter().map(|s| s.ruta.as_path()), &p.ruta)).map_or(-1, |i| i as i32));
        // Si se apaga el ordenador sin cerrar la app, que las pestanas no se pierdan.
        if s.recordar && (s.ajustes.activa != s.activa || !s.pestanas.iter().map(|p| &p.ruta).eq(&s.ajustes.pestanas)) {
            let d = app.as_weak();
            s.espera_guardar.start(TimerMode::SingleShot, Duration::from_secs(3), move || if let Some(app) = d.upgrade() { guardar_ajustes(&app); });
        }
    });
}

/// Lee la carpeta de la pestana activa en otro hilo y la muestra al terminar.
fn cargar(app: &App, como: Llegada) {
    let turno = CARPETA.fetch_add(1, Relaxed) + 1;
    let ruta = con(|s| s.pestanas[s.activa].ruta.clone());
    let como = con(|s| {
        let como = match s.pendiente.take() {
            Some((r, antes)) if como.igual && r == ruta => como.con_lo_de(antes),
            _ => como,
        };
        s.pendiente = Some((ruta.clone(), como.clone()));
        como
    });
    if !como.igual {
        dejar_de_medir();
        minis::olvidar_pedidas();
        con(|s| (s.ultimo_clic, s.mirada) = (None, None));
    }
    pintar(app);
    app.set_cargando(true);
    vigilar(None);
    let debil = app.as_weak();
    std::thread::spawn(move || {
        let t = Instant::now();
        let vigente = || CARPETA.load(Relaxed) == turno;
        // Antes de leer: si algo cambia a mitad, se nota despues.
        let cuando = fecha_de(&ruta);
        let r = std::panic::catch_unwind(|| {
            if sistema::es_equipo(&ruta) { return Ok(vec![]); }
            let mut v = if papelera::es(&ruta) { papelera::listar(vigente) } else { carpeta::leer(&ruta, vigente)? };
            carpeta::ordenar(&mut v);
            Ok(v)
        }).unwrap_or_else(|_| Err(std::io::Error::other("fallo interno")));
        en_ventana(&debil, move |app| {
            if CARPETA.load(Relaxed) != turno {
                return;
            }
            TARDANZA.store(t.elapsed().as_millis() as u64, Relaxed);
            vigilar(Some((ruta.clone(), cuando)));
            app.set_cargando(false);
            con(|s| s.pendiente = None);
            // Se elige por nombre, y antes de cambiar la lista.
            let mut como = if como.igual { como_esta(&app, como) } else { como };
            let despues = como.despues.take();
            let hondo = con(|s| {
                s.leida = ruta;
                (s.todo, s.error) = match r {
                    Ok(v) => (Rc::new(RefCell::new(v)), None),
                    Err(e) => (Rc::default(), Some(explicar(&e))),
                };
                if s.error.is_some() { s.mirada = None; }
                if !como.igual { su_vista(s); }
                hay_que_buscar(s, &app.get_filtro())
            });
            if con(|s| s.mirada.is_some()) {
                if como.rebuscar { repasar(&app, como); }
            } else if !hondo {
                con(|s| s.hallados = None);
                mostrar(&app, como);
                medir(&app);
            } else if !como.igual || como.rebuscar {
                buscar(&app, como);
            }
            if let Some(id) = despues.filter(|_| con(|s| s.error.is_none())) {
                acciones::hacer(&app, id, acciones::Sobre::Carpeta);
            }
        });
    });
}

/// Rellena lo que falte de `como` con lo que se ve ahora.
fn como_esta(app: &App, como: Llegada) -> Llegada {
    let f = filas();
    let sin = como.elegidas.is_empty() && como.foco.is_none();
    Llegada {
        elegidas: if sin { f.elegidas().into_iter().filter_map(|i| f.nombre(i)).collect() } else { como.elegidas },
        foco: if sin { foco(app).and_then(|i| f.nombre(i)) } else { como.foco },
        pos: Some(app.get_posicion()),
        ..como
    }
}

/// Aplica filtro y orden a lo ya leido.
fn mostrar(app: &App, como: Llegada) {
    let filtro = app.get_filtro();
    let asomar = como.pos.is_none() || como.rebuscar;
    let (filas, foco) = con(|s| {
        let (todo, filtro, orden) = match &s.hallados {
            Some(h) => (h.clone(), if s.mirada.is_some() { filtro.as_str() } else { "" }, s.orden_hallados),
            None => (s.todo.clone(), filtro.as_str(), s.orden),
        };
        let con_pesos = s.pesos.is_some() && s.hallados.is_none() || s.mirada == Some(Mirada::Grandes);
        // Lo que mas ocupa suele estar escondido: al medir se ve todo.
        let hoy = hoy();
        let mut vista = carpeta::vista(&todo.borrow(), &carpeta::Filtro::new(filtro, hoy), s.ajustes.ocultos || con_pesos || s.hallados.is_some(), orden, con_pesos && orden.columna == 3);
        if let Some(e) = &s.encargo { let t = todo.borrow(); vista.retain(|&j| e.se_ve(&t[j as usize])); }
        let (mut foco, mut marcadas, mut mayor) = (None, vec![false; vista.len()], 0);
        {
            let t = todo.borrow();
            let elegidas: HashSet<&OsStr> = como.elegidas.iter().map(|n| n.as_os_str()).collect();
            for (i, &j) in vista.iter().enumerate() {
                let e = &t[j as usize];
                mayor = mayor.max(e.tam.get());
                marcadas[i] = !elegidas.is_empty() && elegidas.contains(&*e.nombre);
                if como.foco.as_deref() == Some(&*e.nombre) { foco = Some(i); }
            }
        }
        if !s.acciones.cortadas.is_empty() && !sistema::hay_copiado() {
            s.acciones.cortadas = Rc::default();
        }
        s.ancla = foco;
        s.al_soltar = None;
        s.filas = Rc::new(Filas {
            carpeta: s.leida.clone(), todo, vista: vista.into(), marcadas: marcadas.into(), cortadas: s.acciones.cortadas.clone(),
            con_minis: s.ajustes.cuadricula && s.pesos.is_none() && s.mirada.is_none(), con_pesos,
            con_ext: s.ajustes.extensiones, grupos: (s.ajustes.grupos || matches!(orden.columna, 1 | 4) && (papelera::es(&s.leida) || s.descargas.as_ref().is_some_and(|d| d.as_ref() == Some(&s.leida))) || s.mirada == Some(Mirada::Recientes)).then_some((orden.columna, hoy)),
            mayor: mayor.into(), aviso: ModelNotify::default(),
        });
        app.set_papelera(papelera::es(&s.leida));
        let equipo = sistema::es_equipo(&s.leida);
        if equipo && !app.get_equipo() {
            // El teclado empieza en el disco del que se viene.
            let p = &s.pestanas[s.activa];
            let vengo = p.atras.last().or(p.adelante.last());
            let i = s.sitios.iter().filter(|l| l.clase == sistema::Clase::Disco).enumerate()
                .filter(|(_, l)| vengo.is_some_and(|v| v.starts_with(&l.ruta))).max_by_key(|(_, l)| l.ruta.as_os_str().len()).map_or(0, |(i, _)| i);
            app.set_disco(i as i32);
        }
        app.set_equipo(equipo);
        app.set_orden(orden.columna);
        app.set_baja(orden.baja);
        app.set_hondo(s.hondo);
        app.set_pesos(con_pesos);
        app.set_cuadricula(s.filas.con_minis);
        app.set_mosaico(s.ajustes.mosaico);
        app.set_mirada(s.mirada.map_or(String::new(), |m| format!("{} en «{}»", match m { Mirada::Grandes => "Archivos más grandes", Mirada::Repetidos => "Repetidos", _ => "Lo último que cambió" }, nombre_de(&s.leida))).into());
        app.set_mirada_copias(s.mirada == Some(Mirada::Repetidos));
        app.set_mirada_icono(match s.mirada { Some(Mirada::Repetidos) => 62, Some(Mirada::Recientes) => 65, _ => 61 });
        (s.filas.clone(), foco)
    });
    medida_minis(app);
    app.set_filas(ModelRc::from(filas));
    app.invoke_nuevas_filas(como.pos.unwrap_or(0.0));
    app.invoke_poner_elegido(foco.map_or(-1, |p| p as i32));
    if let (Some(p), true) = (foco, asomar) {
        app.invoke_mostrar(p as i32);
    }
    if let Some(s) = como.sentido {
        app.invoke_entrar(s);
    }
    poner_estado(app);
    eleccion_cambiada(app);
    if como.renombrar {
        acciones::empezar_renombre(app);
    }
}

/// La linea de abajo y el aviso de carpeta vacia.
fn poner_estado(app: &App) {
    let filtro: String = app.get_filtro().trim().chars().take(60).collect();
    let buscando = app.get_buscando();
    let (estado, aviso, detalle, boton) = con(|s| {
        let n = s.filas.row_count();
        let total = s.filas.todo.borrow().len();
        let mut estado = if n == 1 { "1 elemento".into() } else { format!("{n} elementos") };
        if let Some(m) = s.mirada {
            let t = s.filas.todo.borrow();
            let suma: u64 = t.iter().map(|e| e.tam.get()).sum();
            // Lo que se ganaria dejando uno de cada.
            let mut vistos = HashSet::new();
            let sobra: u64 = t.iter().filter(|e| !vistos.insert(e.grupo)).map(|e| e.tam.get()).sum();
            estado = match (buscando, s.mirados, m) {
                (true, (_, Some((a, b))), _) => format!("Comparando… {} de {}{}", cuenta(a), cuenta(b), if sobra > 0 { format!(" · sobran {} hasta ahora", tamano(sobra)) } else { String::new() }),
                (true, (v, _), _) => format!("Mirando… {} archivos", cuenta(v)),
                (_, (v, _), Mirada::Grandes) if v <= total => format!("{} archivos, de mayor a menor · {} en total", cuenta(total), tamano(suma)),
                (_, (v, _), Mirada::Grandes) => format!("Los {} más grandes de {} archivos · {} juntos", cuenta(total), cuenta(v), tamano(suma)),
                (_, (v, _), Mirada::Recientes) => format!("{} de {} archivos, de lo más nuevo a lo más viejo", cuenta(total), cuenta(v.max(total))),
                (_, _, Mirada::Repetidos) => format!("{} con copias · sobran {}", match vistos.len() { 1 => "1 archivo".into(), n => format!("{} archivos", cuenta(n)) }, tamano(sobra)),
            };
            if total == 0 && !buscando { estado = format!("{} archivos mirados", cuenta(s.mirados.0)); }
            else if n < total { estado += &format!(" · {} sin mostrar", total - n); }
        } else if s.hallados.is_some() {
            estado = match (buscando, n) { (true, _) => format!("Buscando… {n}"), (_, 1) => "1 encontrado".into(), _ => format!("{n} encontrados") };
            if s.cortado { estado += " · hay más: escribe algo más concreto"; }
        } else if s.filas.con_pesos {
            let t = s.filas.todo.borrow();
            let suma: u64 = s.filas.vista.borrow().iter().map(|&j| t[j as usize].tam.get()).sum();
            estado = match s.midiendo {
                Some((a, b)) => format!("Midiendo… {a} de {b} carpetas · {} hasta ahora", tamano(suma)),
                None => format!("{estado} · {} en total", tamano(suma)),
            };
        } else if n < total {
            estado += &format!(" · {} sin mostrar", total - n);
        } else if papelera::es(&s.leida) && n > 0 {
            estado += &format!(" · {} en total", tamano(s.filas.todo.borrow().iter().map(|e| e.tam.get()).sum()));
        }
        if sistema::es_equipo(&s.leida) {
            let v: Vec<_> = s.sitios.iter().filter(|l| l.clase == sistema::Clase::Disco).collect();
            let (libre, total) = v.iter().fold((0, 0), |a, l| (a.0 + l.espacio.0, a.1 + l.espacio.1));
            estado = if v.len() == 1 { "1 disco".into() } else { format!("{} discos", v.len()) };
            if total > 0 { estado += &format!(" · {} libres de {} en total", tamano(libre), tamano(total)); }
            app.set_hay_error(false);
            return (estado, String::new(), String::new(), "");
        }
        let (a, d, b) = match &s.error {
            Some(e) => {
                estado.clear();
                ("No pude abrir esta carpeta".into(), e.clone(), "")
            }
            None if n > 0 || buscando => (String::new(), String::new(), ""),
            None if s.mirada.is_some() && total == 0 => match s.mirada {
                Some(Mirada::Repetidos) => ("No hay archivos repetidos".into(), "Se miran los de más de 1 MB que tienen exactamente lo mismo dentro. Lo oculto y lo de Windows no se mira.".into(), ""),
                _ => ("Aquí dentro no hay archivos".into(), String::new(), ""),
            },
            None if s.mirada.is_some() => (format!("Nada coincide con «{filtro}»"), "Pulsa Esc para quitar el filtro.".into(), ""),
            None if s.hallados.is_some() => (format!("Nada coincide con «{filtro}»"), "Tampoco en las subcarpetas. Pulsa Esc para quitar el filtro.".into(), ""),
            None if !filtro.is_empty() => (format!("Nada coincide con «{filtro}»"), "Pulsa Esc para quitar el filtro.".into(), "Buscar en las subcarpetas"),
            None if s.encargo.is_some() && total > 0 => ("Aquí no hay nada que sirva".into(), if s.encargo.as_ref().is_some_and(|e| e.que == elegir::Que::Carpeta) { "No hay más carpetas dentro de esta." } else { "Los demás archivos no son de los que pide la otra app." }.into(), ""),
            None if papelera::es(&s.leida) => ("La papelera está vacía".into(), "Aquí llega lo que borras, por si te arrepientes.".into(), ""),
            None if total > 0 => ("Aquí solo hay archivos ocultos".into(), "Pulsa Ctrl+H para verlos.".into(), "Mostrar los ocultos"),
            None => ("Esta carpeta está vacía".into(), String::new(), ""),
        };
        app.set_hay_error(s.error.is_some());
        (estado, a, d, b)
    });
    app.set_estado(estado.into());
    app.set_aviso_detalle(detalle.into());
    app.set_aviso_boton(boton.into());
    app.set_aviso(aviso.into());
}

// ---------- Elegir ----------

/// La fila donde esta el teclado.
fn foco(app: &App) -> Option<usize> {
    usize::try_from(app.get_elegido()).ok()
}

fn eleccion_cambiada(app: &App) {
    let f = filas();
    let v = f.elegidas();
    let (mut suma, mut sabida) = (0u64, true);
    for &i in &v {
        f.con_entrada(i, |e| {
            suma += e.tam.get();
            sabida &= e.medida.get();
        });
    }
    app.set_cuantas(v.len() as i32);
    let que = if v.len() == 1 { "1 elegido".into() } else { format!("{} elegidos", v.len()) };
    app.set_seleccion(if v.is_empty() { "".into() } else if sabida { format!("{que} · {}", tamano(suma)).into() } else { que.into() });
    elegir::al_elegir(app);
    pedir_previa(app);
}

/// De la fila `a` a la `b`, las dos incluidas.
fn tramo(f: &Filas, a: usize, b: usize) {
    let n = f.row_count();
    f.marcar((0..n).map(|i| (a.min(b)..=a.max(b)).contains(&i)).collect());
}

/// Con el teclado.
fn elegir(app: &App, i: i32, ampliar: bool) {
    let (f, i) = (filas(), i.max(0) as usize);
    match con(|s| s.ancla).filter(|_| ampliar) {
        Some(a) => tramo(&f, a, i),
        None => {
            con(|s| s.ancla = Some(i));
            f.marcar_solo(Some(i));
            elegir::copiar_nombre(app, i);
        }
    }
    eleccion_cambiada(app);
}

/// Se apreto el raton sobre una fila, o en un hueco (-1). Se responde aqui, sin esperar a que se suelte.
fn pulsar(app: &App, i: i32, derecho: bool, control: bool, mayus: bool) {
    let f = filas();
    con(|s| s.al_soltar = None);
    let Ok(i) = usize::try_from(i) else {
        con(|s| (s.ancla, s.ultimo_clic) = (None, None));
        f.marcar_solo(None);
        return eleccion_cambiada(app);
    };
    let Some(ruta) = f.ruta(i) else { return };
    let marcada = f.marcadas.borrow().get(i).is_some_and(|m| *m);
    if derecho {
        if marcada { return; }
    } else if control || mayus {
        con(|s| s.ultimo_clic = None);
        match con(|s| s.ancla).filter(|_| mayus) {
            Some(a) => tramo(&f, a, i),
            None => {
                con(|s| s.ancla = Some(i));
                let mut v = f.marcadas.borrow().clone();
                v[i] = !v[i];
                f.marcar(v);
            }
        }
        return eleccion_cambiada(app);
    } else {
        let doble = con(|s| {
            let d = s.ultimo_clic.as_ref().is_some_and(|(r, t)| *r == ruta && t.elapsed() < DOBLE);
            s.ultimo_clic = (!d).then(|| (ruta, Instant::now()));
            d
        });
        if doble {
            return abrir(app, i);
        }
        if marcada && app.get_cuantas() > 1 {
            // Puede ser el principio de arrastrar todas.
            con(|s| s.al_soltar = Some(i));
            return;
        }
    }
    con(|s| s.ancla = Some(i));
    f.marcar_solo(Some(i));
    if !derecho { elegir::copiar_nombre(app, i); }
    eleccion_cambiada(app);
}

/// El marco que se dibuja con el raton, en medidas de la lista.
fn marcar(app: &App, x0: f32, y0: f32, x1: f32, y1: f32, suma: bool) {
    let f = filas();
    let (cols, w, h, n) = (app.get_cols().max(1) as usize, app.get_celda_w().max(1.0), app.get_alto().max(1.0), f.row_count());
    let mut v = con(|s| {
        if s.base.is_empty() { s.base = if suma { f.marcadas.borrow().clone() } else { vec![false; n] }; }
        s.base.clone()
    });
    v.resize(n, false);
    let mut ultima = None;
    if x1 >= 0.0 && y1 >= 0.0 && x0 < w * cols as f32 {
        for r in (y0.max(0.0) / h) as usize..=(y1 / h) as usize {
            for c in (x0.max(0.0) / w) as usize..=((x1 / w) as usize).min(cols - 1) {
                if let Some(m) = v.get_mut(r * cols + c) {
                    *m = true;
                    ultima = Some(r * cols + c);
                }
            }
        }
    }
    f.marcar(v);
    if let Some(u) = ultima {
        con(|s| s.ancla = Some(u));
        app.invoke_poner_elegido(u as i32);
    }
    eleccion_cambiada(app);
}

/// Deja elegido solo `r`, si esta en la lista.
fn elegir_ruta(app: &App, r: &Path) {
    let f = filas();
    if let Some(i) = f.buscar(r) {
        con(|s| s.ancla = Some(i));
        f.marcar_solo(Some(i));
        app.invoke_poner_elegido(i as i32);
        app.invoke_mostrar(i as i32);
        eleccion_cambiada(app);
    }
}

/// Carpeta, imagen, o lo que sea con su programa.
fn abrir(app: &App, i: usize) {
    if elegir::abrir(app, i) { return; }
    let Some(p) = entrada(i as i32) else { return };
    if p.clase == 0 {
        entrar(app, p.ruta);
    } else if previa::es_imagen(&carpeta::extension(p.ruta.as_os_str())) {
        foto::abrir(app, p.ruta);
    } else {
        acciones::abrir_fuera(app, p.ruta);
    }
}

fn entrada(i: i32) -> Option<Pedido> {
    let f = filas();
    let i = usize::try_from(i).ok()?;
    f.con_entrada(i, |e| Pedido { ruta: f.carpeta.join(&*e.nombre), nombre: visible(e.corto()), fecha: e.fecha, tam: e.tam.get(), clase: carpeta::clase(e.corto(), e.dir).0, caja: (0, 0) })
}

// ---------- Que ocupa mas ----------

fn dejar_de_medir() {
    MEDIDA.fetch_add(1, Relaxed);
    con(|s| s.midiendo = None);
}

/// Mide las carpetas que se ven, si se pidio, y al terminar las ordena.
fn medir(app: &App) {
    dejar_de_medir();
    let turno = MEDIDA.load(Relaxed);
    let Some((todo, faltan, hechas)) = con(|s| {
        if s.pesos.is_none() || s.hallados.is_some() || s.error.is_some() { return None; }
        let (mut faltan, mut hechas) = (vec![], 0);
        for (i, e) in s.todo.borrow().iter().enumerate().filter(|(_, e)| e.dir) {
            let r = s.leida.join(&*e.nombre);
            match s.medidas.get(&r) {
                Some(&n) => {
                    e.tam.set(n);
                    e.medida.set(true);
                    hechas += 1;
                }
                None => faltan.push((i as u32, r)),
            }
        }
        s.midiendo = (!faltan.is_empty()).then_some((hechas, hechas + faltan.len()));
        Some((s.todo.clone(), faltan, hechas))
    }) else { return };
    let ordenar = |app: &App| {
        let como = como_esta(app, Llegada { sentido: Some(0), ..Default::default() });
        mostrar(app, Llegada { pos: como.pos.filter(|_| foco(app).is_some()), ..como });
    };
    if faltan.is_empty() {
        if hechas > 0 { ordenar(app); }
        return;
    }
    poner_estado(app);
    let debil = app.as_weak();
    std::thread::spawn(move || {
        let vigente = || MEDIDA.load(Relaxed) == turno;
        medir::medir(faltan, vigente, |tanda| en_ventana(&debil, move |app| {
            if MEDIDA.load(Relaxed) != turno { return; }
            let f = filas();
            con(|s| {
                let t = s.todo.borrow();
                for &(i, n) in &tanda {
                    let e = &t[i as usize];
                    e.tam.set(n);
                    e.medida.set(true);
                    s.medidas.insert(s.leida.join(&*e.nombre), n);
                    f.mayor.set(f.mayor.get().max(n));
                }
                if let Some(m) = &mut s.midiendo { m.0 += tanda.len(); }
            });
            // Las barras son relativas a la mayor: cambian todas.
            (0..f.row_count()).for_each(|i| f.aviso.row_changed(i));
            poner_estado(&app);
        }));
        en_ventana(&debil, move |app| {
            if MEDIDA.load(Relaxed) == turno {
                con(|s| s.midiendo = None);
                ordenar(&app);
            }
        });
    });
    let _ = todo;
}

fn alternar_pesos(app: &App) {
    if app.get_equipo() { return; }
    dejar_de_medir();
    let venia = dejar_mirada(app);
    let como = if venia { Llegada::default() } else { como_esta(app, Llegada::default()) };
    con(|s| match s.pesos.take() {
        Some(o) if venia => s.pesos = Some(o),
        Some(o) => {
            s.orden = o;
            s.medidas = HashMap::new();
            s.todo.borrow().iter().filter(|e| e.dir && e.de.is_none()).for_each(|e| { e.tam.set(0); e.medida.set(false); });
        }
        None => s.pesos = Some(std::mem::replace(&mut s.orden, Orden { columna: 3, baja: true })),
    });
    mostrar(app, Llegada { sentido: Some(0), pos: None, ..como });
    medir(app);
}

// ---------- Lo mas grande y lo repetido de todo lo de dentro ----------

fn mirar(app: &App, que: Mirada) {
    if con(|s| s.error.is_some() || s.leida != s.pestanas[s.activa].ruta || sistema::especial(&s.leida)) { return; }
    dejar_de_medir();
    sin_filtro(app);
    let turno = BUSCA.load(Relaxed);
    let raiz = con(|s| {
        (s.mirada, s.mirados, s.cortado) = (Some(que), (0, None), false);
        s.orden_hallados = Orden { columna: match que { Mirada::Grandes => 3, Mirada::Recientes => 1, _ => -1 }, baja: true };
        s.hallados = Some(Lista::default());
        s.recientes = que == Mirada::Recientes && s.leida == sistema::inicio();
        s.leida.clone()
    });
    pintar(app);
    app.set_buscando(true);
    mostrar(app, Llegada { sentido: Some(0), ..Default::default() });
    let debil = app.as_weak();
    std::thread::spawn(move || {
        let vigente = || BUSCA.load(Relaxed) == turno;
        let ultimo = RefCell::new(None);
        let poner = |v: Option<Vec<Entrada>>, mirados| {
            if let Some(v) = &v { ultimo.replace(Some((v.clone(), mirados))); }
            en_ventana(&debil, move |app| poner_mirada(&app, turno, v, mirados, false));
        };
        match que {
            Mirada::Grandes => medir::grandes(&raiz, vigente, |v, n| poner(Some(v), (n, None))),
            Mirada::Recientes => medir::recientes(&raiz, vigente, |v, n| poner(Some(v), (n, None))),
            Mirada::Repetidos => {
                let mut n = 0;
                medir::repetidos(&raiz, vigente, |p| match p {
                    medir::Paso::Mirando(m) => { n = m; poner(None, (n, None)) }
                    medir::Paso::Comparando(a, b, v) => poner(Some(v), (n, Some((a, b)))),
                });
            }
        }
        // Algo pudo borrarse mientras se miraba.
        let (v, mirados) = ultimo.take().unwrap_or_default();
        let v = que_siguen(&raiz, v, que);
        en_ventana(&debil, move |app| poner_mirada(&app, turno, Some(v), mirados, true));
    });
}

/// Los que siguen en el disco. Un repetido que se queda solo ya no lo es.
fn que_siguen(raiz: &Path, mut v: Vec<Entrada>, que: Mirada) -> Vec<Entrada> {
    v.retain(|e| archivos::existe(&raiz.join(&*e.nombre)));
    if que == Mirada::Repetidos {
        let mut n: HashMap<u32, u32> = HashMap::new();
        for e in &v { *n.entry(e.grupo).or_default() += 1; }
        v.retain(|e| n[&e.grupo] > 1);
    }
    v
}

fn poner_mirada(app: &App, turno: u64, v: Option<Vec<Entrada>>, mirados: (usize, Option<(usize, usize)>), fin: bool) {
    if BUSCA.load(Relaxed) != turno { return; }
    // Mientras se arrastra o se escribe un nombre la lista no se mueve; lo ultimo espera a que se acabe.
    if v.is_some() && (app.get_renombrando() || app.get_arrastrando() || app.get_marco()) {
        if fin {
            let d = app.as_weak();
            Timer::single_shot(Duration::from_millis(200), move || if let Some(app) = d.upgrade() { poner_mirada(&app, turno, v, mirados, true) });
        }
        return;
    }
    con(|s| s.mirados = mirados);
    if fin { app.set_buscando(false); }
    let v = v.filter(|v| con(|s| s.hallados.as_ref().is_none_or(|h| {
        let h = h.borrow();
        h.len() != v.len() || h.iter().zip(v).any(|(a, b)| a.nombre != b.nombre || a.grupo != b.grupo)
    })));
    if let Some(v) = v {
        // Se elige por nombre, y antes de cambiar la lista.
        let como = como_esta(app, Llegada::default());
        con(|s| s.hallados = Some(Rc::new(RefCell::new(v))));
        mostrar(app, como);
    } else {
        poner_estado(app);
    }
}

/// Tras un cambio nuestro: lo que ya no esta sale de la lista, sin volver a mirarlo todo.
fn repasar(app: &App, como: Llegada) {
    if app.get_buscando() { return; }
    let Some((que, raiz, v, turno)) = con(|s| {
        s.repaso += 1;
        Some((s.mirada?, s.leida.clone(), s.hallados.as_ref()?.borrow().clone(), s.repaso))
    }) else { return };
    let debil = app.as_weak();
    std::thread::spawn(move || {
        let v = que_siguen(&raiz, v, que);
        en_ventana(&debil, move |app| if con(|s| s.repaso == turno && s.mirada == Some(que) && s.leida == raiz) && !app.get_buscando() {
            con(|s| s.hallados = Some(Rc::new(RefCell::new(v))));
            mostrar(&app, como);
        });
    });
}

/// Lo que cambia de nombre o de carpeta sigue en la lista con su ruta nueva.
fn mudar(pares: &[(PathBuf, PathBuf)]) {
    con(|s| if let (true, Some(h)) = (s.mirada.is_some(), &s.hallados) {
        let m: HashMap<&Path, &Path> = pares.iter().map(|(de, a)| (de.as_path(), a.as_path())).collect();
        for e in h.borrow_mut().iter_mut() {
            if let Some(n) = m.get(&*s.leida.join(&*e.nombre)).and_then(|a| a.strip_prefix(&s.leida).ok()) { e.nombre = n.as_os_str().into(); }
        }
    });
}

fn dejar_mirada(app: &App) -> bool {
    let habia = con(|s| s.mirada.take().is_some());
    if habia {
        sin_filtro(app);
        con(|s| s.hallados = None);
        pintar(app);
    }
    habia
}

/// Vuelve a la carpeta normal.
fn cerrar_mirada(app: &App) -> bool {
    let habia = dejar_mirada(app);
    if habia {
        mostrar(app, Llegada { sentido: Some(-1), ..Default::default() });
        medir(app);
    }
    habia
}

/// De cada grupo de iguales, todos menos el mas antiguo.
fn elegir_copias(app: &App) {
    let f = filas();
    let v = {
        let (t, mut vistos) = (f.todo.borrow(), HashSet::new());
        let copias: Vec<bool> = t.iter().map(|e| e.grupo > 0 && !vistos.insert(e.grupo)).collect();
        f.vista.borrow().iter().map(|&j| copias[j as usize]).collect()
    };
    f.marcar(v);
    eleccion_cambiada(app);
}

// ---------- Filtrar y buscar ----------

fn filtrar(app: &App) {
    if con(|s| s.mirada.is_some()) {
        let como = como_esta(app, Llegada::default());
        return mostrar(app, Llegada { pos: None, ..como });
    }
    let hondo = con(|s| hay_que_buscar(s, &app.get_filtro()));
    BUSCA.fetch_add(1, Relaxed);
    if hondo {
        // Una pausa corta, para no empezar de nuevo con cada letra.
        let d = app.as_weak();
        con(|s| s.espera_busca.start(TimerMode::SingleShot, Duration::from_millis(170), move || if let Some(app) = d.upgrade() { buscar(&app, Llegada { sentido: Some(0), ..Default::default() }) }));
        return;
    }
    con(|s| s.espera_busca.stop());
    app.set_buscando(false);
    // Lo elegido en la busqueda y en la carpeta no se llaman igual.
    let venia = con(|s| s.hallados.take().is_some());
    let como = if venia { Llegada { sentido: Some(0), ..Default::default() } } else { como_esta(app, Llegada::default()) };
    mostrar(app, Llegada { pos: None, ..como });
    if venia { medir(app); }
}

/// Busca en la carpeta y en todo lo que tiene dentro. Va mostrando lo que encuentra, salvo si es la misma busqueda otra vez.
fn buscar(app: &App, como: Llegada) {
    dejar_de_medir();
    let turno = BUSCA.fetch_add(1, Relaxed) + 1;
    let igual = como.igual;
    let filtro = carpeta::Filtro::new(&app.get_filtro(), hoy());
    let nuevos = Lista::default();
    let (raiz, ocultos) = con(|s| {
        s.cortado = false;
        if !igual {
            s.orden_hallados = Orden { columna: -1, baja: false };
            s.hallados = Some(nuevos.clone());
        }
        (s.leida.clone(), s.ajustes.ocultos)
    });
    app.set_buscando(true);
    if !igual { mostrar(app, Llegada { sentido: como.sentido, ..Default::default() }); }
    let debil = app.as_weak();
    std::thread::spawn(move || {
        let vigente = || BUSCA.load(Relaxed) == turno;
        let mut guardados = vec![];
        let cortado = medir::buscar(&raiz, &filtro, ocultos, vigente, |tanda| {
            if igual { guardados.extend(tanda); return; }
            en_ventana(&debil, move |app| if BUSCA.load(Relaxed) == turno {
                let f = filas();
                let (antes, n) = (f.todo.borrow().len(), tanda.len());
                f.todo.borrow_mut().extend(tanda);
                f.vista.borrow_mut().extend(antes as u32..(antes + n) as u32);
                f.marcadas.borrow_mut().resize(antes + n, false);
                if n > 0 { f.aviso.row_added(antes, n); }
                poner_estado(&app);
            });
        });
        en_ventana(&debil, move |app| if BUSCA.load(Relaxed) == turno {
            app.set_buscando(false);
            con(|s| {
                s.cortado = cortado;
                if igual { s.hallados = Some(Rc::new(RefCell::new(guardados))); }
            });
            if igual { let c = como_esta(&app, como); mostrar(&app, c); } else { poner_estado(&app); }
        });
    });
}

// ---------- Ir de un sitio a otro ----------

/// Mueve la pestana activa a otra carpeta y anota de donde venia.
fn ir(app: &App, destino: PathBuf, como: Llegada) {
    let cambia = con(|s| {
        let p = &mut s.pestanas[s.activa];
        if p.ruta == destino {
            return false;
        }
        p.atras.push(std::mem::replace(&mut p.ruta, destino));
        p.adelante.clear();
        true
    });
    if cambia {
        sin_filtro(app);
        cargar(app, como);
    } else {
        cerrar_mirada(app);
        cargar(app, Llegada { igual: como.foco.is_none(), sentido: None, ..como });
    }
}

fn sin_filtro(app: &App) {
    BUSCA.fetch_add(1, Relaxed);
    con(|s| s.espera_busca.stop());
    app.set_buscando(false);
    app.set_filtro(SharedString::new());
}

fn entrar(app: &App, destino: PathBuf) {
    ir(app, destino, Llegada::a(None, 1));
}

/// El hijo de `arriba` por el que se llega a `de`, para dejarlo elegido al volver.
fn hijo_hacia(arriba: &Path, de: &Path) -> Option<OsString> {
    match de.strip_prefix(arriba).ok()?.components().next()? {
        Component::Normal(n) => Some(n.to_owned()),
        _ => None,
    }
}

fn historial(app: &App, atras: bool) {
    if atras && cerrar_mirada(app) { return; }
    let como = con(|s| {
        let p = &mut s.pestanas[s.activa];
        let destino = if atras { p.atras.pop() } else { p.adelante.pop() }?;
        let de = std::mem::replace(&mut p.ruta, destino);
        let elegir = hijo_hacia(&p.ruta, &de);
        if atras { p.adelante.push(de) } else { p.atras.push(de) }
        Some(Llegada::a(elegir, if atras { -1 } else { 1 }))
    });
    if let Some(como) = como {
        sin_filtro(app);
        cargar(app, como);
    }
}

/// Varios pasos de golpe, elegidos en la lista de los botones.
fn saltar(app: &App, pasos: usize, atras: bool) {
    dejar_mirada(app);
    con(|s| {
        let p = &mut s.pestanas[s.activa];
        for _ in 1..pasos {
            let Some(d) = (if atras { p.atras.pop() } else { p.adelante.pop() }) else { break };
            let de = std::mem::replace(&mut p.ruta, d);
            if atras { p.adelante.push(de) } else { p.atras.push(de) }
        }
    });
    historial(app, atras);
}

/// A una carpeta que contiene a la actual.
fn salir_a(app: &App, destino: PathBuf) {
    let elegir = con(|s| hijo_hacia(&destino, &s.pestanas[s.activa].ruta));
    ir(app, destino, Llegada::a(elegir, -1));
}

fn pedir_previa(app: &App) {
    let pedido = entrada(app.get_elegido()).filter(|_| app.get_vista_abierta())
        .map(|p| Pedido { caja: (app.get_v_caja_w().clamp(16, 2000) as u32, app.get_v_caja_h().clamp(16, 2000) as u32), ..p });
    let (repetido, misma) = con(|s| {
        let r = (s.previa == pedido, matches!((&s.previa, &pedido), (Some(a), Some(b)) if a.ruta == b.ruta));
        s.previa = pedido.clone();
        r
    });
    if repetido {
        return;
    }
    let turno = PREVIA.fetch_add(1, Relaxed) + 1;
    let Some(p) = pedido else {
        con(|s| s.espera.stop());
        app.set_v_nombre(SharedString::new());
        app.set_v_datos(SharedString::new());
        app.set_v_texto(SharedString::new());
        app.set_v_hay_imagen(false);
        app.set_v_imagen(Image::default());
        return;
    };
    let debil = app.as_weak();
    // Una pausa corta: al bajar rapido por la lista no se abre cada archivo.
    let arrancar = move || {
        let (debil, p) = (debil.clone(), p.clone());
        std::thread::spawn(move || {
            let vigente = || PREVIA.load(Relaxed) == turno;
            let Some(v) = previa::preparar(&p.ruta, p.caja, vigente) else { return };
            let _ = slint::invoke_from_event_loop(move || {
                let Some(app) = debil.upgrade() else { return };
                if PREVIA.load(Relaxed) != turno {
                    return;
                }
                app.set_v_nombre(p.nombre.as_str().into());
                let cuando = fecha(p.fecha);
                app.set_v_datos(if cuando.is_empty() { v.datos } else { format!("{}\n{} {cuando}", v.datos, if app.get_papelera() { "Eliminado" } else { "Modificado" }) }.into());
                app.set_v_texto(v.texto.into());
                app.set_v_clase(p.clase);
                app.set_v_hay_imagen(v.imagen.is_some());
                app.set_v_imagen(v.imagen.map_or_else(Image::default, |(px, w, h)| {
                    Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(&px, w, h))
                }));
                if !misma {
                    app.invoke_entrar_vista();
                }
            });
        });
    };
    con(|s| s.espera.start(TimerMode::SingleShot, Duration::from_millis(90), arrancar));
}

/// Quita "." y ".." y las barras que sobran, sin tocar el disco.
fn limpia(r: &Path) -> PathBuf {
    let mut l = PathBuf::new();
    for c in r.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => { l.pop(); }
            c => l.push(c),
        }
    }
    l
}

/// Cambia cada %NOMBRE% que exista por su valor.
fn variables(t: &str, valor: impl Fn(&str) -> Option<String>) -> String {
    let (mut r, mut resto) = (String::new(), t);
    while let Some(a) = resto.find('%') {
        let Some(b) = resto[a + 1..].find('%') else { break };
        match valor(&resto[a + 1..a + 1 + b]).filter(|_| b > 0) {
            Some(v) => {
                r += &resto[..a];
                r += &v;
                resto = &resto[a + b + 2..];
            }
            None => {
                r += &resto[..a + 1 + b];
                resto = &resto[a + 1 + b..];
            }
        }
    }
    r + resto
}

/// Lo que se escribe en la barra: con comillas, ~, %VARIABLES% o a partir de la carpeta actual.
fn ruta_escrita(t: &str, actual: &Path) -> Option<PathBuf> {
    let t = t.trim().trim_matches('"').trim();
    if t.is_empty() {
        return None;
    }
    for r in [sistema::EQUIPO, papelera::PAPELERA] {
        if t.to_lowercase() == r.to_lowercase() && !actual.join(t).exists() { return Some(r.into()); }
    }
    let casa = sistema::inicio();
    let actual = if sistema::especial(actual) { casa.as_path() } else { actual };
    let casa = t.strip_prefix('~').filter(|r| r.is_empty() || r.starts_with(['/', '\\']));
    if let Some(r) = casa {
        return Some(limpia(&sistema::inicio().join(r.trim_start_matches(['/', '\\']))));
    }
    let literal = actual.join(t);
    let r = if t.contains('%') && !literal.exists() { actual.join(variables(t, |n| std::env::var(n).ok())) } else { literal };
    let c = r.to_string_lossy();
    // "C:" a secas significa otra cosa en Windows.
    Some(limpia(&if c.len() == 2 && c.ends_with(':') { PathBuf::from(format!("{c}\\")) } else { r }))
}

/// En Windows "c:\\users" sirve igual que "C:\\Users": se muestra como esta en el disco.
fn como_en_disco(r: PathBuf) -> PathBuf {
    if !cfg!(windows) {
        return r;
    }
    let Ok(real) = std::fs::canonicalize(&r) else { return r };
    let real = real.to_string_lossy();
    let real = real.strip_prefix(r"\\?\").unwrap_or(&real);
    // Si es distinta de verdad (un acceso a otra carpeta), se respeta la escrita.
    if real.to_lowercase() == r.to_string_lossy().to_lowercase() { real.into() } else { r }
}

/// Tab al escribir la ruta: la primera carpeta que empieza asi, y con mas Tab las siguientes.
fn completar(app: &App, t: String, atras: bool) {
    let sigue = con(|s| {
        let (v, i) = &mut s.propuestas;
        if v.get(*i) != Some(&t) || v.len() < 2 { return None; }
        *i = (*i + if atras { v.len() - 1 } else { 1 }) % v.len();
        Some(v[*i].clone())
    });
    if let Some(t) = sigue { return app.invoke_poner_ruta(t.into()); }
    let (actual, debil) = (con(|s| s.pestanas[s.activa].ruta.clone()), app.as_weak());
    std::thread::spawn(move || {
        let corte = t.rfind(['/', '\\']).map_or(0, |i| i + 1);
        let (antes, empieza) = t.split_at(corte);
        let donde = if antes.is_empty() { Some(actual) } else { ruta_escrita(antes, &actual) };
        let empieza = carpeta::aplanar(empieza);
        let mut v: Vec<String> = donde.and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten()
            .filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| carpeta::aplanar(n).starts_with(&empieza)).collect();
        v.sort_by_key(|n| (n.starts_with('.'), carpeta::aplanar(n)));
        // Si solo puede ser una, se deja lista para seguir por dentro.
        let barra = if v.len() == 1 { std::path::MAIN_SEPARATOR_STR } else { "" };
        let v: Vec<String> = v.into_iter().take(200).map(|n| format!("{antes}{n}{barra}")).collect();
        en_ventana(&debil, move |app| {
            let Some(primera) = v.first().filter(|_| app.get_editando() && app.get_ruta_escrita() == t.as_str()).cloned() else { return };
            con(|s| s.propuestas = (v, 0));
            app.invoke_poner_ruta(primera.into());
        });
    });
}

/// Va a la ruta escrita. Si es un archivo, abre su carpeta y lo deja elegido.
fn ir_a_escrita(app: &App, t: String) {
    let actual = con(|s| s.pestanas[s.activa].ruta.clone());
    let turno = CARPETA.load(Relaxed);
    let debil = app.as_weak();
    // En otro hilo: preguntar por una unidad de red caida tarda.
    std::thread::spawn(move || {
        let Some(r) = ruta_escrita(&t, &actual).map(como_en_disco) else { return };
        let archivo = r.is_file();
        let _ = slint::invoke_from_event_loop(move || {
            let Some(app) = debil.upgrade() else { return };
            if CARPETA.load(Relaxed) != turno {
                return;
            }
            match (r.parent(), r.file_name()) {
                (Some(p), Some(n)) if archivo => ir(&app, p.to_path_buf(), Llegada::a(Some(n.to_owned()), 1)),
                _ => entrar(&app, r),
            }
        });
    });
}

/// Guarda donde estabas en la pestana que se deja de ver.
fn guardar(app: &App) {
    if con(|s| s.mirada.is_some()) { return; }
    let f = filas();
    let (filtro, foco, pos) = (app.get_filtro(), foco(app).and_then(|i| f.nombre(i)), app.get_posicion());
    let elegidas = f.elegidas().into_iter().filter_map(|i| f.nombre(i)).collect();
    con(|s| {
        let p = &mut s.pestanas[s.activa];
        // Si aun estaba cargando, lo que se ve es de otra carpeta.
        if s.leida == p.ruta {
            (p.filtro, p.foco, p.elegidas, p.pos) = (filtro, foco, elegidas, pos);
        }
    });
}

/// Muestra la pestana activa tal como se dejo.
fn retomar(app: &App, sentido: i32) {
    sin_filtro(app);
    let como = con(|s| {
        let p = &mut s.pestanas[s.activa];
        app.set_filtro(p.filtro.clone());
        Llegada { foco: p.foco.clone(), elegidas: std::mem::take(&mut p.elegidas), pos: Some(p.pos), sentido: Some(sentido), ..Default::default() }
    });
    cargar(app, como);
}

fn cerrar_pestana(app: &App, i: usize) {
    enum Queda { Nada, Igual, Otra }
    guardar(app);
    let queda = con(|s| {
        if i >= s.pestanas.len() { return Queda::Igual; }
        if s.pestanas.len() == 1 { return Queda::Nada; }
        let p = s.pestanas.remove(i);
        if s.cerradas.len() >= 20 { s.cerradas.remove(0); }
        s.cerradas.push(p.ruta);
        s.m_pestanas.remove(i);
        let era = i == s.activa;
        if i < s.activa || s.activa == s.pestanas.len() { s.activa -= 1; }
        if era { Queda::Otra } else { Queda::Igual }
    });
    match queda {
        Queda::Nada => cerrar(app),
        Queda::Igual => pintar(app),
        Queda::Otra => retomar(app, 0),
    }
}

/// Junto a la actual. Con `quedarse`, sin dejar de ver la de ahora.
fn nueva_pestana(app: &App, ruta: Option<PathBuf>, quedarse: bool) {
    if con(|s| s.pestanas.len() >= MAX_PESTANAS) {
        acciones::avisar(app, &format!("Ya hay {MAX_PESTANAS} pestañas abiertas"));
        return;
    }
    if !quedarse { guardar(app); }
    con(|s| {
        let ruta = ruta.unwrap_or_else(|| s.pestanas[s.activa].ruta.clone());
        let i = s.activa + 1;
        s.m_pestanas.insert(i, nombre_de(&ruta).into());
        s.pestanas.insert(i, Pestana { ruta, ..Default::default() });
        if !quedarse { s.activa = i; }
    });
    if quedarse { pintar(app); } else { retomar(app, 1); }
}

/// Otra app, el escritorio o Win+E piden ver una carpeta, quiza con algo elegido.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn abrir_de_fuera(app: &App, ruta: PathBuf, elegir: &[OsString]) {
    app.invoke_despejar();
    let ruta = como_en_disco(limpia(&ruta));
    let (ya, activa, hay) = con(|s| {
        let es = |i: &usize| s.pestanas[*i].ruta == ruta;
        (Some(s.activa).filter(es).or_else(|| (0..s.pestanas.len()).find(es)), s.activa, s.pestanas.len())
    });
    match ya {
        Some(i) if i == activa => {}
        Some(i) => app.invoke_cambiar_pestana(i as i32),
        None if hay >= MAX_PESTANAS => entrar(app, ruta.clone()),
        None => nueva_pestana(app, Some(ruta.clone()), false),
    }
    if !elegir.is_empty() {
        sin_filtro(app);
        ir(app, ruta, Llegada { foco: elegir.first().cloned(), elegidas: elegir.to_vec(), ..Default::default() });
    }
}

fn cerrar(app: &App) {
    if elegir::eligiendo() { return elegir::responder(app, elegir::Respuesta::Nada); }
    guardar_ajustes(app);
    let _ = app.hide();
}

/// Busca carpetas y discos en otro hilo: un disco dormido tarda en contestar.
fn buscar_lugares(app: &App) {
    let debil = app.as_weak();
    std::thread::spawn(move || {
        let v = sistema::sitios();
        en_ventana(&debil, move |app| {
            con(|s| s.sitios = v);
            pintar_lugares(&app);
        });
    });
}

/// Las carpetas de siempre, las fijadas y los discos. En `sitios` quedan en el mismo orden que en pantalla.
fn pintar_lugares(app: &App) {
    use sistema::{Clase, Sitio};
    const COLORES: [u32; 10] = [0x4a90f5, 0x21aabf, 0x2fa574, 0x7d83f0, 0x2fb58c, 0xa273f2, 0xe2609f, 0x7f8aa3, 0xe39a3b, 0x21aabf];
    con(|s| {
        s.sitios.retain(|l| l.clase != Clase::Fijado);
        let i = s.sitios.iter().position(|l| l.clase != Clase::Carpeta).unwrap_or(s.sitios.len());
        let fijados: Vec<Sitio> = s.ajustes.fijados.iter()
            .map(|r| Sitio { nombre: nombre_de(r), ruta: r.clone(), detalle: String::new(), clase: Clase::Fijado, uso: 0.0, espacio: (0, 0), icono: 23 }).collect();
        s.sitios.splice(i..i, fijados);
        let (mut y, mut rotulos, mut antes) = (4.0, vec![], Clase::Carpeta);
        let lugares = s.sitios.iter().map(|l| {
            let suelta = matches!(l.clase, Clase::Papelera | Clase::Recientes | Clase::Equipo);
            if l.clase != antes && !suelta {
                y += 10.0;
                rotulos.push(Rotulo { texto: if l.clase == Clase::Fijado { "Fijadas" } else { "Discos" }.into(), y });
                y += 24.0;
            }
            antes = if suelta { antes } else { l.clase };
            let l = Lugar {
                nombre: l.nombre.as_str().into(),
                detalle: l.detalle.as_str().into(),
                disco: !l.detalle.is_empty(),
                uso: l.uso,
                icono: l.icono,
                tinte: match l.clase {
                    Clase::Fijado => Color::from_argb_u8(0, 0, 0, 0),
                    Clase::Papelera => Color::from_rgb_u8(0x7f, 0x8a, 0xa3),
                    Clase::Recientes => Color::from_rgb_u8(0xe3, 0x9a, 0x3b),
                    Clase::Equipo => Color::from_rgb_u8(0x4a, 0x90, 0xf5),
                    _ => Color::from_argb_encoded(0xff00_0000 | COLORES[(l.icono - 13).clamp(0, 9) as usize]),
                },
                y,
            };
            y += if l.disco { 58.0 } else { 36.0 };
            l
        }).collect();
        igualar(&s.m_lugares, lugares);
        igualar(&s.m_rotulos, rotulos);
        igualar(&s.m_discos, s.sitios.iter().enumerate().filter(|(_, l)| l.clase == Clase::Disco).map(|(i, l)| Disco {
            nombre: l.nombre.as_str().into(),
            libre: if l.espacio.1 > 0 { format!("{} libres", tamano(l.espacio.0)) } else { "Sin datos del espacio".into() }.into(),
            total: if l.espacio.1 > 0 { format!("de {}", tamano(l.espacio.1)) } else { String::new() }.into(),
            uso: l.uso, icono: l.icono, lugar: i as i32,
        }).collect());
    });
    pintar(app);
    if app.get_equipo() { poner_estado(app); }
}

/// Cada dos segundos mira si la carpeta o los discos cambiaron desde fuera.
fn vigia(debil: Weak<App>) {
    let mut discos = sistema::discos();
    loop {
        // Una carpeta lenta se vuelve a leer menos a menudo.
        std::thread::sleep(Duration::from_millis(2000.max(TARDANZA.load(Relaxed) * 20)));
        let d = sistema::discos();
        if d != discos {
            discos = d;
            if debil.upgrade_in_event_loop(|app| buscar_lugares(&app)).is_err() { return }
        }
        let v = VIGILADA.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Some((ruta, antes)) = v else { continue };
        if fecha_de(&ruta) == antes {
            continue;
        }
        let r = debil.upgrade_in_event_loop(move |app| {
            let sigue = VIGILADA.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|v| v.0 == ruta);
            // A mitad de escribir un nombre, de arrastrar o de medir, la lista no se toca.
            let ocupado = app.get_renombrando() || app.get_arrastrando() || app.get_marco() || con(|s| s.midiendo.is_some());
            if sigue && !ocupado {
                cargar(&app, Llegada { igual: true, ..Default::default() });
            }
        });
        if r.is_err() { return }
    }
}

// ---------- Ajustes ----------

fn guardar_ajustes(app: &App) {
    // Elegir algo para otra app no cambia como se deja la de siempre.
    if elegir::eligiendo() { return; }
    let a = con(|s| {
        s.espera_guardar.stop();
        if s.recordar { (s.ajustes.pestanas, s.ajustes.activa) = (s.pestanas.iter().map(|p| p.ruta.clone()).collect(), s.activa); }
        anotar_sitio(s);
        s.ajustes.panel = app.get_ver_vista();
        s.ajustes.lateral = app.get_ver_lateral();
        s.ajustes.anchos = [app.get_l_elegido(), app.get_v_elegido(), app.get_p_elegido(), app.get_c_fecha(), app.get_c_tipo(), app.get_c_tam(), app.get_c_creada()].map(|x| x.round() as i32);
        let v = s.general.unwrap_or_else(|| vista_de(s));
        Ajustes { cuadricula: v.cuadricula, mosaico: v.mosaico, columna: v.columna, baja: v.baja, ..s.ajustes.clone() }
    });
    if !cfg!(test) { a.guardar(); }
}

/// Apunta donde esta la ventana, y dice si es otro sitio que el que habia.
#[cfg(windows)]
fn anotar_sitio(s: &mut Estado) -> bool {
    let Some((d, m)) = ventana::sitio() else { return false };
    let antes = (s.ajustes.sitio.replace(d), std::mem::replace(&mut s.ajustes.maximizada, m));
    antes != (Some(d), m)
}

#[cfg(not(windows))]
fn anotar_sitio(_: &mut Estado) -> bool { false }

/// Cuanto miden las miniaturas en la pantalla. Se guardan las justas para unas dos ventanas.
fn medida_minis(app: &App) {
    let t = app.window().size();
    if minis::medida(app.get_mini_px().clamp(0, 640) as u32, (t.width as usize * t.height as usize * 8).clamp(8 << 20, 48 << 20)) {
        let f = filas();
        (0..f.row_count()).for_each(|i| f.aviso.row_changed(i));
    }
}

fn mosaico(app: &App, d: i32) {
    let cambia = con(|s| {
        let antes = (s.ajustes.cuadricula, s.ajustes.mosaico);
        // Desde la lista, agrandar pasa a la cuadricula; y achicar del todo, a la lista.
        s.ajustes = match (s.ajustes.cuadricula && s.pesos.is_none() && s.mirada.is_none(), d > 0) {
            (false, true) => Ajustes { cuadricula: true, mosaico: 0, ..s.ajustes.clone() },
            (false, false) => return false,
            (true, false) if s.ajustes.mosaico == 0 => Ajustes { cuadricula: false, mosaico: 1, ..s.ajustes.clone() },
            _ => Ajustes { mosaico: (s.ajustes.mosaico + d).clamp(0, 3), ..s.ajustes.clone() },
        };
        antes != (s.ajustes.cuadricula, s.ajustes.mosaico)
    });
    if cambia { cambiar_vista(app); }
}

/// Lista o cuadricula, sin perder de vista donde estabas.
fn cambiar_vista(app: &App) {
    let como = como_esta(app, Llegada::default());
    let (cols, alto) = (app.get_cols().max(1) as f32, app.get_alto().max(1.0));
    let primera = (-app.get_posicion() / alto).floor() * cols;
    let como = if con(|s| s.ajustes.cuadricula) && dejar_mirada(app) { Llegada::default() } else { como };
    if let Some(o) = con(|s| s.pesos.take().filter(|_| s.ajustes.cuadricula)) {
        dejar_de_medir();
        con(|s| s.orden = o);
    }
    con(anotar_vista);
    mostrar(app, Llegada { sentido: Some(0), pos: None, ..como });
    medida_minis(app);
    if foco(app).is_none() {
        app.invoke_nuevas_filas(-(primera / app.get_cols().max(1) as f32).floor() * app.get_alto());
    }
    guardar_ajustes(app);
}

fn zona_barra(app: &App) {
    #[cfg(windows)]
    {
        let e = app.window().scale_factor();
        let p = |x: f32| (x * e).round() as i32;
        ventana::LIBRE_DESDE.store(p(app.get_libre_desde()), Relaxed);
        ventana::LIBRE_HASTA.store(p(app.get_libre_hasta()), Relaxed);
        ventana::BARRA_ALTO.store(p(app.get_alto_barra()), Relaxed);
    }
    let _ = app;
}

fn enlazar<A: 'static>(app: &App, f: impl Fn(&App, A) + 'static) -> impl Fn(A) + 'static {
    let d: Weak<App> = app.as_weak();
    move |a| if let Some(app) = d.upgrade() { f(&app, a) }
}
/// Une una llamada sin datos con lo que hace.
macro_rules! al { ($app:ident, $m:ident, $f:expr) => {{ let g = enlazar(&$app, $f); $app.$m(move || g(())); }}; }
pub(crate) use al;

fn poner_anchos(app: &App, a: [i32; 7]) {
    let [l, v, p, f, t, n, c] = a.map(|x| x as f32);
    app.set_l_elegido(l);
    app.set_v_elegido(v);
    app.set_p_elegido(p);
    app.set_c_fecha(f);
    app.set_c_tipo(t);
    app.set_c_tam(n);
    app.set_c_creada(c);
}

fn poner_columnas(app: &App) {
    let [f, t, n, c] = con(|s| s.ajustes.columnas);
    app.set_con_fecha(f);
    app.set_con_tipo(t);
    app.set_con_tam(n);
    app.set_con_creada(c);
}

/// Lo que va pasando, a un archivo. Solo en la copia que se compila para las pruebas en Windows: en la que se publica no
/// queda nada de esto.
#[cfg(windows)]
pub fn diario(t: impl FnOnce() -> String) {
    if option_env!("EXPLORADOR_DIARIO").is_none() { return; }
    use std::io::Write;
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() % 1_000_000);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("explorador-diario.txt")) {
        let _ = writeln!(f, "{ms:06} {}", t());
    }
}

/// Los ajustes se escriben un poco despues, por si se sigue cambiando.
fn guardar_luego(app: &App) {
    let d = app.as_weak();
    con(|s| s.espera_guardar.start(TimerMode::SingleShot, Duration::from_millis(1200), move || if let Some(app) = d.upgrade() { guardar_ajustes(&app); }));
}

/// Crea la ventana y conecta cada boton.
fn construir(ruta: PathBuf, a: Ajustes) -> Result<App, slint::PlatformError> {
    let app = App::new()?;
    app.set_version(env!("CARGO_PKG_VERSION").into());
    let (m_pestanas, m_migas, m_lugares, m_rotulos) = (Rc::<VecModel<_>>::default(), Rc::<VecModel<_>>::default(), Rc::<VecModel<_>>::default(), Rc::<VecModel<_>>::default());
    app.set_pestanas(ModelRc::from(m_pestanas.clone()));
    app.set_migas(ModelRc::from(m_migas.clone()));
    app.set_lugares(ModelRc::from(m_lugares.clone()));
    app.set_rotulos(ModelRc::from(m_rotulos.clone()));
    let m_discos = Rc::<VecModel<Disco>>::default();
    app.set_discos(ModelRc::from(m_discos.clone()));
    app.set_ver_vista(a.panel);
    app.set_ver_lateral(a.lateral);
    poner_anchos(&app, a.anchos);
    app.set_ancho_inicial(a.ancho as f32);
    app.set_alto_inicial(a.alto as f32);
    app.set_sin_marco(!cfg!(windows));
    if a.oscuro.is_some_and(|o| o != app.global::<Tema>().get_oscuro()) {
        app.global::<Tema>().invoke_alternar();
    }
    // Las de la ultima vez, si la que se pide es la que se estaba viendo.
    let (rutas, activa) = if a.pestanas.get(a.activa) == Some(&ruta) { (a.pestanas.clone(), a.activa) } else { (vec![ruta], 0) };
    ESTADO.set(Some(Estado {
        pestanas: rutas.into_iter().map(|ruta| Pestana { ruta, ..Default::default() }).collect(),
        activa,
        cerradas: vec![],
        recordar: false,
        mirada: None,
        mirados: (0, None),
        repaso: 0,
        leida: PathBuf::new(),
        todo: Lista::default(),
        hallados: None,
        cortado: false,
        error: None,
        filas: Rc::new(Filas::vacia()),
        orden: Orden { columna: a.columna, baja: a.baja },
        orden_hallados: Orden { columna: -1, baja: false },
        ajustes: a,
        general: None,
        propuestas: Default::default(),
        encargo: None,
        descargas: None,
        pendiente: None,
        hondo: false,
        pesos: None,
        midiendo: None,
        medidas: HashMap::new(),
        sitios: vec![],
        previa: None,
        espera: Timer::default(),
        espera_busca: Timer::default(),
        espera_guardar: Timer::default(),
        ancla: None,
        ultimo_clic: None,
        al_soltar: None,
        base: vec![],
        acciones: Default::default(),
        m_pestanas,
        m_migas,
        m_lugares,
        m_rotulos,
        m_discos,
        recientes: false,
    }));

    poner_columnas(&app);
    al!(app, on_medidas_cambiadas, |app, ()| guardar_luego(app));
    al!(app, on_anchos_normales, |app, ()| {
        let de = ajustes::ANCHOS.map(|a| a.1);
        poner_anchos(app, [app.get_l_elegido() as i32, app.get_v_elegido() as i32, app.get_p_elegido() as i32, de[3], de[4], de[5], de[6]]);
        guardar_luego(app);
    });
    let f = enlazar(&app, |app, (t, atras): (SharedString, bool)| completar(app, t.into(), atras));
    app.on_completar(move |t, atras| f((t, atras)));
    al!(app, on_actualizar, |app, ()| acciones::actualizar(app));

    let escala = |app: &App, e: f32| {
        app.global::<Iconos>().set_lista(ModelRc::new(VecModel::from(iconos::todos(e))));
        app.global::<Iconos>().set_grandes(ModelRc::new(VecModel::from(iconos::grandes(e))));
        zona_barra(app);
    };
    escala(&app, app.window().scale_factor());
    app.on_escala_cambiada(enlazar(&app, escala));
    al!(app, on_zona_barra, |app, ()| zona_barra(app));
    app.on_tapada(|t| {
        #[cfg(windows)]
        ventana::TAPADA.store(t, Relaxed);
        let _ = t;
    });
    al!(app, on_medida_cambiada, |app, ()| {
        let w = app.window();
        app.set_maximizada(w.is_maximized());
        if !w.is_maximized() && !w.is_fullscreen() {
            let t = w.size().to_logical(w.scale_factor());
            #[cfg(windows)]
            let t = slint::LogicalSize { height: t.height - ventana::barra_fantasma() / app.window().scale_factor(), ..t };
            con(|s| (s.ajustes.ancho, s.ajustes.alto) = (t.width.round() as u32, t.height.round() as u32));
        }
        medida_minis(app);
    });
    al!(app, on_minimizar, |app, ()| app.window().set_minimized(true));
    al!(app, on_maximizar, |app, ()| app.window().set_maximized(!app.window().is_maximized()));
    al!(app, on_cerrar, |app, ()| cerrar(app));
    al!(app, on_alternar_completa, |app, ()| {
        let c = !app.get_completa();
        app.set_completa(c);
        app.window().set_fullscreen(c);
    });
    let d = app.as_weak();
    app.window().on_close_requested(move || {
        if let Some(app) = d.upgrade() {
            if elegir::eligiendo() { elegir::responder(&app, elegir::Respuesta::Nada); }
            guardar_ajustes(&app);
        }
        slint::CloseRequestResponse::HideWindow
    });

    app.on_ir(enlazar(&app, |app, t: SharedString| ir_a_escrita(app, t.into())));
    let ir_lugar = enlazar(&app, |app, (i, aparte): (i32, bool)| {
        let Some((r, clase)) = con(|s| s.sitios.get(i as usize).map(|l| (l.ruta.clone(), l.clase))) else { return };
        if clase == sistema::Clase::Papelera && elegir::eligiendo() { acciones::avisar(app, "De la papelera no se puede elegir: antes hay que restaurarlo"); }
        else if clase == sistema::Clase::Recientes { acciones::recientes(app); }
        else if aparte { nueva_pestana(app, Some(r), true); } else { entrar(app, r); }
    });
    app.on_ir_lugar(move |i, aparte| ir_lugar((i, aparte)));
    app.on_lugar_en(|y| con(|s| {
        (0..s.m_lugares.row_count()).find(|&i| s.m_lugares.row_data(i).is_some_and(|l| (l.y..l.y + if l.disco { 54.0 } else { 34.0 }).contains(&y)))
            .map_or(-1, |i| i as i32)
    }));
    app.on_ir_miga(enlazar(&app, |app, i: i32| {
        if let Some(r) = con(|s| migas(&s.pestanas[s.activa].ruta).into_iter().nth(i as usize)) { salir_a(app, r); }
    }));
    al!(app, on_atras, |app, ()| historial(app, true));
    al!(app, on_adelante, |app, ()| historial(app, false));
    al!(app, on_subir, |app, ()| {
        // Por encima de un disco estan todos los discos.
        let r = con(|s| s.pestanas[s.activa].ruta.clone());
        if !sistema::es_equipo(&r) { salir_a(app, r.parent().filter(|p| !p.as_os_str().is_empty()).map_or_else(|| sistema::EQUIPO.into(), Path::to_path_buf)); }
    });
    al!(app, on_recargar, |app, ()| recargar(app));
    app.on_abrir(enlazar(&app, |app, i: i32| acciones::abrir_elegidas(app, i)));
    app.on_abrir_aparte(enlazar(&app, |app, i: i32| if let Some(p) = entrada(i).filter(|p| p.clase == 0 && !app.get_papelera()) { nueva_pestana(app, Some(p.ruta), true); }));
    app.on_ordenar(enlazar(&app, |app, c: i32| {
        // Fechas y tamanos empiezan por lo mas nuevo o lo mas grande.
        con(|s| {
            let o = if s.hallados.is_some() { &mut s.orden_hallados } else { &mut s.orden };
            *o = Orden { columna: c, baja: if o.columna == c { !o.baja } else { matches!(c, 1 | 3 | 4) } };
            anotar_vista(s);
        });
        let como = como_esta(app, Llegada { sentido: Some(0), ..Default::default() });
        mostrar(app, Llegada { pos: None, ..como });
    }));
    app.on_filtrar(enlazar(&app, |app, _t: SharedString| filtrar(app)));
    al!(app, on_alternar_hondo, |app, ()| {
        con(|s| s.hondo = !s.hondo);
        app.set_hondo(con(|s| s.hondo));
        filtrar(app);
    });
    al!(app, on_alternar_ocultos, |app, ()| {
        con(|s| s.ajustes.ocultos = !s.ajustes.ocultos);
        let como = como_esta(app, Llegada { sentido: Some(0), ..Default::default() });
        if con(|s| s.hallados.is_some()) { filtrar(app); } else { mostrar(app, Llegada { pos: None, ..como }); }
        guardar_ajustes(app);
    });
    al!(app, on_boton_aviso, |app, ()| if app.get_filtro().trim().is_empty() { app.invoke_alternar_ocultos() } else { app.invoke_alternar_hondo() });
    al!(app, on_alternar_pesos, |app, ()| alternar_pesos(app));
    al!(app, on_cerrar_mirada, |app, ()| { cerrar_mirada(app); });
    al!(app, on_elegir_copias, |app, ()| elegir_copias(app));
    al!(app, on_reabrir_pestana, |app, ()| if let Some(r) = con(|s| s.cerradas.pop()) { nueva_pestana(app, Some(r), false) });
    al!(app, on_alternar_vista, |app, ()| {
        con(|s| s.ajustes.cuadricula = !s.filas.con_minis);
        cambiar_vista(app);
    });
    app.on_cambiar_mosaico(enlazar(&app, mosaico));
    al!(app, on_mosaico_cambiado, |app, ()| medida_minis(app));
    let f = enlazar(&app, |app, (i, a): (i32, bool)| elegir(app, i, a));
    app.on_elegir(move |i, a, _| f((i, a)));
    let f = enlazar(&app, |app, (i, d, c, m): (i32, bool, bool, bool)| pulsar(app, i, d, c, m));
    app.on_pulsar(move |i, d, c, m| f((i, d, c, m)));
    app.on_soltada(enlazar(&app, |app, i: i32| if con(|s| s.al_soltar.take()) == usize::try_from(i).ok() && i >= 0 {
        con(|s| s.ancla = Some(i as usize));
        filas().marcar_solo(Some(i as usize));
        eleccion_cambiada(app);
    }));
    al!(app, on_elegir_todo, |app, ()| {
        let f = filas();
        f.marcar(vec![true; f.row_count()]);
        eleccion_cambiada(app);
    });
    app.on_alternar_elegida(enlazar(&app, |app, i: i32| pulsar(app, i, false, true, false)));
    let f = enlazar(&app, |app, (a, b, c, d, s): (f32, f32, f32, f32, bool)| marcar(app, a, b, c, d, s));
    app.on_marcar(move |a, b, c, d, s| f((a, b, c, d, s)));
    app.on_fin_marco(|| con(|s| s.base = vec![]));
    al!(app, on_vista_cambiada, |app, ()| pedir_previa(app));
    al!(app, on_nueva_pestana, |app, ()| nueva_pestana(app, None, false));
    app.on_cerrar_pestana(enlazar(&app, |app, i: i32| cerrar_pestana(app, i as usize)));
    app.on_cambiar_pestana(enlazar(&app, |app, i: i32| {
        let i = i as usize;
        let antes = con(|s| s.activa);
        if i != antes && i < con(|s| s.pestanas.len()) {
            guardar(app);
            con(|s| s.activa = i);
            retomar(app, if i > antes { 1 } else { -1 });
        }
        app.invoke_enfocar_lista();
    }));
    let f = enlazar(&app, |app, (de, a): (i32, i32)| {
        let hay = con(|s| s.pestanas.len());
        let (de, a) = (de as usize, a as usize);
        if de == a || de >= hay || a >= hay { return; }
        con(|s| {
            let p = s.pestanas.remove(de);
            s.pestanas.insert(a, p);
            s.activa = a;
        });
        pintar(app);
    });
    app.on_mover_pestana(move |de, a| f((de, a)));
    app.on_es_texto(|t| t.chars().next().is_some_and(|c| !c.is_control() && !('\u{E000}'..='\u{F8FF}').contains(&c)));
    acciones::conectar(&app);
    elegir::conectar(&app);
    foto::conectar(&app);

    pintar_lugares(&app);
    buscar_lugares(&app);
    cargar(&app, Llegada { sentido: Some(0), ..Default::default() });
    Ok(app)
}

fn recargar(app: &App) {
    con(|s| {
        s.previa = None;
        s.medidas = HashMap::new();
    });
    dejar_de_medir();
    buscar_lugares(app);
    let mirada = con(|s| s.mirada);
    cargar(app, Llegada { igual: true, rebuscar: mirada.is_none(), ..Default::default() });
    if let Some(m) = mirada { mirar(app, m); }
}

fn main() -> Result<(), slint::PlatformError> {
    #[cfg(windows)]
    {
        let mut a = std::env::args();
        if a.nth(1).as_deref() == Some("--ayudante") {
            std::process::exit(ayudante::principal(&a.next().unwrap_or_default()));
        }
        if std::env::args().nth(1).as_deref() == Some("--portero") {
            std::process::exit(portero::principal());
        }
    }
    let mut args = std::env::args_os().skip(1).peekable();
    // Windows pide ver una carpeta, porque esta es la app de siempre.
    #[cfg(windows)]
    let pedida = if args.next_if(|a| a == "--abrir").is_some() {
        let Some(r) = siempre::atender(args.next()) else { return Ok(()) };
        Some(r)
    } else { None };
    #[cfg(not(windows))]
    let pedida: Option<PathBuf> = None;
    // Otra app espera que se le elija un archivo.
    #[cfg(windows)]
    let encargo = if args.next_if(|a| a == "--elegir").is_some() {
        let Some(e) = args.next().and_then(|a| portero::encargo(a.to_str()?)) else { return Ok(()) };
        Some(e)
    } else { None };
    #[cfg(windows)]
    let pedida = pedida.or_else(|| encargo.as_ref().map(|e| e.2.clone()));
    // Se acaba de instalar, y esta sigue donde estaba la otra.
    let relevo = args.next_if(|a| a == "--relevo").is_some();
    let actualizada = args.next_if(|a| a == "--actualizada").is_some();
    #[cfg(windows)]
    ventana::preparar();
    sistema::preparar();
    let mut ajustes = Ajustes::leer();
    ajustes.pestanas_que_estan();
    // Si se pide una carpeta, se abre solo esa y las pestanas guardadas no se tocan.
    let pedida = pedida.or_else(|| args.next().map(PathBuf::from)).filter(|p| sistema::especial(p) || p.is_dir())
        .and_then(|p| if sistema::especial(&p) { Some(p) } else { std::path::absolute(p).ok() }).map(|p| limpia(&p));
    let recordar = pedida.is_none();
    let ruta = pedida.or_else(|| ajustes.pestanas.get(ajustes.activa).cloned()).unwrap_or_else(sistema::inicio);
    #[cfg(windows)]
    if encargo.is_some() { ajustes.pestanas.clear(); }
    // En el monitor y en el sitio donde se dejo.
    #[cfg(windows)]
    let sitio = if encargo.is_none() { ventana::donde(&mut ajustes, !relevo && !actualizada) } else { None };
    let app = construir(ruta, ajustes)?;
    #[cfg(windows)]
    if let Some((x, y)) = sitio { app.window().set_position(slint::PhysicalPosition::new(x, y)); }
    con(|s| s.recordar = recordar);
    let debil = app.as_weak();
    let _ = std::thread::Builder::new().stack_size(128 * 1024).spawn(move || vigia(debil));

    let reloj = Timer::default();
    let debil = app.as_weak();
    reloj.start(TimerMode::Repeated, Duration::from_secs(2), move || {
        let (Some(app), Some((b, tarea))) = (debil.upgrade(), sistema::memoria()) else { return };
        let t = format!("RAM {:.0} MB{}", b as f64 / 1048576.0, if tarea { "" } else { " (reservada)" });
        if app.get_memoria() != t.as_str() { app.set_memoria(t.into()); }
        // No solo al cerrar: si se apaga el equipo con la app abierta, tambien se acuerda.
        if !elegir::eligiendo() && con(anotar_sitio) { guardar_luego(&app); }
    });
    #[cfg(windows)]
    let _enganche = acciones::esperar_ventana(&app);
    #[cfg(windows)]
    if let Some((d, e, _)) = encargo {
        elegir::poner(&app, e);
        portero::colocar(&app, &d);
        let a = app.as_weak();
        Timer::single_shot(Duration::ZERO, move || if let Some(app) = a.upgrade() { portero::empezar(&app, d); });
    } else {
        acciones::escuchar(&app);
        std::thread::spawn(siempre::revisar);
    }
    #[cfg(windows)]
    if !elegir::eligiendo() {
        acciones::vigilar_versiones(&app);
        if !relevo && !actualizada { acciones::ofrecer_siempre(&app); }
    }
    if relevo || actualizada {
        let d = app.as_weak();
        let t = if relevo { acciones::YA_SIEMPRE.to_owned() } else { format!("Actualizado: ya tienes la {}", env!("CARGO_PKG_VERSION")) };
        Timer::single_shot(Duration::from_millis(700), move || if let Some(app) = d.upgrade() { acciones::avisar(&app, &t); });
    }
    let r = app.run();
    acciones::terminar();
    r
}
