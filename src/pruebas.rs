//! Pruebas: rutas, imagenes y la ventana entera manejada con teclas y clics.
//! Escriben solo en una carpeta temporal propia.

use super::*;
use i_slint_backend_testing as banco;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{LogicalPosition, LogicalSize};
use std::cell::Cell;

struct Temporal(PathBuf);

impl Temporal {
    fn new(n: &str) -> Self {
        let r = std::env::temp_dir().join(format!("explorador-prueba-{n}-{}", std::process::id()));
        std::fs::create_dir_all(&r).unwrap();
        Self(std::fs::canonicalize(r).unwrap())
    }
    fn archivo(&self, n: &str, b: impl AsRef<[u8]>) {
        let r = self.0.join(n);
        std::fs::create_dir_all(r.parent().unwrap()).unwrap();
        std::fs::write(r, b).unwrap();
    }
}

impl Drop for Temporal {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn tamanos_legibles() {
    for (b, t) in [(0, "0 B"), (1023, "1023 B"), (1024, "1,0 KB"), (1536, "1,5 KB"), (50 << 20, "50 MB"), ((1 << 20) - 1, "1,0 MB"), (10 << 10, "10 KB"), ((10 << 10) - 1, "10 KB"), (u64::MAX, "16 EB")] {
        assert_eq!(tamano(b), t);
    }
}

#[test]
fn rutas_escritas_a_mano() {
    let t = Temporal::new("rutas");
    t.archivo("%HOME%/x", "");
    t.archivo("sub/x", "");
    let r = |s: &str| ruta_escrita(s, &t.0);
    assert_eq!(r(" \"/tmp/a b\" "), Some("/tmp/a b".into()));
    assert_eq!(r("  "), None);
    assert_eq!(r("\"\""), None);
    assert_eq!(r("~"), Some(sistema::inicio()));
    assert_eq!(r("~/a/"), Some(sistema::inicio().join("a")));
    assert_eq!(r("~a"), Some(t.0.join("~a")));
    assert_eq!(r("sub"), Some(t.0.join("sub")));
    assert_eq!(r("./sub/../sub/"), Some(t.0.join("sub")));
    assert_eq!(r(".."), Some(t.0.parent().unwrap().into()));
    assert_eq!(r("/../../.."), Some("/".into()));
    // Una carpeta que se llama asi de verdad gana a la variable.
    assert_eq!(r("%HOME%"), Some(t.0.join("%HOME%")));
    assert_eq!(r("%HOME%/otra"), Some(PathBuf::from(std::env::var("HOME").unwrap()).join("otra")));
}

#[test]
fn variables_en_la_ruta() {
    let v = |n: &str| (n == "A").then(|| "valor".to_string());
    for (t, r) in [("%A%", "valor"), ("x%A%y%A%", "xvaloryvalor"), ("100%", "100%"), ("%%", "%%"), ("%B%A%", "%Bvalor"), ("%", "%"), ("ñ%A%ñ", "ñvalorñ")] {
        assert_eq!(variables(t, v), r, "{t}");
    }
}

#[test]
fn migas_y_lugares() {
    assert_eq!(migas(Path::new("/a/b")), [Path::new("/"), Path::new("/a"), Path::new("/a/b")]);
    assert_eq!(migas(Path::new("/1/2/3/4/5/6/7/8/9/10/11/12")).len(), 10);
    let s = [PathBuf::from("/home/yo"), "/home/yo/Descargas".into(), "/".into(), PathBuf::new()];
    let l = |r: &str| lugar_de(s.iter().map(|p| p.as_path()), Path::new(r));
    assert_eq!((l("/home/yo/Descargas/x"), l("/home/yo"), l("/home/yo2"), l("relativa")), (Some(1), Some(0), Some(2), None));
    assert_eq!(hijo_hacia(Path::new("/a"), Path::new("/a/b/c")), Some("b".into()));
    assert_eq!(hijo_hacia(Path::new("/a"), Path::new("/z")), None);
}

#[test]
fn nombres_tramposos() {
    assert_eq!(visible(OsStr::new("foto\u{202E}gpj.exe\n")), "foto\u{FFFD}gpj.exe\u{FFFD}");
}

#[test]
fn fotos_de_varios_tipos() {
    let t = Temporal::new("fotos");
    let color = |n: &str, b: &[u8], caja| {
        t.archivo(n, b);
        let p = previa::preparar(&t.0.join(n), caja, || true).unwrap();
        let (px, w, h) = p.imagen.unwrap_or_else(|| panic!("{n}: {}", p.datos));
        assert!(w <= caja.0 && h <= caja.1);
        let punto = |x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; [px[i], px[i + 1], px[i + 2]] };
        (p.datos, w, h, punto(w / 10, h / 10), punto(w - 1 - w / 10, h - 1 - h / 10))
    };
    let rojo = |c: [u8; 3]| c[0] > 170 && c[2] < 90;
    let azul = |c: [u8; 3]| c[2] > 170 && c[0] < 90;
    // Tomada con el telefono de lado: se ve derecha y con las medidas al derecho.
    let (d, w, h, a, b) = color("girada.jpg", include_bytes!("../pruebas/girada.jpg"), (300, 300));
    assert!(d.contains("600 × 1200 px"), "{d}");
    assert!((w, h) == (150, 300) && rojo(a) && azul(b), "{w}x{h} {a:?} {b:?}");
    let (_, w, h, a, b) = color("progresiva.jpg", include_bytes!("../pruebas/progresiva.jpg"), (300, 300));
    assert!((w, h) == (120, 60) && rojo(a) && azul(b));
    let (_, _, _, a, b) = color("imprenta.jpg", include_bytes!("../pruebas/imprenta.jpg"), (300, 300));
    assert!(rojo(a) && azul(b), "{a:?} {b:?}");
    let (_, _, _, a, b) = color("gris.jpg", include_bytes!("../pruebas/gris.jpg"), (300, 300));
    assert!(a[0] > 200 && b[0] < 40);
    // Una textura de 16 x 16 se amplia sin emborronar.
    let mut png = std::io::Cursor::new(vec![]);
    image::RgbImage::from_fn(16, 16, |x, _| image::Rgb(if x < 8 { [220, 0, 0] } else { [0, 0, 220] })).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let (_, w, h, a, b) = color("textura.png", png.get_ref(), (273, 300));
    assert!((w, h) == (256, 256) && rojo(a) && azul(b));
    // Con la extension equivocada tambien se reconoce.
    color("en-realidad-png.jpg", png.get_ref(), (273, 300));
}

// ---------- La ventana ----------

async fn dormir(ms: u64) {
    let listo = Rc::new(Cell::new(false));
    std::future::poll_fn(|cx| {
        if listo.get() { return std::task::Poll::Ready(()); }
        let (l, w) = (listo.clone(), cx.waker().clone());
        Timer::single_shot(Duration::from_millis(ms), move || { l.set(true); w.wake(); });
        std::task::Poll::Pending
    }).await;
}

async fn hasta(que: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(8), "no llego: {que}");
        dormir(4).await;
    }
}

/// Espera a que termine de leer la carpeta.
async fn quieta(app: &App) {
    dormir(12).await;
    hasta("carpeta leida", || !app.get_cargando()).await;
}

fn teclas(app: &App, con: &[Key], t: impl Into<SharedString>) {
    let t = t.into();
    let w = app.window();
    for &m in con { w.dispatch_event(WindowEvent::KeyPressed { text: m.into() }); }
    w.dispatch_event(WindowEvent::KeyPressed { text: t.clone() });
    w.dispatch_event(WindowEvent::KeyReleased { text: t });
    for &m in con { w.dispatch_event(WindowEvent::KeyReleased { text: m.into() }); }
}

fn clic(app: &App, x: f32, y: f32, boton: PointerEventButton) {
    let position = LogicalPosition::new(x, y);
    let w = app.window();
    w.dispatch_event(WindowEvent::PointerMoved { position });
    w.dispatch_event(WindowEvent::PointerPressed { position, button: boton });
    w.dispatch_event(WindowEvent::PointerReleased { position, button: boton });
}

fn nombres(app: &App) -> Vec<String> {
    app.get_filas().iter().map(|f| f.nombre.into()).collect()
}

fn elegida(app: &App) -> String {
    app.get_filas().row_data(app.get_elegido() as usize).map_or(String::new(), |f| f.nombre.into())
}

fn ruta(app: &App) -> PathBuf {
    app.get_ruta().as_str().into()
}

fn escribir_ruta(app: &App, t: &str) {
    teclas(app, &[Key::Control], "l");
    assert!(app.get_editando());
    for c in t.chars() { teclas(app, &[], c); }
    teclas(app, &[], Key::Return);
    assert!(!app.get_editando());
}

async fn paseo(app: &App, t: &Temporal) {
    quieta(app).await;
    let inicio = ["Alfa", "Beta", "a1.txt", "a2.txt", "a10.txt", "foto.png", "rota.png"];
    assert_eq!(nombres(app), inicio);
    assert_eq!(app.get_estado(), "7 elementos · 1 sin mostrar");

    // Flechas, principio, final y paginas; nunca se sale de la lista.
    teclas(app, &[], Key::UpArrow);
    assert_eq!(app.get_elegido(), 0);
    teclas(app, &[], Key::DownArrow);
    assert_eq!(elegida(app), "Beta");
    teclas(app, &[], Key::End);
    teclas(app, &[], Key::DownArrow);
    teclas(app, &[], Key::PageDown);
    assert_eq!(elegida(app), "rota.png");
    teclas(app, &[], Key::Home);
    teclas(app, &[], Key::PageUp);
    assert_eq!(elegida(app), "Alfa");

    // Escribir filtra, en el orden en que se escribe. Enter abre el primero.
    for c in "bet".chars() { teclas(app, &[], c); }
    assert_eq!((app.get_filtro().as_str(), nombres(app)), ("bet", vec!["Beta".to_string()]));
    teclas(app, &[], Key::Return);
    quieta(app).await;
    assert_eq!((ruta(app), app.get_filtro().as_str(), app.get_aviso().as_str()), (t.0.join("Beta"), "", "Esta carpeta está vacía"));
    // Volver deja elegida la carpeta de la que se sale.
    teclas(app, &[Key::Alt], Key::LeftArrow);
    quieta(app).await;
    assert_eq!((ruta(app), elegida(app)), (t.0.clone(), "Beta".into()));
    teclas(app, &[Key::Alt], Key::RightArrow);
    quieta(app).await;
    app.invoke_enfocar_lista();
    teclas(app, &[], Key::Backspace);
    quieta(app).await;
    assert_eq!((ruta(app), elegida(app)), (t.0.clone(), "Beta".into()));
    // El segundo Alt+derecha no tiene adonde ir.
    assert!(!app.get_puede_adelante());

    // Sin resultados, y Esc lo limpia. AltGr (Control + Alt) tambien escribe.
    teclas(app, &[Key::Control, Key::Alt], "#");
    assert_eq!((app.get_filtro().as_str(), app.get_aviso().as_str()), ("#", "Nada coincide con «#»"));
    teclas(app, &[], Key::Escape);
    assert_eq!((app.get_filtro().as_str(), app.get_filas().row_count(), app.get_aviso().as_str()), ("", 7, ""));

    // Atajos con bloqueo de mayusculas.
    teclas(app, &[Key::Control], "H");
    assert_eq!(nombres(app).len(), 8);
    teclas(app, &[Key::Control], "h");
    assert_eq!(nombres(app).len(), 7);

    // Ordenar mantiene lo elegido; repetir da la vuelta. Las carpetas siguen arriba.
    app.invoke_poner_elegido(3);
    app.invoke_elegir(3, false, false);
    app.invoke_ordenar(0);
    assert_eq!(nombres(app), ["Beta", "Alfa", "rota.png", "foto.png", "a10.txt", "a2.txt", "a1.txt"]);
    assert_eq!(elegida(app), "a2.txt");
    app.invoke_ordenar(3);
    assert_eq!(nombres(app)[2], "a10.txt");
    app.invoke_ordenar(0);
    assert_eq!((nombres(app), elegida(app).as_str()), (inicio.map(String::from).to_vec(), "a2.txt"));

    // La barra: relativa, archivo, inexistente y cancelar.
    escribir_ruta(app, "Alfa/dentro/");
    dormir(20).await;
    quieta(app).await;
    assert_eq!((ruta(app), elegida(app)), (t.0.join("Alfa/dentro"), String::new()));
    escribir_ruta(app, "../../a10.txt");
    dormir(20).await;
    quieta(app).await;
    assert_eq!((ruta(app), elegida(app).as_str()), (t.0.clone(), "a10.txt"));
    escribir_ruta(app, "no existe");
    dormir(20).await;
    quieta(app).await;
    assert!(app.get_hay_error() && app.get_filas().row_count() == 0 && app.get_aviso() == "No pude abrir esta carpeta");
    app.invoke_ordenar(1);
    assert!(app.get_hay_error(), "el error sigue al ordenar");
    app.invoke_ordenar(0);
    teclas(app, &[Key::Alt], Key::LeftArrow);
    quieta(app).await;
    assert!(!app.get_hay_error() && ruta(app) == t.0);
    teclas(app, &[Key::Control], "l");
    teclas(app, &[], "z");
    teclas(app, &[], Key::Escape);
    assert!(!app.get_editando() && ruta(app) == t.0);

    // El menu del clic derecho no cierra la barra a medio escribir.
    teclas(app, &[Key::Control], "l");
    clic(app, 300.0, 65.0, PointerEventButton::Right);
    dormir(30).await;
    assert!(app.get_editando());
    teclas(app, &[], Key::Escape);
    teclas(app, &[], Key::Escape);
    dormir(30).await;
    teclas(app, &[Key::Control], "f");
    dormir(30).await;
    assert!(!app.get_editando());
    teclas(app, &[], Key::Escape);

    // Migas.
    let n = app.get_migas().row_count();
    app.invoke_ir_miga(n as i32 - 2);
    quieta(app).await;
    assert_eq!((ruta(app).as_path(), elegida(app)), (t.0.parent().unwrap(), nombre_de(&t.0)));
    teclas(app, &[Key::Alt], Key::LeftArrow);
    quieta(app).await;

    // Mientras carga otra carpeta, lo que se ve sigue siendo de la anterior.
    app.invoke_poner_elegido(0);
    app.invoke_abrir(0);
    assert_eq!(entrada(1).unwrap().ruta, t.0.join("Beta"));
    app.invoke_abrir(1);
    quieta(app).await;
    assert_eq!(ruta(app), t.0.join("Beta"));
    teclas(app, &[Key::Alt], Key::UpArrow);
    quieta(app).await;

    // Pestanas: cada una recuerda filtro y seleccion.
    app.invoke_poner_elegido(4);
    app.invoke_elegir(4, false, false);
    teclas(app, &[Key::Control], "t");
    quieta(app).await;
    assert_eq!((app.get_pestanas().row_count(), app.get_pestana(), app.get_elegido()), (2, 1, -1));
    for c in "foto".chars() { teclas(app, &[], c); }
    teclas(app, &[Key::Control], Key::Tab);
    quieta(app).await;
    assert_eq!((app.get_pestana(), app.get_filtro().as_str(), elegida(app).as_str()), (0, "", "a10.txt"));
    teclas(app, &[Key::Control, Key::Shift], Key::Backtab);
    quieta(app).await;
    assert_eq!((app.get_pestana(), app.get_filtro().as_str(), nombres(app).len()), (1, "foto", 1));
    // Cerrar otra no molesta a la que se ve.
    app.invoke_cerrar_pestana(0);
    assert_eq!((app.get_pestanas().row_count(), app.get_pestana(), app.get_filtro().as_str()), (1, 0, "foto"));
    for _ in 0..MAX_PESTANAS + 3 { app.invoke_nueva_pestana(); }
    quieta(app).await;
    assert_eq!(app.get_pestanas().row_count(), MAX_PESTANAS);
    assert!(app.get_brindis().contains("24"));
    while app.get_pestanas().row_count() > 1 { app.invoke_cerrar_pestana(app.get_pestana()); }
    quieta(app).await;
    app.set_filtro("".into());
    app.invoke_filtrar("".into());

    // Vista previa.
    let ver = async |n: &str| {
        let i = nombres(app).iter().position(|x| x == n).unwrap() as i32;
        app.invoke_poner_elegido(i);
        app.invoke_elegir(i, false, false);
        hasta(n, || app.get_v_nombre() == n).await;
    };
    ver("foto.png").await;
    assert!(app.get_v_hay_imagen() && app.get_v_datos().contains("1000 × 500 px"));
    assert_eq!(app.get_v_imagen().size().width as i32, app.get_v_caja_w());
    ver("rota.png").await;
    assert!(!app.get_v_hay_imagen() && app.get_v_datos().contains("dañada"));
    ver("Alfa").await;
    assert!(app.get_v_datos().contains("3 elementos"));
    ver("a1.txt").await;
    assert_eq!(app.get_v_texto(), "hola");
    teclas(app, &[], Key::F3);
    hasta("panel cerrado", || app.get_v_nombre().is_empty()).await;
    teclas(app, &[], Key::F3);
    hasta("panel abierto", || app.get_v_nombre() == "a1.txt").await;

    // Cambios hechos desde fuera: aparece lo nuevo y sigue elegido lo mismo.
    t.archivo("a0.txt", "nuevo");
    hasta("archivo nuevo", || app.get_filas().row_count() == 8).await;
    assert_eq!(elegida(app), "a1.txt");
    std::fs::remove_file(t.0.join("a1.txt")).unwrap();
    hasta("archivo borrado", || app.get_filas().row_count() == 7).await;
    assert_eq!(app.get_elegido(), -1);

    // Clic en una fila, clic en el vacio y botones laterales del raton.
    clic(app, 400.0, 88.0 + 36.0 + 16.0, PointerEventButton::Left);
    assert_eq!(app.get_elegido(), 0);
    clic(app, 400.0, 88.0 + 36.0 + 32.0 * 8.0, PointerEventButton::Left);
    assert_eq!(app.get_elegido(), -1);
    app.invoke_abrir(0);
    quieta(app).await;
    clic(app, 400.0, 500.0, PointerEventButton::Back);
    quieta(app).await;
    assert_eq!(ruta(app), t.0);
    clic(app, 100.0, 110.0, PointerEventButton::Forward);
    quieta(app).await;
    assert_eq!(ruta(app), t.0.join("Alfa"));
    clic(app, 100.0, 600.0, PointerEventButton::Left);
    escribir_ruta(app, t.0.to_str().unwrap());
    dormir(20).await;
    quieta(app).await;

    // Recargar no mueve la lista de sitio.
    escribir_ruta(app, "Alfa/muchos");
    dormir(20).await;
    quieta(app).await;
    assert_eq!(app.get_filas().row_count(), 300);
    teclas(app, &[], Key::End);
    let (p, e) = (app.get_posicion(), elegida(app));
    assert!(p < -5000.0 && e == "n299");
    teclas(app, &[], Key::F5);
    quieta(app).await;
    assert_eq!((app.get_posicion(), elegida(app)), (p, e));
    // Con menos filas que antes, no queda en blanco.
    app.set_filtro("n29".into());
    app.invoke_filtrar("n29".into());
    assert_eq!((app.get_filas().row_count(), app.get_posicion()), (11, 0.0));
}

