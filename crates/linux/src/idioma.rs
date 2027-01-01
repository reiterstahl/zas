//! Los textos de la versión para Linux, en el idioma del sistema.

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
    pub transparencia: &'static str,
    pub transparencias: [&'static str; 5],
    pub color: &'static str,
    pub colores: [&'static str; 4],
    pub otro_color: &'static str,
    pub solo_en_ventana: &'static str,
    pub sin_traslucido: &'static str,
    pub sin_colores: &'static str,
    pub efecto: &'static str,
    pub efecto_si: &'static str,
    pub efecto_no: &'static str,
    pub al_abrir: &'static str,
    pub modos: [&'static str; 3],
    pub cerrar: &'static str,
    pub ver_si_hay_nueva: &'static str,
    /// La versión va después del «#»: el navegador no se la manda a nadie.
    pub pagina_version: &'static str,
    pub sin_navegador: &'static str,
    pub sin_dialogo: &'static str,
    pub imagenes: &'static str,

    no_se_pudo_abrir: &'static str,
    no_esta: &'static str,
    sin_permiso: &'static str,
    danada: &'static str,
    muy_grande: &'static str,
    falta_codec: &'static str,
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
    transparencia: "Transparencia del fondo",
    transparencias: ["Ninguna", "Poca (20 %)", "Media (40 %)", "Mucha (60 %)", "Máxima (80 %)"],
    color: "Color del fondo",
    colores: ["Tinta de Zas", "Negro", "Gris", "Blanco"],
    otro_color: "Otro color…",
    solo_en_ventana: "La transparencia se ve en ventana, no a pantalla completa",
    sin_traslucido: "Este escritorio no admite el fondo traslúcido",
    sin_colores: "No hay con qué elegir un color",
    efecto: "Efecto de apertura",
    efecto_si: "Efecto de apertura: activado",
    efecto_no: "Efecto de apertura: desactivado",
    al_abrir: "Al abrir una foto",
    modos: ["Como la última vez", "Siempre a pantalla completa", "Siempre en ventana"],
    cerrar: "Cerrar",
    ver_si_hay_nueva: "Ver si hay una nueva",
    pagina_version: concat!(
        "https://zas.centeran.com/es/version/#linux-",
        env!("CARGO_PKG_VERSION")
    ),
    sin_navegador: "No se pudo abrir el navegador",
    sin_dialogo: "No hay con qué elegir archivos: abrí la foto desde su carpeta",
    imagenes: "Imágenes",
    no_se_pudo_abrir: "No se pudo abrir",
    no_esta: "el archivo ya no está",
    sin_permiso: "no hay permiso para leer el archivo",
    danada: "el archivo está dañado o no es una imagen compatible",
    muy_grande: "la imagen es demasiado grande",
    falta_codec: "falta instalar el paquete",
    por_ciento: " %",
};

static INGLES: Textos = Textos {
    invitacion: "Click to choose an image",
    abriendo: "Opening…",
    ver_en_ventana: "View in a window",
    ver_completa: "View full screen",
    abrir_otra: "Open another image…",
    copiar: "Copy the image",
    copiando: "Copying the image…",
    copiada: "Image copied",
    sin_copiar: "The image could not be copied",
    girar: "Rotate",
    repetir: "Repeat the animation",
    repite_si: "The animation repeats",
    repite_no: "The animation plays once",
    transparencia: "Background transparency",
    transparencias: ["None", "Low (20%)", "Medium (40%)", "High (60%)", "Maximum (80%)"],
    color: "Background color",
    colores: ["Zas ink", "Black", "Gray", "White"],
    otro_color: "Other color…",
    solo_en_ventana: "Transparency shows in a window, not in full screen",
    sin_traslucido: "This desktop does not support the translucent background",
    sin_colores: "There is no color chooser",
    efecto: "Opening effect",
    efecto_si: "Opening effect: on",
    efecto_no: "Opening effect: off",
    al_abrir: "When opening a photo",
    modos: ["Same as last time", "Always full screen", "Always in a window"],
    cerrar: "Close",
    ver_si_hay_nueva: "Check for a newer one",
    pagina_version: concat!("https://zas.centeran.com/version/#linux-", env!("CARGO_PKG_VERSION")),
    sin_navegador: "Could not open the browser",
    sin_dialogo: "There is no file chooser: open the photo from its folder",
    imagenes: "Images",
    no_se_pudo_abrir: "Could not open",
    no_esta: "the file is no longer there",
    sin_permiso: "you don't have permission to read the file",
    danada: "the file is damaged or is not a supported image",
    muy_grande: "the image is too large",
    falta_codec: "you need to install the package",
    por_ciento: "%",
};

/// `LANGUAGE` es una lista por orden de gusto y manda sobre las demás, salvo que no haya ningún idioma.
fn es_espanol(variable: impl Fn(&str) -> Option<String>) -> bool {
    let puesta = |v: &str| variable(v).filter(|t| !t.is_empty());
    let idioma = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(puesta).unwrap_or_default();
    if idioma.is_empty() || idioma == "C" || idioma.starts_with("C.") || idioma == "POSIX" {
        return false;
    }
    let lista = puesta("LANGUAGE").unwrap_or(idioma);
    lista == "es" || ["es_", "es:", "es.", "es@"].iter().any(|p| lista.starts_with(p))
}

pub fn textos() -> &'static Textos {
    static ELEGIDO: OnceLock<bool> = OnceLock::new();
    if *ELEGIDO.get_or_init(|| es_espanol(|v| std::env::var(v).ok())) { &ESPANOL } else { &INGLES }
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
        Error::FaltaCodec(f) => format!("{} {}", t.falta_codec, crate::sistema::paquete(*f)),
        Error::Lectura(e) => e.clone(),
        Error::Cancelada => String::new(),
    };
    format!("{} {}: {motivo}", t.no_se_pudo_abrir, nombre(ruta))
}

#[cfg(test)]
mod pruebas {
    use super::es_espanol;

    #[test]
    fn elige_el_idioma_del_sistema() {
        let con = |v: &'static [(&str, &str)]| {
            es_espanol(|n| v.iter().find(|x| x.0 == n).map(|x| x.1.to_string()))
        };
        assert!(con(&[("LANG", "es_CR.UTF-8")]));
        assert!(con(&[("LANG", "en_US.UTF-8"), ("LC_ALL", "es_AR.UTF-8")]));
        assert!(con(&[("LANG", "en_US.UTF-8"), ("LANGUAGE", "es:en")]));
        assert!(!con(&[("LANG", "es_ES.UTF-8"), ("LANGUAGE", "en:es")]));
        assert!(!con(&[("LANG", "C.UTF-8"), ("LANGUAGE", "es")]));
        assert!(!con(&[("LANG", "et_EE.UTF-8")]) && !con(&[]));
    }
}
