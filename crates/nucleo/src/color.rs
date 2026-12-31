//! Perfiles de color: lleva los colores de la foto a sRGB, lo que espera la pantalla.

use crate::Mapa;
use moxcms::{ColorProfile, DataColorSpace, Layout, Transform8BitExecutor, TransformOptions};
use std::sync::Arc;

/// Cómo pasar a sRGB los colores de una foto.
pub struct Perfil {
    cambio: Arc<Transform8BitExecutor>,
    clase: Clase,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Clase {
    Color,
    Gris,
    Tintas,
}

impl Perfil {
    /// `None` si el perfil no se entiende o no cambiaría nada: casi siempre es sRGB, con uno u otro
    /// nombre.
    pub fn leer(icc: &[u8]) -> Option<Self> {
        let origen = ColorProfile::new_from_slice(icc).ok()?;
        let (clase, disposicion) = match origen.color_space {
            DataColorSpace::Rgb => (Clase::Color, Layout::Rgba),
            DataColorSpace::Gray => (Clase::Gris, Layout::Gray),
            DataColorSpace::Cmyk => (Clase::Tintas, Layout::Rgba),
            _ => return None,
        };
        let (srgb, opciones) = (ColorProfile::new_srgb(), TransformOptions::default());
        let cambio =
            origen.create_transform_8bit(disposicion, &srgb, Layout::Rgba, opciones).ok()?;
        let perfil = Self { cambio, clase };
        (!perfil.es_neutro()).then_some(perfil)
    }

    /// Prueba con colores repartidos por todo el rango: una diferencia de 2 en 255 no se ve.
    fn es_neutro(&self) -> bool {
        const NIVELES: [u8; 6] = [0, 32, 80, 128, 192, 255];
        if self.clase == Clase::Tintas {
            return false;
        }
        let mut m = Mapa { ancho: 216, alto: 1, bgrx: Vec::with_capacity(216 * 4) };
        for b in NIVELES {
            for g in NIVELES {
                for r in NIVELES {
                    m.bgrx.extend(if self.clase == Clase::Gris {
                        [r, r, r, 255]
                    } else {
                        [b, g, r, 255]
                    });
                }
            }
        }
        let antes = m.bgrx.clone();
        self.aplicar(&mut m);
        antes.iter().zip(&m.bgrx).all(|(a, b)| a.abs_diff(*b) <= 2)
    }

    /// `true` si es para una imagen de cuatro tintas.
    pub fn es_de_tintas(&self) -> bool {
        self.clase == Clase::Tintas
    }

    /// Cambia los colores en el lugar. En una de tintas, los cuatro bytes son C, M, Y y K, con 255
    /// para el máximo de tinta; a la salida son BGRX. En las demás, el cuarto byte queda como estaba.
    pub fn aplicar(&self, m: &mut Mapa) {
        let fila = m.ancho.max(1) * 4;
        let hilos = crate::nucleos().min(m.bgrx.len() / (256 * 1024) + 1);
        let por_hilo = m.alto.div_ceil(hilos).max(1) * fila;
        std::thread::scope(|s| {
            let mut tandas = m.bgrx.chunks_mut(por_hilo);
            let primera = tandas.next();
            for t in tandas {
                s.spawn(|| self.aplicar_filas(t, fila));
            }
            if let Some(t) = primera {
                self.aplicar_filas(t, fila);
            }
        });
    }