// ---------- Elegir y cambiar archivos ----------

fn boton(app: &App, x: f32, y: f32, baja: bool, b: PointerEventButton) {
    let position = LogicalPosition::new(x, y);
    app.window().dispatch_event(if baja { WindowEvent::PointerPressed { position, button: b } } else { WindowEvent::PointerReleased { position, button: b } });
}
fn raton(app: &App, x: f32, y: f32) {
    app.window().dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
}
/// Centro de una fila en la lista.
fn fila_y(i: usize) -> f32 {
    88.0 + 36.0 + 16.0 + 32.0 * i as f32
}
fn marcadas(app: &App) -> Vec<String> {
    app.get_filas().iter().filter(|f| f.elegida).map(|f| f.nombre.into()).collect()
}
fn fila(app: &App, n: &str) -> usize {
    nombres(app).iter().position(|x| x == n).unwrap_or_else(|| panic!("no esta {n} en {:?}", nombres(app)))
}
fn escribe(app: &App, t: &str) {
    for c in t.chars() { teclas(app, &[], c); }
}
async fn a(app: &App, r: &Path) {
    escribir_ruta(app, r.to_str().unwrap());
    dormir(20).await;
    hasta("ir", || ruta(app) == r && !app.get_cargando()).await;
    app.invoke_enfocar_lista();
}
async fn tranquila(app: &App) {
    dormir(8).await;
    hasta("trabajo hecho", || con(|s| s.acciones.libre()) && !app.get_cargando() && !app.get_buscando()).await;
}

/// Con algo agarrado, quedarse encima de una pestana, una carpeta o un sitio lo abre.
async fn al_paso(app: &App, t: &Temporal) {
    let d = t.0.join("Paso");
    for n in ["A/uno.txt", "A/dos.txt", "B/Dentro/ya.txt", "B/b.txt"] { t.archivo(&format!("Paso/{n}"), n); }
    let hay = |r: &str| d.join(r).exists();
    a(app, &d.join("A")).await;
    let (yo, otra) = (app.get_pestana(), app.get_pestana() + 1);
    let en_pestana = |i: i32| (12.0 + 210.0 * i as f32 + 80.0, 25.0);
    app.invoke_poner_elegido(-1);
    nueva_pestana(app, Some(d.join("B")), true);
    let agarra = |n: &str| {
        let y = fila_y(fila(app, n));
        raton(app, 500.0, y);
        boton(app, 500.0, y, true, PointerEventButton::Left);
        raton(app, 505.0, y + 9.0);
        assert!(app.get_arrastrando() && app.get_arr_texto() == n);
    };
    let suelta = |x: f32, y: f32| boton(app, x, y, false, PointerEventButton::Left);

    // De paso no se abre nada; esperando, si, y se sigue llevando lo mismo.
    agarra("uno.txt");
    let p = en_pestana(otra);
    raton(app, p.0, p.1);
    assert_eq!(app.get_obj_pestana(), otra);
    dormir(40).await;
    raton(app, 700.0, 62.0);
    dormir(40).await;
    assert!(app.get_pestana() == yo && app.get_obj_pestana() == -1);
    raton(app, p.0, p.1);
    hasta("abrir la pestaña", || app.get_pestana() == otra && ruta(app) == d.join("B") && !app.get_cargando()).await;
    assert!(app.get_arrastrando() && app.get_suelto() && app.get_arr_texto() == "uno.txt");
    // Y de ahi a una carpeta de dentro.
    let y = fila_y(fila(app, "Dentro"));
    raton(app, 520.0, y);
    assert_eq!(app.get_obj_fila(), fila(app, "Dentro") as i32);
    hasta("abrir la carpeta", || ruta(app) == d.join("B/Dentro") && !app.get_cargando()).await;
    assert!(app.get_arrastrando() && app.get_obj_fila() == -1, "lo que quede debajo no cuenta hasta mover el raton");
    suelta(520.0, y);
    assert!(!app.get_arrastrando() && !app.get_suelto());
    tranquila(app).await;
    assert!(hay("B/Dentro/uno.txt") && !hay("A/uno.txt"));
    assert_eq!(marcadas(app), ["uno.txt"]);
    // El raton queda como si nada.
    clic(app, 500.0, fila_y(fila(app, "ya.txt")), PointerEventButton::Left);
    assert_eq!(marcadas(app), ["ya.txt"]);
    teclas(app, &[Key::Control], "z");
    tranquila(app).await;
    assert!(!hay("B/Dentro/uno.txt") && hay("A/uno.txt"));

    // Escape lo deja; y volver a la pestana de la que salio y soltarlo ahi no es nada.
    app.invoke_cambiar_pestana(yo);
    quieta(app).await;
    agarra("dos.txt");
    raton(app, p.0, p.1);
    teclas(app, &[], Key::Escape);
    assert!(!app.get_arrastrando());
    suelta(p.0, p.1);
    tranquila(app).await;
    assert!(hay("A/dos.txt") && app.get_pestana() == yo);
    agarra("dos.txt");
    raton(app, p.0, p.1);
    hasta("abrir otra vez", || app.get_pestana() == otra && !app.get_cargando()).await;
    let q = en_pestana(yo);
    raton(app, q.0, q.1);
    hasta("volver", || app.get_pestana() == yo && !app.get_cargando()).await;
    raton(app, 500.0, 500.0);
    suelta(500.0, 500.0);
    tranquila(app).await;
    assert!(hay("A/dos.txt") && std::fs::read_dir(d.join("A")).unwrap().count() == 2);

    // Un sitio de la izquierda. Suelto en la barra no va a ninguna parte.
    agarra("dos.txt");
    let i = con(|s| s.sitios.iter().position(|l| l.ruta == sistema::inicio())).unwrap();
    let y = con(|s| s.m_lugares.row_data(i).unwrap().y) + 88.0 + 17.0;
    raton(app, 80.0, y);
    assert_eq!(app.get_obj_lugar(), i as i32);
    hasta("abrir el sitio", || ruta(app) == sistema::inicio() && !app.get_cargando()).await;
    raton(app, 700.0, 62.0);
    suelta(700.0, 62.0);
    tranquila(app).await;
    assert!(hay("A/dos.txt") && !app.get_arrastrando());
    // Lo mismo con lo que trae otra app.
    app.invoke_apuntar(p.0, p.1, false);
    hasta("abrir para otra app", || app.get_pestana() == otra && !app.get_cargando()).await;
    app.invoke_no_apuntar();
    app.invoke_cerrar_pestana(otra);
    quieta(app).await;
}

async fn clics_rapidos(app: &App, t: &Temporal) {
    app.set_filtro("".into());
    app.invoke_filtrar("".into());
    a(app, &t.0.join("Alfa/muchos")).await;
    teclas(app, &[], Key::Home);
    // Se nota al apretar, sin esperar a que se suelte, aunque el raton ya vaya hacia otra fila.
    for i in 0..60 {
        let k = i * 7 % 16;
        raton(app, 500.0, fila_y(k));
        boton(app, 500.0, fila_y(k), true, PointerEventButton::Left);
        assert_eq!((app.get_elegido(), marcadas(app).len()), (k as i32, 1), "clic {i}");
        raton(app, 500.0, fila_y((k + 1) % 16));
        boton(app, 500.0, fila_y((k + 1) % 16), false, PointerEventButton::Left);
        assert_eq!(marcadas(app), [nombres(app)[k].clone()]);
    }
    assert_eq!(ruta(app), t.0.join("Alfa/muchos"), "en filas distintas no abre nada");
    // Doble clic: abre al apretar por segunda vez.
    a(app, &t.0).await;
    let p = fila_y(fila(app, "Alfa"));
    clic(app, 500.0, p, PointerEventButton::Left);
    raton(app, 500.0, p);
    boton(app, 500.0, p, true, PointerEventButton::Left);
    assert_eq!(ruta(app), t.0.join("Alfa"));
    boton(app, 500.0, p, false, PointerEventButton::Left);
    quieta(app).await;
    // Pestanas: tambien al apretar.
    teclas(app, &[Key::Control], "t");
    quieta(app).await;
    // El boton de anadir se aparta deslizandose: hasta que para, esta donde ira la pestana.
    dormir(300).await;
    for i in [0, 1, 0, 1, 0] {
        raton(app, 60.0 + i as f32 * 210.0, 25.0);
        boton(app, 60.0 + i as f32 * 210.0, 25.0, true, PointerEventButton::Left);
        assert_eq!(app.get_pestana(), i);
        boton(app, 60.0 + i as f32 * 210.0, 25.0, false, PointerEventButton::Left);
    }
    assert_eq!(app.get_pestanas().row_count(), 2);
    // Y se cambian de orden arrastrando.
    quieta(app).await;
    escribir_ruta(app, t.0.join("Beta").to_str().unwrap());
    dormir(20).await;
    quieta(app).await;
    raton(app, 60.0, 25.0);
    boton(app, 60.0, 25.0, true, PointerEventButton::Left);
    raton(app, 100.0, 25.0);
    raton(app, 300.0, 25.0);
    boton(app, 300.0, 25.0, false, PointerEventButton::Left);
    assert_eq!((app.get_pestana(), app.get_pestanas().row_data(1).unwrap().as_str(), ruta(app)), (1, "Beta", t.0.join("Beta")));
    app.invoke_cerrar_pestana(1);
    quieta(app).await;
    // Lugares de la izquierda.
    raton(app, 100.0, 105.0);
    boton(app, 100.0, 105.0, true, PointerEventButton::Left);
    assert_eq!(ruta(app), sistema::inicio());
    boton(app, 100.0, 105.0, false, PointerEventButton::Left);
    quieta(app).await;
}

