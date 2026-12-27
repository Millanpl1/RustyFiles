//! Lo que depende del sistema operativo.

use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq)]
pub enum Clase {
    Carpeta,
    Papelera,
    /// Lo ultimo que cambio.
    Recientes,
    /// Todos los discos juntos.
    Equipo,
    /// La puso el usuario.
    Fijado,
    Disco,
}

pub struct Sitio {
    pub nombre: String,
    pub ruta: PathBuf,
    pub detalle: String,
    pub clase: Clase,
    pub uso: f32,
    /// Lo que queda libre y lo que cabe, si se sabe.
    pub espacio: (u64, u64),
    /// Posicion en `Iconos` (ui/tema.slint).
    pub icono: i32,
}

/// La pagina con todos los discos. No es una carpeta: Windows tampoco tiene una con ese nombre.
pub const EQUIPO: &str = "Este equipo";

pub fn es_equipo(r: &std::path::Path) -> bool {
    r.as_os_str() == EQUIPO
}

/// Las paginas que no son una carpeta del disco.
pub fn especial(r: &std::path::Path) -> bool {
    es_equipo(r) || crate::papelera::es(r)
}

#[cfg(windows)]
mod imp {
    use super::{Clase, Sitio};
    use std::ffi::OsString;
    use std::fs::Metadata;
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, MoveFileExW,
    };
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetErrorMode};
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
        PROCESS_MEMORY_COUNTERS_EX2,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    use windows_sys::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music,
        FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_Videos, SHGetKnownFolderPath,
        DragQueryFileW,
    };
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
    use windows_sys::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
    use crate::ayudante::{self, ancho};

    const OCULTO: u32 = 0x2;
    const SIN_CONEXION: u32 = 0x1000;
    const TRAER_AL_ABRIR: u32 = 0x4_0000;
    const TRAER_AL_LEER: u32 = 0x40_0000;

    pub fn preparar() {
        // Un lector de tarjetas vacio no debe abrir un aviso de Windows.
        unsafe { SetErrorMode(SEM_FAILCRITICALERRORS) };
    }

    pub fn es_oculto(_nombre: &std::ffi::OsStr, m: &Metadata) -> bool {
        m.file_attributes() & OCULTO != 0
    }

    /// Leer uno de estos archivos haria que OneDrive lo descargara.
    pub fn solo_en_la_nube(m: &Metadata) -> bool {
        m.file_attributes() & (SIN_CONEXION | TRAER_AL_ABRIR | TRAER_AL_LEER) != 0
    }

    /// Si su disco esta puesto. No se mira la carpeta: despertar un disco retrasaria el arranque.
    pub fn puede_estar(ruta: &Path) -> bool {
        let t = ruta.as_os_str().as_encoded_bytes();
        t.starts_with(b"\\\\") || t.first().is_some_and(|c| c.is_ascii_alphabetic() && discos() & (1 << (c.to_ascii_uppercase() - b'A')) != 0)
    }

    /// Lo que se puede escribir todavia en el disco de esa carpeta.
    pub fn espacio_libre(carpeta: &Path) -> Option<u64> {
        let mut libre = 0u64;
        let nada = std::ptr::null_mut();
        (unsafe { GetDiskFreeSpaceExW(ancho(carpeta.as_os_str()).as_ptr(), &mut libre, nada, nada) } != 0).then_some(libre)
    }

    /// Lo de Windows y los programas: ahi no se buscan repetidos.
    pub fn carpetas_del_sistema() -> Vec<PathBuf> {
        ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect()
    }

    pub fn hora_local(unix: i64) -> Option<(i32, u32, u32, u32, u32)> {
        let t = u64::try_from(unix.checked_add(11_644_473_600)?).ok()?.checked_mul(10_000_000)?;
        let ft = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
        let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
        let mut l: SYSTEMTIME = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            FileTimeToSystemTime(&ft, &mut utc) != 0
                && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut l) != 0
        };
        ok.then_some((l.wYear.into(), l.wMonth.into(), l.wDay.into(), l.wHour.into(), l.wMinute.into()))
    }

    fn carpeta(id: &windows_sys::core::GUID) -> Option<PathBuf> {
        let mut p: *mut u16 = std::ptr::null_mut();
        let r = unsafe { SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut p) };
        let ruta = (r >= 0 && !p.is_null()).then(|| unsafe {
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(p, n)))
        });
        unsafe { CoTaskMemFree(p.cast()) };
        ruta
    }

    pub fn inicio() -> PathBuf {
        carpeta(&FOLDERID_Profile).unwrap_or_else(|| PathBuf::from("C:\\"))
    }

    pub fn descargas() -> Option<PathBuf> {
        carpeta(&FOLDERID_Downloads)
    }

    /// Cambia al conectar o quitar una unidad.
    pub fn discos() -> u32 {
        unsafe { GetLogicalDrives() }
    }

    pub fn sitios() -> Vec<Sitio> {
        let mut v = vec![];
        for (i, (nombre, id)) in [
            ("Inicio", &FOLDERID_Profile),
            ("Escritorio", &FOLDERID_Desktop),
            ("Descargas", &FOLDERID_Downloads),
            ("Documentos", &FOLDERID_Documents),
            ("Imágenes", &FOLDERID_Pictures),
            ("Música", &FOLDERID_Music),
            ("Vídeos", &FOLDERID_Videos),
        ].into_iter().enumerate() {
            if let Some(ruta) = carpeta(id) {
                v.push(Sitio { nombre: nombre.into(), ruta, detalle: String::new(), clase: Clase::Carpeta, uso: 0.0, espacio: (0, 0), icono: 13 + i as i32 });
            }
        }
        v.push(Sitio { nombre: "Recientes".into(), ruta: PathBuf::new(), detalle: String::new(), clase: Clase::Recientes, uso: 0.0, espacio: (0, 0), icono: 65 });
        v.push(Sitio { nombre: "Papelera".into(), ruta: crate::papelera::PAPELERA.into(), detalle: String::new(), clase: Clase::Papelera, uso: 0.0, espacio: (0, 0), icono: 43 });
        v.push(Sitio { nombre: super::EQUIPO.into(), ruta: super::EQUIPO.into(), detalle: String::new(), clase: Clase::Equipo, uso: 0.0, espacio: (0, 0), icono: 70 });
        let bits = discos();
        for i in 0..26u8 {
            if bits & (1 << i) == 0 {
                continue;
            }
            let letra = (b'A' + i) as char;
            let ruta = PathBuf::from(format!("{letra}:\\"));
            let w = ancho(ruta.as_os_str());
            // 2 extraible, 3 fijo, 4 de red, 5 CD
            let clase = unsafe { GetDriveTypeW(w.as_ptr()) };
            let (mut nombre, mut detalle, mut uso, mut espacio) = (String::new(), String::new(), 0.0, (0, 0));
            // Preguntar por el espacio de una unidad de red caida bloquearia el arranque.
            if clase == 3 || clase == 2 {
                let mut etiqueta = [0u16; 64];
                let (mut libre, mut total) = (0u64, 0u64);
                unsafe {
                    let nada = std::ptr::null_mut();
                    if GetVolumeInformationW(w.as_ptr(), etiqueta.as_mut_ptr(), 64, nada, nada, nada, nada.cast(), 0) != 0 {
                        let n = etiqueta.iter().position(|&c| c == 0).unwrap_or(0);
                        nombre = String::from_utf16_lossy(&etiqueta[..n]);
                    }
                    if GetDiskFreeSpaceExW(w.as_ptr(), &mut libre, &mut total, std::ptr::null_mut()) != 0 && total > 0 {
                        detalle = format!("{} libres de {}", crate::tamano(libre), crate::tamano(total));
                        uso = 1.0 - libre as f32 / total as f32;
                        espacio = (libre, total);
                    }
                }
            }
            if nombre.is_empty() {
                nombre = match clase { 2 => "Extraíble", 4 => "Red", 5 => "CD", _ => "Disco" }.into();
            }
            v.push(Sitio { nombre: format!("{nombre} ({letra}:)"), ruta, detalle, clase: Clase::Disco, uso, espacio, icono: match clase { 2 => 21, 4 => 22, _ => 20 } });
        }
        v
    }

    /// Con su programa. Puede tardar: desde otro hilo.
    pub fn abrir(ruta: &Path) -> bool {
        ayudante::esperar("abrir", &[ruta.as_os_str()]) == Some(0)
    }

    pub fn abrir_con(ruta: &Path) {
        ayudante::lanzar("con", &[ruta.as_os_str()]);
    }

    pub fn propiedades(ruta: &Path) {
        ayudante::lanzar("propiedades", &[ruta.as_os_str()]);
    }

    /// Pide permiso de administrador antes.
    pub fn como_administrador(ruta: &Path) {
        ayudante::lanzar("administrador", &[ruta.as_os_str()]);
    }

    pub fn imprimir(ruta: &Path) -> bool {
        ayudante::esperar("imprimir", &[ruta.as_os_str()]) == Some(0)
    }

    /// Un USB o un CD. Windows avisa el mismo si algo lo esta usando.
    pub fn expulsar(ruta: &Path) -> bool {
        ayudante::esperar("expulsar", &[ruta.as_os_str()]) == Some(0)
    }

    pub fn acceso_directo(de: &Path, en: &Path) -> bool {
        ayudante::esperar("enlace", &[de.as_os_str(), en.as_os_str()]) == Some(0)
    }

    pub fn poner_fondo(ruta: &Path) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW};
        unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, ancho(ruta.as_os_str()).as_ptr() as *mut _, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) != 0 }
    }

    /// El menu del clic derecho de Windows, con lo que hayan puesto otros programas.
    pub fn menu(x: i32, y: i32, carpeta: &Path, rutas: &[PathBuf]) {
        let (x, y) = crate::ventana::a_pantalla(x, y);
        let (x, y) = (x.to_string(), y.to_string());
        let mut a = vec![x.as_ref(), y.as_ref(), carpeta.as_os_str()];
        a.extend(rutas.iter().map(|r| r.as_os_str()));
        ayudante::esperar("menu", &a);
    }

    pub fn vaciar_papelera() {
        ayudante::esperar("vaciar", &[]);
    }

    /// El Explorador de Windows, con el archivo ya elegido.
    pub fn en_windows(ruta: &Path) {
        use std::os::windows::process::CommandExt;
        // explorer.exe tiene su propia forma de leer las comillas.
        let mut a = OsString::from("/select,\"");
        a.push(ruta);
        a.push("\"");
        let _ = std::process::Command::new("explorer.exe").raw_arg(a).spawn();
    }

    pub fn terminal(carpeta: &Path) -> bool {
        use std::os::windows::process::CommandExt;
        const CONSOLA_NUEVA: u32 = 0x10;
        std::process::Command::new("wt.exe").arg("-d").arg(carpeta).spawn().is_ok()
            || std::process::Command::new("powershell.exe").current_dir(carpeta).creation_flags(CONSOLA_NUEVA).spawn().is_ok()
    }

    pub fn mover_sin_pisar(de: &Path, a: &Path) -> std::io::Result<()> {
        // Sin MOVEFILE_REPLACE_EXISTING: si ya hay uno con ese nombre, falla.
        if unsafe { MoveFileExW(ancho(de.as_os_str()).as_ptr(), ancho(a.as_os_str()).as_ptr(), 0) } != 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
    }

    // ---------- Portapapeles ----------

    pub fn rutas_de_hdrop(h: *mut core::ffi::c_void) -> Vec<PathBuf> {
        unsafe {
            (0..DragQueryFileW(h, u32::MAX, std::ptr::null_mut(), 0)).map(|i| {
                let mut b = vec![0u16; DragQueryFileW(h, i, std::ptr::null_mut(), 0) as usize + 1];
                let n = DragQueryFileW(h, i, b.as_mut_ptr(), b.len() as u32) as usize;
                PathBuf::from(OsString::from_wide(&b[..n]))
            }).collect()
        }
    }

    /// Lo tiene abierto mientras se usa. Otra app puede tenerlo ocupado un momento.
    struct Portapapeles;

    impl Portapapeles {
        fn abrir() -> Option<Self> {
            (0..12).find_map(|i| {
                if i > 0 { std::thread::sleep(std::time::Duration::from_millis(8)); }
                (unsafe { OpenClipboard(std::ptr::null_mut()) } != 0).then_some(Self)
            })
        }

        fn poner(&self, formato: u32, b: &[u8]) -> bool {
            unsafe {
                let h = GlobalAlloc(GMEM_MOVEABLE, b.len());
                if h.is_null() { return false; }
                std::ptr::copy_nonoverlapping(b.as_ptr(), GlobalLock(h).cast(), b.len());
                GlobalUnlock(h);
                !SetClipboardData(formato, h).is_null()
            }
        }
    }

    impl Drop for Portapapeles {
        fn drop(&mut self) {
            unsafe { CloseClipboard() };
        }
    }

    fn formato_efecto() -> u32 {
        unsafe { RegisterClipboardFormatW(ancho("Preferred DropEffect".as_ref()).as_ptr()) }
    }

    /// Como lo hace Windows, para que tambien se pueda pegar en otras apps.
    pub fn copiar_rutas(rutas: &[PathBuf], cortar: bool) -> bool {
        // Cabecera DROPFILES: donde empiezan los nombres (20) y que van en UTF-16.
        let mut b: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|n| n.to_le_bytes()).collect();
        b.extend(rutas.iter().flat_map(|r| ancho(r.as_os_str())).chain(Some(0)).flat_map(u16::to_le_bytes));
        let Some(p) = Portapapeles::abrir() else { return false };
        unsafe { EmptyClipboard() };
        p.poner(CF_HDROP as u32, &b) && p.poner(formato_efecto(), &(if cortar { 2u32 } else { 5 }).to_le_bytes())
    }

    pub fn copiar_texto(t: &str) -> bool {
        let b: Vec<u8> = ancho(t.as_ref()).into_iter().flat_map(u16::to_le_bytes).collect();
        let Some(p) = Portapapeles::abrir() else { return false };
        unsafe { EmptyClipboard() };
        p.poner(CF_UNICODETEXT as u32, &b)
    }

    /// Los archivos copiados, y si se cortaron.
    pub fn copiado() -> Option<(Vec<PathBuf>, bool)> {
        let _p = Portapapeles::abrir()?;
        unsafe {
            let h = GetClipboardData(CF_HDROP as u32);
            if h.is_null() { return None; }
            let r = rutas_de_hdrop(h);
            let e = GetClipboardData(formato_efecto());
            let cortar = !e.is_null() && GlobalSize(e) >= 4 && {
                let p = GlobalLock(e).cast::<u32>();
                let v = if p.is_null() { 0 } else { p.read_unaligned() };
                GlobalUnlock(e);
                v & 2 != 0 && v & 1 == 0
            };
            (!r.is_empty()).then_some((r, cortar))
        }
    }

    pub fn hay_copiado() -> bool {
        unsafe { IsClipboardFormatAvailable(CF_HDROP as u32) != 0 }
    }

    pub fn vaciar_copiado() {
        if let Some(_p) = Portapapeles::abrir() {
            unsafe { EmptyClipboard() };
        }
    }

    /// La misma cifra que la columna Memoria del Administrador de tareas, si Windows la da.
    /// El segundo valor dice si es esa o la memoria reservada, que es mayor.
    pub fn memoria() -> Option<(u64, bool)> {
        unsafe {
            let yo = GetCurrentProcess();
            let mut a: PROCESS_MEMORY_COUNTERS_EX2 = std::mem::zeroed();
            let n = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
            if K32GetProcessMemoryInfo(yo, (&raw mut a).cast::<PROCESS_MEMORY_COUNTERS>(), n) != 0 && a.PrivateWorkingSetSize > 0 {
                return Some((a.PrivateWorkingSetSize as u64, true));
            }
            let mut b: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
            let n = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            (K32GetProcessMemoryInfo(yo, (&raw mut b).cast::<PROCESS_MEMORY_COUNTERS>(), n) != 0 && b.PrivateUsage > 0)
                .then_some((b.PrivateUsage as u64, false))
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{Clase, Sitio};
    use std::fs::Metadata;
    use std::path::{Path, PathBuf};

    pub fn preparar() {}

    pub fn es_oculto(nombre: &std::ffi::OsStr, _m: &Metadata) -> bool {
        nombre.as_encoded_bytes().first() == Some(&b'.')
    }

    pub fn solo_en_la_nube(_m: &Metadata) -> bool {
        false
    }

    pub fn puede_estar(ruta: &Path) -> bool {
        ruta.is_dir()
    }

    pub fn espacio_libre(_: &Path) -> Option<u64> {
        None
    }

    pub fn carpetas_del_sistema() -> Vec<PathBuf> {
        ["/proc", "/sys", "/dev", "/usr"].map(PathBuf::from).to_vec()
    }

    pub fn hora_local(unix: i64) -> Option<(i32, u32, u32, u32, u32)> {
        // Fecha civil a partir de los dias desde 1970 (UTC).
        let (dias, s) = (unix.div_euclid(86_400), unix.rem_euclid(86_400));
        let z = dias + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let mes = if mp < 10 { mp + 3 } else { mp - 9 };
        let ano = yoe + era * 400 + i64::from(mes <= 2);
        Some((ano as i32, mes as u32, (doy - (153 * mp + 2) / 5 + 1) as u32, (s / 3600) as u32, (s % 3600 / 60) as u32))
    }

    pub fn inicio() -> PathBuf {
        std::env::var_os("HOME").map_or_else(|| "/".into(), PathBuf::from)
    }

    pub fn descargas() -> Option<PathBuf> {
        Some(inicio().join("Descargas"))
    }

    pub fn sitios() -> Vec<Sitio> {
        let s = |nombre: &str, ruta: PathBuf, clase, icono| Sitio { nombre: nombre.into(), ruta, detalle: String::new(), clase, uso: 0.0, espacio: (0, 0), icono };
        let mut v = vec![s("Inicio", inicio(), Clase::Carpeta, 13)];
        // Para probar en Linux la barra lateral con carpetas y discos, como en Windows.
        for (i, n) in ["Escritorio", "Descargas", "Documentos", "Imágenes", "Música", "Vídeos"].into_iter().enumerate() {
            if inicio().join(n).is_dir() {
                v.push(s(n, inicio().join(n), Clase::Carpeta, 14 + i as i32));
            }
        }
        let varias = v.len() > 1;
        v.push(s("Recientes", PathBuf::new(), Clase::Recientes, 65));
        v.push(s("Papelera", crate::papelera::PAPELERA.into(), Clase::Papelera, 43));
        v.push(s(super::EQUIPO, super::EQUIPO.into(), Clase::Equipo, 70));
        const GB: u64 = 1 << 30;
        v.push(Sitio { detalle: if varias { "128 GB libres de 476 GB".into() } else { String::new() }, uso: if varias { 0.73 } else { 0.0 }, espacio: if varias { (128 * GB, 476 * GB) } else { (0, 0) }, ..s("Sistema (/)", "/".into(), Clase::Disco, 20) });
        if varias {
            v.push(Sitio { detalle: "925 GB libres de 1,8 TB".into(), uso: 0.5, espacio: (925 * GB, 1863 * GB), ..s("Nuevo vol (/usr)", "/usr".into(), Clase::Disco, 20) });
            v.push(Sitio { detalle: "41 GB libres de 466 GB".into(), uso: 0.91, espacio: (41 * GB, 466 * GB), ..s("NVME (/opt)", "/opt".into(), Clase::Disco, 20) });
            v.push(s("Red (/mnt)", "/mnt".into(), Clase::Disco, 22));
        }
        v
    }

    pub fn discos() -> u32 {
        0
    }

    pub fn abrir(ruta: &Path) -> bool {
        // En las pruebas no se abre nada de verdad.
        cfg!(test) || std::process::Command::new("xdg-open").arg(ruta).spawn().is_ok()
    }

    pub fn abrir_con(_: &Path) {}
    pub fn propiedades(_: &Path) {}
    pub fn como_administrador(_: &Path) {}
    pub fn imprimir(_: &Path) -> bool { true }
    pub fn expulsar(_: &Path) -> bool { true }
    pub fn poner_fondo(_: &Path) -> bool { true }
    pub fn acceso_directo(de: &Path, en: &Path) -> bool {
        std::os::unix::fs::symlink(de, en).is_ok()
    }
    pub fn menu(_: i32, _: i32, _: &Path, _: &[PathBuf]) {}
    pub fn en_windows(_: &Path) {}
    pub fn terminal(_: &Path) -> bool {
        true
    }

    pub fn mover_sin_pisar(de: &Path, a: &Path) -> std::io::Result<()> {
        if crate::archivos::existe(a) {
            return Err(std::io::ErrorKind::AlreadyExists.into());
        }
        std::fs::rename(de, a)
    }

    // En Linux los archivos copiados solo sirven dentro de la app: es para las pruebas.
    static COPIADO: std::sync::Mutex<Option<(Vec<PathBuf>, bool)>> = std::sync::Mutex::new(None);

    pub fn copiar_rutas(rutas: &[PathBuf], cortar: bool) -> bool {
        *COPIADO.lock().unwrap() = Some((rutas.to_vec(), cortar));
        true
    }
    pub fn copiar_texto(_: &str) -> bool {
        true
    }
    pub fn copiado() -> Option<(Vec<PathBuf>, bool)> {
        COPIADO.lock().unwrap().clone()
    }
    pub fn hay_copiado() -> bool {
        COPIADO.lock().unwrap().is_some()
    }
    pub fn vaciar_copiado() {
        *COPIADO.lock().unwrap() = None;
    }

    pub fn memoria() -> Option<(u64, bool)> {
        let t = std::fs::read_to_string("/proc/self/smaps_rollup").ok()?;
        let kb: u64 = t.lines().filter(|l| l.starts_with("Private_Clean") || l.starts_with("Private_Dirty"))
            .filter_map(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).sum();
        Some((kb * 1024, true))
    }
}

pub use imp::*;
