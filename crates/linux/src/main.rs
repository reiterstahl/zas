//! Zas para Linux.
//!
//! `zas-linux [--x11 | --wayland] [--tiempos archivo.txt] [foto]`
//!
//! Sin elegir, usa Wayland si la sesión lo ofrece, y si no, X11.

#[cfg(target_os = "linux")]
mod app;
#[cfg(target_os = "linux")]
mod elegir;
#[cfg(target_os = "linux")]
mod evento;
#[cfg(target_os = "linux")]
mod idioma;
#[cfg(target_os = "linux")]
mod letras;
#[cfg(target_os = "linux")]
mod logo;
#[cfg(target_os = "linux")]
mod memoria;
#[cfg(target_os = "linux")]
mod menu;
#[cfg(target_os = "linux")]
mod pintar;
#[cfg(target_os = "linux")]
mod portapapeles;
#[cfg(target_os = "linux")]
mod preferencias;
#[cfg(target_os = "linux")]
mod sistema;
#[cfg(target_os = "linux")]
mod teclado;
#[cfg(target_os = "linux")]
mod tiempos;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(target_os = "linux")]
fn main() {
    let mut tiempos = tiempos::Tiempos::nuevos();
    let (mut foto, mut con) = (None, None);
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--x11") => con = Some(false),
            Some("--wayland") => con = Some(true),
            Some("--tiempos") => tiempos.archivo = args.next().map(Into::into),
            Some("--version") => return println!("Zas {}", env!("CARGO_PKG_VERSION")),
            Some("--") => foto = foto.or(args.next()),
            // Con varias, se abre la primera: las demás suelen ser de la misma carpeta.
            _ => foto = foto.or(Some(a)),
        }
    }
    let foto = foto.map(|f| {
        let ruta = f.to_str().and_then(elegir::de_uri).unwrap_or(f.into());
        // Con la ruta entera se puede leer la carpeta.
        std::path::absolute(&ruta).unwrap_or(ruta)
    });
    zas_nucleo::usar_sistema(sistema::abrir);
    if let Err(e) = abrir(con, foto, tiempos) {
        eprintln!("Zas: {e}");
        std::process::exit(1);
    }
    // Sin esperar a los hilos que estén leyendo fotos vecinas.
    std::process::exit(0);
}

#[cfg(target_os = "linux")]
fn abrir(
    con_wayland: Option<bool>,
    foto: Option<std::path::PathBuf>,
    mut tiempos: tiempos::Tiempos,
) -> evento::Res<()> {
    // Nadie pidió una foto: la bienvenida va siempre en ventana.
    let en_ventana = foto.is_none() || preferencias::abrir_en_ventana();
    let wayland = con_wayland.unwrap_or_else(|| std::env::var_os("WAYLAND_DISPLAY").is_some());
    let mut ventana: Option<Box<dyn evento::Ventana>> = None;
    if wayland {
        match wayland::Wayland::conectar(en_ventana) {
            Ok(v) => ventana = Some(Box::new(v)),
            Err(e) if con_wayland.is_some() || std::env::var_os("DISPLAY").is_none() => {
                return Err(e);
            }
            Err(_) => {}
        }
    }
    let ventana = match ventana {
        Some(v) => v,
        None => Box::new(x11::X11::conectar(en_ventana)?),
    };
    tiempos.marcar("conectado");
    app::correr(ventana, foto, tiempos)
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Esta versión de Zas es para Linux.");
}
