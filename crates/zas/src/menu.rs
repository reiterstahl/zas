//! Menú del clic derecho: lo poco que se puede elegir en Zas, sin ventana de opciones.

use crate::preferencias::{AlAbrir, Aspecto};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};
use zas_nucleo::marca::TINTA;

#[derive(Clone, Copy)]
pub enum Accion {
    AlternarVentana,
    AbrirOtra,
    AlternarEfecto,
    Transparencia(u8),
    Color([u8; 3]),
    OtroColor,
    AlAbrir(AlAbrir),
    Cerrar,
}

/// Lo que hoy está elegido.
pub struct Estado {
    pub completa: bool,
    pub efecto: bool,
    pub aspecto: Aspecto,
    pub al_abrir: AlAbrir,
}

const TRANSPARENCIAS: [(&str, u8); 5] = [
    ("Ninguna", 0),
    ("Poca (20 %)", 20),
    ("Media (40 %)", 40),
    ("Mucha (60 %)", 60),
    ("Máxima (80 %)", 80),
];
const COLORES: [(&str, [u8; 3]); 4] =
    [("Tinta de Zas", TINTA), ("Negro", [0; 3]), ("Gris", [0x80; 3]), ("Blanco", [0xFF; 3])];
const MODOS: [(&str, AlAbrir); 3] = [
    ("Como la última vez", AlAbrir::Ultima),
    ("Siempre a pantalla completa", AlAbrir::Completa),
    ("Siempre en ventana", AlAbrir::Ventana),
];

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

    let modo = if e.completa { "Ver en ventana\tF" } else { "Ver a pantalla completa\tF" };
    renglon(menu, modo, false, Accion::AlternarVentana)?;
    renglon(menu, "Abrir otra imagen…\tCtrl+O", false, Accion::AbrirOtra)?;
    separar()?;
    let s = submenu("Transparencia del fondo")?;
    for (texto, t) in TRANSPARENCIAS {
        renglon(s, texto, e.aspecto.transparencia == t, Accion::Transparencia(t))?;
    }
    let s = submenu("Color del fondo")?;
    for (texto, c) in COLORES {
        renglon(s, texto, e.aspecto.color == c, Accion::Color(c))?;
    }
    let propio = COLORES.iter().all(|c| c.1 != e.aspecto.color);
    renglon(s, "Otro color…", propio, Accion::OtroColor)?;
    let s = submenu("Al abrir una foto")?;
    for (texto, m) in MODOS {
        renglon(s, texto, e.al_abrir == m, Accion::AlAbrir(m))?;
    }
    renglon(menu, "Efecto de apertura\tE", e.efecto, Accion::AlternarEfecto)?;
    separar()?;
    renglon(menu, "Cerrar\tEsc", false, Accion::Cerrar)
}
