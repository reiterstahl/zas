use crate::animacion::puede_moverse;
use crate::color::{Perfil, icc_de_heif, icc_de_jpeg};
use crate::jpeg::{self, Factores, MAX_PIXELES};
use crate::permiso::{Lector, siempre};
use crate::{Mapa, Orientacion, Paso, Permiso, encajar, reducir, reservar};
use image::{ColorType, DynamicImage, ImageDecoder, ImageReader, Limits, RgbaImage};
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Por qué no se pudo abrir una foto. El texto lo pone cada interfaz, en su idioma.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    NoEsta,
    SinPermiso,
    Danada,
    MuyGrande(usize, usize),
    /// Windows sabe abrirlo, pero le falta instalar el decodificador.
    FaltaCodec(Formato),
    /// Otro problema al leer el archivo, tal como lo cuenta el sistema.
    Lectura(String),
    /// Dejó de hacer falta antes de terminar. Nadie llega a verlo.
    Cancelada,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formato {
    Heic,
    Avif,
}

/// Foto lista para mostrar: derecha, sin transparencia y ajustada al destino.
pub struct Foto {
    pub mapa: Mapa,
    /// Tamaño del archivo a escala real, ya con la orientación aplicada.
    pub original: (usize, usize),
    /// Puede tener más cuadros. `mapa` es el primero.
    pub animada: bool,
    pub etapas: Etapas,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Etapas {
    pub leer: Duration,
    pub decodificar: Duration,
    pub ajustar: Duration,
}

/// Abre la foto al tamaño exacto con el que entra en `destino`, con hasta `hilos` núcleos.
pub fn abrir(
    ruta: &Path,
    destino: (usize, usize),
    fondo: [u8; 3],
    hilos: usize,
) -> Result<Foto, Error> {
    abrir_con(ruta, destino, fondo, hilos, &siempre)
}

pub fn abrir_con(
    ruta: &Path,
    destino: (usize, usize),
    fondo: [u8; 3],
    hilos: usize,
    permiso: Permiso,
) -> Result<Foto, Error> {
    preparar(ruta, destino, fondo, true, hilos, permiso)
}

/// Cuántos hilos vale la pena usar para una sola foto.
pub fn nucleos() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get()).min(16)
}

/// Abre la foto a escala real, o lo más grande que admita la GPU si excede `max_lado`.
pub fn abrir_completa(
    ruta: &Path,
    max_lado: usize,
    fondo: [u8; 3],
    permiso: Permiso,
) -> Result<Foto, Error> {
    preparar(ruta, (max_lado, max_lado), fondo, false, nucleos(), permiso)
}

fn preparar(
    ruta: &Path,
    destino: (usize, usize),
    fondo: [u8; 3],
    a_pantalla: bool,
    hilos: usize,
    permiso: Permiso,
) -> Result<Foto, Error> {
    let t = Instant::now();
    leer(ruta, permiso)
        .and_then(|datos| {
            let leer = t.elapsed();
            let mut foto = interpretar(&datos, destino, fondo, a_pantalla, hilos, permiso)?;
            foto.etapas.leer = leer;
            Ok(foto)
        })
        // Una decodificación cortada parece un archivo dañado.
        .map_err(|e| if permiso(Paso::Seguir) { e } else { Error::Cancelada })
}

fn leer(ruta: &Path, permiso: Permiso) -> Result<Vec<u8>, Error> {
    /// Ninguna foto de las que se aceptan pesa esto.
    const MAX_ARCHIVO: u64 = 2 << 30;
    let error = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::NotFound => Error::NoEsta,
        std::io::ErrorKind::PermissionDenied => Error::SinPermiso,
        _ => Error::Lectura(e.to_string()),
    };
    let archivo = std::fs::File::open(ruta).map_err(error)?;
    let largo = archivo.metadata().map_err(error)?.len();
    if largo > MAX_ARCHIVO {
        return Err(Error::Danada);
    }
    if !permiso(Paso::Leer(largo as usize)) {
        return Err(Error::Cancelada);
    }
    let mut datos = Vec::new();
    datos.try_reserve_exact(largo as usize).map_err(|e| error(e.into()))?;
    archivo.take(MAX_ARCHIVO).read_to_end(&mut datos).map_err(error)?;
    Ok(datos)
}