    /// Lo mismo, sin repartir: `fila` es el largo de cada una en bytes.
    pub fn aplicar_filas(&self, tanda: &mut [u8], fila: usize) {
        let mut entrada = Vec::with_capacity(fila);
        let mut salida = vec![0u8; fila];
        for f in tanda.chunks_exact_mut(fila) {
            entrada.clear();
            match self.clase {
                Clase::Color => entrada
                    .extend(f.as_chunks::<4>().0.iter().flat_map(|&[b, g, r, _]| [r, g, b, 255])),
                Clase::Gris => entrada.extend(f.as_chunks::<4>().0.iter().map(|p| p[0])),
                Clase::Tintas => entrada.extend_from_slice(f),
            }
            if self.cambio.transform(&entrada, &mut salida).is_err() {
                continue; // queda con los colores del archivo
            }
            let tintas = self.clase == Clase::Tintas;
            for (p, &[r, g, b, _]) in f.as_chunks_mut::<4>().0.iter_mut().zip(salida.as_chunks().0)
            {
                *p = [b, g, r, if tintas { 255 } else { p[3] }];
            }
        }
    }
}

/// Junta el perfil de un JPEG, que puede venir repartido en varios segmentos.
pub fn icc_de_jpeg(jpeg: &[u8]) -> Option<Vec<u8>> {
    let mut partes: Vec<(u8, &[u8])> = Vec::new();
    let mut resto = jpeg.strip_prefix(&[0xFF, 0xD8])?;
    // Con el inicio de los datos de imagen se acabaron los metadatos.
    while let [0xFF, tipo, a, b, ..] = *resto
        && tipo != 0xDA
        && tipo != 0xD9
    {
        let largo = u16::from_be_bytes([a, b]) as usize;
        let Some(cuerpo) = resto.get(4..2 + largo) else { break };
        if tipo == 0xE2
            && let Some([n, _, datos @ ..]) = cuerpo.strip_prefix(b"ICC_PROFILE\0")
        {
            partes.push((*n, datos));
        }
        resto = &resto[2 + largo..];
    }
    partes.sort_by_key(|p| p.0);
    let icc: Vec<u8> = partes.iter().flat_map(|p| p.1).copied().collect();
    (!icc.is_empty()).then_some(icc)
}

type Caja<'a> = (&'a [u8], &'a [u8]);

/// Recorre las cajas de un HEIC o un AVIF: un largo de 4 bytes, un tipo de 4 y el contenido, que
/// puede tener más cajas. `Err` con el tipo de la primera que no está entera.
fn cajas(mut d: &[u8]) -> impl Iterator<Item = Result<Caja<'_>, &[u8]>> {
    std::iter::from_fn(move || {
        let largo = u32::from_be_bytes(d.get(..4)?.try_into().ok()?) as usize;
        let tipo = d.get(4..8)?;
        // 0 es «hasta el final», y 1, un largo de 8 bytes que solo usan los datos de la imagen.
        let entera = match largo {
            0 => Some(8..d.len()),
            1 => d
                .get(8..16)
                .and_then(|l| u64::from_be_bytes(l.try_into().ok()?).try_into().ok())
                .map(|hasta| 16..hasta),
            _ => Some(8..largo),
        };
        let Some((hasta, contenido)) = entera.and_then(|r| Some((r.end, d.get(r)?))) else {
            d = &[];
            return Some(Err(tipo));
        };
        d = &d[hasta..];
        Some(Ok((tipo, contenido)))
    })
}

/// El perfil de un HEIC o un AVIF. Windows no lo entrega, aunque esté.
pub fn icc_de_heif(datos: &[u8]) -> Option<Vec<u8>> {
    let dentro = |d, tipo: &[u8]| cajas(d).flatten().find(|c| c.0 == tipo).map(|c| c.1);
    let meta = dentro(datos, b"meta")?.get(4..)?; // la versión y las marcas
    let propiedades = dentro(dentro(meta, b"iprp")?, b"ipco")?;
    cajas(propiedades)
        .flatten()
        .filter(|c| c.0 == b"colr")
        .find_map(|(_, c)| c.strip_prefix(b"prof").or_else(|| c.strip_prefix(b"rICC")))
        .map(<[u8]>::to_vec)
}

