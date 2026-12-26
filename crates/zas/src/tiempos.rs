//! Desglose de lo que tarda el primer cuadro, para `--tiempos`.

use crate::adelanto;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Performance::*;
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::*;
use zas_nucleo::Etapas;

static MARCAS: Mutex<Vec<(&str, i64)>> = Mutex::new(Vec::new());

fn reloj() -> i64 {
    let mut t = 0;
    unsafe { _ = QueryPerformanceCounter(&mut t) };
    t
}

pub fn marcar(etapa: &'static str) {
    MARCAS.lock().unwrap().push((etapa, reloj()));
}

/// Agrega una fila: marcas en ms desde que Windows creó el proceso y duración de cada etapa.
pub fn anotar(archivo: &Path, pintor: &str, etapas: Option<Etapas>) -> std::io::Result<()> {
    let mut por_segundo = 0;
    let desde_creacion = unsafe {
        _ = QueryPerformanceFrequency(&mut por_segundo);
        let [mut creado, mut x, mut y, mut z] = [FILETIME::default(); 4];
        _ = GetProcessTimes(GetCurrentProcess(), &mut creado, &mut x, &mut y, &mut z);
        let entero = |f: FILETIME| ((f.dwHighDateTime as i64) << 32) | f.dwLowDateTime as i64;
        entero(GetSystemTimePreciseAsFileTime()) - entero(creado)
    };
    let ahora = reloj();
    let ms = |t: i64| desde_creacion as f64 / 1e4 - (ahora - t) as f64 * 1e3 / por_segundo as f64;

    let mut fila = pintor.to_string();
    for (etapa, t) in MARCAS.lock().unwrap().iter() {
        fila += &format!(";{etapa}={:.1}", ms(*t));
    }
    if let Some(e) = etapas {
        for (nombre, d) in
            [("leer", e.leer), ("decodificar", e.decodificar), ("ajustar", e.ajustar)]
        {
            fila += &format!(";dura_{nombre}={:.1}", d.as_secs_f64() * 1e3);
        }
    }
    let (pintando, partes, estrenadas) = adelanto::costo();
    fila += &format!(
        ";dura_adelanto={:.1};partes={partes};estrenadas={estrenadas}",
        pintando.as_secs_f64() * 1e3
    );
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(archivo)?;
    writeln!(f, "{fila}")
}