/// Abre una foto que ya está en memoria.
pub fn interpretar(
    datos: &[u8],
    destino: (usize, usize),
    fondo: [u8; 3],
    a_pantalla: bool,
    hilos: usize,
    permiso: Permiso,
) -> Result<Foto, Error> {
    let t = Instant::now();
    let mut animada = false;
    let (mapa, original, orientacion, icc) = if datos.starts_with(&[0xFF, 0xD8]) {
        let o = Orientacion::de_jpeg(datos);
        let max = o.dimensiones(destino.0, destino.1);
        let factores = if a_pantalla { Factores::Potencias } else { Factores::Octavos };
        let icc = icc_de_jpeg(datos);
        let (mapa, original) =
            jpeg::decodificar(datos, max, factores, hilos, icc.as_deref(), permiso)?;
        (mapa, original, o, icc)
    } else {
        animada = puede_moverse(datos);
        otros_formatos(datos, fondo, permiso)?
    };
    let decodificar = t.elapsed();
    if !permiso(Paso::Seguir) {
        return Err(Error::Cancelada);
    }

    let t = Instant::now();
    // Reducir antes de girar: hay menos píxeles que mover.
    let max = orientacion.dimensiones(destino.0, destino.1);
    let (w, h) = encajar(mapa.ancho, mapa.alto, max.0, max.1);
    let mut mapa = if (w, h) == (mapa.ancho, mapa.alto) { mapa } else { reducir(&mapa, w, h) };
    // También después de reducir. Las de cuatro tintas ya pasaron por su perfil.
    if let Some(p) = icc.and_then(|icc| Perfil::leer(&icc)).filter(|p| !p.es_de_tintas()) {
        p.aplicar(&mut mapa);
    }
    let mapa = orientacion.aplicar(mapa);
    Ok(Foto {
        mapa,
        original: orientacion.dimensiones(original.0, original.1),
        animada,
        etapas: Etapas { leer: Duration::ZERO, decodificar, ajustar: t.elapsed() },
    })
}

type Decodificada = (Mapa, (usize, usize), Orientacion, Option<Vec<u8>>);

/// PNG, WebP, GIF y BMP; con lo demás se intenta por el sistema. El formato sale del contenido, no de
/// la extensión.
fn otros_formatos(datos: &[u8], fondo: [u8; 3], permiso: Permiso) -> Result<Decodificada, Error> {
    use image::ImageFormat::{Bmp, Gif, Png, WebP};
    if !matches!(image::guess_format(datos), Ok(Png | WebP | Gif | Bmp)) {
        let mut mapa = SISTEMA.get().ok_or(Error::Danada)?(datos, permiso)?;
        let original = (mapa.ancho, mapa.alto);
        let icc = icc_de_heif(datos);
        let opaca = mapa.bgrx.as_chunks::<4>().0.iter().fold(255, |o, p| o & p[3]) == 255;
        let icc = if opaca { icc } else { apoyar_con_perfil(&mut mapa, fondo, icc) };
        return Ok((mapa, original, Orientacion::NORMAL, icc));
    }
    let error = |_| Error::Danada;
    let mut lector = ImageReader::new(Lector::nuevo(datos, permiso))
        .with_guessed_format()
        .map_err(|_| Error::Danada)?;
    lector.limits(limites());
    let mut d = lector.into_decoder().map_err(error)?;
    let (w, h) = d.dimensions();
    let original = (w as usize, h as usize);
    if original.0 * original.1 > MAX_PIXELES {
        return Err(Error::MuyGrande(original.0, original.1));
    }
    let orientacion =
        d.orientation().map_or(Orientacion::NORMAL, |o| Orientacion::nueva(o.to_exif() as u32));
    let icc = d.icc_profile().ok().flatten();
    // Lo que no es RGBA de 8 bits se copia para convertirlo.
    let copia = if d.color_type() == ColorType::Rgba8 { 0 } else { original.0 * original.1 * 4 };
    reservar(permiso, d.total_bytes() as usize + copia, original)?;
    let imagen = DynamicImage::from_decoder(d).map_err(error)?;
    let (mut mapa, opaca) = a_mapa(imagen.into_rgba8());
    let icc = if opaca { icc } else { apoyar_con_perfil(&mut mapa, fondo, icc) };
    Ok((mapa, original, orientacion, icc))
}

