//! Los textos de la versión para Mac, en el idioma del sistema.

use objc2_foundation::NSLocale;
use std::path::Path;
use std::sync::OnceLock;
use zas_nucleo::Error;

pub struct Textos {
    pub invitacion: &'static str,
    pub abriendo: &'static str,
    pub ver_en_ventana: &'static str,
    pub ver_completa: &'static str,
    pub abrir_otra: &'static str,
    pub copiar: &'static str,
    pub copiando: &'static str,
    pub copiada: &'static str,
    pub sin_copiar: &'static str,
    pub girar: &'static str,
    pub repetir: &'static str,
    pub repite_si: &'static str,
    pub repite_no: &'static str,
    pub al_abrir: &'static str,
    pub modos: [&'static str; 3],
    pub cerrar: &'static str,
    pub salir: &'static str,
    pub archivo: &'static str,
    pub edicion: &'static str,
    pub ver_si_hay_nueva: &'static str,
    /// La versión va después del «#»: el navegador no se la manda a nadie.
    pub pagina_version: &'static str,
    pub sin_navegador: &'static str,

    no_se_pudo_abrir: &'static str,
    no_esta: &'static str,
    sin_permiso: &'static str,
    danada: &'static str,
    muy_grande: &'static str,
    falta_avif: &'static str,
    por_ciento: &'static str,
}

static ESPANOL: Textos = Textos {
    invitacion: "Hacé clic para elegir una imagen",
    abriendo: "Abriendo…",
    ver_en_ventana: "Ver en ventana",
    ver_completa: "Ver a pantalla completa",
    abrir_otra: "Abrir otra imagen…",
    copiar: "Copiar la imagen",
    copiando: "Copiando la imagen…",
    copiada: "Imagen copiada",
    sin_copiar: "No se pudo copiar la imagen",
    girar: "Girar",
    repetir: "Repetir la animación",
    repite_si: "La animación se repite",
    repite_no: "La animación se ve una sola vez",
    al_abrir: "Al abrir una foto",
    modos: ["Como la última vez", "Siempre a pantalla completa", "Siempre en ventana"],
    cerrar: "Cerrar",
    salir: "Salir de Zas",
    archivo: "Archivo",
    edicion: "Edición",
    ver_si_hay_nueva: "Ver si hay una nueva",
    pagina_version: concat!("https://zas.centeran.com/es/version/#mac-", env!("CARGO_PKG_VERSION")),
    sin_navegador: "No se pudo abrir el navegador",
    no_se_pudo_abrir: "No se pudo abrir",
    no_esta: "el archivo ya no está",
    sin_permiso: "no hay permiso para leer el archivo",
    danada: "el archivo está dañado o no es una imagen compatible",
    muy_grande: "la imagen es demasiado grande",
    falta_avif: "las fotos AVIF necesitan macOS 13 o más nuevo",
    por_ciento: " %",
};

static INGLES: Textos = Textos {
    invitacion: "Click to choose an image",
    abriendo: "Opening…",
    ver_en_ventana: "View in a Window",
    ver_completa: "View Full Screen",
    abrir_otra: "Open Another Image…",
    copiar: "Copy the Image",
    copiando: "Copying the image…",
    copiada: "Image copied",
    sin_copiar: "The image could not be copied",
    girar: "Rotate",
    repetir: "Repeat the Animation",
    repite_si: "The animation repeats",
    repite_no: "The animation plays once",
    al_abrir: "When Opening a Photo",
    modos: ["Same as Last Time", "Always Full Screen", "Always in a Window"],
    cerrar: "Close",
    salir: "Quit Zas",
    archivo: "File",
    edicion: "Edit",
    ver_si_hay_nueva: "Check for a Newer One",
    pagina_version: concat!("https://zas.centeran.com/version/#mac-", env!("CARGO_PKG_VERSION")),
    sin_navegador: "Could not open the browser",
    no_se_pudo_abrir: "Could not open",
    no_esta: "the file is no longer there",
    sin_permiso: "you don't have permission to read the file",
    danada: "the file is damaged or is not a supported image",
    muy_grande: "the image is too large",
    falta_avif: "AVIF photos need macOS 13 or later",
    por_ciento: "%",
};

pub fn textos() -> &'static Textos {
    static ELEGIDO: OnceLock<bool> = OnceLock::new();
    let espanol = ELEGIDO.get_or_init(|| {
        NSLocale::preferredLanguages()
            .firstObject()
            .is_some_and(|i| i.to_string().starts_with("es"))
    });
    if *espanol { &ESPANOL } else { &INGLES }
}

pub fn porcentaje(fraccion: f64) -> String {
    format!("{:.0}{}", fraccion * 100.0, textos().por_ciento)
}

pub fn nombre(ruta: &Path) -> String {
    ruta.file_name().unwrap_or(ruta.as_os_str()).to_string_lossy().into_owned()
}

pub fn no_se_pudo_abrir(ruta: &Path, e: &Error) -> String {
    let t = textos();
    let motivo = match e {
        Error::NoEsta => t.no_esta.into(),
        Error::SinPermiso => t.sin_permiso.into(),
        Error::Danada => t.danada.into(),
        Error::MuyGrande(w, h) => format!("{} ({w}×{h})", t.muy_grande),
        Error::FaltaCodec(_) => t.falta_avif.into(),
        Error::Lectura(e) => e.clone(),
        Error::Cancelada => String::new(),
    };
    format!("{} {}: {motivo}", t.no_se_pudo_abrir, nombre(ruta))
}
