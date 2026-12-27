//! Une el visor de imagenes (visor.rs) con la ventana: abrir, pasar a la siguiente, girar...

use super::*;

struct Abierta {
    ruta: PathBuf,
    datos: Option<Rc<visor::Foto>>,
    giros: u8,
    /// Ya se pidio con todo el detalle.
    entera: bool,
}

thread_local! {
    static FOTO: RefCell<Option<Abierta>> = const { RefCell::new(None) };
}
static TURNO: AtomicU64 = AtomicU64::new(0);

/// Las posiciones de la lista que son imagenes.
fn imagenes(f: &Filas) -> Vec<usize> {
    (0..f.row_count()).filter(|&i| f.con_entrada(i, |e| !e.dir && previa::es_imagen(&carpeta::extension(&e.nombre))).unwrap_or(false)).collect()
}

fn poner(app: &App, f: visor::Foto) {
    app.set_foto_w(f.w as f32);
    app.set_foto_h(f.h as f32);
    app.set_foto_hay(true);
    FOTO.with_borrow_mut(|a| if let Some(a) = a { a.datos = Some(Rc::new(f)); });
    app.set_foto_version(app.get_foto_version().wrapping_add(1));
}

pub fn abrir(app: &App, ruta: PathBuf) {
    let turno = TURNO.fetch_add(1, Relaxed) + 1;
    let f = filas();
    let (todas, yo) = (imagenes(&f), f.buscar(&ruta));
    let cual = todas.iter().position(|i| Some(*i) == yo);
    let tam = yo.and_then(|i| f.con_entrada(i, |e| e.tam.get()));
    let nueva = !app.get_visor_abierto();
    FOTO.with_borrow_mut(|a| {
        // Hasta que este la nueva se sigue viendo la de antes.
        let datos = a.take().and_then(|a| a.datos).filter(|_| !nueva);
        *a = Some(Abierta { ruta: ruta.clone(), datos, giros: 0, entera: false });
    });
    if nueva { app.set_foto_hay(false); }
    let mut texto = cual.map_or(String::new(), |c| format!("{} de {}", c + 1, todas.len()));
    app.set_foto_nombre(nombre_de(&ruta).into());
    app.set_foto_datos(texto.as_str().into());
    app.set_foto_aviso(SharedString::new());
    app.set_foto_varias(todas.len() > 1);
    app.set_visor_abierto(true);
    app.invoke_enfocar_lista();
    let d = app.as_weak();
    // La barra de carga, solo si tarda.
    Timer::single_shot(Duration::from_millis(140), move || if let Some(app) = d.upgrade() {
        if TURNO.load(Relaxed) == turno && FOTO.with_borrow(|a| a.is_some()) && LISTA.load(Relaxed) != turno { app.set_foto_cargando(true); }
    });
    let t = app.window().size();
    let caja = (t.width.max(64), t.height.max(64));
    let d = app.as_weak();
    std::thread::spawn(move || {
        if TURNO.load(Relaxed) != turno { return; }
        let r = visor::abrir(&ruta, Some(caja));
        let gif = carpeta::extension(ruta.as_os_str()) == "gif" && r.is_ok();
        en_ventana(&d, move |app| {
            if TURNO.load(Relaxed) != turno { return; }
            LISTA.store(turno, Relaxed);
            app.set_foto_cargando(false);
            match r {
                Ok(f) => {
                    for x in [Some(format!("{} × {} px", f.w, f.h)), tam.map(tamano)].into_iter().flatten() {
                        if !texto.is_empty() { texto += " · "; }
                        texto += &x;
                    }
                    app.set_foto_datos(texto.into());
                    poner(&app, f);
                    app.invoke_foto_nueva();
                }
                Err(e) => {
                    FOTO.with_borrow_mut(|a| if let Some(a) = a { a.datos = None; });
                    app.set_foto_hay(false);
                    app.set_foto_aviso(e.into());
                }
            }
        });
        if gif { animar(&d, &ruta, turno); }
    });
}

/// El ultimo turno que ya se ve.
static LISTA: AtomicU64 = AtomicU64::new(0);

fn animar(d: &Weak<App>, ruta: &Path, turno: u64) {
    // Si la ventana va mas despacio que el GIF, se salta cuadros en vez de amontonarlos.
    let hueco: std::sync::Arc<Mutex<Option<visor::Foto>>> = Default::default();
    visor::animar(ruta, |f| {
        if TURNO.load(Relaxed) != turno { return false; }
        let habia = hueco.lock().unwrap_or_else(|e| e.into_inner()).replace(f).is_some();
        if habia { return true; }
        let hueco = hueco.clone();
        d.upgrade_in_event_loop(move |app| {
            let Some(mut f) = hueco.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
            if TURNO.load(Relaxed) != turno { return; }
            let giros = FOTO.with_borrow(|a| a.as_ref().map_or(0, |a| a.giros));
            (0..giros).for_each(|_| f.girar());
            poner(&app, f);
        }).is_ok()
    });
}

