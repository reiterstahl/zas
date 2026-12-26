//! Fotos de prueba deterministas: textura con detalle y ruido, y un bloque magenta en el centro.

use std::path::{Path, PathBuf};
use turbojpeg::{Compressor, Image, PixelFormat, Subsamp};

const TAMANOS: [(&str, usize, usize); 3] =
    [("12mp", 4000, 3000), ("24mp", 6000, 4000), ("45mp", 8256, 5504)];

/// Crea las fotos que falten; sin `todas`, solo la de 24 MP.
pub fn preparar(carpeta: &Path, todas: bool) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(carpeta).map_err(|e| e.to_string())?;
    let guardar = |nombre: &str, crear: &dyn Fn() -> Result<Vec<u8>, String>| {
        let ruta = carpeta.join(format!("zas-{nombre}.jpg"));
        if !ruta.exists() {
            std::fs::write(&ruta, crear()?).map_err(|e| e.to_string())?;
        }
        Ok(ruta)
    };
    let mut fotos = TAMANOS
        .iter()
        .filter(|t| todas || t.0 == "24mp")
        .map(|&(nombre, w, h)| guardar(nombre, &|| crear(w, h)))
        .collect::<Result<Vec<_>, String>>()?;
    if todas {
        let acostada = fotos[0].clone();
        fotos.push(guardar("12mp-vertical", &|| {
            std::fs::read(&acostada).map(vertical).map_err(|e| e.to_string())
        })?);
    }
    Ok(fotos)
}

/// La misma foto como la guarda un celular derecho: acostada, y con el aviso EXIF de que hay que girarla.
fn vertical(mut jpeg: Vec<u8>) -> Vec<u8> {
    let exif =
        b"\xFF\xE1\0\x22Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
    jpeg.splice(2..2, *exif);
    jpeg
}

fn crear(ancho: usize, alto: usize) -> Result<Vec<u8>, String> {
    let mut rgb = vec![0u8; ancho * alto * 3];
    // El bloque ocupa 40 % × 40 %: 16 % de la imagen.
    let (x0, x1) = (ancho * 3 / 10, ancho * 7 / 10);
    let (y0, y1) = (alto * 3 / 10, alto * 7 / 10);
    let mut azar = 0x9E37_79B9u32;
    for (y, fila) in rgb.chunks_exact_mut(ancho * 3).enumerate() {
        for (x, px) in fila.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            azar ^= azar << 13;
            azar ^= azar >> 17;
            azar ^= azar << 5;
            if (x0..x1).contains(&x) && (y0..y1).contains(&y) {
                px.copy_from_slice(&[255, 0, 255]);
                continue;
            }
            let base = textura(x, y);
            let ruido = (azar & 31) as i32 - 16;
            // Verdosa y apagada, para que nada se confunda con el magenta.
            px[0] = (base * 5 / 8 + ruido + 20).clamp(0, 255) as u8;
            px[1] = (base * 6 / 8 + ruido + 50).clamp(0, 255) as u8;
            px[2] = (base * 4 / 8 + ruido + 20).clamp(0, 255) as u8;
        }
    }
    let mut c = Compressor::new().map_err(|e| e.to_string())?;
    c.set_quality(90).map_err(|e| e.to_string())?;
    c.set_subsamp(Subsamp::Sub2x2).map_err(|e| e.to_string())?;
    c.compress_to_vec(Image {
        pixels: rgb.as_slice(),
        width: ancho,
        pitch: ancho * 3,
        height: alto,
        format: PixelFormat::RGB,
    })
    .map_err(|e| e.to_string())
}

/// Ruido suave en varias escalas, parecido al detalle de una foto real.
fn textura(x: usize, y: usize) -> i32 {
    [(256, 90), (64, 70), (16, 50), (4, 30)]
        .iter()
        .map(|&(celda, fuerza)| suave(x, y, celda) * fuerza / 255)
        .sum()
}

fn suave(x: usize, y: usize, celda: usize) -> i32 {
    let punto = |cx: usize, cy: usize| {
        let mut h = (cx as u32).wrapping_mul(0x85EB_CA6B)
            ^ (cy as u32).wrapping_mul(0xC2B2_AE35)
            ^ (celda as u32).wrapping_mul(0x27D4_EB2F);
        h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
        ((h ^ (h >> 13)) & 255) as i32
    };
    let (cx, cy) = (x / celda, y / celda);
    let (fx, fy, c) = ((x % celda) as i32, (y % celda) as i32, celda as i32);
    let arriba = punto(cx, cy) * (c - fx) + punto(cx + 1, cy) * fx;
    let abajo = punto(cx, cy + 1) * (c - fx) + punto(cx + 1, cy + 1) * fx;
    (arriba * (c - fy) + abajo * fy) / (c * c)
}
