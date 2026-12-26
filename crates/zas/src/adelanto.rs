//! Pinta la primera foto mientras se termina de decodificar. La ventana ya está mostrada, pero tapada:
//! nadie la ve hasta que la foto está entera.

use crate::gdi;
use crate::tiempos::marcar;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use zas_nucleo::{Mapa, Parte};

struct Adelanto {
    lugar: Lugar,
    /// Tamaño de la foto que se viene pintando, y cuántas filas van.
    foto: (usize, usize),
    filas: usize,
    pintando: Duration,
    veces: usize,
    estrenadas: usize,
}

enum Lugar {
    /// La foto suele empezar a salir antes de que exista la ventana.
    Falta,
    Ventana(isize, (usize, usize)),
    /// Desde acá la ventana es de quien la muestra.
    Cerrado,
}

static ADELANTO: Mutex<Adelanto> = Mutex::new(Adelanto {
    lugar: Lugar::Falta,
    foto: (0, 0),
    filas: 0,
    pintando: Duration::ZERO,
    veces: 0,
    estrenadas: 0,
});
static HAY_LUGAR: Condvar = Condvar::new();
/// Ya hay algo para pintar.
static LLEGO: AtomicBool = AtomicBool::new(false);

fn tomar() -> MutexGuard<'static, Adelanto> {
    ADELANTO.lock().unwrap_or_else(|e| e.into_inner())
}

/// Dónde pintar, con su tamaño, o `None` si no hay que adelantar nada. Hay que llamarla siempre: hasta
/// entonces, la foto espera.
pub fn empezar(ventana: Option<(HWND, (usize, usize))>) {
    tomar().lugar =
        ventana.map_or(Lugar::Cerrado, |(hwnd, tamano)| Lugar::Ventana(hwnd.0 as isize, tamano));
    HAY_LUGAR.notify_all();
}

/// Windows recién consigue la memoria de una ventana cuando se pinta en ella, y a pantalla completa eso
/// tarda más que copiar la foto. Conviene hacerlo mientras se la espera; apenas llega, se deja.
pub fn estrenar() {
    const FILAS: usize = 32;
    for y in (0..).step_by(FILAS) {
        let mut a = tomar();
        let Lugar::Ventana(hwnd, tamano) = a.lugar else { return };
        if y >= tamano.1 || LLEGO.load(Ordering::Relaxed) {
            return;
        }
        gdi::vaciar_filas(HWND(hwnd as _), tamano.0, y, FILAS);
        a.estrenadas = tamano.1.min(y + FILAS);
    }
}

/// La foto está lista, o al menos una parte.
pub fn llego() {
    LLEGO.store(true, Ordering::Relaxed);
}

pub fn pintar(p: Parte) {
    llego();
    let a = tomar();
    if a.veces == 0 {
        marcar("parte");
    }
    let mut a = HAY_LUGAR
        .wait_while(a, |a| matches!(a.lugar, Lugar::Falta))
        .unwrap_or_else(|e| e.into_inner());
    let Lugar::Ventana(hwnd, tamano) = a.lugar else { return };
    if p.ancho > tamano.0 || p.alto > tamano.1 {
        return;
    }
    let empezo = Instant::now();
    gdi::pintar_filas(HWND(hwnd as _), tamano, &p);
    a.pintando += empezo.elapsed();
    a.veces += 1;
    a.foto = (p.ancho, p.alto);
    a.filas += p.pixeles.len() / (p.ancho * 4);
}

/// Cuánto tiempo se fue en pintar, en cuántas partes, y cuántas filas de la ventana se estrenaron antes.
pub fn costo() -> (Duration, usize, usize) {
    let a = tomar();
    (a.pintando, a.veces, a.estrenadas)
}

/// Deja de pintar. `true` si esta foto ya quedó entera en una ventana de este tamaño.
pub fn terminar(foto: Option<&Mapa>, ventana: (usize, usize)) -> bool {
    let mut a = tomar();
    let lugar = std::mem::replace(&mut a.lugar, Lugar::Cerrado);
    matches!(lugar, Lugar::Ventana(_, t) if t == ventana)
        && foto.is_some_and(|m| (m.ancho, m.alto) == a.foto && m.alto == a.filas)
}