/// Si a un HEIC o un AVIF le falta el final. macOS igual lo da por bueno y pinta negro lo que falta.
pub fn heif_cortado(datos: &[u8]) -> bool {
    // Después de la foto puede haber cualquier cosa, y no importa.
    cajas(datos).any(|c| matches!(c, Err(b"mdat" | b"meta")))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn pasar(perfil: &ColorProfile, bgrx: [u8; 4]) -> Option<[u8; 3]> {
        let p = Perfil::leer(&perfil.encode().unwrap())?;
        // Varias filas: que ninguna quede sin cambiar.
        let mut m = Mapa { ancho: 7, alto: 5, bgrx: bgrx.repeat(35) };
        p.aplicar(&mut m);
        let c = m.bgrx.as_chunks::<4>().0;
        assert!(c.iter().all(|x| x == &c[0]));
        Some([c[0][2], c[0][1], c[0][0]])
    }

    fn cerca(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2)
    }

    #[test]
    fn srgb_no_cuesta_nada() {
        assert!(Perfil::leer(&ColorProfile::new_srgb().encode().unwrap()).is_none());
        assert!(Perfil::leer(b"cualquier cosa").is_none());
    }

    #[test]
    fn convierte_los_perfiles_mas_comunes() {
        // Valores calculados con la definición de cada espacio, no con la biblioteca.
        let p3 = pasar(&ColorProfile::new_display_p3(), [100, 150, 200, 255]).unwrap();
        assert!(cerca(p3, [209, 147, 91]), "{p3:?}");
        let adobe = pasar(&ColorProfile::new_adobe_rgb(), [100, 150, 200, 255]).unwrap();
        assert!(cerca(adobe, [217, 151, 97]), "{adobe:?}");
        let gris = pasar(&ColorProfile::new_gray_with_gamma(1.0), [55, 55, 55, 255]).unwrap();
        assert!(cerca(gris, [128, 128, 128]), "{gris:?}");
    }

    #[test]
    fn encuentra_el_perfil_de_heic_y_avif() {
        for d in [
            &include_bytes!("../../../tools/muestras/p3.heic")[..],
            include_bytes!("../../../tools/muestras/p3.avif"),
        ] {
            let icc = icc_de_heif(d).unwrap();
            // Un perfil empieza con su largo.
            assert_eq!(icc.first_chunk().map(|l| u32::from_be_bytes(*l)), Some(icc.len() as u32));
            let mut m = Mapa { ancho: 1, alto: 1, bgrx: vec![100, 150, 200, 255] };
            Perfil::leer(&icc).unwrap().aplicar(&mut m);
            assert!(cerca([m.bgrx[2], m.bgrx[1], m.bgrx[0]], [209, 147, 91]), "{:?}", m.bgrx);
            for n in 0..d.len() {
                _ = icc_de_heif(&d[..n]);
                let mut roto = d.to_vec();
                roto[n] ^= 0xFF; // un largo imposible no puede hacerlo fallar
                _ = icc_de_heif(&roto);
            }
        }
        assert_eq!(icc_de_heif(include_bytes!("../../../tools/muestras/girada.heic")), None);
    }

    #[test]
    fn reconoce_un_heic_cortado() {
        for d in [
            &include_bytes!("../../../tools/muestras/girada.heic")[..],
            include_bytes!("../../../tools/muestras/girada.avif"),
        ] {
            assert!(!heif_cortado(d));
            assert!(heif_cortado(&d[..d.len() - 1]) && heif_cortado(&d[..d.len() / 2]));
            let con_basura = [d, b"\xFF\xFF\xFF\xFFotra cosa"].concat();
            assert!(!heif_cortado(&con_basura));
        }
    }

    #[test]
    fn junta_el_perfil_repartido() {
        let mut j = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2];
        for (n, d) in [(2u8, b"cd"), (1, b"ab")] {
            j.extend([0xFF, 0xE2, 0, 18]);
            j.extend(b"ICC_PROFILE\0");
            j.extend([n, 2]);
            j.extend(d);
        }
        assert_eq!(icc_de_jpeg(&j), Some(b"abcd".to_vec()));
        assert_eq!(icc_de_jpeg(&j[..8]), None);
        for n in 0..j.len() {
            _ = icc_de_jpeg(&j[..n]); // cortado en cualquier lado, no falla
        }
    }
}
