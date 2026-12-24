use crate::{Mapa, encajar};
use turbojpeg::{Decompressor, Image, PixelFormat, ScalingFactor};

/// Tope de píxeles que se aceptan decodificar, para que un archivo malicioso no agote la memoria.
const MAX_PIXELES: usize = 512 * 1024 * 1024;

/// Qué reducciones puede usar el decodificador.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Factores {
    /// Siempre completa.
    Ninguno,
    /// 1, 1/2, 1/4 y 1/8.
    Potencias,
    /// Todos los octavos, de 1/8 a 1.
    Octavos,
}

impl Factores {
    fn octavos(self) -> &'static [usize] {
        match self {
            Factores::Ninguno => &[8],
            Factores::Potencias => &[1, 2, 4, 8],
            Factores::Octavos => &[1, 2, 3, 4, 5, 6, 7, 8],
        }
    }
}

pub fn dimensiones(jpeg: &[u8]) -> Result<(usize, usize), String> {
    let c = turbojpeg::read_header(jpeg).map_err(|e| e.to_string())?;
    Ok((c.width, c.height))
}

/// Decodifica al menor tamaño que todavía cubre la pantalla.
pub fn decodificar_para(
    jpeg: &[u8],
    max_ancho: usize,
    max_alto: usize,
    factores: Factores,
) -> Result<Mapa, String> {
    let mut d = Decompressor::new().map_err(|e| e.to_string())?;
    let cabecera = d.read_header(jpeg).map_err(|e| e.to_string())?;
    let (ancho_final, alto_final) = encajar(cabecera.width, cabecera.height, max_ancho, max_alto);

    let factor = factores
        .octavos()
        .iter()
        .map(|&n| ScalingFactor::new(n, 8))
        .find(|f| f.scale(cabecera.width) >= ancho_final && f.scale(cabecera.height) >= alto_final)
        .unwrap_or(ScalingFactor::ONE);
    d.set_scaling_factor(factor).map_err(|e| e.to_string())?;

    let (ancho, alto) = (factor.scale(cabecera.width), factor.scale(cabecera.height));
    if ancho.saturating_mul(alto) > MAX_PIXELES {
        return Err(format!("imagen demasiado grande: {ancho}×{alto}"));
    }
    let mut bgrx = vec![0u8; ancho * alto * 4];
    d.decompress(
        jpeg,
        Image {
            pixels: bgrx.as_mut_slice(),
            width: ancho,
            pitch: ancho * 4,
            height: alto,
            format: PixelFormat::BGRX,
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(Mapa { ancho, alto, bgrx })
}
