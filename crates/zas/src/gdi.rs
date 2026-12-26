//! Pintor del primer cuadro. Solo muestra la foto ajustada; el zoom espera a la GPU.

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::*;
use zas_nucleo::{Mapa, Parte};

pub fn pintar(hwnd: HWND, tamano: (usize, usize), mapa: Option<&Mapa>, color: [u8; 3]) {
    pintar_barras(hwnd, tamano, mapa.map_or((0, 0), |m| (m.ancho, m.alto)), color);
    if let Some(m) = mapa {
        let todo = Parte { ancho: m.ancho, alto: m.alto, y: 0, pixeles: &m.bgrx };
        pintar_filas(hwnd, tamano, &todo);
    }
}

/// Lo que queda alrededor de una foto de tamaño `foto`.
pub fn pintar_barras(
    hwnd: HWND,
    (ancho, alto): (usize, usize),
    foto: (usize, usize),
    color: [u8; 3],
) {
    let (ancho, alto) = (ancho as i32, alto as i32);
    let (w, h) = (foto.0 as i32, foto.1 as i32);
    let (x, y) = ((ancho - w) / 2, (alto - h) / 2);
    unsafe {
        let dc = GetDC(Some(hwnd));
        let pincel = CreateSolidBrush(colorref(color));
        // Solo las barras: rellenar todo y pintar encima se vería como un parpadeo.
        for barra in [
            RECT { left: 0, top: 0, right: ancho, bottom: y },
            RECT { left: 0, top: y + h, right: ancho, bottom: alto },
            RECT { left: 0, top: y, right: x, bottom: y + h },
            RECT { left: x + w, top: y, right: ancho, bottom: y + h },
        ] {
            FillRect(dc, &barra, pincel);
        }
        _ = DeleteObject(pincel.into());
        ReleaseDC(Some(hwnd), dc);
    }
}

/// Algunas filas de la foto, en el lugar que les toca. Sirve desde cualquier hilo.
pub fn pintar_filas(hwnd: HWND, (ancho, alto): (usize, usize), p: &Parte) {
    let filas = p.pixeles.len() / (p.ancho * 4);
    let info = describir(p.ancho, filas);
    unsafe {
        let dc = GetDC(Some(hwnd));
        SetDIBitsToDevice(
            dc,
            (ancho as i32 - p.ancho as i32) / 2,
            (alto as i32 - p.alto as i32) / 2 + p.y as i32,
            p.ancho as u32,
            filas as u32,
            0,
            0,
            0,
            filas as u32,
            p.pixeles.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(Some(hwnd), dc);
    }
}

pub fn colorref(color: [u8; 3]) -> COLORREF {
    let [r, g, b] = color.map(u32::from);
    COLORREF(b << 16 | g << 8 | r)
}

/// Deja la ventana sin nada pintado. Con la transparencia encendida, el negro de GDI es un hueco.
pub fn vaciar(hwnd: HWND, (ancho, alto): (usize, usize)) {
    vaciar_filas(hwnd, ancho, 0, alto);
}

pub fn vaciar_filas(hwnd: HWND, ancho: usize, y: usize, filas: usize) {
    unsafe {
        let dc = GetDC(Some(hwnd));
        let r = RECT { left: 0, top: y as i32, right: ancho as i32, bottom: (y + filas) as i32 };
        FillRect(dc, &r, HBRUSH(GetStockObject(BLACK_BRUSH).0));
        ReleaseDC(Some(hwnd), dc);
    }
}

/// Formato de un `Mapa` para GDI.
pub fn describir(ancho: usize, alto: usize) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: ancho as i32,
            biHeight: -(alto as i32), // negativo: la primera fila es la de arriba
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}