async fn cambios(app: &App, t: &Temporal) {
    let d = t.0.join("Taller");
    for n in ["uno.txt", "dos.txt", "tres.tar.gz", "foto 1.png", "Caja/dentro.txt", "Otra/x.txt"] { t.archivo(&format!("Taller/{n}"), n); }
    let hay = |r: &str| d.join(r).exists();
    let lee = |r: &str| std::fs::read_to_string(d.join(r)).unwrap();
    a(app, &d).await;
    assert_eq!(nombres(app), ["Caja", "Otra", "dos.txt", "foto 1.png", "tres.tar.gz", "uno.txt"]);

    // Varias: Control, Mayusculas, todas, y con las flechas.
    let ev = |t: Key, baja: bool| app.window().dispatch_event(if baja { WindowEvent::KeyPressed { text: t.into() } } else { WindowEvent::KeyReleased { text: t.into() } });
    clic(app, 500.0, fila_y(2), PointerEventButton::Left);
    ev(Key::Control, true);
    clic(app, 500.0, fila_y(4), PointerEventButton::Left);
    clic(app, 500.0, fila_y(5), PointerEventButton::Left);
    clic(app, 500.0, fila_y(4), PointerEventButton::Left);
    ev(Key::Control, false);
    assert_eq!(marcadas(app), ["dos.txt", "uno.txt"]);
    assert_eq!((app.get_cuantas(), app.get_seleccion().as_str()), (2, "2 elegidos · 14 B"));
    clic(app, 500.0, fila_y(1), PointerEventButton::Left);
    ev(Key::Shift, true);
    clic(app, 500.0, fila_y(3), PointerEventButton::Left);
    assert_eq!(marcadas(app), ["Otra", "dos.txt", "foto 1.png"]);
    clic(app, 500.0, fila_y(0), PointerEventButton::Left);
    ev(Key::Shift, false);
    assert_eq!(marcadas(app), ["Caja", "Otra"]);
    teclas(app, &[Key::Control], "a");
    assert_eq!(app.get_cuantas(), 6);
    // Apretar una de varias no las suelta hasta levantar el boton: puede ser para arrastrarlas.
    raton(app, 500.0, fila_y(3));
    boton(app, 500.0, fila_y(3), true, PointerEventButton::Left);
    assert_eq!(app.get_cuantas(), 6);
    boton(app, 500.0, fila_y(3), false, PointerEventButton::Left);
    assert_eq!(marcadas(app), ["foto 1.png"]);
    teclas(app, &[Key::Shift], Key::DownArrow);
    teclas(app, &[Key::Shift], Key::DownArrow);
    assert_eq!(marcadas(app), ["foto 1.png", "tres.tar.gz", "uno.txt"]);
    teclas(app, &[], Key::UpArrow);
    assert_eq!(marcadas(app), ["tres.tar.gz"]);
    // Con un marco desde el hueco de abajo.
    raton(app, 700.0, 500.0);
    boton(app, 700.0, 500.0, true, PointerEventButton::Left);
    assert_eq!(app.get_cuantas(), 0);
    raton(app, 600.0, 400.0);
    raton(app, 300.0, fila_y(4));
    assert_eq!(marcadas(app), ["tres.tar.gz", "uno.txt"]);
    raton(app, 300.0, 480.0);
    assert_eq!(app.get_cuantas(), 0);
    raton(app, 300.0, fila_y(5));
    boton(app, 300.0, fila_y(5), false, PointerEventButton::Left);
    assert_eq!(marcadas(app), ["uno.txt"]);

    // Copiar y pegar en otra carpeta, y deshacer.
    teclas(app, &[Key::Control], "c");
    a(app, &d.join("Caja")).await;
    teclas(app, &[Key::Control], "v");
    tranquila(app).await;
    assert!(hay("uno.txt") && lee("Caja/uno.txt") == "uno.txt");
    assert_eq!((marcadas(app), app.get_brindis().as_str()), (vec!["uno.txt".into()], "«uno.txt» copiado"));
    teclas(app, &[Key::Control], "z");
    tranquila(app).await;
    assert!(hay("uno.txt") && !hay("Caja/uno.txt"));
    // Otra vez al lado del original: hace una copia, y otra.
    a(app, &d).await;
    for _ in 0..2 {
        teclas(app, &[Key::Control], "v");
        tranquila(app).await;
    }
    assert!(hay("uno - copia.txt") && hay("uno - copia (2).txt") && lee("uno - copia.txt") == "uno.txt");
    // Pegar donde ya hay uno igual no pisa nada.
    std::fs::write(d.join("Otra/uno.txt"), "distinto").unwrap();
    a(app, &d.join("Otra")).await;
    teclas(app, &[Key::Control], "v");
    tranquila(app).await;
    assert_eq!((lee("Otra/uno.txt").as_str(), lee("Otra/uno (2).txt").as_str()), ("distinto", "uno.txt"));

    // Cortar: se ve mas claro, y se mueve al pegar.
    a(app, &d).await;
    clic(app, 500.0, fila_y(fila(app, "dos.txt")), PointerEventButton::Left);
    teclas(app, &[Key::Control], "x");
    assert!(app.get_filas().iter().all(|f| f.cortada == (f.nombre == "dos.txt")) && marcadas(app) == ["dos.txt"]);
    a(app, &d.join("Caja")).await;
    teclas(app, &[Key::Control], "v");
    tranquila(app).await;
    assert!(!hay("dos.txt") && lee("Caja/dos.txt") == "dos.txt" && !sistema::hay_copiado());
    teclas(app, &[Key::Control], "z");
    tranquila(app).await;
    assert!(hay("dos.txt") && !hay("Caja/dos.txt"));

    // Renombrar: queda elegido el nombre sin la extension.
    a(app, &d).await;
    clic(app, 500.0, fila_y(fila(app, "dos.txt")), PointerEventButton::Left);
    teclas(app, &[], Key::F2);
    assert!(app.get_renombrando());
    escribe(app, "dós 2");
    teclas(app, &[], Key::Return);
    tranquila(app).await;
    assert!(!app.get_renombrando() && !hay("dos.txt") && lee("dós 2.txt") == "dos.txt");
    assert_eq!(marcadas(app), ["dós 2.txt"]);
    // Esc lo deja como estaba. Un nombre usado o imposible, tambien.
    for (n, aviso) in [("no", ""), ("uno.txt", "ya hay algo"), ("a:b", "no puede llevar"), ("CON", "se reserva")] {
        app.set_brindis("".into());
        teclas(app, &[], Key::F2);
        teclas(app, &[Key::Control], "a");
        escribe(app, n);
        teclas(app, &[], if aviso.is_empty() { Key::Escape } else { Key::Return });
        tranquila(app).await;
        assert!(hay("dós 2.txt") && lee("uno.txt") == "uno.txt" && app.get_brindis().contains(aviso), "{n}: {}", app.get_brindis());
    }
    // Varias a la vez, y deshacerlo.
    clic(app, 500.0, fila_y(fila(app, "tres.tar.gz")), PointerEventButton::Left);
    teclas(app, &[Key::Shift], Key::DownArrow);
    assert_eq!(marcadas(app), ["tres.tar.gz", "uno - copia (2).txt"]);
    teclas(app, &[], Key::F2);
    escribe(app, "serie");
    teclas(app, &[], Key::Return);
    tranquila(app).await;
    assert!(hay("serie.tar (1).gz") || hay("serie (1).gz"), "{:?}", nombres(app));
    assert!(hay("serie (2).txt") || hay("serie.tar (2).txt"), "{:?}", nombres(app));
    teclas(app, &[Key::Control], "z");
    tranquila(app).await;
    assert!(hay("tres.tar.gz") && hay("uno - copia (2).txt"));

    // Carpeta nueva: se le pone nombre en el momento.
    teclas(app, &[Key::Control, Key::Shift], "N");
    hasta("poner nombre", || app.get_renombrando()).await;
    assert!(hay("Nueva carpeta"));
    escribe(app, "Ideas");
    teclas(app, &[], Key::Return);
    tranquila(app).await;
    assert!(d.join("Ideas").is_dir() && !hay("Nueva carpeta") && marcadas(app) == ["Ideas"]);

    // Arrastrar a una carpeta de la lista: se mueve. Con Control, se copia. Sobre si misma, nada.
    let arrastra = |de: usize, x: f32, y: f32| {
        raton(app, 500.0, fila_y(de));
        boton(app, 500.0, fila_y(de), true, PointerEventButton::Left);
        raton(app, 505.0, fila_y(de) + 6.0);
        raton(app, (500.0 + x) / 2.0, (fila_y(de) + y) / 2.0);
        assert!(app.get_arrastrando());
        raton(app, x, y);
        boton(app, x, y, false, PointerEventButton::Left);
        assert!(!app.get_arrastrando() && app.get_obj_fila() == -1);
    };
    arrastra(fila(app, "uno - copia.txt"), 500.0, fila_y(fila(app, "Caja")));
    tranquila(app).await;
    assert!(!hay("uno - copia.txt") && lee("Caja/uno - copia.txt") == "uno.txt");
    ev(Key::Control, true);
    // Con Control no se cambia lo elegido hasta aqui: se elige antes.
    ev(Key::Control, false);
    arrastra(fila(app, "Caja"), 500.0, fila_y(fila(app, "Caja")) + 3.0);
    tranquila(app).await;
    assert!(d.join("Caja").is_dir());
    arrastra(fila(app, "Ideas"), 500.0, fila_y(fila(app, "Otra")));
    tranquila(app).await;
    assert!(hay("Otra/Ideas") && !hay("Ideas"));
    // A otra pestana.
    app.invoke_poner_elegido(-1);
    nueva_pestana(app, Some(d.join("Caja")), true);
    arrastra(fila(app, "uno.txt"), 300.0, 25.0);
    tranquila(app).await;
    assert!(hay("Caja/uno.txt") && !hay("uno.txt"));
    app.invoke_cerrar_pestana(1);
    teclas(app, &[Key::Control], "z");
    tranquila(app).await;
    assert!(hay("uno.txt") && !hay("Caja/uno.txt"));

    // Eliminar y deshacer seguidos, sin esperar: vuelve lo eliminado y no se toca lo de antes.
    let todo = nombres(app);
    clic(app, 500.0, fila_y(fila(app, "uno.txt")), PointerEventButton::Left);
    teclas(app, &[], Key::Delete);
    teclas(app, &[Key::Control], "z");
    tranquila(app).await;
    assert_eq!(nombres(app), todo);
    teclas(app, &[Key::Control], "y");
    teclas(app, &[Key::Control], "z");
    teclas(app, &[Key::Control], "y");
    tranquila(app).await;
    assert!(!hay("uno.txt"));
    teclas(app, &[Key::Control], "z");
    tranquila(app).await;
    assert_eq!(nombres(app), todo);

    // Eliminar va a la papelera; con Mayusculas pregunta antes.
    clic(app, 500.0, fila_y(fila(app, "uno - copia (2).txt")), PointerEventButton::Left);
    teclas(app, &[], Key::Delete);
    tranquila(app).await;
    assert!(!hay("uno - copia (2).txt") && papelera::listar(|| true).iter().any(|e| e.corto() == "uno - copia (2).txt"));
    assert_eq!(marcadas(app), ["uno.txt"], "queda en el siguiente");
    teclas(app, &[Key::Shift], Key::Delete);
    assert!(app.get_preguntando() && app.get_pregunta().contains("uno.txt"));
    teclas(app, &[], Key::Escape);
    dormir(20).await;
    assert!(!app.get_preguntando() && hay("uno.txt"));
    let en_papelera = || std::fs::read_dir(archivos::papelera()).unwrap().count();
    let habia = en_papelera();
    teclas(app, &[Key::Shift], Key::Delete);
    teclas(app, &[], Key::Return);
    tranquila(app).await;
    assert!(!hay("uno.txt") && en_papelera() == habia);

    // El menu: con el raton y con el teclado.
    clic(app, 500.0, fila_y(fila(app, "foto 1.png")), PointerEventButton::Right);
    assert!(app.get_menu_abierto() && marcadas(app) == ["foto 1.png"]);
    let i = app.get_opciones().iter().position(|o| o.texto == "Duplicar").unwrap();
    for _ in 0..=i { teclas(app, &[], Key::DownArrow); }
    teclas(app, &[], Key::Return);
    assert!(!app.get_menu_abierto());
    tranquila(app).await;
    assert!(hay("foto 1 - copia.png"));
    clic(app, 500.0, 600.0, PointerEventButton::Right);
    let o: Vec<String> = app.get_opciones().iter().map(|o| o.texto.into()).collect();
    assert!(app.get_menu_abierto() && o[0] == "Nueva carpeta" && marcadas(app).is_empty(), "{o:?}");
    // Fuera del menu, lo cierra; y ese clic no hace nada mas.
    clic(app, 300.0, fila_y(0), PointerEventButton::Left);
    assert!(!app.get_menu_abierto() && marcadas(app).is_empty(), "{} {:?}", app.get_menu_abierto(), marcadas(app));
}

