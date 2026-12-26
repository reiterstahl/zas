//! Zas para Mac, fase 0: lo mínimo para saber cuánto tarda en aparecer una foto.
//!
//! macOS no pasa la foto como argumento: abre el programa y después le manda un mensaje. La
//! ventana se prepara mientras ese mensaje llega.
//!
//! `-ZasTiempos archivo.txt` anota cuándo se cumple cada etapa. Va con un solo guion porque
//! AppKit intenta abrir como documento cualquier otro argumento.

#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod imagen;
#[cfg(target_os = "macos")]
mod tiempos;

#[cfg(target_os = "macos")]
fn main() {
    app::ejecutar();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Esta versión de Zas es para macOS.");
}
