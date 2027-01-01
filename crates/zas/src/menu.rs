//! Menú del clic derecho: lo poco que se puede elegir en Zas, sin ventana de opciones.

use crate::idioma::{Idioma, textos};
use crate::preferencias::{AlAbrir, Aspecto};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};
use zas_nucleo::marca::TINTA;

#[derive(Clone, Copy)]
pub enum Accion {
    AlternarVentana,
    AbrirOtra,
    Copiar,
    Girar,
    Repetir,
    AlternarEfecto,
    AlternarPreparar,
    Transparencia(u8),
    Color([u8; 3]),
    OtroColor,
    AlAbrir(AlAbrir),
    Idioma(Idioma),
    Cerrar,
    VerSiHayNueva,
}

/// Lo que hoy está elegido.
pub struct Estado {
    pub hay_foto: bool,
    pub completa: bool,
    /// Nada si la imagen no se mueve.
    pub repite: Option<bool>,
    pub efecto: bool,
    /// Nada en la versión de la Store: a esa, Windows no la revisa cada vez.
    pub prepara: Option<bool>,
    pub aspecto: Aspecto,
    pub al_abrir: AlAbrir,
    pub idioma: Idioma,
}

// En el mismo orden que sus nombres en `Textos`.
const TRANSPARENCIAS: [u8; 5] = [0, 20, 40, 60, 80];
const COLORES: [[u8; 3]; 4] = [TINTA, [0; 3], [0x80; 3], [0xFF; 3]];
const MODOS: [AlAbrir; 3] = [AlAbrir::Ultima, AlAbrir::Completa, AlAbrir::Ventana];

/// Atiende mensajes hasta que se elige algo, así que debe llamarse con `App` libre.
pub fn elegir(hwnd: HWND, donde: POINT, e: &Estado) -> Option<Accion> {
    let mut acciones = Vec::new();
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        // Destruir el principal destruye también los submenús ya colgados.
        let elegido = armar(menu, e, &mut acciones).map(|()| {
            let opciones = TPM_RETURNCMD | TPM_RIGHTBUTTON;
            TrackPopupMenu(menu, opciones, donde.x, donde.y, None, hwnd, None).0 as usize
        });
        _ = DestroyMenu(menu);
        acciones.get(elegido.ok()?.checked_sub(1)?).copied()
    }
}

/// El número de cada renglón es su lugar en `acciones`, contando desde 1.
fn armar(menu: HMENU, e: &Estado, acciones: &mut Vec<Accion>) -> Result<()> {
    let mut renglon = |m: HMENU, texto: &str, marcado: bool, a: Accion| {
        acciones.push(a);
        let marca = if marcado { MF_CHECKED } else { MF_UNCHECKED };
        unsafe { AppendMenuW(m, MF_STRING | marca, acciones.len(), &HSTRING::from(texto)) }
    };
    let submenu = |texto: &str| unsafe {
        let s = CreatePopupMenu()?;
        AppendMenuW(menu, MF_POPUP, s.0 as usize, &HSTRING::from(texto)).map(|()| s)
    };
    let separar = || unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, w!("")) };

    let t = textos();
    let modo = if e.completa { t.ver_en_ventana } else { t.ver_completa };
    renglon(menu, modo, false, Accion::AlternarVentana)?;
    renglon(menu, t.abrir_otra, false, Accion::AbrirOtra)?;
    if e.hay_foto {
        renglon(menu, t.copiar, false, Accion::Copiar)?;
        renglon(menu, t.girar, false, Accion::Girar)?;
    }
    if let Some(si) = e.repite {
        renglon(menu, t.repetir, si, Accion::Repetir)?;
    }
    separar()?;
    let s = submenu(t.transparencia)?;
    for (texto, n) in t.transparencias.into_iter().zip(TRANSPARENCIAS) {
        renglon(s, texto, e.aspecto.transparencia == n, Accion::Transparencia(n))?;
    }
    let s = submenu(t.color)?;
    for (texto, c) in t.colores.into_iter().zip(COLORES) {
        renglon(s, texto, e.aspecto.color == c, Accion::Color(c))?;
    }
    let propio = !COLORES.contains(&e.aspecto.color);
    renglon(s, t.otro_color, propio, Accion::OtroColor)?;
    let s = submenu(t.al_abrir)?;
    for (texto, m) in t.modos.into_iter().zip(MODOS) {
        renglon(s, texto, e.al_abrir == m, Accion::AlAbrir(m))?;
    }
    renglon(menu, t.efecto, e.efecto, Accion::AlternarEfecto)?;
    if let Some(si) = e.prepara {
        renglon(menu, t.preparar, si, Accion::AlternarPreparar)?;
    }
    let s = submenu(t.idioma)?;
    // Cada idioma con su propio nombre: así lo encuentra quien no entiende el actual.
    let idiomas = [
        (t.idioma_automatico, Idioma::Automatico),
        ("Español", Idioma::Espanol),
        ("English", Idioma::Ingles),
    ];
    for (texto, i) in idiomas {
        renglon(s, texto, e.idioma == i, Accion::Idioma(i))?;
    }
    separar()?;
    renglon(menu, t.cerrar, false, Accion::Cerrar)?;
    separar()?;
    let version = format!("Zas {} · {}", env!("CARGO_PKG_VERSION"), t.ver_si_hay_nueva);
    renglon(menu, &version, false, Accion::VerSiHayNueva)
}