async fn buscar_y_medir(app: &App, t: &Temporal) {
    t.archivo("Pesos/chico/a", vec![0u8; 1000]);
    t.archivo("Pesos/grande/b/c/d", vec![0u8; 300_000]);
    t.archivo("Pesos/medio.bin", vec![0u8; 50_000]);
    t.archivo("Pesos/.oculta/e", vec![0u8; 100_000]);
    t.archivo("Pesos/chico/hondo/Canción perdida.mp3", "x");
    let d = t.0.join("Pesos");
    a(app, &d).await;
    app.invoke_alternar_pesos();
    hasta("medido", || con(|s| s.midiendo.is_none())).await;
    assert_eq!(nombres(app), ["grande", ".oculta", "medio.bin", "chico"]);
    let f: Vec<Fila> = app.get_filas().iter().collect();
    assert_eq!((f[0].tam.as_str(), f[3].tam.as_str(), f[0].peso), ("293 KB", "1001 B", 1.0));
    assert!((f[2].peso - 1.0 / 6.0).abs() < 0.01 && app.get_estado().contains("440 KB en total"), "{}", app.get_estado());
    // Dentro sigue midiendo, y al volver ya lo sabe.
    app.invoke_abrir(0);
    quieta(app).await;
    hasta("medido dentro", || con(|s| s.midiendo.is_none())).await;
    assert_eq!(app.get_filas().row_data(0).unwrap().tam, "293 KB");
    app.invoke_atras();
    quieta(app).await;
    assert_eq!((nombres(app)[0].as_str(), con(|s| s.midiendo)), ("grande", None));
    app.invoke_alternar_pesos();
    assert_eq!(nombres(app), ["chico", "grande", "medio.bin"]);
    assert_eq!(app.get_filas().row_data(0).unwrap().tam, "");

    // En la carpeta no esta; en las subcarpetas si.
    escribe(app, "cancion");
    assert_eq!((app.get_filas().row_count(), app.get_aviso_boton().as_str()), (0, "Buscar en las subcarpetas"));
    app.invoke_boton_aviso();
    hasta("encontrado", || app.get_filas().row_count() == 1 && !app.get_buscando()).await;
    let f = app.get_filas().row_data(0).unwrap();
    assert_eq!((f.nombre.as_str(), f.carpeta.as_str(), app.get_estado().as_str()), ("Canción perdida.mp3", "chico/hondo", "1 encontrado"));
    // Lo encontrado se puede cambiar de nombre desde aqui.
    app.invoke_poner_elegido(0);
    app.invoke_elegir(0, false, false);
    app.invoke_enfocar_lista();
    teclas(app, &[], Key::F2);
    escribe(app, "cancion hallada");
    teclas(app, &[], Key::Return);
    tranquila(app).await;
    assert!(d.join("chico/hondo/cancion hallada.mp3").exists());
    assert_eq!((nombres(app), marcadas(app)), (vec!["cancion hallada.mp3".to_string()], vec!["cancion hallada.mp3".to_string()]));
    // Y Esc vuelve a la carpeta.
    teclas(app, &[], Key::Escape);
    quieta(app).await;
    assert_eq!(nombres(app), ["chico", "grande", "medio.bin"]);
    app.invoke_alternar_hondo();
}

async fn fotos_en_grande(app: &App, t: &Temporal) {
    let d = t.0.join("Fotos");
    for (i, (w, h)) in [(3000, 2000), (400, 900), (16, 16)].into_iter().enumerate() {
        let mut png = std::io::Cursor::new(vec![]);
        image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 255 / w) as u8, (y * 255 / h) as u8, 90])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        t.archivo(&format!("Fotos/f{i}.png"), png.get_ref());
    }
    t.archivo("Fotos/f3.png", "no es una foto");
    t.archivo("Fotos/leeme.txt", "hola");
    a(app, &d).await;
    // Cuadricula: salen las miniaturas, y la rota se queda con su icono.
    teclas(app, &[Key::Control], "2");
    assert!(app.get_cuadricula() && app.get_cols() > 2);
    hasta("miniaturas", || app.get_filas().iter().filter(|f| f.hay_mini).count() == 3).await;
    assert!(minis::cuantas().1 < 200_000);
    let antes = app.get_mini_px();
    teclas(app, &[Key::Control], "+");
    dormir(20).await;
    assert!(app.get_mini_px() > antes);
    hasta("mas grandes", || app.get_filas().row_data(0).unwrap().mini.size().width as i32 == app.get_mini_px()).await;
    // Las flechas van por filas y columnas.
    let c = app.get_cols();
    teclas(app, &[], Key::Home);
    teclas(app, &[], Key::RightArrow);
    assert_eq!(app.get_elegido(), 1);
    teclas(app, &[], Key::DownArrow);
    assert_eq!(app.get_elegido(), (1 + c).min(4));
    teclas(app, &[], Key::Home);

    // Espacio la abre en grande, entera; la rueda acerca hacia el raton.
    teclas(app, &[], " ");
    assert!(app.get_visor_abierto());
    hasta("foto abierta", || app.get_foto_hay() && !app.get_foto_cargando()).await;
    assert_eq!((app.get_foto_w(), app.get_foto_h(), app.get_foto_varias()), (3000.0, 2000.0, true));
    assert!(app.get_foto_datos().starts_with("1 de 4 · 3000 × 2000 px"), "{}", app.get_foto_datos());
    dormir(40).await;
    let entera = app.get_visor_zoom();
    assert!((entera - 596.0 / 2000.0).abs() < 0.01, "{entera}");
    // El punto bajo el raton no se mueve de sitio.
    let punto = |x: f32, y: f32| (app.get_visor_cx() + (x - 580.0) / app.get_visor_zoom(), app.get_visor_cy() + (y - 360.0) / app.get_visor_zoom());
    raton(app, 700.0, 300.0);
    let rueda = || app.window().dispatch_event(WindowEvent::PointerScrolled { position: LogicalPosition::new(700.0, 300.0), delta_x: 0.0, delta_y: 120.0 });
    // Mientras es mas estrecha que la ventana va centrada: se mide desde que la llena.
    for _ in 0..2 { rueda(); }
    dormir(330).await;
    let p = punto(700.0, 300.0);
    for _ in 0..3 {
        rueda();
        dormir(30).await;
    }
    dormir(330).await;
    let q = punto(700.0, 300.0);
    assert!(app.get_visor_zoom() > entera * 3.0 && (p.0 - q.0).abs() < 2.0 && (p.1 - q.1).abs() < 2.0, "{} {p:?} {q:?}", app.get_visor_zoom());
    // Arrastrar mueve la imagen con el raton.
    boton(app, 700.0, 300.0, true, PointerEventButton::Left);
    raton(app, 650.0, 280.0);
    let r = punto(650.0, 280.0);
    boton(app, 650.0, 280.0, false, PointerEventButton::Left);
    assert!((r.0 - q.0).abs() < 2.0 && (r.1 - q.1).abs() < 2.0, "{q:?} {r:?}");
    teclas(app, &[], "1");
    hasta("tamano real", || app.get_visor_zoom() == 1.0).await;
    teclas(app, &[], "0");
    hasta("entera otra vez", || (app.get_visor_zoom() - entera).abs() < 0.0001).await;
    teclas(app, &[], "r");
    assert_eq!((app.get_foto_w(), app.get_foto_h()), (2000.0, 3000.0));
    // La siguiente, la rota (avisa) y la vuelta completa.
    teclas(app, &[], Key::RightArrow);
    hasta("segunda", || app.get_foto_h() == 900.0).await;
    teclas(app, &[], Key::LeftArrow);
    teclas(app, &[], Key::LeftArrow);
    hasta("rota", || app.get_foto_aviso().contains("dañada")).await;
    assert!(!app.get_foto_hay());
    teclas(app, &[], Key::RightArrow);
    hasta("primera", || app.get_foto_w() == 3000.0 && app.get_foto_aviso().is_empty()).await;
    teclas(app, &[], Key::Escape);
    assert!(!app.get_visor_abierto() && marcadas(app) == ["f0.png"]);
    hasta("suelta la memoria", || !app.get_foto_hay()).await;
    teclas(app, &[Key::Control], "1");
    assert!(!app.get_cuadricula() && minis::cuantas() == (0, 0));
}

fn mirando(app: &App) -> bool {
    app.get_buscando() || con(|s| !s.acciones.libre())
}

async fn extras(app: &App, t: &Temporal) {
    use acciones::{Sobre, hacer};
    let d = t.0.join("Extras");
    let mb = |s: u8| (0..1_500_000).map(|i| (i / 777) as u8 ^ s).collect::<Vec<u8>>();
    t.archivo("Extras/a/b/pelicula.mkv", [mb(1), mb(2)].concat());
    t.archivo("Extras/mod.jar", mb(3));
    t.archivo("Extras/a/copia de mod.jar", mb(3));
    t.archivo("Extras/c/otra copia.jar", mb(3));
    t.archivo("Extras/c/foto.raw", mb(4));
    t.archivo("Extras/c/foto (2).raw", mb(4));
    t.archivo("Extras/nota.txt", "hola");
    std::fs::File::options().write(true).open(d.join("mod.jar")).unwrap().set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000)).unwrap();
    std::fs::File::options().write(true).open(d.join("c/foto.raw")).unwrap().set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000)).unwrap();
    a(app, &d).await;

    // Lo mas grande de todo lo de dentro.
    hacer(app, 35, Sobre::Carpeta);
    hasta("lo mas grande", || !app.get_buscando()).await;
    assert_eq!((app.get_mirada().as_str(), app.get_filas().row_count(), nombres(app)[0].as_str(), nombres(app)[6].as_str()), ("Archivos más grandes en «Extras»", 7, "pelicula.mkv", "nota.txt"));
    let f = app.get_filas().row_data(0).unwrap();
    assert_eq!((f.carpeta.as_str(), f.peso, f.tam.as_str()), ("a/b", 1.0, "2,9 MB"));
    assert!(app.get_estado().starts_with("7 archivos, de mayor a menor · 10 MB"), "{}", app.get_estado());
    // Se puede filtrar sin perder la lista; un Esc quita el filtro y otro vuelve.
    app.invoke_enfocar_lista();
    escribe(app, "foto");
    assert_eq!((app.get_filas().row_count(), app.get_mirada().is_empty()), (2, false));
    teclas(app, &[], Key::Escape);
    assert_eq!((app.get_filas().row_count(), app.get_mirada().is_empty()), (7, false));
    teclas(app, &[], Key::Escape);
    assert_eq!((nombres(app).join(","), app.get_mirada().is_empty()), ("a,c,mod.jar,nota.txt".into(), true));

    // Repetidos: por grupos, y se queda el mas antiguo.
    hacer(app, 36, Sobre::Carpeta);
    hasta("repetidos", || !app.get_buscando()).await;
    assert_eq!(nombres(app), ["mod.jar", "otra copia.jar", "copia de mod.jar", "foto.raw", "foto (2).raw"]);
    assert_eq!(app.get_filas().iter().map(|f| f.banda).collect::<Vec<_>>(), [true, true, true, false, false]);
    assert_eq!(app.get_estado(), "2 archivos con copias · sobran 4,3 MB");
    app.invoke_elegir_copias();
    assert_eq!(marcadas(app), ["otra copia.jar", "copia de mod.jar", "foto (2).raw"]);
    // Cambiar el nombre de una no la saca de la lista.
    app.invoke_poner_elegido(4);
    app.invoke_elegir(4, false, false);
    app.invoke_enfocar_lista();
    teclas(app, &[], Key::F2);
    escribe(app, "foto igual");
    teclas(app, &[], Key::Return);
    tranquila(app).await;
    hasta("nombre nuevo en la lista", || nombres(app).contains(&"foto igual.raw".to_string())).await;
    assert_eq!((app.get_filas().row_count(), marcadas(app)), (5, vec!["foto igual.raw".to_string()]));
    teclas(app, &[Key::Control], "z");
    hasta("nombre de antes en la lista", || nombres(app).contains(&"foto (2).raw".to_string())).await;
    tranquila(app).await;
    // Al borrar las copias, los que se quedan solos ya no salen.
    app.invoke_elegir_copias();
    app.invoke_enfocar_lista();
    teclas(app, &[], Key::Delete);
    hasta("sin repetidos", || app.get_filas().row_count() == 0 && !mirando(app)).await;
    assert_eq!(app.get_aviso(), "No hay archivos repetidos");
    assert!(d.join("mod.jar").exists() && d.join("c/foto.raw").exists() && !d.join("c/foto (2).raw").exists() && !d.join("c/otra copia.jar").exists());
    // Atras sale de la lista antes que de la carpeta.
    app.invoke_atras();
    assert_eq!((ruta(app), app.get_mirada().as_str(), nombres(app).join(",")), (d.clone(), "", "a,c,mod.jar,nota.txt".into()));

    // Comprimir dos cosas, mirar dentro, extraer y deshacer.
    app.invoke_pulsar(0, false, false, false);
    app.invoke_pulsar(3, false, true, false);
    hacer(app, 33, Sobre::Eleccion);
    hasta("comprimido", || d.join("Extras.zip").exists() && !mirando(app)).await;
    tranquila(app).await;
    assert_eq!(marcadas(app), ["Extras.zip"]);
    hasta("se ve lo de dentro", || app.get_v_texto().contains("a/  (1)") && app.get_v_texto().contains("nota.txt  4 B") && app.get_v_datos().contains("2 archivos dentro")).await;
    hacer(app, 34, Sobre::Eleccion);
    hasta("extraido", || d.join("Extras/a/b/pelicula.mkv").exists() && !mirando(app)).await;
    tranquila(app).await;
    assert_eq!((std::fs::read(d.join("Extras/nota.txt")).unwrap().as_slice(), marcadas(app)), (b"hola".as_slice(), vec!["Extras".to_string()]));
    teclas(app, &[Key::Control], "z");
    hasta("lo extraido fuera", || !d.join("Extras").exists() && !mirando(app)).await;
    tranquila(app).await;
    // Un ZIP que no lo es: lo dice y no deja nada.
    t.archivo("Extras/falso.zip", "no soy un zip");
    app.invoke_recargar();
    tranquila(app).await;
    app.invoke_pulsar(fila(app, "falso.zip") as i32, false, false, false);
    hacer(app, 34, Sobre::Eleccion);
    hasta("aviso", || app.get_brindis().starts_with("No se pudo extraer")).await;
    assert!(!d.join("falso").exists());
    // Parar a medias no deja restos.
    let mut z = Azar(9);
    t.archivo("Extras/ruido.bin", (0..5_000_000).flat_map(|_| (z.n(usize::MAX) as u64).to_le_bytes()).collect::<Vec<u8>>());
    app.invoke_recargar();
    tranquila(app).await;
    app.invoke_pulsar(fila(app, "ruido.bin") as i32, false, false, false);
    hacer(app, 33, Sobre::Eleccion);
    hasta("se puede parar", || app.get_ocupada_cancelable()).await;
    assert!(app.get_ocupada().starts_with("Comprimiendo «ruido.bin»…"));
    app.invoke_cancelar();
    hasta("parado", || !mirando(app)).await;
    assert_eq!((app.get_brindis().as_str(), app.get_ocupada_cancelable()), ("Cancelado", false));
    assert!(std::fs::read_dir(&d).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains("ruido.zip")));

    // Desde un lugar de la izquierda: va alli y lo hace.
    let casa = app.get_pestanas().row_count();
    hacer(app, 35, Sobre::Lugar(d.join("c")));
    hasta("alli", || !app.get_mirada().is_empty() && !app.get_buscando()).await;
    assert_eq!((ruta(app), nombres(app)), (d.join("c"), vec!["foto.raw".to_string()]));
    // Verlo en cuadricula sale de la lista especial.
    teclas(app, &[Key::Control], "2");
    assert_eq!((app.get_cuadricula(), app.get_mirada().as_str()), (true, ""));
    teclas(app, &[Key::Control], "1");
    // Una pestana cerrada vuelve.
    app.invoke_nueva_pestana();
    quieta(app).await;
    a(app, &d.join("a/b")).await;
    teclas(app, &[Key::Control], "w");
    quieta(app).await;
    assert_eq!((app.get_pestanas().row_count(), ruta(app)), (casa, d.join("c")));
    teclas(app, &[Key::Control, Key::Shift], "T");
    quieta(app).await;
    assert_eq!((app.get_pestanas().row_count(), ruta(app)), (casa + 1, d.join("a/b")));
    // Y se recuerdan para la proxima vez.
    con(|s| s.recordar = true);
    guardar_ajustes(app);
    con(|s| {
        assert_eq!((s.ajustes.pestanas.len(), &s.ajustes.pestanas[s.ajustes.activa]), (casa + 1, &d.join("a/b")));
        s.recordar = false;
    });
    teclas(app, &[Key::Control], "w");
    quieta(app).await;

    // Ayuda, y el nombre de los botones al pasar por encima.
    teclas(app, &[], Key::F1);
    assert!(app.get_ayuda_abierta());
    teclas(app, &[], Key::DownArrow);
    teclas(app, &[], "a");
    assert!(app.get_ayuda_abierta() && app.get_filtro().is_empty());
    teclas(app, &[], Key::Escape);
    assert!(!app.get_ayuda_abierta());
    dormir(150).await;
    raton(app, 100.0, 62.0);
    hasta("pista", || app.global::<Pista>().get_texto().starts_with("Subir una carpeta")).await;
    raton(app, 66.0, 62.0);
    hasta("otra pista", || !app.global::<Pista>().get_texto().starts_with("Subir")).await;
    raton(app, 500.0, 400.0);
    hasta("sin pista", || app.global::<Pista>().get_texto().is_empty()).await;
}

