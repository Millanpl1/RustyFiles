//! El menu y todo lo que cambia archivos, hecho desde la ventana.

use super::*;
use crate::archivos::{Fin, Que};
use crate::sistema::Clase;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Lo que se puede deshacer.
enum Vuelta {
    /// Pares (donde estaba, donde esta ahora).
    Mover(Vec<(PathBuf, PathBuf)>),
    /// Copias y cosas nuevas: a la papelera.
    Quitar(Vec<PathBuf>),
    /// Lo que se mando a la papelera.
    Borrar(Vec<PathBuf>),
}

/// Que se hace con la carpeta que se elija en un menu de carpetas.
#[derive(Clone)]
pub enum Para {
    Ir,
    /// Dar tantos pasos atras (o adelante) como diga su sitio en la lista.
    Paso(bool),
    Copiar(Vec<PathBuf>),
    Mover(Vec<PathBuf>),
}

/// Lo que hace el boton del aviso de abajo.
#[derive(Clone, Copy, PartialEq)]
enum Boton {
    Deshacer,
    /// Lo elegido en la papelera, a su sitio.
    Restaurar,
    /// Usar siempre esta app.
    #[cfg(windows)]
    Siempre,
}

/// Lo que se hara si se dice que si.
#[derive(Default)]
enum Pendiente {
    #[default]
    Nada,
    Borrar(Vec<PathBuf>),
    /// Cosas de la papelera.
    Tirar(Vec<PathBuf>),
    Vaciar,
}

/// Sobre que se abrio el menu.
#[derive(Clone, Default)]
pub enum Sobre {
    #[default]
    Eleccion,
    Carpeta,
    Lugar(PathBuf),
    Foto(PathBuf),
    Pestana(usize),
    Lista(Vec<PathBuf>, Para),
}

struct Tarea {
    id: u32,
    texto: String,
    parte: Option<u8>,
    /// Para pedirle que pare, si sabe hacerlo.
    alto: Option<Arc<AtomicBool>>,
    /// Al terminar quedara algo que deshacer.
    vuelve: bool,
}

#[derive(Default)]
pub struct Estado {
    pub cortadas: Rc<HashSet<PathBuf>>,
    vueltas: Vec<Vuelta>,
    /// Lo deshecho, por si se quiere rehacer.
    rehacer: Vec<Vuelta>,
    /// A donde se copio o movio ultimamente con «Copiar a…».
    destinos: Vec<PathBuf>,
    /// La version nueva que hay publicada.
    nueva: Option<crate::actualizar::Aviso>,
    boton: Option<Boton>,
    sobre: Sobre,
    menu_en: (f32, f32),
    /// Rutas que se borrarian del todo si se dice que si.
    por_confirmar: Pendiente,
    renombrando: Vec<PathBuf>,
    en_marcha: Vec<Tarea>,
    /// Lo que se pidio deshacer (o rehacer) antes de que acabara lo que estaba en marcha.
    luego: VecDeque<bool>,
    cuenta: u32,
    /// Lo que se esta arrastrando, y si por el camino se ha abierto otra carpeta.
    llevando: Vec<PathBuf>,
    salto: bool,
}

impl Estado {
    /// Aun no se sabe que es lo ultimo que se hizo.
    fn a_medias(&self) -> bool {
        self.en_marcha.iter().any(|t| t.vuelve)
    }
}

/// Lo que se espera por ello antes de decir que no se puede.
const PACIENCIA: Duration = Duration::from_secs(10);

#[cfg(test)]
impl Estado {
    pub fn libre(&self) -> bool {
        self.en_marcha.is_empty() && self.luego.is_empty()
    }
}

const VER: i32 = 1;
const ABRIR: i32 = 2;
const APARTE: i32 = 3;
const COPIAR: i32 = 4;
const CORTAR: i32 = 5;
const PEGAR: i32 = 6;
const DUPLICAR: i32 = 7;
const RENOMBRAR: i32 = 8;
const BORRAR: i32 = 9;
const BORRAR_YA: i32 = 10;
const CARPETA_NUEVA: i32 = 11;
const ARCHIVO_NUEVO: i32 = 12;
const COPIAR_RUTA: i32 = 13;
const FIJAR: i32 = 14;
const PROPIEDADES: i32 = 15;
const ABRIR_CON: i32 = 16;
const ABRIR_FUERA: i32 = 17;
const MAS_WINDOWS: i32 = 18;
const TERMINAL: i32 = 19;
const EN_WINDOWS: i32 = 20;
const TODO: i32 = 21;
const RECARGAR: i32 = 22;
const DESHACER: i32 = 23;
const OCULTOS: i32 = 24;
const TEMA: i32 = 25;
const VISTA: i32 = 26;
const PESOS: i32 = 27;
const VER_PAPELERA: i32 = 28;
const VACIAR: i32 = 29;
const SU_CARPETA: i32 = 30;
const AGRANDAR: i32 = 31;
const ACHICAR: i32 = 32;
const COMPRIMIR: i32 = 33;
const EXTRAER: i32 = 34;
const GRANDES: i32 = 35;
const REPETIDOS: i32 = 36;
const AYUDA: i32 = 37;
#[cfg(windows)]
const SIEMPRE: i32 = 38;

pub const RECIENTES: i32 = 39;
const REHACER: i32 = 40;
const INVERTIR: i32 = 41;
const VENTANA: i32 = 42;
const COPIAR_A: i32 = 43;
const MOVER_A: i32 = 44;
const ACCESO: i32 = 45;
const ADMIN: i32 = 46;
const EXPULSAR: i32 = 47;
const FONDO: i32 = 48;
const IMPRIMIR: i32 = 49;
const JUNTAR: i32 = 50;
const HUELLA: i32 = 51;
const EXTENSIONES: i32 = 52;
const GRUPOS: i32 = 53;
const RECORDAR: i32 = 54;
const MAS_COSAS: i32 = 55;
const CERRAR_P: i32 = 56;
const CERRAR_OTRAS: i32 = 57;
const CERRAR_DERECHA: i32 = 58;
const REABRIR: i32 = 59;
/// Cuatro seguidos: modificado, tipo, tamano y creado.
const COLUMNA: i32 = 60;
const ANCHOS: i32 = 64;
const LATERAL: i32 = 65;
const SUBIR_FIJADA: i32 = 66;
const BAJAR_FIJADA: i32 = 67;
const COPIAR_NOMBRE: i32 = 68;
const VER_MAS: i32 = 69;
const PANEL: i32 = 70;
const MIRAR_VERSION: i32 = 71;
#[cfg(windows)]
const DIALOGOS: i32 = 72;
const RESTAURAR: i32 = 73;
const RESTAURAR_TODO: i32 = 74;
/// Uno por cada `FILTROS`.
const FILTRO: i32 = 200;
/// Uno por cada carpeta de un menu de carpetas.
const LISTA: i32 = 1000;

/// Lo que se puede poner en la caja de filtrar desde su menu.
const FILTROS: [(&str, &str, i32); 15] = [
    ("Imágenes", "tipo:imágenes", 17), ("Vídeos", "tipo:vídeos", 19), ("Música", "tipo:música", 18), ("Documentos", "tipo:documentos", 16),
    ("Comprimidos", "tipo:comprimidos", 59), ("Programas", "tipo:programas", 34), ("Carpetas", "tipo:carpetas", 44),
    ("De hoy", "fecha:hoy", 65), ("De esta semana", "fecha:semana", 65), ("De este mes", "fecha:mes", 65), ("De este año", "fecha:año", 65),
    ("De más de 10 MB", ">10mb", 37), ("De más de 100 MB", ">100mb", 37), ("De más de 1 GB", ">1gb", 37),
    ("Con un texto dentro…", "dentro:", 45),
];

pub const YA_SIEMPRE: &str = "Listo: desde ahora las carpetas se abren aquí";

pub fn avisar(app: &App, t: &str) {
    avisar_con(app, t, None);
}

fn avisar_con(app: &App, t: &str, b: Option<Boton>) {
    con(|s| s.acciones.boton = b);
    app.set_brindis_boton(match b { Some(Boton::Deshacer) => "Deshacer", Some(Boton::Restaurar) => "Restaurar", #[cfg(windows)] Some(Boton::Siempre) => "Usar siempre", None => "" }.into());
    app.invoke_avisar(t.into());
}

/// "«foto.png»" o "3 elementos".
fn cuales(v: &[PathBuf]) -> String {
    match v {
        [r] => format!("«{}»", nombre_de(r).chars().take(48).collect::<String>()),
        v => format!("{} elementos", v.len()),
    }
}

fn aqui() -> PathBuf {
    con(|s| s.leida.clone())
}

/// Se esta viendo una carpeta de verdad, ya leida.
fn hay_carpeta() -> bool {
    con(|s| s.error.is_none() && s.leida == s.pestanas[s.activa].ruta && !s.leida.as_os_str().is_empty() && !sistema::especial(&s.leida))
}

fn elegidas() -> Vec<PathBuf> {
    let f = filas();
    f.elegidas().into_iter().filter_map(|i| f.ruta(i)).collect()
}

// ---------- Trabajos largos ----------

fn pintar_marcha(app: &App) {
    let (t, parte, cancelable) = con(|s| match s.acciones.en_marcha.as_slice() {
        [] => (String::new(), None, false),
        [t] => (t.parte.map_or_else(|| t.texto.clone(), |p| format!("{} {p} %", t.texto)), t.parte, t.alto.is_some()),
        v => (format!("{} tareas en marcha…", v.len()), None, v.iter().any(|t| t.alto.is_some())),
    });
    app.set_ocupada(t.into());
    app.set_ocupada_parte(parte.map_or(-1.0, |p| p as f32 / 100.0));
    app.set_ocupada_cancelable(cancelable);
}

/// Para la ultima que se pueda parar.
fn cancelar() {
    con(|s| if let Some(a) = s.acciones.en_marcha.iter().rev().find_map(|t| t.alto.as_ref()) { a.store(true, Relaxed); });
}

/// Al cerrar la app: que lo que este a medias pare y recoja lo suyo.
pub fn terminar() {
    con(|s| s.acciones.en_marcha.iter().filter_map(|t| t.alto.as_ref()).for_each(|a| a.store(true, Relaxed)));
    let t = Instant::now();
    while zips::A_MEDIAS.load(Relaxed) > 0 && t.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Hace `trabajo` en otro hilo, diciendo abajo que esta en marcha, y luego `fin` en la ventana.
fn aparte<R: Send + 'static>(app: &App, que: String, trabajo: impl FnOnce() -> R + Send + 'static, fin: impl FnOnce(&App, R) + Send + 'static) {
    tarea(app, que, None, false, move |_, _| trabajo(), fin);
}

/// Como `aparte`, para lo que luego se puede deshacer.
fn cambio<R: Send + 'static>(app: &App, que: String, trabajo: impl FnOnce() -> R + Send + 'static, fin: impl FnOnce(&App, R) + Send + 'static) {
    tarea(app, que, None, true, move |_, _| trabajo(), fin);
}

/// Como `cambio`, pero dice por donde va y se puede parar. `trabajo` recibe (si debe seguir, por donde va).
fn aparte_con_avance<R: Send + 'static>(app: &App, que: String, trabajo: impl FnOnce(&dyn Fn() -> bool, &dyn Fn(u8)) -> R + Send + 'static, fin: impl FnOnce(&App, R) + Send + 'static) {
    tarea(app, que, Some(Arc::default()), true, trabajo, fin);
}