/// Al acercarse mas de lo que da la version reducida, se abre entera.
fn detalle(app: &App, z: f32) {
    let Some(ruta) = FOTO.with_borrow_mut(|a| {
        let a = a.as_mut()?;
        let f = a.datos.as_ref()?;
        if a.entera || !f.falta_detalle(z) { return None; }
        a.entera = true;
        Some(a.ruta.clone())
    }) else { return };
    let (turno, d) = (TURNO.load(Relaxed), app.as_weak());
    std::thread::spawn(move || if let Ok(mut f) = visor::abrir(&ruta, None) {
        en_ventana(&d, move |app| {
            if TURNO.load(Relaxed) != turno { return; }
            let giros = FOTO.with_borrow(|a| a.as_ref().map_or(0, |a| a.giros));
            (0..giros).for_each(|_| f.girar());
            poner(&app, f);
        });
    });
}

fn otra(app: &App, d: i32) {
    let Some(ruta) = FOTO.with_borrow(|a| a.as_ref().map(|a| a.ruta.clone())) else { return };
    let f = filas();
    let v = imagenes(&f);
    let Some(i) = f.buscar(&ruta).and_then(|yo| v.iter().position(|&i| i == yo)) else { return };
    if v.len() < 2 { return; }
    let i = (i as i32 + d).rem_euclid(v.len() as i32) as usize;
    if let Some(r) = f.ruta(v[i]) {
        elegir_ruta(app, &r);
        abrir(app, r);
    }
}

fn girar(app: &App) {
    FOTO.with_borrow_mut(|a| {
        let Some(a) = a else { return };
        let Some(f) = &mut a.datos else { return };
        if let Some(f) = Rc::get_mut(f) {
            f.girar();
            a.giros = (a.giros + 1) % 4;
            app.set_foto_w(f.w as f32);
            app.set_foto_h(f.h as f32);
        }
    });
    app.set_foto_version(app.get_foto_version().wrapping_add(1));
    app.invoke_foto_nueva();
}

pub fn cerrar(app: &App) {
    let turno = TURNO.fetch_add(1, Relaxed) + 1;
    if app.get_completa() { app.invoke_alternar_completa(); }
    app.set_visor_abierto(false);
    app.set_foto_cargando(false);
    if let Some(r) = FOTO.with_borrow(|a| a.as_ref().map(|a| a.ruta.clone())) { elegir_ruta(app, &r); }
    app.invoke_enfocar_lista();
    // Cuando ya no se ve, se suelta la memoria.
    let d = app.as_weak();
    Timer::single_shot(Duration::from_millis(220), move || if TURNO.load(Relaxed) == turno {
        FOTO.set(None);
        if let Some(app) = d.upgrade() { app.set_foto_hay(false); }
    });
}

pub fn borrar(app: &App) {
    let Some(ruta) = FOTO.with_borrow(|a| a.as_ref().map(|a| a.ruta.clone())) else { return };
    let f = filas();
    let varias = imagenes(&f).len() > 1;
    elegir_ruta(app, &ruta);
    if varias { otra(app, 1); } else { cerrar(app); }
    acciones::borrar(app, vec![ruta], false);
}

pub fn conectar(app: &App) {
    app.on_pintar_foto(|cx, cy, z, w, h, _| {
        let f = FOTO.with_borrow(|a| a.as_ref().and_then(|a| a.datos.clone()));
        f.map_or_else(Image::default, |f| Image::from_rgb8(f.pintar(cx, cy, z, w.clamp(1, 8192) as u32, h.clamp(1, 8192) as u32, [11, 12, 16])))
    });
    al!(app, on_foto_cerrar, |app, ()| cerrar(app));
    app.on_foto_otra(enlazar(app, otra));
    al!(app, on_foto_girar, |app, ()| girar(app));
    al!(app, on_foto_borrar, |app, ()| borrar(app));
    al!(app, on_foto_fuera, |app, ()| if let Some(r) = FOTO.with_borrow(|a| a.as_ref().map(|a| a.ruta.clone())) { acciones::abrir_fuera(app, r) });
    app.on_foto_detalle(enlazar(app, detalle));
    let f = enlazar(app, |app, (x, y): (f32, f32)| if let Some(r) = FOTO.with_borrow(|a| a.as_ref().map(|a| a.ruta.clone())) { acciones::menu_foto(app, r, x, y) });
    app.on_foto_menu(move |x, y| f((x, y)));
}
