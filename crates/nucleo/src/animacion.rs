//! GIF, WebP y PNG animados: un hilo prepara cada cuadro y lo entrega cuando le toca.

use crate::color::Perfil;
use crate::foto::{a_mapa, a_salvo, apoyar, limites};
use crate::jpeg::MAX_PIXELES;
use crate::{Error, Mapa};
use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
use image::error::{LimitError, LimitErrorKind};
use image::{AnimationDecoder, Frame, Frames, ImageDecoder, ImageError, ImageFormat, guess_format};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Muchos GIF viejos piden 0 o 10 ms sin quererlo. Los navegadores usan 100, y así se conocen.
const MUY_RAPIDO: Duration = Duration::from_millis(10);
const NORMAL: Duration = Duration::from_millis(100);

#[derive(Default)]
struct Estado {
    /// El cuadro que toca ahora, hasta que alguien lo muestre.
    cuadro: Option<Mapa>,
    parar: bool,
}

#[derive(Default)]
struct Compartido {
    estado: Mutex<Estado>,
    cambio: Condvar,
}

impl Compartido {
    fn estado(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Se detiene al soltarla.
pub struct Animacion(Arc<Compartido>);

impl Animacion {
    /// `avisar` se llama, desde otro hilo, cada vez que hay un cuadro para mostrar.
    pub fn nueva(ruta: PathBuf, fondo: [u8; 3], avisar: impl Fn() + Send + 'static) -> Self {
        let c = Arc::new(Compartido::default());
        let suyo = c.clone();
        std::thread::spawn(move || _ = a_salvo(|| reproducir(&suyo, ruta, fondo, avisar)));
        Self(c)
    }

    /// El cuadro que toca. Mientras nadie lo tome, la animación espera.
    pub fn tomar(&self) -> Option<Mapa> {
        let cuadro = self.0.estado().cuadro.take();
        self.0.cambio.notify_all();
        cuadro
    }
}

impl Drop for Animacion {
    fn drop(&mut self) {
        self.0.estado().parar = true;
        self.0.cambio.notify_all();
    }
}

/// Mira solo el encabezado. De un GIF recién se sabe al llegar al segundo cuadro.
pub fn puede_moverse(datos: &[u8]) -> bool {
    match guess_format(datos) {
        Ok(ImageFormat::Gif) => true,
        Ok(ImageFormat::WebP) => {
            datos.get(12..16) == Some(b"VP8X") && datos.get(20).is_some_and(|b| b & 2 != 0)
        }
        // Si es animado, el bloque acTL viene antes de los datos de la imagen.
        Ok(ImageFormat::Png) => encabezado_png(datos).any(|(tipo, _)| tipo == b"acTL"),
        _ => false,
    }
}

/// Tipo y largo de los bloques de un PNG que vienen antes de la imagen.
fn encabezado_png(datos: &[u8]) -> impl Iterator<Item = (&[u8], usize)> {
    let mut p = 8;
    std::iter::from_fn(move || {
        let (largo, tipo) = datos.get(p..p + 8)?.split_at(4);
        let largo = u32::from_be_bytes(largo.try_into().ok()?) as usize;
        p += 12 + largo;
        (tipo != b"IDAT").then_some((tipo, largo))
    })
}

/// Los colores van de a tres bytes. Si la lista está cortada, la biblioteca de PNG entra en pánico.
pub fn paleta_cortada(datos: &[u8]) -> bool {
    datos.starts_with(b"\x89PNG")
        && encabezado_png(datos).any(|(tipo, largo)| tipo == b"PLTE" && largo % 3 != 0)
}

type Lector<'a> = Cursor<&'a [u8]>;

pub fn cuadros(datos: &[u8]) -> Result<(Frames<'_>, Option<Perfil>), Error> {
    fn preparar<'a, D: ImageDecoder + AnimationDecoder<'a>>(
        mut d: D,
    ) -> image::ImageResult<(Frames<'a>, Option<Perfil>)> {
        d.set_limits(limites())?;
        medida(&d)?;
        let perfil = d.icc_profile().ok().flatten().and_then(|icc| Perfil::leer(&icc));
        Ok((d.into_frames(), perfil))
    }
    /// El de WebP no controla el tamaño por su cuenta.
    fn medida(d: &impl ImageDecoder) -> image::ImageResult<()> {
        let (w, h) = d.dimensions();
        if w as usize * h as usize > MAX_PIXELES {
            let e = LimitErrorKind::DimensionError;
            return Err(ImageError::Limits(LimitError::from_kind(e)));
        }
        Ok(())
    }
    if paleta_cortada(datos) {
        return Err(Error::Danada);
    }
    let lector: Lector = Cursor::new(datos);
    match guess_format(datos) {
        Ok(ImageFormat::Gif) => GifDecoder::new(lector).and_then(preparar),
        Ok(ImageFormat::WebP) => WebPDecoder::new(lector).and_then(preparar),
        Ok(ImageFormat::Png) => PngDecoder::new(lector).and_then(|mut d| {
            d.set_limits(limites())?;
            medida(&d)?;
            let perfil = d.icc_profile().ok().flatten().and_then(|icc| Perfil::leer(&icc));
            Ok((d.apng()?.into_frames(), perfil))
        }),
        _ => return Err(Error::Danada),
    }
    .map_err(|_| Error::Danada)
}

fn duracion(c: &Frame) -> Duration {
    let (n, d) = c.delay().numer_denom_ms();
    let dura = Duration::from_micros(n as u64 * 1000 / d.max(1) as u64);
    if dura <= MUY_RAPIDO { NORMAL } else { dura }
}

fn reproducir(
    c: &Compartido,
    ruta: PathBuf,
    fondo: [u8; 3],
    avisar: impl Fn(),
) -> Result<(), Error> {
    let datos = std::fs::read(ruta).map_err(|e| Error::Lectura(e.to_string()))?;
    let mut toca = Instant::now();
    loop {
        // Cada vuelta decodifica de nuevo: guardar todo podría ocupar gigas.
        let (cuadros, perfil) = cuadros(&datos)?;
        let mut vistos = 0;
        // Si se corta por la mitad, se repite lo que se pudo leer.
        for cuadro in cuadros.map_while(Result::ok) {
            let dura = duracion(&cuadro);
            let (mut mapa, opaca) = a_mapa(cuadro.into_buffer());
            if let Some(p) = &perfil {
                p.aplicar(&mut mapa);
            }
            if !opaca {
                apoyar(&mut mapa, fondo);
            }
            if !esperar_hasta(c, toca) {
                return Ok(());
            }
            let mut e = c.estado();
            // El anterior sigue sin mostrarse: la ventana está ocupada o minimizada.
            while e.cuadro.is_some() && !e.parar {
                e = c.cambio.wait(e).unwrap_or_else(|e| e.into_inner());
            }
            if e.parar {
                return Ok(());
            }
            e.cuadro = Some(mapa);
            drop(e);
            avisar();
            vistos += 1;
            // Un atraso chico se recupera; tras una pausa se sigue desde acá, sin correr.
            let ahora = Instant::now();
            toca = if ahora > toca + NORMAL { ahora } else { toca } + dura;
        }
        if vistos < 2 {
            return Ok(()); // era una imagen quieta
        }
    }
}

/// `false` si hay que parar.
fn esperar_hasta(c: &Compartido, toca: Instant) -> bool {
    loop {
        if c.estado().parar {
            return false;
        }
        let falta = toca.saturating_duration_since(Instant::now());
        if falta.is_zero() {
            return true;
        }
        // En Windows, `sleep` es mucho más preciso que esperar una condición con tiempo límite.
        std::thread::sleep(falta.min(Duration::from_millis(50)));
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Rgba, RgbaImage};
    use std::sync::mpsc;

    fn gif(colores: &[[u8; 4]], ms: u32) -> Vec<u8> {
        let mut v = Vec::new();
        let mut g = GifEncoder::new(&mut v);
        g.set_repeat(Repeat::Infinite).unwrap();
        for &c in colores {
            let i = RgbaImage::from_pixel(8, 6, Rgba(c));
            let espera = Delay::from_numer_denom_ms(ms, 1);
            g.encode_frame(Frame::from_parts(i, 0, 0, espera)).unwrap();
        }
        drop(g);
        v
    }

    fn poner(nombre: &str, datos: &[u8]) -> PathBuf {
        let r = std::env::temp_dir().join(format!("zas-anim-{}-{nombre}", std::process::id()));
        std::fs::write(&r, datos).unwrap();
        r
    }

    const ROJO: [u8; 4] = [255, 0, 0, 255];
    const VERDE: [u8; 4] = [0, 255, 0, 255];

    #[test]
    fn repite_los_cuadros_en_orden_y_a_su_ritmo() {
        let ruta = poner("dos.gif", &gif(&[ROJO, VERDE], 40));
        let (tx, rx) = mpsc::channel();
        let a = Animacion::nueva(ruta.clone(), [0; 3], move || _ = tx.send(Instant::now()));
        let mut tiempos = Vec::new();
        for i in 0..6 {
            tiempos.push(rx.recv_timeout(Duration::from_secs(5)).unwrap());
            let m = a.tomar().unwrap();
            assert_eq!((m.ancho, m.alto), (8, 6));
            let esperado = if i % 2 == 0 { [0, 0, 255, 255] } else { [0, 255, 0, 255] };
            assert_eq!(m.bgrx[..4], esperado, "cuadro {i}");
        }
        let total = tiempos[5] - tiempos[0];
        assert!(total >= Duration::from_millis(190), "demasiado rápido: {total:?}");
        // Sin nadie que los tome, no se acumulan.
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
        drop(a);
        std::fs::remove_file(ruta).unwrap();
    }

    #[test]
    fn mueve_tambien_webp_y_png() {
        let webp = include_bytes!("../../../tools/muestras/mueve.webp").to_vec();
        let mut apng = Vec::new();
        let mut e = png::Encoder::new(&mut apng, 2, 1);
        e.set_color(png::ColorType::Rgba);
        e.set_animated(2, 0).unwrap();
        e.set_frame_delay(400, 1000).unwrap();
        let mut w = e.write_header().unwrap();
        w.write_image_data(&ROJO.repeat(2)).unwrap();
        w.write_image_data(&VERDE.repeat(2)).unwrap();
        w.finish().unwrap();
        for (nombre, datos) in [("m.webp", webp), ("m.png", apng)] {
            assert!(puede_moverse(&datos), "{nombre}");
            let (cuadros, _) = cuadros(&datos).unwrap();
            let vistos: Vec<_> = cuadros
                .map(|c| c.unwrap())
                .map(|c| (duracion(&c).as_millis(), c.into_buffer().get_pixel(0, 0).0))
                .collect();
            assert_eq!(vistos, [(400, ROJO), (400, VERDE)], "{nombre}");
        }
    }

    #[test]
    fn un_tamano_imposible_da_error() {
        let mut webp = include_bytes!("../../../tools/muestras/mueve.webp").to_vec();
        assert!(cuadros(&webp).is_ok());
        webp[24..30].fill(0xFF); // 16 millones por lado
        assert!(cuadros(&webp).is_err());
    }

    #[test]
    fn un_gif_quieto_entrega_su_unico_cuadro_y_termina() {
        let ruta = poner("uno.gif", &gif(&[VERDE], 0));
        let (tx, rx) = mpsc::channel();
        let a = Animacion::nueva(ruta.clone(), [0; 3], move || _ = tx.send(()));
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(a.tomar().is_some());
        // El hilo terminó y soltó el aviso: no viene nada más.
        let fin = rx.recv_timeout(Duration::from_secs(5));
        assert_eq!(fin, Err(mpsc::RecvTimeoutError::Disconnected));
        std::fs::remove_file(ruta).unwrap();
    }

    #[test]
    fn reconoce_los_que_pueden_moverse() {
        assert!(puede_moverse(&gif(&[ROJO, VERDE], 50)));
        let mut quieto = Cursor::new(Vec::new());
        RgbaImage::new(3, 3).write_to(&mut quieto, ImageFormat::Png).unwrap();
        let mut png = quieto.into_inner();
        assert!(!puede_moverse(&png));
        // El bloque acTL va detrás del IHDR, que ocupa siempre lo mismo.
        png.splice(33..33, *b"\0\0\0\x08acTL\0\0\0\x02\0\0\0\0\0\0\0\0");
        assert!(puede_moverse(&png));
        let webp = |marcas| [&b"RIFF\0\0\0\0WEBPVP8X\x0A\0\0\0"[..], &[marcas, 0, 0, 0]].concat();
        assert!(puede_moverse(&webp(2)) && !puede_moverse(&webp(0)));
        assert!(!puede_moverse(b"") && !puede_moverse(b"\x89PNG\r\n\x1a\n\0\0"));
    }
}