fn tarea<R: Send + 'static>(app: &App, texto: String, alto: Option<Arc<AtomicBool>>, vuelve: bool, trabajo: impl FnOnce(&dyn Fn() -> bool, &dyn Fn(u8)) -> R + Send + 'static, fin: impl FnOnce(&App, R) + Send + 'static) {
    let id = con(|s| {
        s.acciones.cuenta += 1;
        s.acciones.en_marcha.push(Tarea { id: s.acciones.cuenta, texto, parte: None, alto: alto.clone(), vuelve });
        s.acciones.cuenta
    });
    // Lo que se acaba en un parpadeo no hace falta anunciarlo.
    let d = app.as_weak();
    Timer::single_shot(Duration::from_millis(250), move || if let Some(app) = d.upgrade() { pintar_marcha(&app); });
    let d = app.as_weak();
    std::thread::spawn(move || {
        let (ultima, cuando) = (Cell::new(255), Cell::new(Instant::now()));
        // Si algo falla de mala manera, que no se quede "en marcha" para siempre.
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| trabajo(&|| alto.as_ref().is_none_or(|a| !a.load(Relaxed)), &|p| if p != ultima.get() && cuando.get().elapsed() > Duration::from_millis(100) {
            ultima.set(p);
            cuando.set(Instant::now());
            en_ventana(&d, move |app| {
                con(|s| if let Some(t) = s.acciones.en_marcha.iter_mut().find(|t| t.id == id) { t.parte = Some(p); });
                pintar_marcha(&app);
            });
        })));
        en_ventana(&d, move |app| {
            con(|s| s.acciones.en_marcha.retain(|t| t.id != id));
            pintar_marcha(&app);
            match r {
                Ok(r) => fin(&app, r),
                Err(_) => { avisar(&app, "Algo falló y no se pudo terminar"); refrescar(&app, &[], false); }
            }
            while let Some(rehacer) = con(|s| if s.acciones.a_medias() { None } else { s.acciones.luego.pop_front() }) { volver(&app, rehacer); }
        });
    });
}

/// Vuelve a leer la carpeta y deja elegido lo que acaba de aparecer en ella.
fn refrescar(app: &App, nuevas: &[PathBuf], renombrar: bool) {
    let f = aqui();
    let buscando = con(|s| s.hallados.is_some());
    let nombres: Vec<OsString> = nuevas.iter()
        .filter_map(|r| if buscando { r.strip_prefix(&f).ok().map(|n| n.as_os_str().to_owned()) } else if r.parent() == Some(&f) { r.file_name().map(OsStr::to_owned) } else { None })
        .collect();
    if con(|s| s.leida != s.pestanas[s.activa].ruta) { return; }
    cargar(app, Llegada { foco: nombres.first().cloned(), elegidas: nombres, igual: true, rebuscar: true, renombrar, ..Default::default() });
}

fn olvidar_medidas(rutas: &[PathBuf]) {
    con(|s| s.medidas.retain(|p, _| !rutas.iter().any(|r| r.starts_with(p) || p.starts_with(r))));
}

fn apuntar_vuelta(v: Vuelta) {
    con(|s| {
        let v_ = &mut s.acciones.vueltas;
        if v_.len() >= 30 { v_.remove(0); }
        v_.push(v);
        s.acciones.rehacer.clear();
    });
}

/// Copia o mueve. Los pares se calculan en el otro hilo, porque hay que mirar el disco.
fn llevar(app: &App, copiar: bool, destino: PathBuf, rutas: Vec<PathBuf>, tras: impl FnOnce() + Send + 'static) {
    let texto = format!("{} {}…", if copiar { "Copiando" } else { "Moviendo" }, cuales(&rutas));
    cambio(app, texto, move || {
        let mut pares = vec![];
        for r in rutas {
            let Some(n) = r.file_name() else { continue };
            let misma = r.parent() == Some(&destino);
            if misma && !copiar { continue; }
            let a = if misma { archivos::libre(&destino, n, r.is_dir(), " - copia") } else { destino.join(n) };
            pares.push((r, a));
        }
        // Si ya habia algo ahi, Windows pregunta que hacer; eso no se puede deshacer sin riesgo de perderlo.
        let nuevos: Vec<_> = pares.iter().filter(|p| !archivos::existe(&p.1)).cloned().collect();
        let fin = archivos::hacer(if copiar { Que::Copiar } else { Que::Mover }, &pares);
        let hechos: Vec<_> = nuevos.into_iter().filter(|(de, a)| archivos::existe(a) && (copiar || !archivos::existe(de))).collect();
        (fin, pares, hechos, destino)
    }, move |app, (fin, pares, hechos, destino)| {
        tras();
        let (de, a): (Vec<PathBuf>, Vec<PathBuf>) = pares.into_iter().unzip();
        olvidar_medidas(&de);
        olvidar_medidas(&a);
        if !copiar { mudar(&hechos); }
        let boton = (!hechos.is_empty()).then_some(Boton::Deshacer);
        let que = format!("{} {}", cuales(&a), match (copiar, a.len() == 1) { (true, true) => "copiado", (true, _) => "copiados", (false, true) => "movido", (false, _) => "movidos" });
        if !hechos.is_empty() {
            apuntar_vuelta(if copiar { Vuelta::Quitar(hechos.into_iter().map(|h| h.1).collect()) } else { Vuelta::Mover(hechos) });
        }
        match fin {
            Fin::Bien if a.is_empty() => {}
            Fin::Bien if destino == aqui() => avisar_con(app, &que, boton),
            Fin::Bien => avisar_con(app, &format!("{que} a {}", nombre_de(&destino)), boton),
            Fin::Cancelado => {}
            Fin::Mal(e) => avisar(app, &format!("No se pudo {}: {e}", if copiar { "copiar" } else { "mover" })),
        }
        refrescar(app, &a, false);
    });
}

pub fn borrar(app: &App, rutas: Vec<PathBuf>, ya: bool) {
    if rutas.is_empty() { return; }
    // El teclado se queda en el siguiente archivo, para poder seguir.
    let sigue = {
        let f = filas();
        let v = f.elegidas();
        v.last().and_then(|&u| f.nombre(u + 1).or_else(|| (0..u).rev().find(|i| !v.contains(i)).and_then(|i| f.nombre(i))))
    };
    let n = rutas.clone();
    cambio(app, format!("Eliminando {}…", cuales(&rutas)), move || {
        let pares: Vec<_> = rutas.into_iter().map(|r| (r, PathBuf::new())).collect();
        archivos::hacer(if ya { Que::BorrarYa } else { Que::Borrar }, &pares)
    }, move |app, fin| {
        olvidar_medidas(&n);
        #[cfg(windows)]
        crate::diario(|| format!("borrado {}", matches!(fin, Fin::Bien)));
        match fin {
            Fin::Bien if ya => avisar(app, &format!("{} {} para siempre", cuales(&n), if n.len() == 1 { "eliminado" } else { "eliminados" })),
            Fin::Bien => {
                avisar_con(app, &format!("{} en la papelera", cuales(&n)), Some(Boton::Deshacer));
                apuntar_vuelta(Vuelta::Borrar(n));
            }
            Fin::Cancelado => {}
            Fin::Mal(e) => avisar(app, &format!("No se pudo eliminar: {e}")),
        }
        let dir = aqui();
        let sigue: Vec<PathBuf> = sigue.map(|s| dir.join(s)).into_iter().collect();
        refrescar(app, &sigue, false);
    });
}

fn preguntar_borrar(app: &App, rutas: Vec<PathBuf>) {
    if rutas.is_empty() { return; }
    app.set_pregunta(format!("¿Eliminar {} para siempre?", cuales(&rutas)).into());
    app.set_pregunta_detalle("No pasa por la papelera: no se puede recuperar.".into());
    app.set_pregunta_si("Eliminar".into());
    con(|s| s.acciones.por_confirmar = Pendiente::Borrar(rutas));
    app.invoke_preguntar();
}

// ---------- La papelera ----------

/// «foto.png» o «3 elementos», con el nombre que tenian antes de borrarlos.
fn cuales_eran(rutas: &[PathBuf]) -> String {
    cuales(&eran(rutas))
}

/// De donde era cada cosa de la papelera que se ve.
fn eran(rutas: &[PathBuf]) -> Vec<PathBuf> {
    let f = filas();
    rutas.iter().filter_map(|r| f.con_entrada(f.buscar(r)?, |e| e.de.as_deref().cloned())?).collect()
}

fn toda_la_papelera() -> Vec<PathBuf> {
    con(|s| if papelera::es(&s.leida) { s.todo.borrow().iter().map(|e| PathBuf::from(&*e.nombre)).collect() } else { vec![] })
}

fn devolver(app: &App, rutas: Vec<PathBuf>) {
    if rutas.is_empty() { return; }
    let (n, total) = (cuales_eran(&rutas), rutas.len());
    cambio(app, format!("Restaurando {n}…"), move || papelera::devolver(&rutas), move |app, (quedan, otras, mal)| {
        con(|s| s.medidas.clear());
        let uno = total == 1;
        match mal {
            Some(e) if quedan.is_empty() => avisar(app, &format!("No se pudo restaurar: {}", explicar_cambio(&e))),
            Some(e) => avisar(app, &format!("{} de {total} no se pudieron restaurar: {}", total - quedan.len(), explicar_cambio(&e))),
            None if uno && otras > 0 => avisar(app, &format!("Allí ya había uno con ese nombre: queda como «{}»", nombre_de(&quedan[0]))),
            None if otras > 0 => avisar(app, &format!("{n} en su sitio, {otras} con otro nombre porque ya había uno igual")),
            None => avisar_con(app, &format!("{n} de vuelta en su sitio"), Some(Boton::Deshacer)),
        }
        // Deshacerlo es volver a tirarlo.
        if !quedan.is_empty() { apuntar_vuelta(Vuelta::Quitar(quedan)); }
        refrescar(app, &[], false);
    });
}

fn preguntar_tirar(app: &App, rutas: Vec<PathBuf>) {
    if rutas.is_empty() { return; }
    app.set_pregunta(format!("¿Eliminar {} para siempre?", cuales_eran(&rutas)).into());
    app.set_pregunta_detalle("Sale de la papelera y ya no se puede recuperar.".into());
    app.set_pregunta_si("Eliminar".into());
    con(|s| s.acciones.por_confirmar = Pendiente::Tirar(rutas));
    app.invoke_preguntar();
}

fn tirar(app: &App, rutas: Vec<PathBuf>) {
    let (n, total) = (cuales_eran(&rutas), rutas.len());
    aparte(app, format!("Eliminando {n}…"), move || papelera::tirar(&rutas), move |app, (hechas, mal)| {
        match mal {
            Some(e) => avisar(app, &format!("{} de {total} no se pudieron eliminar: {}", total - hechas, explicar_cambio(&e))),
            None => avisar(app, &format!("{n} {} para siempre", if total == 1 { "eliminado" } else { "eliminados" })),
        }
        refrescar(app, &[], false);
    });
}

fn preguntar_vaciar(app: &App) {
    let v = toda_la_papelera();
    if app.get_papelera() && v.is_empty() { return avisar(app, "La papelera ya está vacía"); }
    app.set_pregunta("¿Vaciar la papelera?".into());
    app.set_pregunta_detalle(match v.len() {
        0 => "Se borra todo lo que hay en ella, en todos los discos, y no se puede recuperar.".into(),
        1 => "Se borra lo único que hay y no se puede recuperar.".into(),
        n => format!("Se borran los {n} elementos que hay, en todos los discos, y no se pueden recuperar.").into(),
    });
    app.set_pregunta_si("Vaciar".into());
    con(|s| s.acciones.por_confirmar = Pendiente::Vaciar);
    app.invoke_preguntar();
}

fn vaciar(app: &App) {
    aparte(app, "Vaciando la papelera…".into(), papelera::vaciar, |app, mal| {
        match mal {
            Some(e) => avisar(app, &format!("Algo no se pudo borrar: {}", explicar_cambio(&e))),
            None => avisar(app, "Papelera vacía"),
        }
        if app.get_papelera() { refrescar(app, &[], false); }
    });
}