struct Azar(u64);
impl Azar {
    fn n(&mut self, tope: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % tope.max(1) as u64) as usize
    }
}

/// Agarra en un punto, lo lleva a otro y suelta.
fn arrastra(app: &App, de: (f32, f32), a: (f32, f32)) {
    raton(app, de.0, de.1);
    boton(app, de.0, de.1, true, PointerEventButton::Left);
    raton(app, (de.0 + a.0) / 2.0, (de.1 + a.1) / 2.0);
    raton(app, a.0, a.1);
    boton(app, a.0, a.1, false, PointerEventButton::Left);
}

fn refrescar_y_avisar(app: &App, n: &str) {
    cargar(app, Llegada { foco: Some(n.into()), elegidas: vec![n.into()], igual: true, rebuscar: true, ..Default::default() });
    cargar(app, Llegada { igual: true, ..Default::default() });
}

/// Elige del menu abierto, que se cierra. La opcion tiene que estar y poderse usar.
fn elige(app: &App, id: i32) {
    assert!(app.get_opciones().iter().any(|o| o.id == id && o.activa), "no esta {id}");
    teclas(app, &[], Key::Escape);
    assert!(!app.get_menu_abierto());
    app.invoke_del_menu(id);
}

/// Los tamanos que se cambian arrastrando bordes, y el boton de recargar.
async fn medidas(app: &App, t: &Temporal) {
    a(app, &t.0).await;
    app.window().set_size(LogicalSize::new(1160.0, 720.0));
    while app.get_pestanas().row_count() > 1 { app.invoke_cerrar_pestana(app.get_pestana()); }
    if app.get_ver_vista() { teclas(app, &[], Key::F3); }
    app.invoke_anchos_normales();
    dormir(300).await;

    // La barra de la izquierda: crece, tiene un maximo, se esconde y vuelve.
    let borde = |app: &App| (12.0 + app.get_l_elegido() - 1.5, 400.0);
    assert_eq!((app.get_l_elegido(), app.get_ver_lateral()), (204.0, true));
    arrastra(app, borde(app), (274.5, 420.0));
    assert_eq!(app.get_l_elegido(), 264.0);
    arrastra(app, borde(app), (1100.0, 420.0));
    assert_eq!(app.get_l_elegido(), 420.0);
    arrastra(app, borde(app), (30.0, 420.0));
    assert!(!app.get_ver_lateral());
    teclas(app, &[Key::Control], "b");
    assert!(app.get_ver_lateral());
    dormir(320).await;
    let b = borde(app);
    clic(app, b.0, b.1, PointerEventButton::Left);
    clic(app, b.0, b.1, PointerEventButton::Left);
    assert_eq!((app.get_l_elegido(), app.get_elegido()), (204.0, -1));

    // Columnas: lo que gana una lo pierde la de al lado, y el nombre nunca desaparece.
    dormir(600).await;
    let ancho = |c: usize| [app.get_c_fecha(), app.get_c_tipo(), app.get_c_tam(), app.get_c_creada()][c];
    let derecha = 1160.0 - 12.0 - 24.0;
    let en = |c: usize| (derecha - if c == 2 { ancho(2) } else if c == 1 { ancho(2) + 11.0 + ancho(1) } else { ancho(2) + ancho(1) + ancho(0) + 22.0 } - 5.5, 105.0);
    assert_eq!((ancho(0), ancho(1), ancho(2)), (122.0, 72.0, 78.0));
    let p = en(2);
    arrastra(app, p, (p.0 - 12.0, p.1));
    assert_eq!((ancho(0), ancho(1), ancho(2)), (122.0, 60.0, 90.0));
    let p = en(1);
    arrastra(app, p, (p.0 + 1000.0, p.1));
    assert_eq!((ancho(0), ancho(1), ancho(2)), (138.0, 44.0, 90.0));
    let p = en(0);
    arrastra(app, p, (p.0 - 60.0, p.1));
    assert_eq!((ancho(0), ancho(1), ancho(2)), (198.0, 44.0, 90.0));
    let p = en(0);
    arrastra(app, p, (0.0, p.1));
    // El icono y los margenes son 72, y las separaciones 33.
    let nombre = 1160.0 - 24.0 - 204.0 - 72.0 - 33.0 - ancho(0) - ancho(1) - ancho(2);
    assert_eq!(nombre, 128.0);
    assert_eq!(app.get_orden(), 0, "arrastrar el borde no ordena");
    dormir(600).await;
    let p = en(1);
    clic(app, p.0, p.1, PointerEventButton::Left);
    clic(app, p.0, p.1, PointerEventButton::Left);
    assert_eq!((ancho(0), ancho(1), ancho(2)), (122.0, 72.0, 78.0));
    // Quitar y poner columnas.
    clic(app, 700.0, 105.0, PointerEventButton::Right);
    assert!(app.get_menu_abierto());
    elige(app, 63);
    app.invoke_menu_columnas(700.0, 105.0);
    elige(app, 61);
    assert_eq!((app.get_con_fecha(), app.get_con_tipo(), app.get_con_tam(), app.get_con_creada()), (true, false, true, true));
    assert!(!app.get_filas().row_data(0).unwrap().creada.is_empty());
    for c in [61, 63] { app.invoke_menu_columnas(700.0, 105.0); elige(app, c); }

    // Pestanas.
    for _ in 0..2 { teclas(app, &[Key::Control], "t"); quieta(app).await; }
    arrastra(app, (12.0 + 210.0 - 2.0, 25.0), (12.0 + 150.0 - 2.0, 25.0));
    assert_eq!((app.get_p_elegido(), app.get_pestana()), (150.0, 2));
    // Desde la tercera, el raton va al paso de las tres.
    arrastra(app, (12.0 + 450.0 - 2.0, 25.0), (12.0 + 540.0 - 2.0, 25.0));
    assert_eq!(app.get_p_elegido(), 180.0);
    arrastra(app, (12.0 + 180.0 - 2.0, 25.0), (0.0, 25.0));
    assert_eq!(app.get_p_elegido(), 90.0);
    dormir(600).await;
    for _ in 0..2 { clic(app, 12.0 + 90.0 - 2.0, 25.0, PointerEventButton::Left); }
    assert_eq!(app.get_p_elegido(), 210.0);
    // Su menu: cerrar las demas.
    clic(app, 300.0, 25.0, PointerEventButton::Right);
    assert!(app.get_menu_abierto());
    elige(app, 57);
    assert_eq!(app.get_pestanas().row_count(), 1);
    quieta(app).await;
    app.invoke_menu_pestana(0, 100.0, 40.0);
    elige(app, 59);
    quieta(app).await;
    assert_eq!(app.get_pestanas().row_count(), 2);
    app.invoke_cambiar_pestana(0);
    app.invoke_menu_pestana(0, 100.0, 40.0);
    elige(app, 58);
    assert_eq!(app.get_pestanas().row_count(), 1);
    quieta(app).await;

    // La vista previa.
    teclas(app, &[], Key::F3);
    app.invoke_enfocar_lista();
    teclas(app, &[], Key::Home);
    hasta("vista previa", || !app.get_v_nombre().is_empty()).await;
    dormir(300).await;
    let v = (1160.0_f32 * 0.26).clamp(210.0, 400.0);
    arrastra(app, (1160.0 - 12.0 - v - 5.0, 400.0), (1160.0 - 12.0 - 350.0 - 5.0, 400.0));
    assert!((app.get_v_elegido() - 350.0).abs() < 1.0, "{}", app.get_v_elegido());
    arrastra(app, (1160.0 - 12.0 - 350.0 - 5.0, 400.0), (1150.0, 400.0));
    assert_eq!(app.get_v_elegido(), 180.0);
    dormir(600).await;
    for _ in 0..2 { clic(app, 1160.0 - 12.0 - 180.0 - 5.0, 400.0, PointerEventButton::Left); }
    assert_eq!(app.get_v_elegido(), 0.0);

    // Todo se guarda.
    arrastra(app, borde(app), (240.5, 420.0));
    guardar_ajustes(app);
    con(|s| assert_eq!((s.ajustes.anchos, s.ajustes.lateral), ([230, 0, 210, 122, 72, 78, 122], true)));
    app.set_l_elegido(204.0);

    // El boton de recargar, con el raton y con F5.
    let veces = Rc::new(Cell::new(0));
    clic(app, 134.0, 62.0, PointerEventButton::Left);
    veces.set(veces.get() + app.get_cargando() as i32);
    quieta(app).await;
    teclas(app, &[], Key::F5);
    veces.set(veces.get() + app.get_cargando() as i32);
    quieta(app).await;
    assert_eq!((veces.get(), ruta(app)), (2, t.0.clone()));
}

