#![windows_subsystem = "windows"]
//! Zas: abre una foto lo antes posible y deja recorrer su carpeta.
//!
//! `zas [foto] [--efecto ms] [--pintor gdi|traslucido|efecto] [--tiempos archivo.txt]`
//!
//! El primer cuadro se pinta con GDI, que no espera a la tarjeta gráfica. La GPU se prepara
//! después y toma el control para el zoom. El efecto y el fondo traslúcido necesitan al compositor:
//! empiezan con una gráfica provisional, por procesador. `--pintor` ignora las preferencias, para medir.
//! `--efecto` fija la duración del efecto de apertura, o lo apaga con 0, sin mirar la preferencia.
//! `--preparar`, solo, termina enseguida: ver `preparar.rs`.
//! `--demora-gpu ms` simula una tarjeta gráfica lenta para arrancar; es para las pruebas.

#[cfg(windows)]
mod adelanto;
#[cfg(windows)]
mod apertura;
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod compositor;
#[cfg(windows)]
mod dinamico;
#[cfg(windows)]
mod gdi;
#[cfg(windows)]
mod gpu;
#[cfg(windows)]
mod idioma;
#[cfg(windows)]
mod menu;
#[cfg(windows)]
mod portapapeles;
mod preferencias;
#[cfg(windows)]
mod preparar;
#[cfg(windows)]
mod sistema;
#[cfg(windows)]
mod tiempos;
#[cfg(windows)]
mod ventana;

#[cfg(windows)]
fn main() {
    if preparar::es_la_tarea() {
        return;
    }
    #[cfg(target_env = "gnu")]
    zas_nucleo::proteger_la_pila();
    zas_nucleo::usar_sistema(sistema::abrir);
    ventana::ejecutar();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Zas solo funciona en Windows por ahora.");
}
