//! Una imagen lista para llevarla a otro programa por el portapapeles.

use crate::foto::abrir_suelta;
use crate::{Error, Mapa, Orientacion, nucleos};
use std::path::Path;

/// De qué lado se dibuja un SVG, que no tiene un tamaño propio: alcanza para una hoja entera.
const LADO_SVG: usize = 2048;
/// Sobre qué se apoya lo transparente para los programas que no lo entienden.
const PAPEL: u32 = 255;

pub struct Copia {
    /// El cuarto byte dice cuánto tapa cada píxel, sin multiplicar los otros tres.
    mapa: Mapa,
    opaca: bool,
}

impl Copia {
    /// La imagen del archivo, entera y a escala real, con `giro` cuartos de vuelta.
    pub fn del_archivo(ruta: &Path, giro: u8) -> Result<Self, Error> {
        let mapa = abrir_suelta(ruta, giro, LADO_SVG)?;
        let opaca = mapa.bgrx.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
        Ok(Self { mapa, opaca })
    }

    /// Algo que ya se está viendo, como el cuadro de una animación.
    pub fn de_mapa(mapa: Mapa, giro: u8) -> Self {
        let mapa = Orientacion::NORMAL.girar(giro).aplicar(mapa, nucleos());
        Self { mapa, opaca: true }
    }

    /// Si no lo es, conviene llevar también el PNG, que guarda la transparencia.
    pub fn es_opaca(&self) -> bool {
        self.opaca
    }

    pub fn png(&self) -> Option<Vec<u8>> {
        let (ancho, alto) = self.medidas()?;
        let canales = if self.opaca { 3 } else { 4 };
        let mut datos = Vec::new();
        let mut e = png::Encoder::new(&mut datos, ancho, alto);
        e.set_color(if self.opaca { png::ColorType::Rgb } else { png::ColorType::Rgba });
        // Va de un programa a otro: importa que sea rápido, no que ocupe poco.
        e.set_compression(png::Compression::Fast);
        let mut e = e.write_header().ok()?;
        // Por filas, para no tener la imagen entera dos veces en la memoria.
        let mut salida = e.stream_writer().ok()?;
        let mut fila = vec![0; ancho as usize * canales];
        for origen in self.mapa.bgrx.chunks_exact(ancho as usize * 4) {
            for (d, [b, g, r, a]) in fila.chunks_exact_mut(canales).zip(origen.as_chunks().0) {
                d.copy_from_slice(&[*r, *g, *b, *a][..canales]);
            }
            std::io::Write::write_all(&mut salida, &fila).ok()?;
        }
        salida.finish().ok()?;
        e.finish().ok()?;
        Some(datos)
    }

    /// Cuánto ocupa `escribir_dib`. Nada si no entra en ese formato.
    pub fn largo_dib(&self) -> Option<usize> {
        self.medidas()?;
        fila_dib(self.mapa.ancho).checked_mul(self.mapa.alto)?.checked_add(CABECERA)
    }

    /// El mapa de bits de Windows que entienden todos los programas: 24 bits por píxel, de abajo hacia
    /// arriba y sin transparencia. `destino` viene en cero y mide `largo_dib`.
    pub fn escribir_dib(&self, destino: &mut [u8]) {
        let Some((ancho, alto)) = self.medidas() else { return };
        let (cabecera, pixeles) = destino.split_at_mut(CABECERA);
        cabecera[..4].copy_from_slice(&(CABECERA as u32).to_le_bytes());
        cabecera[4..8].copy_from_slice(&ancho.to_le_bytes());
        cabecera[8..12].copy_from_slice(&alto.to_le_bytes());
        cabecera[12] = 1; // planos
        cabecera[14] = 24; // bits por píxel
        let origen = self.mapa.bgrx.chunks_exact(self.mapa.ancho * 4).rev();
        for (fila, origen) in pixeles.chunks_exact_mut(fila_dib(self.mapa.ancho)).zip(origen) {
            for (d, [b, g, r, a]) in
                fila.as_chunks_mut::<3>().0.iter_mut().zip(origen.as_chunks().0)
            {
                *d = [*b, *g, *r];
                if *a != 255 && !self.opaca {
                    let a = *a as u32;
                    for c in d {
                        *c = ((*c as u32 * a + PAPEL * (255 - a) + 127) / 255) as u8;
                    }
                }
            }
        }
    }

    /// Los dos formatos guardan las medidas en 31 bits.
    fn medidas(&self) -> Option<(u32, u32)> {
        let n = |x: usize| i32::try_from(x).ok().filter(|x| *x > 0).map(|x| x as u32);
        Some((n(self.mapa.ancho)?, n(self.mapa.alto)?))
    }
}

/// BITMAPINFOHEADER
const CABECERA: usize = 40;