/// Lo que esta en la papelera solo se puede mirar, devolver o borrar del todo. Dice si `id` sigue su camino de siempre.
fn vale_en_papelera(app: &App, id: i32) -> bool {
    let v = elegidas();
    match id {
        RESTAURAR => devolver(app, v),
        BORRAR | BORRAR_YA => preguntar_tirar(app, v),
        VER => if !v.is_empty() { app.set_ver_vista(!app.get_ver_vista()) },
        COPIAR_NOMBRE | COPIAR_RUTA => {
            let t: Vec<_> = eran(&v).iter().map(|r| if id == COPIAR_RUTA { r.to_string_lossy().into_owned() } else { nombre_de(r) }).collect();
            if !t.is_empty() && sistema::copiar_texto(&t.join(if cfg!(windows) { "\r\n" } else { "\n" })) { avisar(app, "Copiado"); }
        }
        SU_CARPETA => if let Some(p) = eran(&v).first().and_then(|r| r.parent()) {
            if p.is_dir() { entrar(app, p.to_path_buf()); } else { avisar(app, "Esa carpeta ya no existe. Si lo restauras, se vuelve a crear"); }
        },
        ABRIR | APARTE | VENTANA | ABRIR_CON | ABRIR_FUERA | ADMIN | COPIAR | CORTAR | DUPLICAR | RENOMBRAR | COMPRIMIR | EXTRAER | MAS_WINDOWS | PROPIEDADES | TERMINAL | EN_WINDOWS | FIJAR => {
            if !v.is_empty() { avisar_con(app, if v.len() == 1 { "Está en la papelera: restáuralo para usarlo" } else { "Están en la papelera: restáuralos para usarlos" }, Some(Boton::Restaurar)); }
        }
        _ => return true,
    }
    false
}

fn menu_papelera(app: &App, x: f32, y: f32) {
    let (v, hay) = (elegidas(), filas().row_count() > 0);
    let vaciar = |o_: Opcion| Opcion { peligro: true, ..si(raya(o_), hay) };
    let m = if v.is_empty() {
        vec![
            si(o(RESTAURAR_TODO, 52, "Restaurar todo", ""), hay),
            si(o(TODO, 55, "Seleccionar todo", "Ctrl+A"), hay),
            raya(o(VER_MAS, 6, "Ver", "›")),
            o(RECARGAR, 56, "Recargar", "F5"),
            vaciar(o(VACIAR, 43, "Vaciar la papelera…", "")),
        ]
    } else {
        let mut m = vec![o(RESTAURAR, 52, "Restaurar", "")];
        if v.len() == 1 {
            m.push(o(SU_CARPETA, 23, "Ir a la carpeta donde estaba", ""));
            m.push(o(VER, 9, "Vista previa", "Espacio"));
        }
        m.push(raya(o(COPIAR_RUTA, 48, "Copiar su ruta", "Ctrl+Mayús+C")));
        m.push(vaciar(o(BORRAR, 43, "Eliminar para siempre…", "Supr")));
        m
    };
    abrir_menu(app, if v.is_empty() { Sobre::Carpeta } else { Sobre::Eleccion }, m, x, y);
}

/// Deshace lo ultimo, o rehace lo ultimo deshecho. Lo creado y lo borrado van y vuelven de la papelera.
fn volver(app: &App, rehacer: bool) {
    #[cfg(windows)]
    crate::diario(|| con(|s| format!("volver {rehacer}: a medias {}, vueltas {}", s.acciones.a_medias(), s.acciones.vueltas.len())));
    // Borrar y Ctrl+Z seguidos: se espera a que acabe de borrar, o se desharia lo de antes.
    if let Some(hasta) = con(|s| s.acciones.a_medias().then(|| { s.acciones.luego.push_back(rehacer); s.acciones.cuenta })) {
        let d = app.as_weak();
        return Timer::single_shot(PACIENCIA, move || if let Some(app) = d.upgrade()
            && con(|s| { let a = &mut s.acciones; let sigue = !a.luego.is_empty() && a.en_marcha.iter().any(|t| t.id <= hasta); if sigue { a.luego.clear(); } sigue }) {
            avisar(&app, "Espera a que termine lo que está en marcha");
        });
    }
    let Some(v) = con(|s| if rehacer { s.acciones.rehacer.pop() } else { s.acciones.vueltas.pop() }) else {
        return avisar(app, if rehacer { "No hay nada que rehacer" } else { "No hay nada que deshacer" });
    };
    let tirar = |v: Vec<PathBuf>| {
        let v: Vec<_> = v.into_iter().filter(|r| archivos::existe(r)).collect();
        (archivos::hacer(Que::Borrar, &v.iter().map(|r| (r.clone(), PathBuf::new())).collect::<Vec<_>>()), v)
    };
    let sacar = |v: Vec<PathBuf>| (Fin::Bien, papelera::restaurar(&v));
    cambio(app, if rehacer { "Rehaciendo…" } else { "Deshaciendo…" }.into(), move || match v {
        Vuelta::Mover(p) => {
            // Solo lo que sigue donde se dejo y cuyo sitio de antes esta libre.
            let total = p.len();
            let p: Vec<_> = p.into_iter().map(|(de, a)| if rehacer { (de, a) } else { (a, de) }).filter(|(de, a)| archivos::existe(de) && !archivos::existe(a)).collect();
            let mal: Vec<_> = p.iter().filter(|(de, a)| archivos::renombrar(de, a).is_err()).cloned().collect();
            // Entre discos no basta con cambiar el nombre.
            let fin = archivos::hacer(Que::Mover, &mal);
            let hechos: Vec<_> = p.into_iter().filter(|(de, a)| archivos::existe(a) && !archivos::existe(de)).collect();
            let ver = hechos.iter().map(|h| h.1.clone()).collect();
            let falta = total - hechos.len();
            (fin, ver, falta, hechos.clone(), Vuelta::Mover(if rehacer { hechos } else { hechos.into_iter().map(|(de, a)| (a, de)).collect() }))
        }
        Vuelta::Quitar(v) => {
            let n = v.len();
            let (fin, v) = if rehacer { sacar(v) } else { tirar(v) };
            (fin, if rehacer { v.clone() } else { vec![] }, n - v.len(), vec![], Vuelta::Quitar(v))
        }
        Vuelta::Borrar(v) => {
            let n = v.len();
            let (fin, v) = if rehacer { tirar(v) } else { sacar(v) };
            (fin, if rehacer { vec![] } else { v.clone() }, n - v.len(), vec![], Vuelta::Borrar(v))
        }
    }, move |app, (fin, ver, falta, mudados, v)| {
        con(|s| s.medidas.clear());
        mudar(&mudados);
        let nada = match &v { Vuelta::Mover(p) => p.is_empty(), Vuelta::Quitar(v) | Vuelta::Borrar(v) => v.is_empty() };
        if !nada && fin == Fin::Bien { con(|s| if rehacer { s.acciones.vueltas.push(v) } else { s.acciones.rehacer.push(v) }); }
        let hecho = if rehacer { "Rehecho" } else { "Deshecho" };
        match fin {
            Fin::Mal(e) => avisar(app, &format!("No se pudo {}: {e}", if rehacer { "rehacer" } else { "deshacer" })),
            Fin::Cancelado => {}
            _ if nada => avisar(app, "No se pudo: ya no está donde se dejó"),
            _ if falta > 0 => avisar(app, &format!("{hecho} en parte: algo ya no estaba donde se dejó")),
            _ => avisar(app, hecho),
        }
        refrescar(app, &ver, false);
    });
}

/// Mete lo elegido en una carpeta nueva y deja escribiendo su nombre.
fn juntar(app: &App, rutas: Vec<PathBuf>) {
    let Some(d) = rutas.first().and_then(|r| r.parent()).map(Path::to_path_buf) else { return };
    cambio(app, format!("Juntando {}…", cuales(&rutas)), move || {
        let c = archivos::nueva_carpeta(&d).map_err(|e| explicar_cambio(&e))?;
        let pares: Vec<_> = rutas.into_iter().filter(|r| r.parent() == Some(&d)).filter_map(|r| { let a = c.join(r.file_name()?); Some((r, a)) }).collect();
        let fin = archivos::hacer(Que::Mover, &pares);
        let hechos: Vec<_> = pares.into_iter().filter(|(de, a)| archivos::existe(a) && !archivos::existe(de)).collect();
        // Si no entro nada, que no quede una carpeta vacia.
        if hechos.is_empty() { let _ = std::fs::remove_dir(&c); }
        match fin { Fin::Mal(e) if hechos.is_empty() => Err(e), _ => Ok((c, hechos)) }
    }, |app, r| match r {
        Ok((_, hechos)) if hechos.is_empty() => refrescar(app, &[], false),
        Ok((c, hechos)) => {
            con(|s| s.medidas.clear());
            mudar(&hechos);
            apuntar_vuelta(Vuelta::Mover(hechos));
            refrescar(app, &[c], true);
        }
        Err(e) => avisar(app, &format!("No se pudo: {e}")),
    });
}

fn accesos(app: &App, rutas: Vec<PathBuf>) {
    let d = aqui();
    cambio(app, "Creando el acceso directo…".into(), move || rutas.iter().filter_map(|r| {
        let n = OsString::from(format!("{} - acceso directo.lnk", nombre_de(r).trim_end_matches(':')));
        let a = archivos::libre(&d, &n, false, "");
        sistema::acceso_directo(r, &a).then_some(a)
    }).collect::<Vec<_>>(), |app, v| {
        if v.is_empty() { return avisar(app, "No se pudo crear el acceso directo"); }
        apuntar_vuelta(Vuelta::Quitar(v.clone()));
        refrescar(app, &v, false);
    });
}

fn huella(app: &App, r: PathBuf) {
    let n = nombre_de(&r);
    tarea(app, format!("Leyendo «{n}»…"), Some(Arc::default()), false, move |vigente, avance| {
        let h = crate::actualizar::huella(&r, vigente, avance);
        (h, vigente())
    }, |app, r| match r {
        (Some(h), _) => {
            let bien = sistema::copiar_texto(&h);
            avisar(app, &format!("SHA-256{}: {}…{}", if bien { " copiada" } else { "" }, &h[..12], &h[52..]));
        }
        (_, false) => avisar(app, "Cancelado"),
        _ => avisar(app, "No se pudo leer el archivo"),
    });
}

pub fn otra_ventana(app: &App, r: &Path) {
    // En las pruebas no se abre nada de verdad.
    if cfg!(test) { return; }
    let bien = std::env::current_exe().and_then(|e| std::process::Command::new(e).arg(r).spawn());
    if bien.is_err() { avisar(app, "No se pudo abrir otra ventana"); }
}

/// Lo ultimo que cambio en las carpetas del usuario.
pub fn recientes(app: &App) {
    ir(app, sistema::inicio(), Llegada { sentido: Some(1), despues: Some(RECIENTES), ..Default::default() });
}

fn crear(app: &App, carpeta: bool) {
    if !hay_carpeta() { return; }
    cerrar_mirada(app);
    // Con un filtro o una busqueda puesta, lo nuevo no se veria.
    if !app.get_filtro().is_empty() {
        sin_filtro(app);
        filtrar(app);
    }
    let d = aqui();
    cambio(app, "Creando…".into(), move || if carpeta { archivos::nueva_carpeta(&d) } else { archivos::nuevo_archivo(&d) }, |app, r| match r {
        Ok(r) => {
            apuntar_vuelta(Vuelta::Quitar(vec![r.clone()]));
            refrescar(app, &[r], true);
        }
        Err(e) => avisar(app, &format!("No se pudo crear: {}", explicar_cambio(&e))),
    });
}

// ---------- Nombres ----------

pub fn empezar_renombre(app: &App) {
    if app.get_papelera() { vale_en_papelera(app, RENOMBRAR); return; }
    let v = elegidas();
    let f = filas();
    let (Some(r), Some(&i)) = (v.first(), f.elegidas().first()) else { return };
    let Some(n) = r.file_name().and_then(OsStr::to_str) else { return avisar(app, "Ese nombre tiene letras que no se pueden escribir") };
    // Se deja elegido el nombre sin la extension, que es lo que se suele cambiar.
    let hasta = if r.is_dir() { n.len() } else { n.rfind('.').filter(|&p| p > 0).unwrap_or(n.len()) };
    let (n, hasta) = (n.to_owned(), hasta as i32);
    if v.len() > 1 { avisar(app, "* es el nombre de antes, ? el número, y viejo>nuevo cambia una parte"); }
    con(|s| s.acciones.renombrando = v);
    app.invoke_renombrar(i as i32, n.into(), hasta);
}

