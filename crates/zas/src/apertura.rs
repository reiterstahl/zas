//! Efecto opcional: la foto crece desde donde se hizo doble clic mientras el fondo se apaga.
//!
//! Normalmente lo anima el compositor de Windows (ver `compositor`). Acá están el recorrido y la
//! versión de reserva, que calcula cada cuadro con el procesador en dos ventanas de paso.

use crate::ventana::{con_opacidad, crear_de_paso, destruir, esperar_composicion};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;
use zas_nucleo::{Mapa, estirar, reducir};

pub const DURACION: Duration = Duration::from_millis(220);
/// Alto inicial de la foto a 96 ppp: más o menos lo que mide una miniatura del Explorador.
const MINIATURA: f64 = 96.0;

/// Las ventanas de paso siguen a la vista hasta que esto se suelta.
pub struct Apertura {
    telon: HWND,
    foto: HWND,
}

impl Drop for Apertura {
    fn drop(&mut self) {
        // Primero que se componga la ventana de abajo: así el relevo no se nota.
        esperar_composicion();
        destruir(self.foto);
        destruir(self.telon);
    }
}

/// De dónde sale la foto y dónde termina. Las coordenadas son de pantalla o de la ventana, según
/// quién lo use.
pub struct Vuelo {
    /// Lugar que va a ocupar la ventana de Zas, sin sus bordes.
    pub area: RECT,
    pub desde: POINT,
    pub densidad: f32,
    pub dura: Duration,
}

/// Esquina superior izquierda y escala de la foto.
#[derive(Clone, Copy)]
pub struct Pose {
    pub x: f64,
    pub y: f64,
    pub escala: f64,
}

impl Vuelo {
    /// Pasa a coordenadas de la ventana. La foto sale de adentro: lo de afuera no se vería.
    pub fn en_ventana(mut self) -> Self {
        let a = self.area;
        self.area = RECT { left: 0, top: 0, right: a.right - a.left, bottom: a.bottom - a.top };
        self.desde.x = (self.desde.x - a.left).clamp(0, self.area.right);
        self.desde.y = (self.desde.y - a.top).clamp(0, self.area.bottom);
        self
    }

    pub fn extremos(&self, mapa: &Mapa) -> (Pose, Pose) {
        let (w, h) = (mapa.ancho as f64, mapa.alto as f64);
        let (ancho, alto) = (self.area.right - self.area.left, self.area.bottom - self.area.top);
        let escala = (MINIATURA * self.densidad as f64 / h).min(0.4);
        let inicial = Pose {
            x: self.desde.x as f64 - w * escala / 2.0,
            y: self.desde.y as f64 - h * escala / 2.0,
            escala,
        };
        // El mismo lugar, al píxel, donde la va a dejar la ventana.
        let x = self.area.left + (ancho - mapa.ancho as i32) / 2;
        let y = self.area.top + (alto - mapa.alto as i32) / 2;
        (inicial, Pose { x: x as f64, y: y as f64, escala: 1.0 })
    }
}

fn frenar(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(3)
}

pub fn volar(v: &Vuelo, mapa: &Mapa, color: [u8; 3]) -> Result<Apertura> {
    let (de, a) = v.extremos(mapa);
    let telon = crear_de_paso(&v.area, color)?;
    let foto = crear_de_paso(&RECT::default(), color).inspect_err(|_| destruir(telon))?;
    let apertura = Apertura { telon, foto };
    let mut lienzo = Lienzo::nuevo(mapa.ancho, mapa.alto)?;
    // Muy achicada, la foto completa titilaría: para el comienzo alcanza con su mitad.
    let mitad =
        (mapa.ancho > 1 && mapa.alto > 1).then(|| reducir(mapa, mapa.ancho / 2, mapa.alto / 2));
    let comienzo = Instant::now();
    loop {
        let t = (comienzo.elapsed().as_secs_f64() / v.dura.as_secs_f64()).min(1.0);
        let avance = frenar(t);
        let entre = |de: f64, a: f64| de + (a - de) * avance;
        let escala = entre(de.escala, a.escala);
        let lado = |l: usize| (l as f64 * escala).round().max(1.0) as usize;
        let tamano = (lado(mapa.ancho), lado(mapa.alto));
        let fuente = mitad.as_ref().filter(|_| escala <= 0.5).unwrap_or(mapa);
        estirar(fuente, lienzo.pixeles(), mapa.ancho, tamano);
        let esquina =
            POINT { x: entre(de.x, a.x).round() as i32, y: entre(de.y, a.y).round() as i32 };
        con_opacidad(telon, (avance * 255.0) as u8);
        lienzo.mostrar(foto, esquina, tamano)?;
        esperar_composicion();
        if t >= 1.0 {
            return Ok(apertura);
        }
    }
}

/// Mapa de bits compartido con GDI, donde se arma cada cuadro.
struct Lienzo {
    dc: HDC,
    mapa: HBITMAP,
    puntos: *mut u8,
    bytes: usize,
}

impl Lienzo {
    fn nuevo(ancho: usize, alto: usize) -> Result<Self> {
        let info = crate::gdi::describir(ancho, alto);
        let mut puntos = std::ptr::null_mut();
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mapa = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut puntos, None, 0)
                .inspect_err(|_| _ = DeleteDC(dc))?;
            SelectObject(dc, mapa.into());
            Ok(Self { dc, mapa, puntos: puntos.cast(), bytes: ancho * alto * 4 })
        }
    }

    fn pixeles(&mut self) -> &mut [u8] {
        unsafe {
            // GDI no debe tener nada en cola sobre esta memoria mientras se escribe.
            _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.puntos, self.bytes)
        }
    }

    /// Cambia lugar, tamaño y contenido de la ventana en un solo paso.
    fn mostrar(&self, hwnd: HWND, esquina: POINT, (w, h): (usize, usize)) -> Result<()> {
        let mezcla = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            ..Default::default()
        };
        let tamano = SIZE { cx: w as i32, cy: h as i32 };
        let origen = POINT::default();
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&esquina),
                Some(&tamano),
                Some(self.dc),
                Some(&origen),
                COLORREF(0),
                Some(&mezcla),
                ULW_ALPHA,
            )
        }
    }
}

impl Drop for Lienzo {
    fn drop(&mut self) {
        unsafe {
            _ = DeleteDC(self.dc);
            _ = DeleteObject(self.mapa.into());
        }
    }
}
