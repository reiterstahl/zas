#![windows_subsystem = "windows"]
//! Zas: abre una foto lo antes posible y deja recorrer su carpeta.
//!
//! `zas [foto] [--pintor gdi|d3d11] [--tiempos archivo.txt]`
//!
//! El primer cuadro se pinta con GDI, que no espera a la tarjeta gráfica. La GPU se prepara
//! después y toma el control para el zoom. `--pintor d3d11` obliga a esperarla, para comparar.

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod dinamico;
#[cfg(windows)]
mod gdi;
#[cfg(windows)]
mod gpu;
#[cfg(windows)]
mod tiempos;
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
