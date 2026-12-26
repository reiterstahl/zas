//! HEIC y AVIF, con los decodificadores de macOS, que aprovechan el chip de video.

use objc2::rc::autoreleasepool;
use objc2_core_foundation::*;
use objc2_core_graphics::*;
use objc2_image_io::*;
use zas_nucleo::{DelSistema, Error, Formato, Mapa, Orientacion, Permiso, icc_de_heif, reservar};

const MAX_PIXELES: usize = 256 * 1024 * 1024;

pub fn abrir(datos: &[u8], formato: Formato, permiso: Permiso) -> Result<DelSistema, Error> {
    // Los hilos del cargador no tienen quien suelte lo que ImageIO deja para después.
    autoreleasepool(|_| {
        let fuente = unsafe { CGImageSource::with_data(&CFData::from_bytes(datos), None) }
            .ok_or(Error::Danada)?;
        // macOS 12 no conoce AVIF.
        if formato == Formato::Avif && unsafe { fuente.r#type() }.is_none() {
            return Err(Error::FaltaCodec(formato));
        }
        let cual = unsafe { fuente.primary_image_index() };
        // Todavía no la decodifica: solo leyó de qué tamaño es.
        let imagen = unsafe { fuente.image_at_index(cual, None) }.ok_or(Error::Danada)?;
        let (ancho, alto) = (CGImage::width(Some(&imagen)), CGImage::height(Some(&imagen)));
        if ancho == 0 || alto == 0 {
            return Err(Error::Danada);
        }
        if ancho.saturating_mul(alto) > MAX_PIXELES {
            return Err(Error::MuyGrande(ancho, alto));
        }
        reservar(permiso, ancho * alto * 4, (ancho, alto))?;
        let opaca = matches!(
            CGImage::alpha_info(Some(&imagen)),
            CGImageAlphaInfo::None
                | CGImageAlphaInfo::NoneSkipFirst
                | CGImageAlphaInfo::NoneSkipLast
        );
        // Convertir colores lleva tiempo: si la foto trae su perfil, se le aplica ya reducida. A la
        // que los describe de otra forma la convierte macOS.
        let propio = CGImage::color_space(Some(&imagen)).filter(|e| {
            CGColorSpace::model(Some(e)) == CGColorSpaceModel::RGB && e.supports_output()
        });
        let con_perfil = icc_de_heif(datos)
            .zip(propio)
            .and_then(|(icc, espacio)| Some((dibujar(&imagen, &espacio, opaca)?, Some(icc))));
        let (mapa, icc) = match con_perfil {
            Some(m) => m,
            None => {
                let srgb = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))
                    .ok_or(Error::Danada)?;
                (dibujar(&imagen, &srgb, opaca).ok_or(Error::Danada)?, None)
            }
        };
        Ok(DelSistema { mapa, orientacion: orientacion(&fuente, cual), icc, opaca })
    })
}

/// La decodifica con los colores de `espacio`.
fn dibujar(imagen: &CGImage, espacio: &CGColorSpace, opaca: bool) -> Option<Mapa> {
    let (ancho, alto) = (CGImage::width(Some(imagen)), CGImage::height(Some(imagen)));
    let mut bgrx = vec![0u8; ancho * alto * 4];
    let cuarto =
        if opaca { CGImageAlphaInfo::NoneSkipFirst } else { CGImageAlphaInfo::PremultipliedFirst };
    // SAFETY: `bgrx` tiene `alto` filas de `ancho * 4` bytes y vive más que el lienzo.
    let lienzo = unsafe {
        CGBitmapContextCreate(
            bgrx.as_mut_ptr().cast(),
            ancho,
            alto,
            8,
            ancho * 4,
            Some(espacio),
            cuarto.0 | CGImageByteOrderInfo::Order32Little.0,
        )
    }?;
    CGContext::set_blend_mode(Some(&lienzo), CGBlendMode::Copy);
    let todo = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize { width: ancho as f64, height: alto as f64 },
    };
    CGContext::draw_image(Some(&lienzo), todo, Some(imagen));
    drop(lienzo);
    if !opaca {
        separar(&mut bgrx);
    }
    Some(Mapa { ancho, alto, bgrx })
}

