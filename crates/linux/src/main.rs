//! Zas para Linux, fase 0: lo mínimo para saber cuánto tarda en aparecer una foto.
//!
//! `zas-linux [--x11 | --wayland] [--tiempos archivo.txt] foto`
//!
//! Sin elegir, usa Wayland si la sesión lo ofrece, y si no, X11.

#[cfg(target_os = "linux")]
mod memoria;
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
            _ => foto = Some(std::path::PathBuf::from(a)),
        }
    }
    let Some(foto) = foto else {
        eprintln!("uso: zas-linux [--x11 | --wayland] [--tiempos archivo.txt] foto");
        std::process::exit(2);
    };
    let con = con.unwrap_or_else(|| std::env::var_os("WAYLAND_DISPLAY").is_some());
    let r = if con { wayland::mostrar(foto, tiempos) } else { x11::mostrar(foto, tiempos) };
    if let Err(e) = r {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Esta versión de Zas es para Linux.");
}