/// Cada fila se completa hasta un múltiplo de cuatro bytes.
fn fila_dib(ancho: usize) -> usize {
    (ancho * 3).next_multiple_of(4)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;
    use std::path::PathBuf;

    fn archivo(nombre: &str, datos: &[u8]) -> PathBuf {
        let ruta = std::env::temp_dir().join(format!("zas-copia-{}-{nombre}", std::process::id()));
        std::fs::write(&ruta, datos).unwrap();
        ruta
    }

    fn copiar(nombre: &str, datos: &[u8], giro: u8) -> Copia {
        let ruta = archivo(nombre, datos);
        let c = Copia::del_archivo(&ruta, giro).unwrap();
        std::fs::remove_file(ruta).unwrap();
        c
    }

    fn guardar(i: &RgbaImage, formato: ImageFormat) -> Vec<u8> {
        let mut d = Cursor::new(Vec::new());
        let i = DynamicImage::from(i.clone());
        let i = if formato == ImageFormat::Bmp { i.to_rgb8().into() } else { i };
        i.write_to(&mut d, formato).unwrap();
        d.into_inner()
    }

    /// El DIB, leído como un archivo BMP.
    fn leer_dib(c: &Copia) -> RgbaImage {
        let mut dib = vec![0; c.largo_dib().unwrap()];
        c.escribir_dib(&mut dib);
        let mut bmp = b"BM".to_vec();
        bmp.extend((14 + dib.len() as u32).to_le_bytes());
        bmp.extend([0; 4]);
        bmp.extend(54u32.to_le_bytes());
        bmp.extend(dib);
        image::load_from_memory_with_format(&bmp, ImageFormat::Bmp).unwrap().into_rgba8()
    }

    fn leer_png(c: &Copia) -> RgbaImage {
        image::load_from_memory_with_format(&c.png().unwrap(), ImageFormat::Png)
            .unwrap()
            .into_rgba8()
    }

    #[test]
    fn una_opaca_llega_igual_con_cualquier_ancho_y_girada() {
        for ancho in [1, 2, 3, 5, 600] {
            let i = RgbaImage::from_fn(ancho, 501, |x, y| {
                Rgba([x as u8, y as u8, (x * 7 ^ y) as u8, 255])
            });
            for formato in [ImageFormat::Png, ImageFormat::Bmp, ImageFormat::WebP] {
                let datos = guardar(&i, formato);
                let c = copiar("opaca", &datos, 0);
                assert!(c.es_opaca(), "{formato:?} {ancho}");
                assert!(leer_dib(&c) == i && leer_png(&c) == i, "{formato:?} {ancho}");
                let girada = image::imageops::rotate90(&i);
                assert!(leer_dib(&copiar("girada", &datos, 1)) == girada, "{formato:?} {ancho}");
            }
        }
    }

    #[test]
    fn lo_transparente_va_entero_en_el_png_y_sobre_blanco_en_el_dib() {
        // La grande se lee por franjas, y la chica de una vez.
        for lado in [8, 700] {
            let i = RgbaImage::from_fn(lado, lado, |x, y| {
                Rgba([200, 40, y as u8, [0, 1, 128, 255][x as usize % 4]])
            });
            for formato in [ImageFormat::Png, ImageFormat::WebP] {
                let c = copiar("transparente", &guardar(&i, formato), 0);
                assert!(!c.es_opaca());
                assert!(leer_png(&c) == i, "{formato:?} {lado}");
                let d = leer_dib(&c);
                assert_eq!(*d.get_pixel(0, 0), Rgba([255; 4]));
                assert_eq!(*d.get_pixel(2, 3), Rgba([227, 147, 129, 255]));
                assert_eq!(*d.get_pixel(3, 3), Rgba([200, 40, 3, 255]));
            }
        }
    }

    #[test]
    fn un_svg_sale_grande_y_con_el_fondo_transparente() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10"><rect width="10" height="10" fill="#f08010" fill-opacity=".5"/></svg>"##;
        let c = copiar("dibujo.svg", svg, 0);
        let p = leer_png(&c);
        assert_eq!(p.dimensions(), (2048, 1024));
        assert_eq!(p.get_pixel(2000, 500)[3], 0);
        let Rgba([r, g, b, a]) = *p.get_pixel(500, 500);
        assert!(a.abs_diff(128) < 2 && r.abs_diff(240) < 3, "{r} {g} {b} {a}");
        assert!(g.abs_diff(128) < 3 && b.abs_diff(16) < 3, "{r} {g} {b} {a}");
        assert_eq!(leer_png(&copiar("girado.svg", svg, 1)).dimensions(), (1024, 2048));
    }

    #[test]
    fn un_jpeg_va_entero_aunque_sea_mas_grande_que_la_pantalla() {
        let rgb = vec![90u8; 5003 * 31 * 3];
        let imagen = turbojpeg::Image {
            pixels: rgb.as_slice(),
            width: 5003,
            pitch: 5003 * 3,
            height: 31,
            format: turbojpeg::PixelFormat::RGB,
        };
        let j = turbojpeg::compress(imagen, 95, turbojpeg::Subsamp::None).unwrap();
        let c = copiar("foto.jpg", &j, 0);
        assert!(c.es_opaca());
        assert_eq!(leer_dib(&c).dimensions(), (5003, 31));
    }

    #[test]
    fn un_cuadro_ya_visto_solo_se_gira() {
        let mapa = Mapa { ancho: 2, alto: 1, bgrx: vec![1, 2, 3, 0, 4, 5, 6, 0] };
        let d = leer_dib(&Copia::de_mapa(mapa, 1));
        assert_eq!(d.dimensions(), (1, 2));
        assert_eq!(
            (*d.get_pixel(0, 0), *d.get_pixel(0, 1)),
            (Rgba([3, 2, 1, 255]), Rgba([6, 5, 4, 255]))
        );
    }

    #[test]
    fn un_archivo_que_ya_no_esta_o_danado_da_error() {
        assert!(matches!(Copia::del_archivo(Path::new("/no/esta.png"), 0), Err(Error::NoEsta)));
        let ruta = archivo("rota.png", b"\x89PNG\r\n\x1a\nnada");
        assert!(Copia::del_archivo(&ruta, 0).is_err());
        std::fs::remove_file(ruta).unwrap();
    }
}
