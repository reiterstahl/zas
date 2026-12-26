//! Etapas del arranque, en milisegundos desde que macOS creó el proceso.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct Tiempos {
    nacimiento: SystemTime,
    etapas: Vec<(&'static str, f64)>,
    archivo: Option<PathBuf>,
}

impl Tiempos {
    pub fn nuevos() -> Self {
        let mut args = std::env::args_os().skip_while(|a| a != "-ZasTiempos");
        Self {
            nacimiento: nacimiento().unwrap_or_else(SystemTime::now),
            etapas: Vec::new(),
            archivo: args.nth(1).map(PathBuf::from),
        }
    }

    pub fn marcar(&mut self, etapa: &'static str) {
        let ms = self.nacimiento.elapsed().unwrap_or_default().as_secs_f64() * 1e3;
        self.etapas.push((etapa, ms));
    }

    pub fn guardar(&self) {
        let Some(archivo) = &self.archivo else { return };
        let mut texto = String::new();
        for (etapa, ms) in &self.etapas {
            _ = writeln!(texto, "{etapa} {ms:.1}");
        }
        _ = std::fs::write(archivo, texto);
        if std::env::args_os().any(|a| a == "-ZasSalir") {
            std::process::exit(0);
        }
    }
}

fn nacimiento() -> Option<SystemTime> {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let bytes = size_of::<libc::proc_bsdinfo>() as i32;
    let leidos = unsafe {
        libc::proc_pidinfo(
            std::process::id() as i32,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast(),
            bytes,
        )
    };
    (leidos == bytes).then(|| {
        UNIX_EPOCH
            + Duration::from_secs(info.pbi_start_tvsec)
            + Duration::from_micros(info.pbi_start_tvusec)
    })
}
