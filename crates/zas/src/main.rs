#![windows_subsystem = "windows"]
//! Fase 0: abre un JPEG a pantalla completa lo antes posible y anota cuánto tardó cada etapa.
//!
//! `zas foto.jpg [--pintor gdi|d3d11] [--tiempos archivo.csv]`

#[cfg(windows)]
mod d3d;
#[cfg(windows)]
mod ventana;

#[cfg(windows)]
fn main() {
    ventana::ejecutar();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Zas solo funciona en Windows por ahora.");
}