/// Deshacer y rehacer, menus de carpetas, filtros, grupos y demas.
async fn novedades(app: &App, t: &Temporal) {
    use acciones::{Para, Sobre, hacer};
    let d = t.0.join("Nuevo");
    for n in ["uno.txt", "dos.txt", "tres.jpg", "Caja/x.txt", "Otra/y.txt", "Otra/z/w.txt"] { t.archivo(&format!("Nuevo/{n}"), n); }
    t.archivo("Nuevo/cuatro.md", "aquí dentro pone Ñandú, y ya");
    t.archivo("Nuevo/gordo.bin", vec![1u8; 3 << 20]);
    let hay = |r: &str| d.join(r).exists();
    let pon = |v: &[&str]| {
        for n in v { fila(app, n); }
        filas().marcar(nombres(app).iter().map(|n| v.contains(&n.as_str())).collect());
        app.invoke_poner_elegido(fila(app, v[v.len() - 1]) as i32);
        eleccion_cambiada(app);
        assert_eq!(marcadas(app), v);
        app.invoke_enfocar_lista();
    };
    a(app, &d).await;
    let todo = ["Caja", "Otra", "cuatro.md", "dos.txt", "gordo.bin", "tres.jpg", "uno.txt"];
    assert_eq!(nombres(app), todo);

    // Borrar, deshacer, rehacer y deshacer otra vez.
    pon(&["dos.txt", "uno.txt"]);
    app.invoke_enfocar_lista();
    teclas(app, &[], Key::Delete);
    tranquila(app).await;
    assert!(!hay("uno.txt") && !hay("dos.txt"));
    teclas(app, &[Key::Control], "z");
    tranquila(app).await;
    assert!(hay("uno.txt") && hay("dos.txt"), "{}", app.get_brindis());
    assert_eq!((marcadas(app), std::fs::read_to_string(d.join("uno.txt")).unwrap().as_str()), (vec!["dos.txt".into(), "uno.txt".into()], "uno.txt"));
    teclas(app, &[Key::Control], "y");
    tranquila(app).await;
    assert!(!hay("uno.txt") && !hay("dos.txt") && app.get_brindis() == "Rehecho");
    teclas(app, &[Key::Control], "z");
    tranquila(app).await;
    assert!(hay("uno.txt") && hay("dos.txt"));

    // Un nombre: va, vuelve y vuelve a ir.
    pon(&["uno.txt"]);
    teclas(app, &[], Key::F2);
    escribe(app, "un");
    teclas(app, &[], Key::Return);
    tranquila(app).await;
    teclas(app, &[Key::Control], "z");
    tranquila(app).await;
    assert!(hay("uno.txt") && !hay("un.txt"));
    teclas(app, &[Key::Control, Key::Shift], "Z");
    tranquila(app).await;
    assert!(!hay("uno.txt") && hay("un.txt"), "{}", app.get_brindis());
    teclas(app, &[Key::Control], "z");
    tranquila(app).await;
    // Hacer algo nuevo borra lo que habia para rehacer.
    hacer(app, 9, Sobre::Eleccion);
    tranquila(app).await;
    teclas(app, &[Key::Control], "y");
    assert_eq!(app.get_brindis(), "No hay nada que rehacer");
    teclas(app, &[Key::Control], "z");
    tranquila(app).await;
    assert_eq!(nombres(app), todo);

    // Varios nombres con comodines, y sin pisar nada si queda uno imposible.
    pon(&["dos.txt", "uno.txt"]);
    teclas(app, &[], Key::F2);
    teclas(app, &[Key::Control], "a");
    escribe(app, "??-*");
    teclas(app, &[], Key::Return);
    tranquila(app).await;
    assert!(hay("01-dos.txt") && hay("02-uno.txt"), "{:?}", nombres(app));
    pon(&["01-dos.txt", "02-uno.txt"]);
    teclas(app, &[], Key::F2);
    teclas(app, &[Key::Control], "a");
    escribe(app, "0>n");
    teclas(app, &[], Key::Return);
    tranquila(app).await;
    assert!(hay("n1-dos.txt") && hay("n2-uno.txt"), "{:?}", nombres(app));
    for _ in 0..2 { teclas(app, &[Key::Control], "z"); tranquila(app).await; }
    assert_eq!(nombres(app), todo);

    // Llevar cosas a otra carpeta desde el menu.
    pon(&["dos.txt"]);
    hacer(app, 43, Sobre::Eleccion);
    assert!(app.get_opciones().row_count() > 1 && app.get_opciones().iter().all(|o| o.id >= 1000));
    teclas(app, &[], Key::Escape);
    hacer(app, 1001, Sobre::Lista(vec![d.join("Caja"), d.join("Otra")], Para::Copiar(vec![d.join("dos.txt")])));
    tranquila(app).await;
    assert!(hay("dos.txt") && hay("Otra/dos.txt"));
    hacer(app, 1000, Sobre::Lista(vec![d.join("Caja")], Para::Mover(vec![d.join("dos.txt")])));
    tranquila(app).await;
    assert!(!hay("dos.txt") && hay("Caja/dos.txt"));
    // Los ultimos sitios usados salen los primeros.
    pon(&["uno.txt"]);
    hacer(app, 44, Sobre::Eleccion);
    assert_eq!(app.get_opciones().iter().take(2).map(|o| o.texto.to_string()).collect::<Vec<_>>(), ["Caja", "Otra"]);
    teclas(app, &[], Key::Escape);
    for _ in 0..2 { teclas(app, &[Key::Control], "z"); tranquila(app).await; }
    assert!(hay("dos.txt") && !hay("Otra/dos.txt") && !hay("Caja/dos.txt"));

    // Meter en una carpeta nueva, con nombre y todo; y deshacerlo.
    pon(&["dos.txt", "uno.txt"]);
    hacer(app, 50, Sobre::Eleccion);
    hasta("poner nombre", || app.get_renombrando()).await;
    escribe(app, "Junta");
    teclas(app, &[], Key::Return);
    tranquila(app).await;
    assert!(hay("Junta/uno.txt") && hay("Junta/dos.txt") && !hay("uno.txt"));
    for _ in 0..2 { teclas(app, &[Key::Control], "z"); tranquila(app).await; }
    assert!(hay("uno.txt") && hay("dos.txt"));
    let _ = std::fs::remove_dir(d.join("Nueva carpeta"));
    app.invoke_recargar();
    tranquila(app).await;

    // Si se avisa de un cambio justo mientras se refresca, no se pierde lo que habia que dejar elegido.
    refrescar_y_avisar(app, "tres.jpg");
    quieta(app).await;
    assert_eq!(marcadas(app), ["tres.jpg"]);
    // Y con una lectura por llegar, recargar no la convierte en "la misma carpeta".
    ir(app, d.join("Otra"), Llegada { sentido: Some(1), ..Default::default() });
    app.invoke_recargar();
    quieta(app).await;
    assert_eq!((ruta(app), nombres(app)), (d.join("Otra"), vec!["z".to_string(), "y.txt".into()]));
    a(app, &d).await;

    // Invertir, copiar nombres y la huella.
    pon(&["dos.txt", "uno.txt"]);
    teclas(app, &[Key::Control], "i");
    assert_eq!(marcadas(app), ["Caja", "Otra", "cuatro.md", "gordo.bin", "tres.jpg"]);
    pon(&["uno.txt"]);
    hacer(app, 51, Sobre::Eleccion);
    tranquila(app).await;
    // echo -n uno.txt | sha256sum
    assert!(app.get_brindis().starts_with("SHA-256") && app.get_brindis().contains(HUELLA_UNO), "{}", app.get_brindis());

    // Filtros: escritos, desde el menu, y mirando dentro de los archivos.
    app.invoke_menu_filtros(700.0, 80.0);
    elige(app, 200);
    assert_eq!((app.get_filtro().as_str(), nombres(app)), ("tipo:imágenes ", vec!["tres.jpg".to_string()]));
    app.invoke_menu_filtros(700.0, 80.0);
    elige(app, 200);
    app.invoke_menu_filtros(700.0, 80.0);
    elige(app, 211);
    assert_eq!((app.get_filtro().as_str(), app.get_filas().row_count()), (">10mb ", 0));
    app.set_filtro(">1mb".into());
    app.invoke_filtrar(">1mb".into());
    assert_eq!(nombres(app), ["gordo.bin"]);
    app.set_filtro("dentro:ÑANDU".into());
    app.invoke_filtrar("dentro:ÑANDU".into());
    hasta("buscado por dentro", || !app.get_buscando() && nombres(app) == ["cuatro.md"]).await;
    assert_eq!(nombres(app), ["cuatro.md"]);
    app.invoke_enfocar_lista();
    teclas(app, &[], Key::Escape);
    quieta(app).await;
    assert_eq!(nombres(app), todo);

    // Sin extensiones, y separado en grupos.
    hacer(app, 52, Sobre::Carpeta);
    assert_eq!(nombres(app), ["Caja", "Otra", "cuatro", "dos", "gordo", "tres", "uno"]);
    hacer(app, 52, Sobre::Carpeta);
    hacer(app, 53, Sobre::Carpeta);
    app.invoke_ordenar(2);
    let g: Vec<(String, String)> = app.get_filas().iter().map(|f| (f.nombre.into(), f.titulo.into())).collect();
    assert_eq!(g.iter().filter(|g| !g.1.is_empty()).count(), g.iter().map(|g| carpeta::extension(g.0.as_ref())).collect::<HashSet<_>>().len(), "{g:?}");
    hacer(app, 53, Sobre::Carpeta);
    assert!(app.get_filas().iter().all(|f| f.titulo.is_empty()));
    app.invoke_ordenar(0);

    // Una carpeta que se ve a su manera; las demas siguen igual.
    app.invoke_ordenar(3);
    assert!(app.get_baja());
    hacer(app, 54, Sobre::Carpeta);
    app.invoke_ordenar(0);
    app.invoke_ordenar(0);
    assert_eq!((app.get_orden(), app.get_baja()), (0, true));
    guardar_ajustes(app);
    con(|s| assert_eq!((s.ajustes.vistas.len(), s.general.map(|g| g.columna)), (1, Some(3))));
    a(app, &d.join("Otra")).await;
    assert_eq!((app.get_orden(), app.get_baja()), (3, true));
    app.invoke_ordenar(1);
    a(app, &d).await;
    assert_eq!((app.get_orden(), app.get_baja()), (0, true));
    hacer(app, 54, Sobre::Carpeta);
    assert_eq!((app.get_orden(), con(|s| s.ajustes.vistas.len())), (1, 0));
    app.invoke_ordenar(0);
    assert_eq!(nombres(app), todo);

    // En Descargas lo mas nuevo va arriba del todo, por delante de las carpetas, y las demas siguen como estaban.
    let fechar = |n: &str, antes: i64| {
        let t = if antes < 0 { SystemTime::now() + Duration::from_secs(-antes as u64) } else { SystemTime::now() - Duration::from_secs(antes as u64) };
        std::fs::File::open(d.join(n)).unwrap().set_modified(t).unwrap();
    };
    fechar("tres.jpg", -9);
    fechar("Otra", 200_000);
    con(|s| s.descargas = Some(Some(d.clone())));
    a(app, &d.join("Otra")).await;
    a(app, &d).await;
    assert_eq!((app.get_orden(), app.get_baja(), nombres(app)[0].as_str(), nombres(app).last().unwrap().as_str()), (1, true, "tres.jpg", "Otra"));
    assert_eq!(app.get_filas().row_data(0).unwrap().titulo, "Hoy");
    t.archivo("Nuevo/atun.jpg", "x");
    fechar("atun.jpg", -20);
    app.invoke_recargar();
    quieta(app).await;
    assert_eq!(nombres(app)[0], "atun.jpg");
    a(app, &d.join("Otra")).await;
    assert_eq!((app.get_orden(), app.get_baja()), (0, false));
    // Si ahi se prefiere otro orden, se respeta.
    a(app, &d).await;
    app.invoke_ordenar(2);
    a(app, &d.join("Otra")).await;
    assert_eq!(app.get_orden(), 0);
    a(app, &d).await;
    assert_eq!(app.get_orden(), 2);
    con(|s| { s.descargas = Some(None); s.ajustes.vistas.clear(); });
    std::fs::remove_file(d.join("atun.jpg")).unwrap();
    fechar("tres.jpg", 9);
    fechar("Otra", 9);
    a(app, &d.join("Otra")).await;
    a(app, &d).await;
    assert_eq!(nombres(app), todo);

    // Lo ultimo que cambio, desde la barra de la izquierda y desde la carpeta.
    std::fs::File::options().write(true).open(d.join("Otra/z/w.txt")).unwrap().set_modified(SystemTime::now() + Duration::from_secs(5)).unwrap();
    hacer(app, 39, Sobre::Carpeta);
    hasta("recientes", || !app.get_buscando()).await;
    assert_eq!((app.get_mirada().as_str(), nombres(app)[0].as_str(), app.get_filas().row_count()), ("Lo último que cambió en «Nuevo»", "w.txt", 8));
    assert_eq!(app.get_filas().row_data(0).unwrap().titulo, "Hoy");
    app.invoke_cerrar_mirada();
    quieta(app).await;

    // La ruta se completa sola con Tab.
    teclas(app, &[Key::Control], "l");
    escribe(app, "o");
    teclas(app, &[], Key::Tab);
    let barra = std::path::MAIN_SEPARATOR;
    hasta("ruta completa", || app.get_ruta_escrita() == format!("Otra{barra}")).await;
    teclas(app, &[], Key::Tab);
    hasta("sigue por dentro", || app.get_ruta_escrita() == format!("Otra{barra}z{barra}")).await;
    teclas(app, &[], Key::Return);
    dormir(20).await;
    quieta(app).await;
    assert_eq!(ruta(app), d.join("Otra/z"));

    // Las carpetas de al lado, desde la flecha de la ruta; y varios pasos atras de una vez.
    let n = app.get_migas().row_count() as i32;
    app.invoke_menu_hijas(n - 3, 300.0, 80.0);
    hasta("carpetas de al lado", || app.get_menu_abierto()).await;
    assert_eq!(app.get_opciones().iter().map(|o| o.texto.to_string()).collect::<Vec<_>>(), ["Caja", "Otra"]);
    elige(app, 1000);
    quieta(app).await;
    assert_eq!(ruta(app), d.join("Caja"));
    app.invoke_menu_historial(true, 20.0, 80.0);
    assert_eq!(app.get_opciones().iter().take(2).map(|o| o.texto.to_string()).collect::<Vec<_>>(), ["z", "Nuevo"]);
    elige(app, 1001);
    quieta(app).await;
    assert_eq!((ruta(app), app.get_puede_adelante()), (d.clone(), true));
    app.invoke_menu_historial(false, 20.0, 80.0);
    elige(app, 1001);
    quieta(app).await;
    assert_eq!((ruta(app), app.get_puede_adelante()), (d.join("Caja"), false));

    // El boton de actualizar solo esta cuando hay algo, y no se pulsa dos veces.
    a(app, &d).await;
    let lugar = 1160.0 - 138.0 - 66.0;
    clic(app, lugar, 20.0, PointerEventButton::Left);
    assert_eq!(app.get_act(), 0);
    app.set_act(1);
    dormir(600).await;
    acciones::fingir_version();
    clic(app, lugar, 20.0, PointerEventButton::Left);
    assert_eq!(app.get_act(), 2);
    app.set_act(0);
    dormir(300).await;
    for i in 0..15 { app.invoke_menu_filtros(700.0, 80.0); elige(app, 200 + i); }
    app.set_filtro("".into());
    app.invoke_filtrar("".into());
    quieta(app).await;
}
const HUELLA_UNO: &str = "71f8026e4f50";

#[test]
fn filtros_del_menu() {
    use acciones::alternar_filtro as f;
    assert_eq!(f("", "tipo:música"), "tipo:música ");
    assert_eq!(f("tipo:música ", "tipo:música"), "");
    assert_eq!(f("hola fecha:hoy", "fecha:mes"), "hola fecha:mes ");
    assert_eq!(f(">10mb a", ">1gb"), "a >1gb ");
    assert_eq!(f("a", "dentro:"), "a dentro:");
    assert_eq!(f("a dentro:una cosa", "tipo:carpetas"), "a tipo:carpetas dentro:una cosa");
    assert_eq!(f("a dentro:una cosa", "dentro:"), "a ");
}

#[test]
fn nombres_en_serie() {
    use acciones::nombre_en_serie as f;
    assert_eq!(f("viaje", "IMG", ".jpg", 3), "viaje (3).jpg");
    assert_eq!(f("*-???", "IMG", ".jpg", 3), "IMG-003.jpg");
    assert_eq!(f("? *", "a", "", 12), "12 a");
    assert_eq!(f("IMG_>Playa ", "IMG_01", ".jpg", 1), "Playa 01.jpg");
    assert_eq!(f(">x", "a", ".b", 1), "a.b");
    assert_eq!(f("a>", "banana", "", 1), "bnn");
}