/// El nombre para el numero `i` de varios. `base` y `ext` son los de antes.
pub fn nombre_en_serie(patron: &str, base: &str, ext: &str, i: usize) -> String {
    if let Some((de, a)) = patron.split_once('>') {
        return format!("{}{ext}", if de.is_empty() { base.to_owned() } else { base.replace(de, a) });
    }
    if !patron.contains(['*', '?']) { return format!("{patron} ({i}){ext}"); }
    let (mut n, mut letras) = (String::new(), patron.chars().peekable());
    while let Some(c) = letras.next() {
        match c {
            '*' => n += base,
            // Tantas cifras como interrogaciones: ??? es 001.
            '?' => {
                let mut cifras = 1;
                while letras.next_if_eq(&'?').is_some() { cifras += 1; }
                n += &format!("{i:0cifras$}");
            }
            c => n.push(c),
        }
    }
    n + ext
}

fn renombrado(app: &App, nuevo: &str) {
    let v = con(|s| std::mem::take(&mut s.acciones.renombrando));
    let Some(primero) = v.first() else { return };
    let nuevo = nuevo.trim();
    if v.len() == 1 && primero.file_name() == Some(OsStr::new(nuevo)) || nuevo.is_empty() { return; }
    let en_serie = v.len() > 1 && nuevo.contains(['*', '?', '>']);
    if !en_serie && let Err(e) = archivos::valido(nuevo) { return avisar(app, e); }
    let nuevo = nuevo.to_owned();
    cambio(app, "Cambiando el nombre…".into(), move || {
        let ext = |r: &Path| if r.is_dir() { String::new() } else { r.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy())) };
        // A varios se les pone el mismo nombre con un numero, y cada uno conserva su extension.
        let base = nuevo.strip_suffix(&ext(&v[0])).filter(|b| !b.is_empty()).unwrap_or(&nuevo).to_owned();
        let (mut hechos, mut fallo, varios) = (vec![], None, v.len() > 1);
        for (i, de) in v.into_iter().enumerate() {
            let a = if varios {
                let (e, n) = (ext(&de), nombre_de(&de));
                let n = nombre_en_serie(&base, n.strip_suffix(&e).unwrap_or(&n), &e, i + 1);
                if let Err(e) = archivos::valido(&n) { fallo = Some(e.to_owned()); break; }
                de.with_file_name(n)
            } else { de.with_file_name(&nuevo) };
            if a == de { continue; }
            match archivos::renombrar(&de, &a) {
                Ok(()) => hechos.push((de, a)),
                Err(e) => fallo = Some(format!("No se pudo cambiar {}: {}", cuales(&[de]), explicar_cambio(&e))),
            }
        }
        (hechos, fallo)
    }, |app, (hechos, fallo)| {
        let nuevas: Vec<PathBuf> = hechos.iter().map(|h| h.1.clone()).collect();
        if hechos.len() > 1 { avisar_con(app, &format!("{} nombres cambiados", hechos.len()), Some(Boton::Deshacer)); }
        if !hechos.is_empty() {
            olvidar_medidas(&nuevas);
            mudar(&hechos);
            apuntar_vuelta(Vuelta::Mover(hechos));
            refrescar(app, &nuevas, false);
        }
        if let Some(f) = fallo { avisar(app, &f); }
    });
}

// ---------- Copiar y pegar ----------

fn al_portapapeles(app: &App, v: Vec<PathBuf>, cortar: bool) {
    if v.is_empty() { return; }
    if !sistema::copiar_rutas(&v, cortar) { return avisar(app, "Otro programa está usando el portapapeles; prueba otra vez"); }
    let t = cuales(&v);
    let uno = v.len() == 1;
    let antes = con(|s| std::mem::replace(&mut s.acciones.cortadas, Rc::new(if cortar { v.into_iter().collect() } else { HashSet::new() })));
    if cortar || !antes.is_empty() {
        // Lo cortado se ve mas claro hasta que se pega.
        let c = como_esta(app, Llegada::default());
        mostrar(app, c);
    }
    avisar(app, &format!("{t} {}", match (cortar, uno) { (true, true) => "cortado: pégalo donde quieras", (true, _) => "cortados: pégalos donde quieras", (false, true) => "listo para pegar", _ => "listos para pegar" }));
}

fn pegar(app: &App) {
    if !hay_carpeta() { return; }
    let Some((rutas, cortar)) = sistema::copiado() else { return avisar(app, "No hay archivos copiados") };
    let corta = cortar && rutas.iter().any(|r| r.parent() != Some(&aqui()));
    if cortar && !corta {
        con(|s| s.acciones.cortadas = Rc::default());
        sistema::vaciar_copiado();
        let c = como_esta(app, Llegada::default());
        return mostrar(app, c);
    }
    if cortar { con(|s| s.acciones.cortadas = Rc::default()); }
    // Lo pegado va a la carpeta: que se vea.
    cerrar_mirada(app);
    llevar(app, !cortar, aqui(), rutas, move || if cortar { sistema::vaciar_copiado() });
}

/// La carpeta en la que caeria algo soltado ahi, o la papelera. `lista`: si vale soltar en la carpeta que se ve.
fn donde_cae(app: &App, (fila, lugar, pestana): (i32, i32, i32), lista: bool) -> Option<PathBuf> {
    if fila >= 0 { entrada(fila).filter(|p| p.clase == 0).map(|p| p.ruta) }
    else if lugar >= 0 { con(|s| s.sitios.get(lugar as usize).map(|l| if l.clase == Clase::Papelera { papelera::PAPELERA.into() } else { l.ruta.clone() })) }
    else if pestana >= 0 { con(|s| s.pestanas.get(pestana as usize).map(|p| p.ruta.clone())) }
    else { (lista && app.get_obj_lista()).then(aqui) }.filter(|d| d.is_absolute() || papelera::es(d))
}

/// La carpeta que se abre al quedarse encima de una fila o de un sitio.
fn hacia_dentro(fila: i32, lugar: i32) -> Option<PathBuf> {
    let r = if lugar >= 0 { con(|s| s.sitios.get(lugar as usize).map(|l| l.ruta.clone()))? } else { entrada(fila).filter(|p| p.clase == 0)?.ruta };
    (r.is_absolute() && r != aqui() && con(|s| !s.acciones.llevando.contains(&r))).then_some(r)
}

/// Lo que se arrastra lleva un rato encima de algo: se abre, y se sigue arrastrando.
fn abrir_al_paso(app: &App, (fila, lugar, pestana): (i32, i32, i32)) {
    let r = if pestana >= 0 { None } else if let Some(r) = hacia_dentro(fila, lugar) { Some(r) } else { return };
    con(|s| s.acciones.salto = true);
    app.invoke_saltada();
    // La fila de la que se agarro va a desaparecer: que suelte el raton antes.
    if app.get_suelto() { app.window().dispatch_event(slint::platform::WindowEvent::PointerExited); }
    match r {
        Some(r) => crate::entrar(app, r),
        None => app.invoke_cambiar_pestana(pestana),
    }
}

/// Se soltaron archivos sobre algo. `copiar`: si se pidio a proposito.
fn soltados(app: &App, rutas: Vec<PathBuf>, sobre: (i32, i32, i32), copiar: Option<bool>, de_fuera: bool) {
    let Some(destino) = donde_cae(app, sobre, de_fuera || copiar == Some(true)) else { return };
    if papelera::es(&destino) { return borrar(app, rutas, false); }
    // Soltarla sobre si misma no es nada.
    let rutas: Vec<PathBuf> = rutas.into_iter().filter(|r| *r != destino).collect();
    let copiar = copiar.unwrap_or_else(|| rutas.first().is_some_and(|r| !archivos::misma_unidad(r, &destino)));
    if rutas.is_empty() || !copiar && rutas.iter().all(|r| r.parent() == Some(&destino)) { return; }
    llevar(app, copiar, destino, rutas, || ());
}

// ---------- ZIP ----------

fn comprimir(app: &App, rutas: Vec<PathBuf>) {
    let Some(d) = rutas.first().and_then(|r| r.parent()).map(Path::to_path_buf) else { return };
    aparte_con_avance(app, format!("Comprimiendo {}…", cuales(&rutas)), move |vigente, avance| {
        let mut n = match rutas.as_slice() {
            [r] if !r.is_dir() => r.file_stem(),
            [r] => r.file_name(),
            _ => d.file_name(),
        }.unwrap_or(OsStr::new("Archivos")).to_owned();
        n.push(".zip");
        let a = archivos::libre(&d, &n, false, "");
        zips::comprimir(&rutas, &a, vigente, avance).map(|omitidos| (a, omitidos))
    }, |app, r| match r {
        Ok((a, omitidos)) => {
            olvidar_medidas(std::slice::from_ref(&a));
            apuntar_vuelta(Vuelta::Quitar(vec![a.clone()]));
            let ojo = match omitidos { 0 => String::new(), 1 => " · 1 no se pudo leer".into(), n => format!(" · {n} no se pudieron leer") };
            avisar_con(app, &format!("{} listo{ojo}", cuales(std::slice::from_ref(&a))), Some(Boton::Deshacer));
            refrescar(app, &[a], false);
        }
        Err(zips::Fallo::Cancelado) => avisar(app, "Cancelado"),
        Err(zips::Fallo::Mal(e)) => avisar(app, &format!("No se pudo comprimir: {e}")),
    });
}

fn extraer(app: &App, rutas: Vec<PathBuf>) {
    let rutas: Vec<PathBuf> = rutas.into_iter().filter(|r| es_zip(r)).collect();
    if rutas.is_empty() { return; }
    aparte_con_avance(app, format!("Extrayendo {}…", cuales(&rutas)), move |vigente, avance| {
        let (mut hechas, mut omitidos, mut fallo, n) = (vec![], 0, None, rutas.len());
        for (i, r) in rutas.iter().enumerate() {
            let Some(d) = r.parent() else { continue };
            match zips::extraer(r, d, vigente, &|p| avance(((i * 100 + p as usize) / n) as u8)) {
                Ok((a, o)) => { hechas.push(a); omitidos += o; }
                Err(zips::Fallo::Cancelado) => { fallo = Some("Cancelado".to_owned()); break; }
                Err(zips::Fallo::Mal(e)) => fallo = Some(format!("No se pudo extraer {}: {e}", cuales(std::slice::from_ref(r)))),
            }
        }
        (hechas, omitidos, fallo)
    }, |app, (hechas, omitidos, fallo)| {
        if !hechas.is_empty() {
            olvidar_medidas(&hechas);
            let ojo = match omitidos { 0 => String::new(), 1 => " · 1 se omitió por no ser de fiar".into(), n => format!(" · {n} se omitieron por no ser de fiar") };
            avisar_con(app, &format!("Extraído en {}{ojo}", cuales(&hechas)), Some(Boton::Deshacer));
            apuntar_vuelta(Vuelta::Quitar(hechas.clone()));
            refrescar(app, &hechas, false);
        }
        if let Some(f) = fallo { avisar(app, &f); }
    });
}

fn es_zip(r: &Path) -> bool {
    zips::es_zip(&carpeta::extension(r.as_os_str()))
}

// ---------- Abrir ----------

pub fn abrir_fuera(app: &App, r: PathBuf) {
    let n = nombre_de(&r);
    let d = app.as_weak();
    // En otro hilo: Windows puede tardar un rato, y la ventana no debe quedarse quieta.
    std::thread::spawn(move || if !sistema::abrir(&r) {
        en_ventana(&d, move |app| avisar(&app, &format!("No hay ningún programa que abra {n}")));
    });
}

/// Enter: una, o todas las elegidas.
pub fn abrir_elegidas(app: &App, i: i32) {
    let f = filas();
    let v = f.elegidas();
    let Ok(i) = usize::try_from(i) else { return };
    if app.get_papelera() { vale_en_papelera(app, ABRIR); return; }
    if v.len() < 2 || !v.contains(&i) { return abrir(app, i); }
    if crate::elegir::eligiendo() { return crate::elegir::aceptar(app); }
    if v.len() > 15 { return avisar(app, "Son demasiadas para abrirlas a la vez"); }
    for p in v.into_iter().filter_map(|i| entrada(i as i32)) {
        if p.clase == 0 { nueva_pestana(app, Some(p.ruta), true); } else { abrir_fuera(app, p.ruta); }
    }
}