/// macOS entrega los colores ya multiplicados por la opacidad.
fn separar(bgra: &mut [u8]) {
    for p in bgra.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        if a != 0 && a != 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

fn orientacion(fuente: &CGImageSource, cual: usize) -> Orientacion {
    let leer = || {
        let datos = unsafe { fuente.properties_at_index(cual, None) }?;
        // SAFETY: las claves son textos, y el valor de esta es un número.
        let datos = unsafe { CFRetained::cast_unchecked::<CFDictionary<CFString, CFType>>(datos) };
        let valor = datos.get(unsafe { kCGImagePropertyOrientation })?;
        valor.downcast_ref::<CFNumber>()?.as_i32()?.try_into().ok()
    };
    leer().map_or(Orientacion::NORMAL, Orientacion::nueva)
}

#[cfg(test)]
mod pruebas {
    use std::path::Path;
    use zas_nucleo::{Error, Foto, abrir, usar_sistema};

    const FONDO: [u8; 3] = [10, 20, 30];

    fn foto(nombre: &str, destino: (usize, usize)) -> Result<Foto, Error> {
        usar_sistema(super::abrir);
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR"));
        abrir(&raiz.join(nombre), destino, FONDO, 2)
    }

    /// El color a tantos décimos del ancho y del alto.
    fn color(f: &Foto, x: usize, y: usize) -> [u8; 3] {
        let m = &f.mapa;
        let [b, g, r, _] = m.bgrx.as_chunks::<4>().0[m.alto * y / 10 * m.ancho + m.ancho * x / 10];
        [r, g, b]
    }

    fn cerca(que: &str, a: [u8; 3], b: [u8; 3]) {
        assert!(a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 5), "{que}: {a:?}, y va {b:?}");
    }

    #[test]
    fn sale_derecha() {
        for nombre in ["../../tools/muestras/girada.heic", "../../tools/muestras/girada.avif"] {
            for (destino, tamano) in [((2000, 2000), (600, 900)), ((300, 300), (200, 300))] {
                let f = foto(nombre, destino).unwrap();
                assert_eq!((f.original, (f.mapa.ancho, f.mapa.alto)), ((600, 900), tamano));
                cerca(nombre, color(&f, 1, 1), [255, 0, 0]);
                cerca(nombre, color(&f, 9, 1), [0, 255, 0]);
                cerca(nombre, color(&f, 1, 9), [0, 0, 255]);
                cerca(nombre, color(&f, 9, 9), [255, 255, 255]);
            }
        }
    }

    #[test]
    fn aplica_el_perfil_de_color() {
        for nombre in ["../../tools/muestras/p3.heic", "../../tools/muestras/p3.avif"] {
            let f = foto(nombre, (2000, 2000)).unwrap();
            assert_eq!(f.original, (800, 600));
            cerca(nombre, color(&f, 5, 5), [209, 147, 91]);
        }
    }

    #[test]
    fn lo_transparente_deja_ver_el_fondo() {
        for nombre in ["muestras/velo.heic", "muestras/velo.avif"] {
            let f = foto(nombre, (2000, 2000)).unwrap();
            cerca(nombre, color(&f, 2, 5), [105, 60, 40]);
            cerca(nombre, color(&f, 8, 5), [200, 100, 50]);
        }
    }

    /// Qué parte tarda y qué forma de pedir la foto conviene. `ZAS_FOTOS`: archivos, separados por `:`.
    #[test]
    #[ignore = "mide, no comprueba"]
    fn tiempos() {
        use super::*;
        use std::time::Instant;
        let medir = |que: &str, f: &dyn Fn() -> bool| {
            let mut ms: Vec<f64> = (0..5)
                .map(|_| {
                    let t = Instant::now();
                    assert!(autoreleasepool(|_| f()), "{que}");
                    t.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            ms.sort_by(f64::total_cmp);
            println!("  {que}: {:.0} ms ({:.0} a {:.0})", ms[2], ms[0], ms[4]);
        };
        for ruta in std::env::var("ZAS_FOTOS").unwrap().split(':') {
            let datos = std::fs::read(ruta).unwrap();
            println!("{ruta}");
            let fuente =
                || unsafe { CGImageSource::with_data(&CFData::from_bytes(&datos), None) }.unwrap();
            let imagen = || unsafe { fuente().image_at_index(0, None) }.unwrap();
            {
                let i = imagen();
                println!(
                    "  {}x{}, {} bits por componente, {} por píxel, {:?}, {:?}",
                    CGImage::width(Some(&i)),
                    CGImage::height(Some(&i)),
                    CGImage::bits_per_component(Some(&i)),
                    CGImage::bits_per_pixel(Some(&i)),
                    CGImage::bitmap_info(Some(&i)),
                    CGImage::color_space(Some(&i)),
                );
            }
            medir("leer la cabecera", &|| CGImage::width(Some(&imagen())) > 0);
            medir("decodificar, sin dibujar", &|| {
                let i = imagen();
                CGDataProvider::data(CGImage::data_provider(Some(&i)).as_deref()).is_some()
            });
            medir("dibujar con sus colores", &|| {
                let i = imagen();
                dibujar(&i, &CGImage::color_space(Some(&i)).unwrap(), true).is_some()
            });
            medir("dibujar en sRGB", &|| {
                let e = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).unwrap();
                dibujar(&imagen(), &e, true).is_some()
            });
            for lado in [2560, 1024] {
                medir(&format!("pedirla de {lado}"), &|| {
                    let (si, max) = (CFBoolean::new(true), CFNumber::new_i32(lado));
                    let opciones = CFDictionary::<CFString, CFType>::from_slices(
                        &[
                            unsafe { kCGImageSourceCreateThumbnailFromImageAlways },
                            unsafe { kCGImageSourceShouldCacheImmediately },
                            unsafe { kCGImageSourceThumbnailMaxPixelSize },
                        ],
                        &[si.as_ref(), si.as_ref(), max.as_ref()],
                    );
                    unsafe { fuente().thumbnail_at_index(0, Some(opciones.as_opaque())) }
                        .and_then(|i| {
                            let espacio = CGImage::color_space(Some(&i))?;
                            dibujar(&i, &espacio, true)
                        })
                        .is_some()
                });
            }
        }
    }

    #[test]
    fn un_archivo_cortado_avisa_y_no_cierra_el_programa() {
        let entera = include_bytes!("../../../tools/muestras/girada.heic");
        let ruta = std::env::temp_dir().join(format!("zas-cortada-{}.heic", std::process::id()));
        for n in [12, 100, entera.len() / 2] {
            std::fs::write(&ruta, &entera[..n]).unwrap();
            assert_eq!(foto(ruta.to_str().unwrap(), (500, 500)).err(), Some(Error::Danada), "{n}");
        }
        std::fs::remove_file(ruta).unwrap();
    }
}