/// El fondo ya está en los colores de la pantalla: primero se convierte la foto y después se apoya.
/// Devuelve el perfil que falta aplicar, que ya no es ninguno.
fn apoyar_con_perfil(m: &mut Mapa, fondo: [u8; 3], icc: Option<Vec<u8>>) -> Option<Vec<u8>> {
    if let Some(p) = icc.and_then(|icc| Perfil::leer(&icc)).filter(|p| !p.es_de_tintas()) {
        p.aplicar(m);
    }
    apoyar(m, fondo);
    None
}

pub fn limites() -> Limits {
    let mut l = Limits::default();
    l.max_alloc = Some(MAX_PIXELES as u64 * 4);
    l
}

/// Lleva RGBA a BGRA. También dice si es toda opaca.
pub fn a_mapa(imagen: RgbaImage) -> (Mapa, bool) {
    let (ancho, alto) = (imagen.width() as usize, imagen.height() as usize);
    let mut bgrx = imagen.into_raw();
    let mut todas = 255;
    for p in bgrx.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        todas &= p[3];
    }
    (Mapa { ancho, alto, bgrx }, todas == 255)
}

/// Apoya las partes transparentes sobre el fondo.
pub fn apoyar(m: &mut Mapa, [r, g, b]: [u8; 3]) {
    for p in m.bgrx.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        for (c, f) in p.iter_mut().zip([b, g, r]) {
            *c = ((*c as u32 * a + f as u32 * (255 - a) + 127) / 255) as u8;
        }
        p[3] = 255;
    }
}

/// Entrega la imagen derecha, en BGRA y con los colores del archivo.
type Sistema = fn(&[u8], Permiso) -> Result<Mapa, Error>;
static SISTEMA: OnceLock<Sistema> = OnceLock::new();