// ---------- Menu ----------

fn o(id: i32, icono: i32, texto: &str, atajo: &str) -> Opcion {
    Opcion { id, icono, texto: texto.into(), atajo: atajo.into(), activa: true, raya: false, peligro: false, marcada: false, y: 0.0 }
}

fn raya(x: Opcion) -> Opcion { Opcion { raya: true, ..x } }
fn si(x: Opcion, activa: bool) -> Opcion { Opcion { activa, ..x } }
fn visto(x: Opcion, marcada: bool) -> Opcion { Opcion { marcada, ..x } }

fn abrir_menu(app: &App, sobre: Sobre, opciones: Vec<Opcion>, x: f32, y: f32) {
    let rayas = opciones.iter().filter(|o| o.raya).count() as f32 * 9.0;
    let n = opciones.len() as f32;
    let cabe = app.window().size().height as f32 / app.window().scale_factor() - 28.0 - rayas;
    // Si no caben todas se aprietan un poco, y lo que sobre se corre con la rueda.
    let fila = (cabe / n).clamp(26.0, 32.0);
    let mut alto = 0.0;
    let opciones: Vec<Opcion> = opciones.into_iter().map(|o| {
        let o = Opcion { y: alto, ..o };
        alto += fila + if o.raya { 9.0 } else { 0.0 };
        o
    }).collect();
    app.set_menu_fila(fila);
    app.set_menu_alto(alto + 12.0);
    app.set_opciones(ModelRc::new(VecModel::from(opciones)));
    con(|s| (s.acciones.sobre, s.acciones.menu_en) = (sobre, (x, y)));
    app.invoke_abrir_menu(x, y);
}

fn menu_lista(app: &App, x: f32, y: f32) {
    if app.get_papelera() { return menu_papelera(app, x, y); }
    let (v, w) = (elegidas(), cfg!(windows));
    if v.is_empty() {
        if !hay_carpeta() { return; }
        return menu_carpeta(app, x, y);
    }
    let mut m = vec![];
    let dir = |r: &Path| r.is_dir();
    if let [r] = v.as_slice() {
        if dir(r) {
            m.push(o(ABRIR, 23, "Abrir", "Enter"));
            m.push(o(APARTE, 54, "Abrir en otra pestaña", "Ctrl+Enter"));
            m.push(o(VENTANA, 34, "Abrir en otra ventana", ""));
        } else {
            if previa::es_imagen(&carpeta::extension(r.as_os_str())) {
                m.push(o(VER, 58, "Ver en grande", "Espacio"));
                m.push(o(ABRIR_FUERA, 46, "Abrir con su programa", ""));
            } else {
                m.push(o(ABRIR, 46, "Abrir", "Enter"));
            }
            if w {
                m.push(o(ABRIR_CON, 38, "Abrir con…", ""));
                if matches!(carpeta::extension(r.as_os_str()).as_str(), "exe" | "msi" | "bat" | "cmd") { m.push(o(ADMIN, 67, "Ejecutar como administrador", "")); }
            }
        }
        if con(|s| s.hallados.is_some()) { m.push(o(SU_CARPETA, 23, "Ir a la carpeta donde está", "")); }
    }
    if v.iter().all(|r| es_zip(r) && !dir(r)) { m.push(o(EXTRAER, 60, "Extraer aquí", "")); }
    m.push(raya(o(COPIAR, 39, "Copiar", "Ctrl+C")));
    m.push(o(CORTAR, 40, "Cortar", "Ctrl+X"));
    m.push(o(COPIAR_A, 39, "Copiar a…", "›"));
    m.push(o(MOVER_A, 46, "Mover a…", "›"));
    m.push(o(DUPLICAR, 39, "Duplicar", ""));
    m.push(o(RENOMBRAR, 42, "Cambiar nombre", "F2"));
    m.push(Opcion { peligro: true, ..o(BORRAR, 43, "Eliminar", "Supr") });
    m.push(raya(o(COMPRIMIR, 59, "Comprimir en ZIP", "")));
    m.push(o(COPIAR_RUTA, 48, if v.len() == 1 { "Copiar la ruta" } else { "Copiar las rutas" }, "Ctrl+Mayús+C"));
    if let [r] = v.as_slice() && dir(r) { m.push(fijar(r)); }
    m.push(o(MAS_COSAS, 38, "Más cosas", "›"));
    if w {
        m.push(raya(o(MAS_WINDOWS, 38, "Más opciones de Windows…", "")));
        if v.len() == 1 { m.push(o(PROPIEDADES, 49, "Propiedades", "Alt+Enter")); }
    }
    abrir_menu(app, Sobre::Eleccion, m, x, y);
}

/// Lo que se usa menos, en su propio menu.
fn menu_mas_cosas(app: &App) {
    let v = elegidas();
    let (w, uno) = (cfg!(windows), if let [r] = v.as_slice() { Some(r) } else { None });
    let ext = uno.filter(|r| !r.is_dir()).map(|r| carpeta::extension(r.as_os_str())).unwrap_or_default();
    let mut m = vec![
        o(JUNTAR, 44, "Meter en una carpeta nueva", ""),
        o(ACCESO, 46, "Crear acceso directo", ""),
        o(COPIAR_NOMBRE, 42, if v.len() == 1 { "Copiar el nombre" } else { "Copiar los nombres" }, ""),
    ];
    if !ext.is_empty() { m.push(o(HUELLA, 49, "Copiar su huella SHA-256", "")); }
    if w {
        if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "bmp") { m.push(raya(o(FONDO, 17, "Poner de fondo de pantalla", ""))); }
        if matches!(ext.as_str(), "pdf" | "txt" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "jpg" | "jpeg" | "png" | "bmp") { m.push(o(IMPRIMIR, 45, "Imprimir", "")); }
        if uno.is_some() { m.push(raya(o(EN_WINDOWS, 46, "Ver en el de Windows", ""))); }
    }
    let (x, y) = con(|s| s.acciones.menu_en);
    abrir_menu(app, Sobre::Eleccion, m, x, y);
}

/// Un menu de carpetas, para ir a una o para llevar algo a ella.
fn menu_carpetas(app: &App, v: Vec<PathBuf>, para: Para, x: f32, y: f32) {
    if v.is_empty() { return; }
    let icono = |r: &PathBuf| con(|s| s.sitios.iter().find(|l| l.ruta == *r).map_or(23, |l| l.icono));
    let m = v.iter().enumerate().map(|(i, r)| {
        // Si hay dos que se llaman igual, se dice de donde es cada una.
        let (n, repe) = (nombre_de(r), v.iter().filter(|x| x.file_name() == r.file_name()).count() > 1);
        let de = r.parent().filter(|_| repe && !matches!(para, Para::Paso(_))).map(nombre_de).unwrap_or_default();
        o(LISTA + i as i32, icono(r), &n, &de.chars().take(18).collect::<String>())
    }).collect();
    abrir_menu(app, Sobre::Lista(v, para), m, x, y);
}

/// Los sitios a los que se suele llevar algo: los ultimos usados, las pestanas abiertas y la barra de la izquierda.
fn menu_destinos(app: &App, rutas: Vec<PathBuf>, copiar: bool) {
    if rutas.is_empty() { return; }
    let de = rutas[0].parent().map(Path::to_path_buf);
    let (v, (x, y)) = con(|s| {
        let mut v: Vec<PathBuf> = vec![];
        let todos = s.acciones.destinos.iter().rev().chain(s.pestanas.iter().map(|p| &p.ruta)).chain(s.sitios.iter().map(|l| &l.ruta));
        for r in todos {
            if r.is_absolute() && Some(r) != de.as_ref() && !v.contains(r) && !rutas.contains(r) { v.push(r.clone()); }
        }
        v.truncate(24);
        (v, s.acciones.menu_en)
    });
    menu_carpetas(app, v, if copiar { Para::Copiar(rutas) } else { Para::Mover(rutas) }, x, y);
}

fn menu_historial(app: &App, atras: bool, x: f32, y: f32) {
    let v = con(|s| { let p = &s.pestanas[s.activa]; if atras { &p.atras } else { &p.adelante }.iter().rev().take(20).cloned().collect() });
    menu_carpetas(app, v, Para::Paso(atras), x, y);
}

/// Las subcarpetas de un trozo de la ruta. Leerlas puede tardar: en otro hilo.
fn menu_hijas(app: &App, i: i32, x: f32, y: f32) {
    let (Some(r), ocultos) = con(|s| (migas(&s.pestanas[s.activa].ruta).into_iter().nth(i.max(0) as usize), s.ajustes.ocultos)) else { return };
    let d = app.as_weak();
    std::thread::spawn(move || {
        let mut v = carpeta::leer(&r, || true).unwrap_or_default();
        v.retain(|e| e.dir && (ocultos || !e.oculto));
        carpeta::ordenar(&mut v);
        let v: Vec<PathBuf> = v.into_iter().take(150).map(|e| r.join(&*e.nombre)).collect();
        en_ventana(&d, move |app| menu_carpetas(&app, v, Para::Ir, x, y));
    });
}

fn menu_pestana(app: &App, i: i32, x: f32, y: f32) {
    let (n, hay) = con(|s| (s.pestanas.len(), !s.cerradas.is_empty()));
    let i = i.max(0) as usize;
    if i >= n { return; }
    abrir_menu(app, Sobre::Pestana(i), vec![
        o(APARTE, 54, "Duplicar", ""),
        o(VENTANA, 34, "Abrir en otra ventana", ""),
        o(COPIAR_RUTA, 48, "Copiar la ruta", ""),
        raya(o(CERRAR_P, 4, "Cerrar", "Ctrl+W")),
        si(o(CERRAR_OTRAS, 4, "Cerrar las demás", ""), n > 1),
        si(o(CERRAR_DERECHA, 4, "Cerrar las de la derecha", ""), i + 1 < n),
        raya(si(o(REABRIR, 52, "Recuperar la última cerrada", "Ctrl+Mayús+T"), hay)),
    ], x, y);
}

fn columnas() -> Vec<Opcion> {
    let c = con(|s| s.ajustes.columnas);
    let mut m: Vec<Opcion> = ["Modificado", "Tipo", "Tamaño", "Creado"].iter().enumerate().map(|(i, n)| visto(o(COLUMNA + i as i32, 9, n, ""), c[i])).collect();
    m.push(raya(visto(o(GRUPOS, 36, "Separar en grupos", ""), con(|s| s.ajustes.grupos))));
    m.push(visto(o(RECORDAR, 47, "Ver esta carpeta siempre así", ""), con(|s| s.general.is_some())));
    m
}

fn menu_columnas(app: &App, x: f32, y: f32) {
    let mut m = columnas();
    m.push(raya(o(ANCHOS, 51, "Anchos de siempre", "")));
    abrir_menu(app, Sobre::Carpeta, m, x, y);
}

fn menu_ver(app: &App) {
    let cuadricula = app.get_cuadricula();
    let mut m = vec![
        o(VISTA, if cuadricula { 36 } else { 35 }, if cuadricula { "Ver como lista" } else { "Ver como cuadrícula" }, if cuadricula { "Ctrl+1" } else { "Ctrl+2" }),
        si(o(AGRANDAR, 58, "Miniaturas más grandes", "Ctrl +"), !cuadricula || app.get_mosaico() < 3),
        si(o(ACHICAR, 32, "Miniaturas más pequeñas", "Ctrl -"), cuadricula),
    ];
    let mut c = columnas();
    c[0].raya = true;
    m.extend(c);
    m.extend([
        raya(visto(o(OCULTOS, 6, "Archivos ocultos", "Ctrl+H"), con(|s| s.ajustes.ocultos))),
        visto(o(EXTENSIONES, 45, "Extensiones de los nombres", ""), con(|s| s.ajustes.extensiones)),
        visto(o(LATERAL, 9, "Barra de la izquierda", "Ctrl+B"), app.get_ver_lateral()),
        visto(o(PANEL, 9, "Vista previa", "F3"), app.get_ver_vista()),
    ]);
    let (x, y) = con(|s| s.acciones.menu_en);
    abrir_menu(app, Sobre::Carpeta, m, x, y);
}

