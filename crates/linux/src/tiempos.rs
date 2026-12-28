//! Etapas del arranque, en milisegundos desde que se lanzó el programa.

use std::fmt::Write as _;
use std::path::PathBuf;

pub struct Tiempos {
    inicio: f64,
    etapas: Vec<(&'static str, f64)>,
    pub archivo: Option<PathBuf>,
}

/// El reloj que comparten todos los procesos, en milisegundos.
pub fn reloj() -> f64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec as f64 * 1e3 + t.tv_nsec as f64 / 1e6
}

impl Tiempos {
    /// El medidor anota en `ZAS_LANZADO` cuándo lo lanzó: Linux solo lo sabe de a 10 ms.
    pub fn nuevos() -> Self {
        let lanzado = std::env::var("ZAS_LANZADO").ok().and_then(|t| t.parse().ok());
        let mut t =
            Self { inicio: lanzado.unwrap_or_else(reloj), etapas: Vec::new(), archivo: None };
        t.marcar("inicio");
        t
    }

    pub fn marcar(&mut self, etapa: &'static str) {
        self.etapas.push((etapa, reloj() - self.inicio));
    }

    pub fn guardar(&self) {
        let Some(archivo) = &self.archivo else { return };
        let mut texto = String::new();
        for (etapa, ms) in &self.etapas {
            _ = writeln!(texto, "{etapa} {ms:.1}");
        }
        _ = std::fs::write(archivo, texto);
    }
}
