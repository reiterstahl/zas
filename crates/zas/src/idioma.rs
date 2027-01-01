//! Todos los textos que ve la gente, en español y en inglés.

use crate::preferencias;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use zas_nucleo::{Error, Formato};

/// Lo elegido en el menú.
#[derive(Clone, Copy, PartialEq)]
pub enum Idioma {
    /// El de Windows: español si está en español, y si no, inglés.
    Automatico,
    Espanol,
    Ingles,
}

pub struct Textos {
    pub invitacion: &'static str,
    pub aviso_menu: &'static str,
    pub sin_guardar: &'static str,
    pub sin_translucido: &'static str,
    pub efecto_si: &'static str,
    pub efecto_no: &'static str,
    pub prepara_si: &'static str,
    pub prepara_no: &'static str,
    pub sin_tarea: &'static str,
    pub copiando: &'static str,
    pub copiada: &'static str,
    pub sin_copiar: &'static str,
    pub repite_si: &'static str,
    pub repite_no: &'static str,
    pub abriran_como_ultima: &'static str,
    pub abriran_completas: &'static str,
    pub abriran_en_ventana: &'static str,
    pub sin_ventana: &'static str,

    pub ver_en_ventana: &'static str,
    pub ver_completa: &'static str,
    pub abrir_otra: &'static str,
    pub copiar: &'static str,
    pub girar: &'static str,
    pub repetir: &'static str,
    pub transparencia: &'static str,
    pub transparencias: [&'static str; 5],
    pub color: &'static str,
    pub colores: [&'static str; 4],
    pub otro_color: &'static str,
    pub al_abrir: &'static str,
    pub modos: [&'static str; 3],
    pub efecto: &'static str,
    pub preparar: &'static str,
    /// Lo que se lee en el Programador de tareas de Windows.
    pub tarea: &'static str,
    pub idioma: &'static str,
    pub idioma_automatico: &'static str,
    pub cerrar: &'static str,
    pub ver_si_hay_nueva: &'static str,
    /// La versión va después del «#»: el navegador no se la manda a nadie.
    pub pagina_version: &'static str,
    pub sin_navegador: &'static str,
    pub sin_tienda: &'static str,

    pub filtro_imagenes: &'static str,
    pub filtro_todos: &'static str,

    no_se_pudo_abrir: &'static str,
    no_esta: &'static str,
    sin_permiso: &'static str,
    danada: &'static str,
    muy_grande: &'static str,
    falta_heic: &'static str,
    falta_avif: &'static str,
    por_ciento: &'static str,
}

static ESPANOL: Textos = Textos {
    invitacion: "Soltá una imagen acá, o hacé clic para elegirla",
    aviso_menu: "Clic derecho: ventana, fondo y más opciones",
    sin_guardar: "No se pudo guardar la preferencia",
    sin_translucido: "Esta PC no admite el fondo traslúcido",
    efecto_si: "Efecto de apertura: activado",
    efecto_no: "Efecto de apertura: desactivado",
    prepara_si: "La primera foto del día abrirá más rápido",
    prepara_no: "La primera foto ya no se prepara",
    sin_tarea: "Windows no dejó cambiar la tarea",
    copiando: "Copiando la imagen…",
    copiada: "Imagen copiada",
    sin_copiar: "No se pudo copiar la imagen",
    repite_si: "La animación se repite",
    repite_no: "La animación se ve una sola vez",
    abriran_como_ultima: "Las fotos se abrirán como la última vez",
    abriran_completas: "Las fotos se abrirán a pantalla completa",
    abriran_en_ventana: "Las fotos se abrirán en ventana",
    sin_ventana: "Zas no pudo abrir su ventana.",

    ver_en_ventana: "Ver en ventana\tF",
    ver_completa: "Ver a pantalla completa\tF",
    abrir_otra: "Abrir otra imagen…\tCtrl+O",
    copiar: "Copiar la imagen\tCtrl+C",
    girar: "Girar\tR",
    repetir: "Repetir la animación",
    transparencia: "Transparencia del fondo",
    transparencias: ["Ninguna", "Poca (20 %)", "Media (40 %)", "Mucha (60 %)", "Máxima (80 %)"],
    color: "Color del fondo",
    colores: ["Tinta de Zas", "Negro", "Gris", "Blanco"],
    otro_color: "Otro color…",
    al_abrir: "Al abrir una foto",
    modos: ["Como la última vez", "Siempre a pantalla completa", "Siempre en ventana"],
    efecto: "Efecto de apertura\tE",
    preparar: "Preparar la primera foto",
    tarea: "Ejecuta Zas un instante al iniciar sesión y cuando se actualiza el antivirus, para que la primera foto abra más rápido. Se quita desde el menú de Zas.",
    idioma: "Idioma (Language)",
    idioma_automatico: "El de Windows",
    cerrar: "Cerrar\tEsc",
    ver_si_hay_nueva: "Ver si hay una nueva",
    pagina_version: concat!("https://zas.centeran.com/es/version/#", env!("CARGO_PKG_VERSION")),
    sin_navegador: "No se pudo abrir el navegador",
    sin_tienda: "No se pudo abrir la Microsoft Store",

    filtro_imagenes: "Imágenes",
    filtro_todos: "Todos los archivos",

    no_se_pudo_abrir: "No se pudo abrir",
    no_esta: "el archivo ya no está",
    sin_permiso: "no hay permiso para leer el archivo",
    danada: "el archivo está dañado o no es una imagen compatible",
    muy_grande: "la imagen es demasiado grande",
    falta_heic: "a Windows le falta un complemento\n\
        Instalá «HEIF Image Extension» y «HEVC Video Extensions» desde Microsoft Store",
    falta_avif: "a Windows le falta un complemento\n\
        Instalá «HEIF Image Extension» y «AV1 Video Extension» desde Microsoft Store",
    por_ciento: " %",
};

static INGLES: Textos = Textos {
    invitacion: "Drop an image here, or click to choose one",
    aviso_menu: "Right-click for window, background and more options",
    sin_guardar: "Your preference could not be saved",
    sin_translucido: "This PC does not support the translucent background",
    efecto_si: "Opening effect: on",
    efecto_no: "Opening effect: off",
    prepara_si: "The first photo of the day will open faster",
    prepara_no: "The first photo is no longer prepared",
    sin_tarea: "Windows did not allow changing the task",
    copiando: "Copying the image…",
    copiada: "Image copied",
    sin_copiar: "The image could not be copied",
    repite_si: "The animation repeats",
    repite_no: "The animation plays once",
    abriran_como_ultima: "Photos will open the way you last used",
    abriran_completas: "Photos will open in full screen",
    abriran_en_ventana: "Photos will open in a window",
    sin_ventana: "Zas could not open its window.",

    ver_en_ventana: "View in a window\tF",
    ver_completa: "View full screen\tF",
    abrir_otra: "Open another image…\tCtrl+O",
    copiar: "Copy the image\tCtrl+C",
    girar: "Rotate\tR",
    repetir: "Repeat the animation",
    transparencia: "Background transparency",
    transparencias: ["None", "Low (20%)", "Medium (40%)", "High (60%)", "Maximum (80%)"],
    color: "Background color",
    colores: ["Zas ink", "Black", "Gray", "White"],
    otro_color: "Other color…",
    al_abrir: "When opening a photo",
    modos: ["Same as last time", "Always full screen", "Always in a window"],
    efecto: "Opening effect\tE",
    preparar: "Prepare the first photo",
    tarea: "Runs Zas for an instant when you sign in and when the antivirus updates, so the first photo opens faster. Turn it off from the Zas menu.",
    idioma: "Language (Idioma)",
    idioma_automatico: "Same as Windows",
    cerrar: "Close\tEsc",
    ver_si_hay_nueva: "Check for a newer one",
    pagina_version: concat!("https://zas.centeran.com/version/#", env!("CARGO_PKG_VERSION")),
    sin_navegador: "Could not open the browser",
    sin_tienda: "Could not open the Microsoft Store",

    filtro_imagenes: "Images",
    filtro_todos: "All files",

    no_se_pudo_abrir: "Could not open",
    no_esta: "the file is no longer there",
    sin_permiso: "you don't have permission to read the file",
    danada: "the file is damaged or is not a supported image",
    muy_grande: "the image is too large",
    falta_heic: "Windows is missing an add-on\n\
        Install “HEIF Image Extension” and “HEVC Video Extensions” from the Microsoft Store",
    falta_avif: "Windows is missing an add-on\n\
        Install “HEIF Image Extension” and “AV1 Video Extension” from the Microsoft Store",
    por_ciento: "%",
};

/// 0 mientras nadie necesite un texto: la primera foto no paga por averiguarlo.
static ACTUAL: AtomicU8 = AtomicU8::new(0);

pub fn textos() -> &'static Textos {
    match ACTUAL.load(Ordering::Relaxed) {
        0 => {
            aplicar(preferencias::idioma());
            textos()
        }
        1 => &ESPANOL,
        _ => &INGLES,
    }
}

pub fn aplicar(i: Idioma) {
    const PRINCIPAL: u16 = 0x3FF; // el resto de los bits es la variante regional
    const ES: u16 = 0x0A;
    let espanol = match i {
        Idioma::Automatico => unsafe { GetUserDefaultUILanguage() & PRINCIPAL == ES },
        Idioma::Espanol => true,
        Idioma::Ingles => false,
    };
    ACTUAL.store(if espanol { 1 } else { 2 }, Ordering::Relaxed);
}

pub fn porcentaje(fraccion: f64) -> String {
    format!("{:.0}{}", fraccion * 100.0, textos().por_ciento)
}

pub fn no_se_pudo_abrir(ruta: &Path, e: &Error) -> String {
    let t = textos();
    let nombre = ruta.file_name().unwrap_or(ruta.as_os_str()).to_string_lossy();
    let motivo = match e {
        Error::NoEsta => t.no_esta.into(),
        Error::SinPermiso => t.sin_permiso.into(),
        Error::Danada => t.danada.into(),
        Error::MuyGrande(w, h) => format!("{} ({w}×{h})", t.muy_grande),
        Error::FaltaCodec(Formato::Heic) => t.falta_heic.into(),
        Error::FaltaCodec(Formato::Avif) => t.falta_avif.into(),
        // Lo que diga Windows, que ya viene en el idioma de Windows.
        Error::Lectura(e) => e.clone(),
        Error::Cancelada => String::new(),
    };
    format!("{} {nombre}: {motivo}", t.no_se_pudo_abrir)
}