/// Los trozos de lo escrito, y aparte lo que va detras de `dentro:`.
fn trozos(t: &str) -> (Vec<&str>, Option<&str>) {
    let i = t.match_indices("dentro:").map(|m| m.0).find(|&i| i == 0 || t[..i].ends_with(' '));
    (t[..i.unwrap_or(t.len())].split_whitespace().collect(), i.map(|i| &t[i..]))
}

/// Pone o quita un filtro. Solo puede haber una fecha y un tamano; tipos, los que se quieran.
pub fn alternar_filtro(t: &str, f: &str) -> String {
    let (mut v, mut dentro) = trozos(t);
    if f == "dentro:" {
        dentro = if dentro.is_some() { None } else { Some(f) };
    } else if let Some(i) = v.iter().position(|x| *x == f) {
        v.remove(i);
    } else {
        v.retain(|x| !(f.starts_with("fecha:") && x.starts_with("fecha:") || f.starts_with('>') && x.starts_with('>')));
        v.push(f);
    }
    v.extend(dentro);
    let mut r = v.join(" ");
    // Listo para seguir escribiendo.
    if dentro.is_none() && !r.is_empty() { r.push(' '); }
    r
}

fn menu_filtros(app: &App, x: f32, y: f32) {
    let t = app.get_filtro();
    let (v, dentro) = trozos(&t);
    let m = FILTROS.iter().enumerate().map(|(i, (texto, f, icono))| {
        let x = visto(o(FILTRO + i as i32, *icono, texto, ""), v.contains(f) || *f == "dentro:" && dentro.is_some());
        if matches!(i, 7 | 11 | 14) { raya(x) } else { x }
    }).collect();
    abrir_menu(app, Sobre::Carpeta, m, x, y);
}

fn fijar(r: &Path) -> Opcion {
    let ya = con(|s| s.ajustes.fijados.iter().any(|f| f == r));
    o(FIJAR, 47, if ya { "Quitar de la izquierda" } else { "Fijar a la izquierda" }, "")
}

fn menu_carpeta(app: &App, x: f32, y: f32) {
    let (w, copiado, n) = (cfg!(windows), sistema::hay_copiado(), filas().row_count());
    let (hay, rehace) = con(|s| (!s.acciones.vueltas.is_empty(), !s.acciones.rehacer.is_empty()));
    let mut m = vec![
        o(CARPETA_NUEVA, 44, "Nueva carpeta", "Ctrl+Mayús+N"),
        o(ARCHIVO_NUEVO, 45, "Nuevo archivo de texto", ""),
        raya(si(o(PEGAR, 41, "Pegar", "Ctrl+V"), copiado)),
        si(o(DESHACER, 52, "Deshacer", "Ctrl+Z"), hay),
        si(o(REHACER, 66, "Rehacer", "Ctrl+Y"), rehace),
        si(o(TODO, 55, "Seleccionar todo", "Ctrl+A"), n > 0),
        raya(visto(o(PESOS, 37, "Qué ocupa más", ""), con(|s| s.pesos.is_some()))),
        visto(o(GRANDES, 61, "Archivos más grandes", ""), con(|s| s.mirada == Some(Mirada::Grandes))),
        visto(o(REPETIDOS, 62, "Buscar archivos repetidos", ""), con(|s| s.mirada == Some(Mirada::Repetidos))),
        visto(o(RECIENTES, 65, "Lo último que cambió", ""), con(|s| s.mirada == Some(Mirada::Recientes))),
        raya(o(VER_MAS, 6, "Ver", "›")),
        o(RECARGAR, 56, "Recargar", "F5"),
        raya(o(COPIAR_RUTA, 48, "Copiar la ruta de esta carpeta", "Ctrl+Mayús+C")),
        fijar(&aqui()),
    ];
    if w {
        m.push(o(TERMINAL, 48, "Abrir una terminal aquí", ""));
        m.push(raya(o(MAS_WINDOWS, 38, "Más opciones de Windows…", "")));
        m.push(o(PROPIEDADES, 49, "Propiedades", ""));
    }
    abrir_menu(app, Sobre::Carpeta, m, x, y);
}

fn menu_mas(app: &App, x: f32, y: f32) {
    let c = hay_carpeta();
    let mut m = vec![
        si(o(CARPETA_NUEVA, 44, "Nueva carpeta", "Ctrl+Mayús+N"), c),
        si(o(ARCHIVO_NUEVO, 45, "Nuevo archivo de texto", ""), c),
        raya(si(o(PEGAR, 41, "Pegar", "Ctrl+V"), c && sistema::hay_copiado())),
        si(o(DESHACER, 52, "Deshacer", "Ctrl+Z"), con(|s| !s.acciones.vueltas.is_empty())),
        si(o(REHACER, 66, "Rehacer", "Ctrl+Y"), con(|s| !s.acciones.rehacer.is_empty())),
        si(o(TODO, 55, "Seleccionar todo", "Ctrl+A"), c),
        si(o(INVERTIR, 55, "Invertir la selección", "Ctrl+I"), c),
        raya(si(o(GRANDES, 61, "Archivos más grandes", ""), c)),
        si(o(REPETIDOS, 62, "Buscar archivos repetidos", ""), c),
        si(o(RECIENTES, 65, "Lo último que cambió", ""), c),
        raya(o(VER_MAS, 6, "Ver", "›")),
        visto(o(TEMA, 7, "Tema oscuro", "Ctrl+D"), app.global::<Tema>().get_oscuro()),
        raya(o(VENTANA, 34, "Abrir otra ventana", "Ctrl+N")),
    ];
    if cfg!(windows) { m.push(si(o(TERMINAL, 48, "Abrir una terminal aquí", ""), c)); }
    #[cfg(windows)]
    if !crate::elegir::eligiendo() {
        m.push(raya(visto(o(SIEMPRE, 64, "Usar siempre esta app", ""), crate::siempre::activo())));
        if crate::siempre::activo() { m.push(visto(o(DIALOGOS, 46, "Elegir aquí al abrir y guardar en otras apps", ""), crate::portero::activo())); }
    }
    if crate::actualizar::base().is_some() { m.push(o(MIRAR_VERSION, 15, "Buscar actualizaciones", &format!("v{}", env!("CARGO_PKG_VERSION")))); }
    m.push(o(AYUDA, 63, "Atajos del teclado", "F1"));
    abrir_menu(app, Sobre::Carpeta, m, x, y);
}

fn menu_lugar(app: &App, i: i32, x: f32, y: f32) {
    let Some((r, clase)) = con(|s| s.sitios.get(i as usize).map(|l| (l.ruta.clone(), l.clase))) else { return };
    let m = if clase == Clase::Papelera {
        vec![o(VER_PAPELERA, 43, "Abrir la papelera", ""), Opcion { peligro: true, ..raya(o(VACIAR, 43, "Vaciar la papelera…", "")) }]
    } else if matches!(clase, Clase::Recientes | Clase::Equipo) {
        return;
    } else {
        let mut m = vec![
            o(ABRIR, 23, "Abrir", ""),
            o(APARTE, 54, "Abrir en otra pestaña", "Ctrl+clic"),
            o(VENTANA, 34, "Abrir en otra ventana", ""),
            raya(o(PESOS, 37, "Qué ocupa más", "")),
            o(GRANDES, 61, "Archivos más grandes", ""),
            o(REPETIDOS, 62, "Buscar archivos repetidos", ""),
            o(RECIENTES, 65, "Lo último que cambió", ""),
            raya(o(COPIAR_RUTA, 48, "Copiar la ruta", "")),
        ];
        if clase == Clase::Fijado {
            let (i, n) = con(|s| (s.ajustes.fijados.iter().position(|f| *f == r).unwrap_or(0), s.ajustes.fijados.len()));
            m.push(fijar(&r));
            m.push(si(o(SUBIR_FIJADA, 2, "Subirla", ""), i > 0));
            m.push(si(o(BAJAR_FIJADA, 15, "Bajarla", ""), i + 1 < n));
        }
        if cfg!(windows) {
            // Los extraibles llevan el dibujo del USB, y los discos opticos el de red no: solo se expulsa lo que se quita.
            if clase == Clase::Disco && con(|s| s.sitios.get(i as usize).is_some_and(|l| l.icono == 21)) { m.push(o(EXPULSAR, 2, "Expulsar", "")); }
            m.push(o(TERMINAL, 48, "Abrir una terminal aquí", ""));
            m.push(o(PROPIEDADES, 49, "Propiedades", ""));
        }
        m
    };
    abrir_menu(app, Sobre::Lugar(r), m, x, y);
}

pub fn menu_foto(app: &App, r: PathBuf, x: f32, y: f32) {
    let mut m = vec![o(ABRIR_FUERA, 46, "Abrir con su programa", "Enter")];
    if cfg!(windows) { m.push(o(ABRIR_CON, 38, "Abrir con…", "")); }
    m.push(raya(o(COPIAR, 39, "Copiar", "")));
    m.push(o(COPIAR_RUTA, 48, "Copiar la ruta", ""));
    m.push(Opcion { peligro: true, ..raya(o(BORRAR, 43, "Eliminar", "Supr")) });
    if cfg!(windows) { m.push(o(PROPIEDADES, 49, "Propiedades", "")); }
    abrir_menu(app, Sobre::Foto(r), m, x, y);
}