/// Lo que piden otras apps cuando esta es la de siempre.
async fn de_fuera(app: &App, t: &Temporal) {
    let v = ["uno.txt", "dós.txt", "tres.txt"];
    for n in v { t.archivo(&format!("Fuera/{n}"), n); }
    let r = t.0.join("Fuera");
    a(app, &t.0).await;
    let antes = app.get_pestanas().row_count();
    // Con un filtro puesto, el menu abierto y una pregunta en pantalla.
    for c in "alf".chars() { teclas(app, &[], c); }
    app.invoke_abrir_menu(50.0, 50.0);
    app.invoke_preguntar();
    abrir_de_fuera(app, r.clone(), &[]);
    quieta(app).await;
    assert!(!app.get_menu_abierto() && !app.get_preguntando());
    assert_eq!((ruta(app), app.get_pestanas().row_count(), nombres(app).len(), app.get_filtro().as_str()), (r.clone(), antes + 1, 3, ""));
    // Luego llega el archivo, y despues otro mas.
    abrir_de_fuera(app, r.clone(), &["uno.txt".into()]);
    quieta(app).await;
    assert_eq!((elegida(app), marcadas(app)), ("uno.txt".into(), vec!["uno.txt".into()]));
    abrir_de_fuera(app, r.clone(), &["uno.txt".into(), "dós.txt".into()]);
    quieta(app).await;
    assert_eq!(marcadas(app).len(), 2);
    // Desde otra pestana vuelve a la que ya la tenia, y encuentra el archivo aunque estuviera filtrado.
    for c in "tres".chars() { teclas(app, &[], c); }
    app.invoke_cambiar_pestana(0);
    quieta(app).await;
    abrir_de_fuera(app, r.clone(), &["dós.txt".into()]);
    quieta(app).await;
    assert_eq!((ruta(app), app.get_pestanas().row_count(), marcadas(app)), (r.clone(), antes + 1, vec!["dós.txt".into()]));
    app.invoke_cerrar_pestana(app.get_pestana());
    quieta(app).await;
    // Los avisos se quitan solos, tambien si llega otro mientras tanto.
    acciones::avisar(app, "uno");
    dormir(2000).await;
    acciones::avisar(app, "dos");
    dormir(2400).await;
    assert!(app.get_brindis_visible());
    dormir(1700).await;
    assert!(!app.get_brindis_visible());
}