/// Con qué abrir los formatos que Zas no trae, como HEIC y AVIF.
pub fn usar_sistema(f: Sistema) {
    _ = SISTEMA.set(f);
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::orientacion::pruebas::app1;
    use image::{ExtendedColorType, ImageEncoder, ImageFormat, Rgba, RgbaImage};
    use moxcms::ColorProfile;
    use std::cell::Cell;
    use std::io::Cursor;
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
        let f = abrir(&ruta, (100, 20), FONDO, 4).unwrap();
        assert_eq!((f.original, f.mapa.ancho, f.mapa.alto), ((20, 40), 10, 20));
        assert!(parecido(pixel(&f.mapa, 5, 2), [0, 0, 255]), "arriba va el rojo");
        assert!(parecido(pixel(&f.mapa, 5, 17), [255, 0, 0]), "abajo va el azul");
        let c = abrir_completa(&ruta, 16384, FONDO, &siempre).unwrap();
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
            let f = abrir(&ruta, (100, 100), FONDO, 4).unwrap();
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
        assert!(abrir(&cortado, (100, 100), FONDO, 4).is_ok());
        std::fs::remove_file(cortado).unwrap();
        for (nombre, datos) in
            [("vacio.jpg", &b""[..]), ("texto.png", b"hola"), ("solo-inicio.jpg", b"\xFF\xD8\xFF")]
        {
            let ruta = guardar(nombre, datos);
            assert!(abrir(&ruta, (100, 100), FONDO, 4).is_err(), "{nombre}");
            std::fs::remove_file(ruta).unwrap();
        }
        assert_eq!(
            abrir(Path::new("/no/existe.jpg"), (9, 9), FONDO, 4).err().unwrap(),
            Error::NoEsta
        );
    }

    /// Un PNG de 4×4, todo de un color, con ese perfil.
    fn png_con_perfil(pixel: &[u8], color: ExtendedColorType, perfil: &ColorProfile) -> Vec<u8> {
        let mut v = Vec::new();
        let mut e = image::codecs::png::PngEncoder::new(&mut v);
        e.set_icc_profile(perfil.encode().unwrap()).unwrap();
        e.write_image(&pixel.repeat(16), 4, 4, color).unwrap();
        v
    }

    #[test]
    fn el_perfil_de_la_foto_no_cambia_el_color_del_fondo() {
        use ExtendedColorType::{La8, Rgba8};
        const AZUL: [u8; 3] = [40, 90, 200];
        let (p3, gris) = (ColorProfile::new_display_p3(), ColorProfile::new_gray_with_gamma(1.0));
        // P3 (200, 150, 100) es (209, 147, 91) en sRGB; el gris lineal 55 es 128.
        for (nombre, datos, bgr) in [
            ("p3-nada", png_con_perfil(&[200, 150, 100, 0], Rgba8, &p3), [200, 90, 40]),
            ("p3-todo", png_con_perfil(&[200, 150, 100, 255], Rgba8, &p3), [91, 147, 209]),
            ("p3-medio", png_con_perfil(&[200, 150, 100, 128], Rgba8, &p3), [145, 119, 125]),
            ("gris-nada", png_con_perfil(&[55, 0], La8, &gris), [200, 90, 40]),
            ("gris-todo", png_con_perfil(&[55, 255], La8, &gris), [128, 128, 128]),
            ("gris-medio", png_con_perfil(&[55, 128], La8, &gris), [164, 109, 84]),
        ] {
            let ruta = guardar(nombre, &datos);
            let m = abrir(&ruta, (100, 100), AZUL, 4).unwrap().mapa;
            let p = pixel(&m, 1, 1);
            assert!(p.iter().zip(bgr).all(|(a, b)| a.abs_diff(b) <= 2), "{nombre}: {p:?}");
            std::fs::remove_file(ruta).unwrap();
        }
    }

    #[test]
    fn deja_de_decodificar_cuando_ya_no_hace_falta() {
        let mut azar = 7u32;
        let ruido = RgbaImage::from_fn(400, 300, |_, _| {
            azar = azar.wrapping_mul(1_103_515_245).wrapping_add(12345);
            Rgba((azar >> 4).to_le_bytes())
        });
        let mut datos = Cursor::new(Vec::new());
        ruido.write_to(&mut datos, ImageFormat::Png).unwrap();
        let ruta = guardar("ruido.png", datos.get_ref());
        let pasos = Cell::new(0);
        let hasta = |n: usize| {
            pasos.set(0);
            let permiso = |_| {
                pasos.set(pasos.get() + 1);
                pasos.get() <= n
            };
            abrir_con(&ruta, (100, 100), FONDO, 1, &permiso).map(|_| ())
        };
        assert_eq!(hasta(usize::MAX), Ok(()));
        let total = pasos.get();
        assert!(total > 50, "pregunta poco: {total}");
        for n in [0, 1, 2, 5, total / 2, total - 1] {
            assert_eq!(hasta(n), Err(Error::Cancelada), "{n}");
            assert!(pasos.get() <= n + 3, "siguió trabajando: {} de {n}", pasos.get());
        }
        std::fs::remove_file(ruta).unwrap();
    }
}
