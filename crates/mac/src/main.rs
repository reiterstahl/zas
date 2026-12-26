//! Zas para Mac.
//!
//! macOS no pasa la foto como argumento: abre el programa y después le manda un mensaje. La
//! ventana se prepara mientras ese mensaje llega.
//!
//! `-ZasTiempos archivo.txt` anota cuándo se cumple cada etapa. Va con un solo guion porque
//! AppKit intenta abrir como documento cualquier otro argumento.

#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod capas;
#[cfg(target_os = "macos")]
mod delegado;
#[cfg(target_os = "macos")]
mod idioma;
#[cfg(target_os = "macos")]
mod imagen;
#[cfg(target_os = "macos")]
mod lienzo;
#[cfg(target_os = "macos")]
mod menu;
#[cfg(target_os = "macos")]
mod preferencias;
#[cfg(target_os = "macos")]
mod sistema;
#[cfg(target_os = "macos")]
mod tiempos;
#[cfg(target_os = "macos")]
mod ventana;

#[cfg(target_os = "macos")]
fn main() {
    zas_nucleo::usar_sistema(sistema::abrir);
    delegado::ejecutar();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Esta versión de Zas es para macOS.");
}
