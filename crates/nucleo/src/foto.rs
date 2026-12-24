use crate::jpeg::{self, Factores, MAX_PIXELES};
use crate::{Mapa, Orientacion, encajar, reducir};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use std::io::Cursor;
use std::path::Path;
use std::time::{Duration, Instant};

/// Foto lista para mostrar: derecha, sin transparencia y ajustada al destino.
pub struct Foto {
    pub mapa: Mapa,
    /// Tamaño del archivo a escala real, ya con la orientación aplicada.
    pub original: (usize, usize),
    pub etapas: Etapas,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Etapas {
    pub leer: Duration,
    pub decodificar: Duration,
    pub ajustar: Duration,
}

/// Abre la foto al tamaño exacto con el que entra en `destino`.
pub fn abrir(ruta: &Path, destino: (usize, usize), fondo: [u8; 3]) -> Result<Foto, String> {
    preparar(ruta, destino, fondo, true)
}

/// Abre la foto a escala real, o lo más grande que admita la GPU si excede `max_lado`.
pub fn abrir_completa(ruta: &Path, max_lado: usize, fondo: [u8; 3]) -> Result<Foto, String> {
    preparar(ruta, (max_lado, max_lado), fondo, false)
}

fn preparar(
    ruta: &Path,
    destino: (usize, usize),
    fondo: [u8; 3],
    a_pantalla: bool,
) -> Result<Foto, String> {
    let t = Instant::now();
    let datos = std::fs::read(ruta).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "el archivo ya no está".into(),
        std::io::ErrorKind::PermissionDenied => "no hay permiso para leer el archivo".into(),
        _ => e.to_string(),
    })?;
    let leer = t.elapsed();

    let t = Instant::now();
    let (mapa, original, orientacion) = if datos.starts_with(&[0xFF, 0xD8]) {
        let o = Orientacion::de_jpeg(&datos);
        let max = o.dimensiones(destino.0, destino.1);
        let factores = if a_pantalla { Factores::Potencias } else { Factores::Octavos };
        let (mapa, original) = jpeg::decodificar(&datos, max, factores)?;
        (mapa, original, o)
    } else {
        otros_formatos(datos, fondo)?
    };
    let decodificar = t.elapsed();

    let t = Instant::now();
    // Reducir antes de girar: hay menos píxeles que mover.
    let max = orientacion.dimensiones(destino.0, destino.1);
    let (w, h) = encajar(mapa.ancho, mapa.alto, max.0, max.1);
    let mapa = if (w, h) == (mapa.ancho, mapa.alto) { mapa } else { reducir(&mapa, w, h) };
    let mapa = orientacion.aplicar(mapa);
    Ok(Foto {
        mapa,
        original: orientacion.dimensiones(original.0, original.1),
        etapas: Etapas { leer, decodificar, ajustar: t.elapsed() },
    })
}

type Decodificada = (Mapa, (usize, usize), Orientacion);

