//! Pintor del primer cuadro. Solo muestra la foto ajustada; el zoom espera a la GPU.

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::*;
use zas_nucleo::Mapa;

pub fn pintar(hwnd: HWND, (ancho, alto): (usize, usize), mapa: Option<&Mapa>, color: [u8; 3]) {
    let (ancho, alto) = (ancho as i32, alto as i32);
    let (w, h) = mapa.map_or((0, 0), |m| (m.ancho as i32, m.alto as i32));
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
        if let Some(m) = mapa {
            let info = describir(m.ancho, m.alto);
            let datos = m.bgrx.as_ptr().cast();
            SetDIBitsToDevice(
                dc,
                x,
                y,
                w as u32,
                h as u32,
                0,
                0,
                0,
                h as u32,
                datos,
                &info,
                DIB_RGB_COLORS,
            );
        }
        ReleaseDC(Some(hwnd), dc);
    }
}

pub fn colorref(color: [u8; 3]) -> COLORREF {
    let [r, g, b] = color.map(u32::from);
    COLORREF(b << 16 | g << 8 | r)
}

/// Deja la ventana sin nada pintado. Con la transparencia encendida, el negro de GDI es un hueco.
pub fn vaciar(hwnd: HWND, (ancho, alto): (usize, usize)) {
    unsafe {
        let dc = GetDC(Some(hwnd));
        let todo = RECT { left: 0, top: 0, right: ancho as i32, bottom: alto as i32 };
        FillRect(dc, &todo, HBRUSH(GetStockObject(BLACK_BRUSH).0));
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