/// Aprieta cualquier cosa, en cualquier orden y sin esperar.
async fn mono(app: &App, raices: &[PathBuf], semilla: u64, veces: usize) {
    let mut z = Azar(semilla);
    let teclas_ = [Key::DownArrow, Key::UpArrow, Key::PageDown, Key::PageUp, Key::Home, Key::End, Key::Return, Key::Return, Key::Return, Key::Backspace, Key::Escape, Key::F5, Key::F3, Key::Tab, Key::Backtab, Key::Delete, Key::LeftArrow, Key::RightArrow];
    let letras = ["a", "o", "0", ".", "x", "ñ", "😀", "É", "%", "~", "/", "#", " "];
    for paso in 0..veces {
        match z.n(40) {
            0..=8 => teclas(app, &[], teclas_[z.n(teclas_.len())]),
            9 => teclas(app, &[], letras[z.n(letras.len())]),
            10 => teclas(app, &[Key::Control], ["l", "L", "f", "t", "h", "d", "a", "v"][z.n(8)]),
            11 if app.get_pestanas().row_count() > 1 => teclas(app, &[Key::Control], "w"),
            12 => teclas(app, &[Key::Control], Key::Tab),
            13 => teclas(app, &[Key::Alt], [Key::LeftArrow, Key::RightArrow, Key::UpArrow][z.n(3)]),
            14 => app.invoke_ordenar(z.n(4) as i32),
            15 => app.invoke_ir_miga(z.n(12) as i32),
            16 => app.invoke_ir(raices[z.n(raices.len())].to_string_lossy().as_ref().into()),
            17 => app.window().set_size(LogicalSize::new(640.0 + z.n(1300) as f32, 380.0 + z.n(700) as f32)),
            18 => {
                let position = LogicalPosition::new(300.0 + z.n(300) as f32, 200.0 + z.n(200) as f32);
                app.window().dispatch_event(WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: z.n(4000) as f32 - 2000.0 });
            }
            19 if app.get_pestanas().row_count() > 2 => app.invoke_cerrar_pestana(z.n(30) as i32),
            20 => app.invoke_cambiar_pestana(z.n(30) as i32),
            21 => teclas(app, &[Key::Control], ["c", "x", "v", "z", "1", "2", "+", "-", "n", "a"][z.n(10)]),
            22 => teclas(app, &[Key::Shift], [Key::Delete, Key::DownArrow, Key::UpArrow, Key::RightArrow, Key::End, Key::F10][z.n(6)]),
            23 => teclas(app, &[Key::Control, Key::Shift], "N"),
            24 => teclas(app, &[], Key::F2),
            25 => { for _ in 0..z.n(4) { teclas(app, &[], ["+", "-", "0", "1", "r", " "][z.n(6)]); } }
            26 => teclas(app, &[], " "),
            27 => app.invoke_alternar_pesos(),
            28 => app.invoke_alternar_hondo(),
            29 => {
                // Una opcion cualquiera del menu que este abierto.
                let o: Vec<i32> = app.get_opciones().iter().filter(|o| o.activa).map(|o| o.id).collect();
                if !o.is_empty() { app.invoke_del_menu(o[z.n(o.len())]); }
            }
            30 | 31 => {
                // Arrastrar de cualquier parte a cualquier otra.
                let t = app.window().size();
                let mut p = || (z.n(t.width as usize) as f32, 50.0 + z.n(t.height as usize) as f32);
                let (a, b) = (p(), p());
                raton(app, a.0, a.1);
                boton(app, a.0, a.1, true, PointerEventButton::Left);
                raton(app, (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                if z.n(2) == 0 { dormir(8).await; }
                raton(app, b.0, b.1);
                if z.n(5) == 0 { teclas(app, &[], Key::Escape); }
                boton(app, b.0, b.1, false, PointerEventButton::Left);
            }
            32 => acciones::hacer(app, [35, 36, 33, 34, 37][z.n(5)], if z.n(2) == 0 { acciones::Sobre::Carpeta } else { acciones::Sobre::Eleccion }),
            33 => match z.n(5) {
                0 => app.invoke_cerrar_mirada(),
                1 | 2 => app.invoke_elegir_copias(),
                3 => app.invoke_cancelar(),
                _ => teclas(app, &[Key::Control, Key::Shift], "T"),
            },
            34 => teclas(app, &[], [Key::F1, Key::Escape, Key::Escape][z.n(3)]),
            35 => acciones::hacer(app, [27, 35, 36][z.n(3)], acciones::Sobre::Lugar(raices[z.n(raices.len().min(5))].clone())),
            36 => match z.n(9) {
                0 => teclas(app, &[Key::Control], ["y", "i", "b", "z"][z.n(4)]),
                1 => app.invoke_menu_pestana(z.n(30) as i32 - 2, 300.0, 40.0),
                2 => app.invoke_menu_hijas(z.n(12) as i32 - 2, 300.0, 80.0),
                3 => app.invoke_menu_historial(z.n(2) == 0, 20.0, 80.0),
                4 => app.invoke_menu_columnas(700.0, 100.0),
                5 => app.invoke_menu_filtros(700.0, 80.0),
                6 => app.invoke_completar(["", "A", "/u", "/usr/", "~", "../", "ñ"][z.n(7)].into(), z.n(2) == 0),
                7 => acciones::hacer(app, 39 + z.n(33) as i32, acciones::Sobre::Eleccion),
                _ => { app.set_act(z.n(4) as i32); app.invoke_actualizar(); }
            },
            _ => {
                let t = app.window().size();
                // Los primeros 50 px son las pestanas: ahi se cerraria la ultima.
                clic(app, z.n(t.width as usize) as f32, 50.0 + z.n(t.height as usize) as f32, [PointerEventButton::Left, PointerEventButton::Left, PointerEventButton::Right, PointerEventButton::Back, PointerEventButton::Forward][z.n(5)]);
            }
        }
        if z.n(3) == 0 { dormir(z.n(9) as u64).await; }
        let (n, e) = (app.get_filas().row_count() as i32, app.get_elegido());
        assert!(e >= -1 && e < n.max(0) || (e == -1), "semilla {semilla}, paso {paso}: elegido {e} de {n}");
        let (p, q) = (app.get_pestanas().row_count() as i32, app.get_pestana());
        assert!(q >= 0 && q < p && p <= MAX_PESTANAS as i32, "semilla {semilla}, paso {paso}: pestana {q} de {p}");
        con(|s| assert_eq!((s.pestanas.len(), s.activa), (p as usize, q as usize)));
        let y = app.get_posicion();
        let alto = if app.get_cuadricula() { 260.0 } else { 32.0 };
        assert!(y <= 0.0 && y >= -(n as f32) * alto, "semilla {semilla}, paso {paso}: posicion {y} con {n} filas");
        for i in [0, n / 2, n - 1] {
            if let Some(f) = app.get_filas().row_data(i.max(0) as usize) { assert!(!f.nombre.contains('\n')); }
        }
    }
    // Al soltarlo, todo termina de asentarse.
    quieta(app).await;
}

/// Recientes, «Este equipo» y la papelera: paginas que no son una carpeta.
async fn paginas(app: &App, t: &Temporal) {
    use sistema::Clase;
    let sitio = |c: Clase| con(|s| s.sitios.iter().position(|l| l.clase == c)).unwrap() as i32;
    let marca = || app.get_lugar();
    a(app, &t.0).await;

    // La marca de la izquierda se va a Recientes desde el primer momento, sin pasar por Inicio.
    app.invoke_ir_lugar(sitio(Clase::Recientes), false);
    assert_eq!(marca(), sitio(Clase::Recientes), "nada mas pulsar");
    for _ in 0..40 {
        dormir(5).await;
        assert_eq!(marca(), sitio(Clase::Recientes));
    }
    hasta("recientes", || !app.get_mirada().is_empty() && !app.get_buscando()).await;
    assert_eq!(marca(), sitio(Clase::Recientes), "al terminar");
    app.invoke_cerrar_mirada();
    assert_eq!(marca(), con(|s| s.sitios.iter().position(|l| l.ruta == sistema::inicio())).unwrap() as i32, "de vuelta en Inicio");
    a(app, &t.0).await;

    // Este equipo.
    app.invoke_ir_lugar(sitio(Clase::Equipo), false);
    quieta(app).await;
    let hay = app.get_discos().row_count();
    assert!(app.get_equipo() && hay >= 1 && !app.get_puede_subir() && app.get_aviso().is_empty() && marca() == sitio(Clase::Equipo));
    assert!(app.get_estado().contains("disco"), "{}", app.get_estado());
    assert_eq!(app.get_migas().row_count(), 1);
    // Aqui no se puede crear, pegar, medir ni buscar dentro.
    teclas(app, &[Key::Control, Key::Shift], "n");
    teclas(app, &[Key::Control], "v");
    app.invoke_alternar_pesos();
    app.invoke_subir();
    acciones::hacer(app, acciones::RECIENTES, acciones::Sobre::Carpeta);
    dormir(30).await;
    assert!(app.get_equipo() && !app.get_pesos() && app.get_mirada().is_empty() && !app.get_renombrando());
    // Con el teclado: Intro entra en el disco, y Subir desde el disco vuelve.
    app.invoke_enfocar_lista();
    teclas(app, &[], Key::Return);
    quieta(app).await;
    assert!(!app.get_equipo() && ruta(app) == Path::new("/") && app.get_puede_subir());
    app.invoke_subir();
    quieta(app).await;
    assert!(app.get_equipo());
    escribir_ruta(app, &t.0.to_string_lossy());
    quieta(app).await;
    assert!(!app.get_equipo());
    escribir_ruta(app, "este equipo");
    quieta(app).await;
    assert!(app.get_equipo());

    // La papelera, sin lo que han dejado las pruebas de antes.
    papelera::vaciar();
    for (n, b) in [("Tirar/uno.txt", "1"), ("Tirar/foto.png", "22"), ("Tirar/Carpeta/dentro.txt", "333"), ("Tirar/queda.txt", "4")] { t.archivo(n, b); }
    let d = t.0.join("Tirar");
    a(app, &d).await;
    let (uno, foto, carpeta) = (d.join("uno.txt"), d.join("foto.png"), d.join("Carpeta"));
    acciones::borrar(app, vec![uno.clone(), foto.clone(), carpeta.clone()], false);
    tranquila(app).await;
    assert_eq!(nombres(app), ["queda.txt"]);
    app.invoke_ir_lugar(sitio(Clase::Papelera), false);
    assert_eq!(marca(), sitio(Clase::Papelera));
    quieta(app).await;
    assert!(app.get_papelera() && !app.get_equipo() && marca() == sitio(Clase::Papelera));
    let ven = || { let mut v = nombres(app); v.sort(); v };
    for n in ["uno.txt", "foto.png", "Carpeta"] { assert!(ven().contains(&n.to_string()), "{:?}", ven()); }
    let f = app.get_filas().row_data(fila(app, "uno.txt")).unwrap();
    assert!(f.carpeta.ends_with("Tirar") && f.tam == "1 B" && !f.fecha.is_empty(), "{f:?}");
    assert!(app.get_estado().contains("en total"), "{}", app.get_estado());
    let toca = |n: &str| { let i = fila(app, n); app.invoke_poner_elegido(i as i32); app.invoke_pulsar(i as i32, false, false, false); con(|s| s.ultimo_clic = None); };

    // Se filtra y se ordena por el nombre que tenia.
    escribe(app, "uno");
    dormir(80).await;
    assert!(ven().iter().all(|n| n.contains("uno")) && !ven().is_empty(), "{:?}", ven());
    teclas(app, &[], Key::Escape);
    dormir(80).await;
    app.invoke_enfocar_lista();

    // Usar algo sin restaurarlo no se puede, y lo dice.
    toca("uno.txt");
    let habia = ven();
    for (c, k) in [(vec![Key::Control], SharedString::from("c")), (vec![Key::Control], "x".into()), (vec![], Key::F2.into()), (vec![], Key::Return.into())] {
        teclas(app, &c, k.clone());
        assert!(app.get_brindis().contains("papelera") && app.get_brindis_boton() == "Restaurar", "{k:?}: «{}» {:?}", app.get_brindis(), marcadas(app));
        app.set_brindis("".into());
    }
    teclas(app, &[Key::Control], "v");
    assert!(!app.get_renombrando() && ven() == habia);

    // De vuelta a su sitio; si alli ya hay otro, al lado y sin pisarlo.
    t.archivo("Tirar/uno.txt", "otro");
    toca("uno.txt");
    acciones::hacer(app, 73, acciones::Sobre::Eleccion);
    tranquila(app).await;
    assert_eq!((std::fs::read_to_string(&uno).unwrap(), std::fs::read_to_string(d.join("uno (2).txt")).unwrap()), ("otro".into(), "1".into()));
    assert!(!ven().contains(&"uno.txt".into()), "{:?}", ven());
    assert_eq!(app.get_brindis(), "Allí ya había uno con ese nombre: queda como «uno (2).txt»");
    toca("Carpeta");
    acciones::hacer(app, 73, acciones::Sobre::Eleccion);
    tranquila(app).await;
    assert_eq!((app.get_brindis().as_str(), app.get_brindis_boton().as_str()), ("«Carpeta» de vuelta en su sitio", "Deshacer"));
    assert_eq!(std::fs::read_to_string(carpeta.join("dentro.txt")).unwrap(), "333");
    // Deshacer lo vuelve a tirar.
    teclas(app, &[Key::Control], "z");
    tranquila(app).await;
    assert!(!carpeta.exists() && ven().contains(&"Carpeta".into()));

    // Eliminar para siempre pregunta, y no se lleva nada mas.
    toca("foto.png");
    teclas(app, &[], Key::Delete);
    assert!(app.get_preguntando() && app.get_pregunta().contains("foto.png"), "{}", app.get_pregunta());
    teclas(app, &[], Key::Escape);
    dormir(20).await;
    assert!(ven().contains(&"foto.png".into()));
    teclas(app, &[], Key::Delete);
    teclas(app, &[], Key::Return);
    tranquila(app).await;
    assert!(!ven().contains(&"foto.png".into()) && ven().contains(&"Carpeta".into()));
    assert_eq!(app.get_brindis(), "«foto.png» eliminado para siempre");
    // Con el menu, y al ir a la carpeta donde estaba.
    toca("Carpeta");
    acciones::hacer(app, 5000, acciones::Sobre::Eleccion);
    clic(app, 500.0, fila_y(fila(app, "Carpeta")) + 46.0, PointerEventButton::Right);
    let textos: Vec<String> = app.get_opciones().iter().map(|o| o.texto.to_string()).collect();
    assert!(textos.contains(&"Restaurar".into()) && !textos.iter().any(|t| t == "Copiar" || t == "Renombrar"), "{textos:?}");
    teclas(app, &[], Key::Escape);

    // Restaurar todo y vaciar.
    filas().marcar_solo(None);
    eleccion_cambiada(app);
    acciones::hacer(app, 74, acciones::Sobre::Eleccion);
    tranquila(app).await;
    assert!(carpeta.join("dentro.txt").exists() && ven().is_empty() && app.get_aviso() == "La papelera está vacía", "{:?}", ven());
    a(app, &d).await;
    acciones::borrar(app, vec![uno.clone(), carpeta.clone()], false);
    tranquila(app).await;
    // Una pestana en la papelera se guarda, y lo que llega mientras se ve aparece solo.
    escribir_ruta(app, "papelera");
    quieta(app).await;
    assert_eq!(ven(), ["Carpeta", "uno.txt"]);
    dormir(20).await;
    std::fs::write(d.join("tarde.txt"), "x").unwrap();
    archivos::hacer(archivos::Que::Borrar, &[(d.join("tarde.txt"), PathBuf::new())]);
    app.invoke_recargar();
    quieta(app).await;
    assert_eq!(ven(), ["Carpeta", "tarde.txt", "uno.txt"]);
    acciones::hacer(app, 29, acciones::Sobre::Eleccion);
    assert!(app.get_preguntando() && app.get_pregunta_detalle().contains("3 elementos"), "{}", app.get_pregunta_detalle());
    teclas(app, &[], Key::Return);
    tranquila(app).await;
    assert!(ven().is_empty() && std::fs::read_dir(archivos::papelera()).unwrap().count() == 0);
    assert!(d.join("queda.txt").exists() && d.join("uno (2).txt").exists());
    a(app, &t.0).await;
    assert!(!app.get_papelera());
}

/// Otra app pide un archivo: abrir uno o varios, guardar y elegir una carpeta.
async fn para_otra(app: &App, t: &Temporal) {
    use elegir::{Encargo, Que, Respuesta};
    let d = t.0.join("Pedido");
    for n in ["a.png", "b.jpg", "c.txt", "Dentro/d.png", "Textos/e.txt"] { t.archivo(&format!("Pedido/{n}"), n); }
    let dado = Rc::<RefCell<Vec<Respuesta>>>::default();
    let pedir = |que, nombre: &str, tipos: &[&str], varios| {
        let dado = dado.clone();
        elegir::poner(app, Encargo { que, para: "Brave".into(), nombre: nombre.into(), tipos: tipos.iter().map(|t| t.to_string()).collect(), solo: Cell::new(!tipos.is_empty()), varios: Cell::new(varios),
            responder: Box::new(move |_, r| dado.borrow_mut().push(r)) });
    };
    let pon = |v: &[&str]| {
        filas().marcar(nombres(app).iter().map(|n| v.contains(&n.as_str())).collect());
        app.invoke_poner_elegido(fila(app, v[v.len() - 1]) as i32);
        eleccion_cambiada(app);
    };
    let sale = |que: &str, r: Respuesta| assert_eq!(dado.take(), [r], "{que}");
    let estas = |v: &[&str]| Respuesta::Estas(v.iter().map(|n| d.join(n)).collect());

    // Abrir: solo se ven los tipos que sirven, y se pueden ver todos.
    pedir(Que::Abrir, "", &["png", "jpg", "gif", "webp"], true);
    assert_eq!((app.get_elige(), app.get_elige_titulo().as_str(), app.get_elige_tipos().as_str(), app.get_elige_puede()), (1, "Elige archivos para Brave", "Solo png, jpg, gif…", false));
    a(app, &d).await;
    assert_eq!(nombres(app), ["Dentro", "Textos", "a.png", "b.jpg"]);
    app.invoke_elige_filtrar();
    assert_eq!(nombres(app), ["Dentro", "Textos", "a.png", "b.jpg", "c.txt"]);
    app.invoke_elige_filtrar();
    app.invoke_elige_aceptar();
    assert!(dado.borrow().is_empty());
    pon(&["b.jpg"]);
    assert_eq!((app.get_elige_cual().as_str(), app.get_elige_puede()), ("b.jpg", true));
    app.invoke_elige_aceptar();
    sale("uno", estas(&["b.jpg"]));
    pon(&["Dentro", "a.png", "b.jpg"]);
    assert_eq!(app.get_elige_cual(), "2 archivos");
    app.invoke_abrir(fila(app, "a.png") as i32);
    sale("varios", estas(&["a.png", "b.jpg"]));
    filas().marcar_solo(None);
    eleccion_cambiada(app);
    app.invoke_enfocar_lista();
    teclas(app, &[Key::Control], "a");
    teclas(app, &[], Key::Return);
    sale("todos con el teclado", estas(&["a.png", "b.jpg"]));
    // Doble clic: en un archivo lo da, y una imagen no se abre en el visor; en una carpeta entra.
    let i = fila(app, "a.png") as i32;
    app.invoke_pulsar(i, false, false, false);
    app.invoke_pulsar(i, false, false, false);
    sale("doble clic", estas(&["a.png"]));
    assert!(!app.get_visor_abierto());
    pon(&["Dentro"]);
    app.invoke_elige_aceptar();
    quieta(app).await;
    assert_eq!((nombres(app), dado.borrow().len()), (vec!["d.png".to_owned()], 0));
    a(app, &d.join("Textos")).await;
    assert_eq!((nombres(app).len(), app.get_aviso().as_str()), (0, "Aquí no hay nada que sirva"));
    a(app, &d).await;

    // Si solo cabe uno, vale el ultimo que se toco. Se sabe un instante despues de abrirse.
    pedir(Que::Abrir, "", &[], true);
    assert_eq!((app.get_elige_titulo().as_str(), app.get_elige_cual().as_str()), ("Elige archivos para Brave", "Elige uno o varios archivos"));
    elegir::solo_uno(app);
    assert_eq!((app.get_elige_titulo().as_str(), app.get_elige_cual().as_str()), ("Elige un archivo para Brave", "Elige un archivo"));
    app.invoke_recargar();
    quieta(app).await;
    pon(&["a.png", "c.txt"]);
    assert_eq!(app.get_elige_cual(), "c.txt");
    app.invoke_elige_aceptar();
    sale("solo uno", estas(&["c.txt"]));

    // Una carpeta: la elegida, o esta misma.
    pedir(Que::Carpeta, "", &[], false);
    app.invoke_recargar();
    quieta(app).await;
    assert_eq!(nombres(app), ["Dentro", "Textos"]);
    pon(&["Textos"]);
    app.invoke_elige_aceptar();
    sale("carpeta", estas(&["Textos"]));
    filas().marcar_solo(None);
    eleccion_cambiada(app);
    assert_eq!((app.get_elige_cual().as_str(), app.get_elige_puede()), ("Pedido", true));
    app.invoke_elige_aceptar();
    sale("esta", Respuesta::Estas(vec![d.clone()]));

    // Guardar: con el nombre que propone, con otro, con el de uno que ya esta, y nunca con uno imposible.
    pedir(Que::Guardar, "foto nueva.png", &[], false);
    app.invoke_recargar();
    quieta(app).await;
    assert_eq!(nombres(app).len(), 5);
    elegir::empezar(app);
    app.invoke_elige_aceptar();
    sale("propuesto", estas(&["foto nueva.png"]));
    // El nombre esta marcado sin la extension: se escribe encima y con Enter se guarda.
    escribe(app, "ñandú");
    assert_eq!(app.get_elige_nombre(), "ñandú.png");
    teclas(app, &[], Key::Return);
    sale("escrito encima", estas(&["ñandú.png"]));
    app.invoke_pulsar(fila(app, "c.txt") as i32, false, false, false);
    assert_eq!(app.get_elige_nombre(), "c.txt");
    app.set_elige_nombre("  ñu.txt ".into());
    app.invoke_elige_aceptar();
    sale("otro", estas(&["ñu.txt"]));
    for malo in ["", "  ", "a/b", "..", "x?"] {
        app.set_elige_nombre(malo.into());
        app.invoke_elige_aceptar();
        assert!(dado.borrow().is_empty(), "{malo}");
    }
    app.set_elige_nombre("Dentro".into());
    app.invoke_elige_aceptar();
    quieta(app).await;
    assert_eq!((nombres(app), dado.borrow().len()), (vec!["d.png".to_owned()], 0));

    // Esc cancela, y el boton de Windows se lo deja a Windows.
    app.invoke_enfocar_lista();
    teclas(app, &[], Key::Escape);
    sale("Esc", Respuesta::Nada);
    app.invoke_elige_windows();
    sale("Windows", Respuesta::EnWindows);
    con(|s| s.encargo = None);
    app.set_elige(0);
    a(app, &t.0.clone()).await;
}

#[test]
fn la_ventana_entera() {
    banco::init_integration_test_with_system_time();
    let t = Temporal::new("ventana");
    for (n, b) in [("a1.txt", "hola"), ("a2.txt", "x"), ("a10.txt", "más largo que nadie en esta carpeta, con diferencia, para ordenar por tamaño sin dudas: esto mide mucho más que las imágenes que hay al lado, que son de un solo color y por eso se comprimen tanto que casi no ocupan nada en el disco"), (".oculto", ""), ("Alfa/uno", ""), ("Alfa/dentro/x", ""), ("rota.png", "\u{89}PNG no")] { t.archivo(n, b.repeat(if n == "a10.txt" { 40 } else { 1 })); }
    for i in 0..300 { t.archivo(&format!("Alfa/muchos/n{i}"), ""); }
    std::fs::create_dir_all(t.0.join("Beta")).unwrap();
    let mut png = std::io::Cursor::new(vec![]);
    image::GrayImage::new(1000, 500).write_to(&mut png, image::ImageFormat::Png).unwrap();
    t.archivo("foto.png", png.get_ref());

    let app = construir(t.0.clone(), Ajustes::default()).unwrap();
    app.window().set_size(LogicalSize::new(1160.0, 720.0));
    app.show().unwrap();
    let debil = app.as_weak();
    std::thread::spawn(move || vigia(debil));

    let fallo = Rc::new(Cell::new(true));
    let (f, a) = (fallo.clone(), app.as_weak());
    slint::spawn_local(async move {
        let app = a.unwrap();
        // Se pueden correr solo algunas partes: EXPLORADOR_PARTES=medidas,novedades
        let partes = std::env::var("EXPLORADOR_PARTES").unwrap_or_default();
        macro_rules! parte { ($($n:ident)*) => { $(if partes.is_empty() || partes.split(',').any(|p| p == stringify!($n)) {
            $n(&app, &t).await;
            println!("{}: bien, quedan {} pestañas", stringify!($n), app.get_pestanas().row_count());
        })* } }
        parte!(paseo clics_rapidos al_paso cambios buscar_y_medir extras fotos_en_grande de_fuera medidas novedades para_otra paginas);
        let mut raices = vec![t.0.clone(), t.0.join("Taller"), t.0.join("Fotos"), "/usr/share".into(), "/no/existe".into(), "/".into()];
        if let Some(r) = std::env::var_os("EXPLORADOR_RAROS") {
            raices.extend(["imagenes", "textos", "nombres", "enlaces", "profunda"].map(|n| Path::new(&r).join(n)));
        }
        let veces = std::env::var("EXPLORADOR_MONO").ok().and_then(|v| v.parse().ok()).unwrap_or(1500);
        let semilla = std::env::var("EXPLORADOR_SEMILLA").ok().and_then(|v| v.parse().ok()).unwrap_or(77);
        quieta(&app).await;
        mono(&app, &raices, semilla, veces).await;
        println!("mono: {veces} pasos con la semilla {semilla}");
        f.set(false);
        let _ = slint::quit_event_loop();
    }).unwrap();
    slint::run_event_loop_until_quit().unwrap();
    assert!(!fallo.get());
}