/// PNG, WebP, GIF y BMP. El formato sale del contenido, no de la extensión.
fn otros_formatos(datos: Vec<u8>, fondo: [u8; 3]) -> Result<Decodificada, String> {
    let error = |_| "el archivo está dañado o no es una imagen compatible".to_string();
    let mut lector =
        ImageReader::new(Cursor::new(datos)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut limites = Limits::default();
    limites.max_alloc = Some(MAX_PIXELES as u64 * 4);
    lector.limits(limites);
    let mut d = lector.into_decoder().map_err(error)?;
    let (w, h) = d.dimensions();
    if w as usize * h as usize > MAX_PIXELES {
        return Err(format!("la imagen es demasiado grande ({w}×{h})"));
    }
    let orientacion =
        d.orientation().map_or(Orientacion::NORMAL, |o| Orientacion::nueva(o.to_exif() as u32));
    let imagen = DynamicImage::from_decoder(d).map_err(error)?;
    let con_alfa = imagen.color().has_alpha();
    let mut bgrx = imagen.into_rgba8().into_raw();
    let [fr, fg, fb] = fondo.map(u32::from);
    for p in bgrx.as_chunks_mut::<4>().0 {
        let [r, g, b, a] = p.map(u32::from);
        let mezcla = |c: u32, f: u32| ((c * a + f * (255 - a) + 127) / 255) as u8;
        *p = if con_alfa && a < 255 {
            [mezcla(b, fb), mezcla(g, fg), mezcla(r, fr), 255]
        } else {
            [b as u8, g as u8, r as u8, 255]
        };
    }
    let original = (w as usize, h as usize);
    Ok((Mapa { ancho: original.0, alto: original.1, bgrx }, original, orientacion))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::orientacion::pruebas::app1;
    use image::{ImageFormat, Rgba, RgbaImage};
    use std::path::PathBuf;

    const FONDO: [u8; 3] = [10, 20, 30];

    fn guardar(nombre: &str, datos: &[u8]) -> PathBuf {
        let ruta = std::env::temp_dir().join(format!("zas-{}-{nombre}", std::process::id()));
        std::fs::write(&ruta, datos).unwrap();
        ruta
    }

    /// 40×20: mitad izquierda roja, mitad derecha azul.
    fn jpeg() -> Vec<u8> {
        let rgb: Vec<u8> =
            (0..800).flat_map(|i| if i % 40 < 20 { [255u8, 0, 0] } else { [0, 0, 255] }).collect();
        let imagen = turbojpeg::Image {
            pixels: rgb.as_slice(),
            width: 40,
            pitch: 120,
            height: 20,
            format: turbojpeg::PixelFormat::RGB,
        };
        turbojpeg::compress(imagen, 95, turbojpeg::Subsamp::None).unwrap().to_vec()
    }

    fn pixel(m: &Mapa, x: usize, y: usize) -> &[u8] {
        &m.bgrx[(y * m.ancho + x) * 4..][..3]
    }

    fn parecido(a: &[u8], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) < 12)
    }

    #[test]
    fn un_jpeg_girado_sale_derecho_y_del_tamano_pedido() {
        let mut j = jpeg();
        j.splice(2..2, app1(6, true));
        let ruta = guardar("girado.jpg", &j);
        // Orientación 6: lo que estaba a la izquierda queda arriba.
        let f = abrir(&ruta, (100, 20), FONDO).unwrap();
        assert_eq!((f.original, f.mapa.ancho, f.mapa.alto), ((20, 40), 10, 20));
        assert!(parecido(pixel(&f.mapa, 5, 2), [0, 0, 255]), "arriba va el rojo");
        assert!(parecido(pixel(&f.mapa, 5, 17), [255, 0, 0]), "abajo va el azul");
        let c = abrir_completa(&ruta, 16384, FONDO).unwrap();
        assert_eq!((c.mapa.ancho, c.mapa.alto), (20, 40));
        std::fs::remove_file(ruta).unwrap();
    }

    #[test]
    fn abre_los_demas_formatos_y_apoya_la_transparencia_en_el_fondo() {
        let img =
            RgbaImage::from_fn(8, 4, |x, _| Rgba([200, 100, 50, if x < 4 { 255 } else { 0 }]));
        for (formato, nombre, alfa) in [
            (ImageFormat::Png, "a.png", true),
            (ImageFormat::WebP, "a.webp", true),
            (ImageFormat::Gif, "a.gif", true),
            (ImageFormat::Bmp, "a.bmp", true),
        ] {
            let mut datos = Cursor::new(Vec::new());
            img.write_to(&mut datos, formato).unwrap();
            // Extensión equivocada a propósito: manda el contenido.
            let ruta = guardar(&format!("{nombre}.jpg"), datos.get_ref());
            let f = abrir(&ruta, (100, 100), FONDO).unwrap();
            assert_eq!((f.mapa.ancho, f.mapa.alto, f.original), (8, 4, (8, 4)), "{nombre}");
            assert!(parecido(pixel(&f.mapa, 0, 0), [50, 100, 200]), "{nombre}");
            assert!(!alfa || pixel(&f.mapa, 7, 3) == [30, 20, 10], "{nombre}");
            std::fs::remove_file(ruta).unwrap();
        }
    }

    #[test]
    fn un_jpeg_cortado_se_muestra_y_la_basura_da_error() {
        let j = jpeg();
        let cortado = guardar("cortado.jpg", &j[..j.len() - 20]);
        assert!(abrir(&cortado, (100, 100), FONDO).is_ok());
        std::fs::remove_file(cortado).unwrap();
        for (nombre, datos) in
            [("vacio.jpg", &b""[..]), ("texto.png", b"hola"), ("solo-inicio.jpg", b"\xFF\xD8\xFF")]
        {
            let ruta = guardar(nombre, datos);
            assert!(abrir(&ruta, (100, 100), FONDO).is_err(), "{nombre}");
            std::fs::remove_file(ruta).unwrap();
        }
        assert_eq!(
            abrir(Path::new("/no/existe.jpg"), (9, 9), FONDO).err().unwrap(),
            "el archivo ya no está"
        );
    }
}
