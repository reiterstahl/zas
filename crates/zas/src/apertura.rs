//! Efecto opcional: la foto crece desde donde se hizo doble clic mientras el escritorio se apaga.
//!
//! Lo dibujan dos ventanas de paso, sin esperar a la GPU: un telón liso que gana opacidad y la
//! foto encima. Al terminar, la ventana de Zas aparece debajo con lo mismo y las dos se van.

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

pub fn volar(
    pantalla: RECT,
    desde: POINT,
    mapa: &Mapa,
    densidad: f32,
    dura: Duration,
) -> Result<Apertura> {
    let (w, h) = (mapa.ancho as f64, mapa.alto as f64);
    let (ancho, alto) = (pantalla.right - pantalla.left, pantalla.bottom - pantalla.top);
    let a = Apertura { telon: crear_de_paso(&pantalla)?, foto: crear_de_paso(&RECT::default())? };
    let mut lienzo = Lienzo::nuevo(mapa.ancho, mapa.alto)?;
    // Muy achicada, la foto completa titilaría: para el comienzo alcanza con su mitad.
    let mitad =
        (mapa.ancho > 1 && mapa.alto > 1).then(|| reducir(mapa, mapa.ancho / 2, mapa.alto / 2));

    let inicial = (MINIATURA * densidad as f64 / h).min(0.4);
    let centro_final = (
        pantalla.left as f64 + ((ancho - w as i32) / 2) as f64 + w / 2.0,
        pantalla.top as f64 + ((alto - h as i32) / 2) as f64 + h / 2.0,
    );
    let comienzo = Instant::now();
    loop {
        let t = (comienzo.elapsed().as_secs_f64() / dura.as_secs_f64()).min(1.0);
        // Sale rápido y frena al llegar.
        let avance = 1.0 - (1.0 - t).powi(3);
        let entre = |de: f64, a: f64| de + (a - de) * avance;
        let escala = entre(inicial, 1.0);
        let (fw, fh) = ((w * escala).round().max(1.0), (h * escala).round().max(1.0));
        let tamano = (fw as usize, fh as usize);
        let fuente = mitad.as_ref().filter(|_| escala <= 0.5).unwrap_or(mapa);
        estirar(fuente, lienzo.pixeles(), mapa.ancho, tamano);
        let esquina = POINT {
            x: (entre(desde.x as f64, centro_final.0) - fw / 2.0).round() as i32,
            y: (entre(desde.y as f64, centro_final.1) - fh / 2.0).round() as i32,
        };
        con_opacidad(a.telon, (avance * 255.0) as u8);
        lienzo.mostrar(a.foto, esquina, tamano)?;
        esperar_composicion();
        if t >= 1.0 {
            return Ok(a);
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
