use crate::color::Perfil;
use crate::{Error, Mapa, Permiso, encajar, paralelo, reservar};
use turbojpeg::{Colorspace, Decompressor, Image, PixelFormat, ScalingFactor, Subsamp};

/// Tope de píxeles que se aceptan decodificar, para que un archivo malicioso no agote la memoria.
pub const MAX_PIXELES: usize = 256 * 1024 * 1024;

/// Qué reducciones puede usar el decodificador.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Factores {
    /// Siempre completa.
    Ninguno,
    /// 1, 1/2, 1/4 y 1/8: las que tienen código SIMD. Rinden mejor que los octavos.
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

/// Decodifica al menor tamaño que todavía cubre `max`, con hasta `hilos` núcleos; si puede, ya la
/// deja del tamaño justo. Devuelve también el tamaño original. El perfil solo se usa acá si es de cuatro tintas.
pub fn decodificar(
    jpeg: &[u8],
    max: (usize, usize),
    factores: Factores,
    hilos: usize,
    icc: Option<&[u8]>,
    permiso: Permiso,
) -> Result<(Mapa, (usize, usize)), Error> {
    let mut d = Decompressor::new().map_err(|_| Error::Danada)?;
    // Una foto cortada o con daños leves se muestra hasta donde se pueda.
    d.set_accept_warnings(true);
    let cabecera = d.read_header(jpeg).map_err(|_| Error::Danada)?;
    let original = (cabecera.width, cabecera.height);
    let final_ = encajar(original.0, original.1, max.0, max.1);

    let factor = factores
        .octavos()
        .iter()
        .map(|&n| ScalingFactor::new(n, 8))
        .find(|f| f.scale(original.0) >= final_.0 && f.scale(original.1) >= final_.1)
        .unwrap_or(ScalingFactor::ONE);
    // El modo sin pérdida de JPEG no admite reducción.
    let factor = if cabecera.is_lossless { ScalingFactor::ONE } else { factor };
    d.set_scaling_factor(factor).map_err(|_| Error::Danada)?;

    let (ancho, alto) = (factor.scale(original.0), factor.scale(original.1));
    // Un progresivo se arma entero en memoria, por más que se pida reducido.
    let enteros = if cabecera.is_progressive { original.0 * original.1 } else { 0 };
    if ancho.saturating_mul(alto).max(enteros) > MAX_PIXELES {
        return Err(Error::MuyGrande(original.0, original.1));
    }
    let por_pixel = if cabecera.subsamp == Subsamp::Sub2x2 { 3 } else { 6 };
    reservar(permiso, ancho * alto * 4 + enteros * por_pixel, original)?;
    let cmyk = matches!(cabecera.colorspace, Colorspace::CMYK | Colorspace::YCCK);
    let ajustada = encajar(ancho, alto, max.0, max.1);
    let destino = (ajustada != (ancho, alto)).then_some(ajustada);
    if !cmyk && let Some(mapa) = paralelo::decodificar(jpeg, factor, hilos, destino) {
        return Ok((mapa, original));
    }
    let mut bgrx = vec![0u8; ancho * alto * 4];
    d.decompress(
        jpeg,
        Image {
            pixels: bgrx.as_mut_slice(),
            width: ancho,
            pitch: ancho * 4,
            height: alto,
            format: if cmyk { PixelFormat::CMYK } else { PixelFormat::BGRX },
        },
    )
    .map_err(|_| Error::Danada)?;
    if cmyk {
        // Los CMYK de Adobe guardan los valores invertidos: 255 es sin tinta.
        if let Some(p) = icc.and_then(Perfil::leer).filter(Perfil::es_de_tintas) {
            bgrx.iter_mut().for_each(|b| *b = 255 - *b);
            let mut mapa = Mapa { ancho, alto, bgrx };
            p.aplicar(&mut mapa);
            return Ok((mapa, original));
        }
        for p in bgrx.as_chunks_mut::<4>().0 {
            let [c, m, y, k] = p.map(u32::from);
            *p = [(y * k / 255) as u8, (m * k / 255) as u8, (c * k / 255) as u8, 255];
        }
    }
    Ok((Mapa { ancho, alto, bgrx }, original))
}