/// Lo que se elige en el menu o con un atajo.
pub fn hacer(app: &App, id: i32, sobre: Sobre) {
    if app.get_papelera() && matches!(sobre, Sobre::Eleccion) && !vale_en_papelera(app, id) { return; }
    let rutas = match &sobre {
        Sobre::Eleccion => elegidas(),
        Sobre::Carpeta => if hay_carpeta() { vec![aqui()] } else { vec![] },
        Sobre::Lugar(r) | Sobre::Foto(r) => vec![r.clone()],
        Sobre::Pestana(i) => con(|s| s.pestanas.get(*i).map(|p| p.ruta.clone()).into_iter().collect()),
        Sobre::Lista(..) => vec![],
    };
    let una = if rutas.len() == 1 { rutas.first().cloned() } else { None };
    match id {
        VER => if let Some(i) = foco(app) {
            let Some(p) = entrada(i as i32) else { return };
            if previa::es_imagen(&carpeta::extension(p.ruta.as_os_str())) { foto::abrir(app, p.ruta); }
            else if p.clase == 0 { app.set_ver_vista(true); }
            else if app.get_ver_vista() { app.set_ver_vista(false); } else { app.set_ver_vista(true); }
        },
        ABRIR => match (sobre, una) {
            (Sobre::Lugar(_), Some(r)) => entrar(app, r),
            _ => if let Some(i) = foco(app) { abrir(app, i) },
        },
        APARTE => if let Some(r) = una { nueva_pestana(app, Some(r), false); },
        VENTANA => if let Some(r) = una { otra_ventana(app, &r); },
        LISTA.. => if let Sobre::Lista(v, para) = sobre {
            let n = (id - LISTA) as usize;
            let Some(r) = v.get(n).cloned() else { return };
            match para {
                Para::Ir => entrar(app, r),
                Para::Paso(atras) => saltar(app, n + 1, atras),
                Para::Copiar(x) | Para::Mover(x) if x.contains(&r) => {}
                Para::Copiar(ref x) | Para::Mover(ref x) => {
                    con(|s| {
                        let d = &mut s.acciones.destinos;
                        d.retain(|y| *y != r);
                        if d.len() >= 4 { d.remove(0); }
                        d.push(r.clone());
                    });
                    llevar(app, matches!(para, Para::Copiar(_)), r, x.clone(), || ());
                }
            }
        },
        FILTRO..LISTA => if let Some(f) = FILTROS.get((id - FILTRO) as usize) {
            app.set_filtro(alternar_filtro(&app.get_filtro(), f.1).into());
            app.invoke_enfocar_filtro();
            filtrar(app);
        },
        COPIAR_A | MOVER_A => menu_destinos(app, rutas, id == COPIAR_A),
        MAS_COSAS => menu_mas_cosas(app),
        VER_MAS => menu_ver(app),
        JUNTAR => juntar(app, rutas),
        ACCESO => accesos(app, rutas),
        HUELLA => if let Some(r) = una { huella(app, r) },
        ADMIN => if let Some(r) = una { std::thread::spawn(move || sistema::como_administrador(&r)); },
        IMPRIMIR => if let Some(r) = una {
            let d = app.as_weak();
            std::thread::spawn(move || if !sistema::imprimir(&r) { en_ventana(&d, |app| avisar(&app, "No hay ningún programa que lo imprima")); });
        },
        FONDO => if let Some(r) = una {
            aparte(app, "Cambiando el fondo…".into(), move || sistema::poner_fondo(&r), |app, bien| avisar(app, if bien { "Fondo de pantalla cambiado" } else { "No se pudo cambiar el fondo" }));
        },
        EXPULSAR => if let Some(r) = una {
            // Si se esta viendo algo de ese disco, Windows no lo suelta.
            let n = nombre_de(&r);
            if con(|s| s.pestanas[s.activa].ruta.starts_with(&r)) { entrar(app, sistema::inicio()); }
            aparte(app, format!("Expulsando {n}…"), move || { let bien = sistema::expulsar(&r); bien && !r.exists() }, move |app, fuera| {
                avisar(app, &if fuera { format!("Ya puedes quitar {n}") } else { format!("{n} se está usando: cierra lo que tengas abierto de ahí") });
                buscar_lugares(app);
            });
        },
        COPIAR_NOMBRE => {
            let t = rutas.iter().map(|r| nombre_de(r)).collect::<Vec<_>>().join(if cfg!(windows) { "\r\n" } else { "\n" });
            if !t.is_empty() && sistema::copiar_texto(&t) { avisar(app, if rutas.len() == 1 { "Nombre copiado" } else { "Nombres copiados" }); }
        }
        INVERTIR => {
            let f = filas();
            let v = f.marcadas.borrow().iter().map(|m| !m).collect();
            f.marcar(v);
            eleccion_cambiada(app);
        }
        COLUMNA..ANCHOS => {
            con(|s| { let c = &mut s.ajustes.columnas[(id - COLUMNA) as usize]; *c = !*c; });
            poner_columnas(app);
            guardar_ajustes(app);
        }
        ANCHOS => app.invoke_anchos_normales(),
        EXTENSIONES | GRUPOS => {
            con(|s| { let a = &mut s.ajustes; let x = if id == GRUPOS { &mut a.grupos } else { &mut a.extensiones }; *x = !*x; });
            let como = como_esta(app, Llegada::default());
            mostrar(app, como);
            guardar_ajustes(app);
        }
        RECORDAR => if hay_carpeta() { recordar_vista(app) },
        LATERAL => { app.set_ver_lateral(!app.get_ver_lateral()); guardar_ajustes(app); }
        PANEL => { app.set_ver_vista(!app.get_ver_vista()); guardar_ajustes(app); }
        REABRIR => app.invoke_reabrir_pestana(),
        CERRAR_P | CERRAR_OTRAS | CERRAR_DERECHA => if let Sobre::Pestana(i) = sobre {
            if id == CERRAR_P { return cerrar_pestana(app, i); }
            app.invoke_cambiar_pestana(i as i32);
            for j in (0..con(|s| s.pestanas.len())).rev().filter(|&j| j > i || id == CERRAR_OTRAS && j < i) { cerrar_pestana(app, j); }
        },
        SUBIR_FIJADA | BAJAR_FIJADA => if let Some(r) = una {
            con(|s| {
                let f = &mut s.ajustes.fijados;
                let Some(i) = f.iter().position(|x| *x == r) else { return };
                let j = if id == SUBIR_FIJADA { i.saturating_sub(1) } else { (i + 1).min(f.len() - 1) };
                f.swap(i, j);
            });
            pintar_lugares(app);
            guardar_ajustes(app);
        },
        MIRAR_VERSION => mirar_version(app),
        REHACER => volver(app, true),
        COPIAR | CORTAR => al_portapapeles(app, rutas, id == CORTAR),
        PEGAR => pegar(app),
        DUPLICAR => {
            // Cada uno, junto al original.
            let mut por: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
            for r in rutas { if let Some(p) = r.parent() { por.entry(p.into()).or_default().push(r); } }
            for (d, v) in por { llevar(app, true, d, v, || ()); }
        }
        RENOMBRAR => empezar_renombre(app),
        BORRAR => match sobre {
            Sobre::Foto(_) => foto::borrar(app),
            Sobre::Eleccion => borrar(app, rutas, false),
            _ => {}
        },
        BORRAR_YA => if matches!(sobre, Sobre::Eleccion) { preguntar_borrar(app, rutas) },
        CARPETA_NUEVA | ARCHIVO_NUEVO => crear(app, id == CARPETA_NUEVA),
        COPIAR_RUTA => {
            let t = rutas.iter().map(|r| r.to_string_lossy()).collect::<Vec<_>>().join(if cfg!(windows) { "\r\n" } else { "\n" });
            if !t.is_empty() && sistema::copiar_texto(&t) { avisar(app, if rutas.len() == 1 { "Ruta copiada" } else { "Rutas copiadas" }); }
        }
        FIJAR => if let Some(r) = una {
            con(|s| {
                let f = &mut s.ajustes.fijados;
                match f.iter().position(|x| *x == r) { Some(i) => { f.remove(i); } None => f.push(r) }
            });
            pintar_lugares(app);
            guardar_ajustes(app);
        },
        PROPIEDADES => if let Some(r) = una { std::thread::spawn(move || sistema::propiedades(&r)); },
        ABRIR_CON => if let Some(r) = una { std::thread::spawn(move || sistema::abrir_con(&r)); },
        ABRIR_FUERA => if let Some(r) = una { abrir_fuera(app, r) },
        MAS_WINDOWS => {
            let e = app.window().scale_factor();
            let (x, y) = con(|s| s.acciones.menu_en);
            let rutas = if matches!(sobre, Sobre::Carpeta) { vec![] } else { rutas };
            // En una busqueda pueden ser de carpetas distintas: Windows solo admite las de una.
            let dir = rutas.first().and_then(|r| r.parent()).map_or_else(aqui, Path::to_path_buf);
            let rutas: Vec<_> = rutas.into_iter().filter(|r| r.parent() == Some(&dir)).collect();
            let d = app.as_weak();
            std::thread::spawn(move || {
                sistema::menu((x * e) as i32, (y * e) as i32, &dir, &rutas);
                en_ventana(&d, |app| refrescar(&app, &[], false));
            });
        }
        TERMINAL => if let Some(r) = una {
            if !sistema::terminal(&r) { avisar(app, "No encontré ninguna terminal"); }
        },
        EN_WINDOWS => if let Some(r) = una { sistema::en_windows(&r); },
        TODO => app.invoke_elegir_todo(),
        RECARGAR => recargar(app),
        DESHACER => volver(app, false),
        OCULTOS => app.invoke_alternar_ocultos(),
        TEMA => {
            app.global::<Tema>().invoke_alternar();
            let o = app.global::<Tema>().get_oscuro();
            con(|s| s.ajustes.oscuro = Some(o));
            guardar_ajustes(app);
        }
        VISTA => app.invoke_alternar_vista(),
        // Desde la izquierda, primero se va alli.
        PESOS | GRANDES | REPETIDOS | RECIENTES if matches!(sobre, Sobre::Lugar(_)) => if let Some(r) = una {
            let ya = id == PESOS && con(|s| s.pesos.is_some());
            ir(app, r, Llegada { sentido: Some(1), despues: (!ya).then_some(id), ..Default::default() });
        },
        PESOS => alternar_pesos(app),
        GRANDES => mirar(app, Mirada::Grandes),
        REPETIDOS => mirar(app, Mirada::Repetidos),
        RECIENTES => mirar(app, Mirada::Recientes),
        COMPRIMIR => if matches!(sobre, Sobre::Eleccion) && !rutas.is_empty() { comprimir(app, rutas) },
        EXTRAER => if matches!(sobre, Sobre::Eleccion) { extraer(app, rutas) },
        AYUDA => app.invoke_ver_ayuda(),
        #[cfg(windows)]
        SIEMPRE => siempre(app),
        #[cfg(windows)]
        DIALOGOS => avisar(app, if crate::portero::alternar() { "Cuando otra app pida un archivo, saldrá esta ventana" } else { "Cuando otra app pida un archivo, saldrá la de Windows" }),
        VER_PAPELERA => entrar(app, papelera::PAPELERA.into()),
        VACIAR => preguntar_vaciar(app),
        RESTAURAR_TODO => devolver(app, toda_la_papelera()),
        SU_CARPETA => if let Some((p, n)) = una.as_ref().and_then(|r| Some((r.parent()?, r.file_name()?))) {
            let l = Llegada::a(Some(n.to_owned()), 1);
            if p == aqui() {
                sin_filtro(app);
                con(|s| (s.hallados, s.mirada) = (None, None));
            }
            ir(app, p.to_path_buf(), l);
        },
        AGRANDAR => app.invoke_cambiar_mosaico(1),
        ACHICAR => app.invoke_cambiar_mosaico(-1),
        _ => {}
    }
}

pub fn conectar(app: &App) {
    app.on_hacer(enlazar(app, |app, id: i32| hacer(app, id, Sobre::Eleccion)));
    app.on_del_menu(enlazar(app, |app, id: i32| { let s = con(|s| s.acciones.sobre.clone()); hacer(app, id, s) }));
    let f = enlazar(app, |app, (x, y): (f32, f32)| menu_lista(app, x, y));
    app.on_menu_lista(move |x, y| f((x, y)));
    let f = enlazar(app, |app, (x, y): (f32, f32)| menu_mas(app, x, y));
    app.on_menu_mas(move |x, y| f((x, y)));
    let f = enlazar(app, |app, (i, x, y): (i32, f32, f32)| menu_lugar(app, i, x, y));
    app.on_menu_lugar(move |i, x, y| f((i, x, y)));
    let f = enlazar(app, |app, (i, x, y): (i32, f32, f32)| menu_pestana(app, i, x, y));
    app.on_menu_pestana(move |i, x, y| f((i, x, y)));
    let f = enlazar(app, |app, (i, x, y): (i32, f32, f32)| menu_hijas(app, i, x, y));
    app.on_menu_hijas(move |i, x, y| f((i, x, y)));
    let f = enlazar(app, |app, (atras, x, y): (bool, f32, f32)| menu_historial(app, atras, x, y));
    app.on_menu_historial(move |a, x, y| f((a, x, y)));
    let f = enlazar(app, |app, (x, y): (f32, f32)| menu_columnas(app, x, y));
    app.on_menu_columnas(move |x, y| f((x, y)));
    let f = enlazar(app, |app, (x, y): (f32, f32)| menu_filtros(app, x, y));
    app.on_menu_filtros(move |x, y| f((x, y)));
    al!(app, on_otra_ventana, |app, ()| if hay_carpeta() { otra_ventana(app, &aqui()) } else if sistema::especial(&aqui()) { otra_ventana(app, &aqui()) });
    al!(app, on_empezar_renombre, |app, ()| empezar_renombre(app));
    app.on_renombrado(enlazar(app, |app, t: SharedString| renombrado(app, &t)));
    app.on_nuevo(enlazar(app, crear));
    al!(app, on_deshacer, |app, ()| volver(app, false));
    al!(app, on_rehacer, |app, ()| volver(app, true));
    app.on_cancelar(cancelar);
    al!(app, on_confirmado, |app, ()| match con(|s| std::mem::take(&mut s.acciones.por_confirmar)) {
        Pendiente::Nada => {}
        Pendiente::Borrar(v) => borrar(app, v, true),
        Pendiente::Tirar(v) => tirar(app, v),
        Pendiente::Vaciar => vaciar(app),
    });
    al!(app, on_boton_brindis, |app, ()| match con(|s| s.acciones.boton.take()) {
        Some(Boton::Deshacer) => volver(app, false),
        #[cfg(windows)]
        Some(Boton::Siempre) => siempre(app),
        Some(Boton::Restaurar) => if app.get_papelera() { devolver(app, elegidas()) },
        None => {}
    });
    let f = enlazar(app, |app, (a, b, c, control, mayus): (i32, i32, i32, bool, bool)| {
        let (v, salto) = con(|s| (std::mem::take(&mut s.acciones.llevando), s.acciones.salto));
        soltados(app, v, (a, b, c), if control { Some(true) } else if mayus { Some(false) } else { None }, salto)
    });
    app.on_soltar(move |a, b, c, d, e| f((a, b, c, d, e)));
    al!(app, on_coger, |app, ()| {
        let v = elegidas();
        app.set_arr_texto(if v.len() == 1 { filas().elegidas().first().and_then(|&i| filas().con_entrada(i, |e| crate::visible(e.corto()))).unwrap_or_default() } else { format!("{} elementos", v.len()) }.into());
        #[cfg(windows)]
        {
            crate::diario(|| format!("coger {}", v.len()));
            ventana::calentar(&v);
        }
        con(|s| (s.acciones.llevando, s.acciones.salto, s.al_soltar) = (v, false, None));
    });
    app.on_se_abre(|fila, lugar| hacia_dentro(fila, lugar).is_some());
    let f = enlazar(app, |app, sobre| abrir_al_paso(app, sobre));
    app.on_saltar(move |a, b, c| f((a, b, c)));
    al!(app, on_sacar, |app, ()| sacar(app));
    al!(app, on_vigilar, |app, ()| vigilar(app));
}

/// El raton salio de la ventana arrastrando: que siga hacia la otra app.
#[cfg(windows)]
fn sacar(app: &App) {
    let v = con(|s| s.acciones.llevando.clone());
    crate::diario(|| format!("sacar {}", v.len()));
    if v.is_empty() { return; }
    let (d, e) = (app.as_weak(), app.as_weak());
    ventana::arrastrar_fuera(v, move || if let Some(app) = d.upgrade() {
        slint::platform::update_timers_and_animations();
        if app.window().has_active_animations() { app.window().request_redraw(); }
    }, move || if let Some(app) = e.upgrade() {
        app.window().dispatch_event(slint::platform::WindowEvent::PointerExited);
        app.invoke_no_apuntar();
        refrescar(&app, &[], false);
    });
}

#[cfg(not(windows))]
fn sacar(_: &App) {}

/// Mientras se arrastra: si otra ventana se pone delante (Alt+Tab, la barra de tareas), tambien es salir.
#[cfg(windows)]
fn vigilar(app: &App) {
    if ventana::boton_abajo() {
        if ventana::ajena() { crate::diario(|| "ajena".into()); app.invoke_salir(); sacar(app); }
    } else if app.get_suelto() {
        // Se solto donde no se pudo oir.
        app.invoke_no_apuntar();
    }
}

#[cfg(not(windows))]
fn vigilar(_: &App) {}

/// Lo que diria Windows junto al raton: si copia o mueve, y a donde.
#[cfg(windows)]
fn anunciar(app: &App, copiar: Option<bool>) -> Option<(bool, String)> {
    let a = donde_cae(app, (app.get_obj_fila(), app.get_obj_lugar(), app.get_obj_pestana()), true)?;
    let n = nombre_de(&a);
    if papelera::es(&a) { return Some((false, n)); }
    con(|s| {
        let v = &s.acciones.llevando;
        let copiar = copiar.unwrap_or_else(|| v.first().is_some_and(|r| !archivos::misma_unidad(r, &a)));
        (copiar || v.iter().any(|r| *r != a && r.parent() != Some(&a))).then_some((copiar, n))
    })
}

/// La ventana de Windows no existe hasta que arranca: entonces se le dice que acepte archivos de fuera.
#[cfg(windows)]
pub fn escuchar(app: &App) {
    let d = app.as_weak();
    // Lo que se ha pedido ver elegido, mientras siga siendo en la misma carpeta.
    let juntas: std::rc::Rc<std::cell::RefCell<(PathBuf, Vec<std::ffi::OsString>)>> = Default::default();
    crate::siempre::escuchar(move |r| {
        let (ruta, elegir) = match r {
            crate::siempre::Recado::Abre(r) => (r, vec![]),
            crate::siempre::Recado::Elige(r, suma) => {
                let (Some(p), Some(n)) = (r.parent(), r.file_name()) else { return };
                let mut j = juntas.borrow_mut();
                if !suma || j.0 != p { *j = (p.to_path_buf(), vec![]); }
                j.1.push(n.to_owned());
                j.clone()
            }
        };
        // Cuando la app termine lo que este haciendo.
        en_ventana(&d, move |app| crate::abrir_de_fuera(&app, ruta, &elegir));
    });
}

/// Las primeras veces, por si no se ha visto en el menu.
#[cfg(windows)]
pub fn ofrecer_siempre(app: &App) {
    use crate::siempre::{NUESTRA, activo, escribir, leer};
    let veces = leer(NUESTRA, "ofrecido").and_then(|t| t.parse::<u32>().ok()).unwrap_or(0);
    if veces >= 3 || activo() { return; }
    let d = app.as_weak();
    Timer::single_shot(Duration::from_millis(1500), move || if let Some(app) = d.upgrade() && app.get_brindis_boton().is_empty() {
        let _ = escribir(NUESTRA, "ofrecido", &(veces + 1).to_string());
        avisar_con(&app, "¿Abrir siempre las carpetas con esta app?", Some(Boton::Siempre));
    });
}

#[cfg(windows)]
fn siempre(app: &App) {
    use crate::siempre;
    if siempre::activo() {
        return aparte(app, "Dejándolo como estaba…".into(), siempre::quitar, |app, _| avisar(app, "Listo: las carpetas vuelven a abrirse con el de Windows"));
    }
    aparte(app, "Preparándolo…".into(), siempre::poner, |app, r| match r {
        Err(e) => avisar(app, &format!("No se pudo: {}", crate::explicar_cambio(&e))),
        Ok(otra) => {
            // Se sigue en la copia instalada, para que al anclarla quede anclada esa. Con algo a medias, mas adelante.
            let libre = con(|s| s.acciones.en_marcha.is_empty());
            if let Some(exe) = otra.filter(|_| libre) {
                let mut c = std::process::Command::new(exe);
                c.arg("--relevo");
                crate::guardar_ajustes(app);
                if con(|s| !s.recordar) { c.arg(aqui()); }
                if c.spawn().is_ok() { return crate::cerrar(app); }
            }
            avisar(app, YA_SIEMPRE);
        }
    });
}

// ---------- Versiones nuevas ----------

/// Al rato de abrir y luego cada seis horas.
#[cfg(windows)]
pub fn vigilar_versiones(app: &App) {
    let d = app.as_weak();
    let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
        // Lo que quedo de la version anterior, cuando ya se haya cerrado del todo.
        std::thread::sleep(Duration::from_secs(4));
        if let Ok(e) = std::env::current_exe() { let _ = std::fs::remove_file(e.with_extension("viejo")); }
        while crate::actualizar::base().is_some() {
            if let Some(a) = crate::actualizar::mirar() { en_ventana(&d, move |app| hay_version(&app, a)); }
            std::thread::sleep(Duration::from_secs(6 * 3600));
        }
    });
}

fn hay_version(app: &App, a: crate::actualizar::Aviso) {
    // Si ya se esta bajando una, esa va primero.
    if app.get_act() > 1 { return; }
    app.set_act_pista(a.novedades.iter().fold(format!("Versión {}", a.version), |t, n| format!("{t}  ·  {n}")).chars().take(150).collect::<String>().into());
    con(|s| s.acciones.nueva = Some(a));
    app.set_act(1);
}

fn mirar_version(app: &App) {
    #[cfg(windows)]
    aparte(app, "Buscando una versión nueva…".into(), crate::actualizar::mirar, |app, a| match a {
        Some(a) => { avisar(app, &format!("Hay una versión nueva: la {}. Dale a «Actualizar», arriba a la derecha", a.version)); hay_version(app, a); }
        None => avisar(app, &format!("No hay ninguna más nueva: tienes la {}", env!("CARGO_PKG_VERSION"))),
    });
    #[cfg(not(windows))]
    let _ = (app, hay_version as fn(&App, _));
}

#[cfg(test)]
pub fn fingir_version() {
    con(|s| s.acciones.nueva = Some(crate::actualizar::Aviso { version: "9.9.9".into(), archivo: "x".into(), tam: 1, sha256: "0".repeat(64), novedades: vec![] }));
}

/// Se pulso «Actualizar»: se baja, se comprueba, se cambia y la app vuelve a abrirse donde estaba.
pub fn actualizar(app: &App) {
    let Some(a) = con(|s| s.acciones.nueva.clone()).filter(|_| app.get_act() == 1) else { return };
    app.set_act(2);
    app.set_act_parte(0.0);
    app.invoke_callar();
    #[cfg(windows)]
    {
        let d = app.as_weak();
        std::thread::spawn(move || {
            let r = crate::actualizar::traer(&a, |p| en_ventana(&d, move |app| app.set_act_parte(p as f32 / 100.0)));
            en_ventana(&d, move |app| match r {
                Ok(nueva) => estrenar(&app, nueva),
                Err(e) => { app.set_act(1); avisar(&app, &format!("No se pudo actualizar: {e}")); }
            });
        });
    }
    #[cfg(not(windows))]
    let _ = a;
}

#[cfg(windows)]
fn estrenar(app: &App, nueva: PathBuf) {
    app.set_act(3);
    // Con una copia a medias se espera a que termine.
    if con(|s| !s.acciones.en_marcha.is_empty()) {
        let d = app.as_weak();
        return Timer::single_shot(Duration::from_millis(500), move || if let Some(app) = d.upgrade() { estrenar(&app, nueva) });
    }
    let r = std::env::current_exe().and_then(|exe| {
        crate::actualizar::cambiar(&nueva, &exe)?;
        let mut c = std::process::Command::new(&exe);
        c.arg("--actualizada");
        crate::guardar_ajustes(app);
        if con(|s| !s.recordar) { c.arg(aqui()); }
        c.spawn()
    });
    match r {
        Ok(_) => crate::cerrar(app),
        Err(e) => { app.set_act(1); avisar(app, &format!("No se pudo actualizar: {}", explicar_cambio(&e))); }
    }
}

#[cfg(windows)]
pub fn esperar_ventana(app: &App) -> Timer {
    let t = Timer::default();
    let (d, hecho) = (app.as_weak(), Cell::new(false));
    t.start(TimerMode::Repeated, Duration::from_millis(60), move || {
        if hecho.get() || !ventana::lista() { return; }
        hecho.set(true);
        let Some(app) = d.upgrade() else { return };
        zona_barra(&app);
        app.set_maximizada(app.window().is_maximized());
        let d = d.clone();
        ventana::recibir(move |v| {
            let app = d.upgrade()?;
            let e = app.window().scale_factor();
            match v {
                ventana::Visita::Entra(rutas) => con(|s| (s.acciones.llevando, s.acciones.salto) = (rutas, false)),
                ventana::Visita::Encima(x, y, copiar) => {
                    app.invoke_apuntar(x as f32 / e, y as f32 / e, false);
                    return anunciar(&app, copiar);
                }
                ventana::Visita::Fuera => app.invoke_no_apuntar(),
                ventana::Visita::Suelta { x, y, rutas, copiar } => {
                    app.invoke_apuntar(x as f32 / e, y as f32 / e, false);
                    soltados(&app, rutas, (app.get_obj_fila(), app.get_obj_lugar(), app.get_obj_pestana()), copiar, true);
                    app.invoke_no_apuntar();
                }
            }
            None
        });
    });
    t
}
