//! GIF, WebP, PNG y SVG animados: un hilo prepara cada cuadro y lo entrega cuando le toca.

use crate::color::Perfil;
use crate::foto::{Animado, PILA_LARGA};
use crate::foto::{a_mapa, a_salvo, apoyar, leer, limites};
use crate::{Error, Mapa, nucleos, validar_dimensiones};
use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
use image::error::{LimitError, LimitErrorKind};
use image::{AnimationDecoder, Frame, Frames, ImageDecoder, ImageError, ImageFormat, guess_format};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Muchos GIF viejos piden 0 o 10 ms sin quererlo. Los navegadores usan 100, y así se conocen.
const MUY_RAPIDO: Duration = Duration::from_millis(10);
const NORMAL: Duration = Duration::from_millis(100);

/// Cada cuánto se mira si un SVG cambió, y hasta qué tamaño se lo dibuja mientras se mueve.
const PASO: Duration = Duration::from_micros(16_667);
const LADO_EN_MOVIMIENTO: usize = 3840;
/// Si un cuadro tarda más que esto, se achican los que siguen; y si no alcanza, se lo deja quieto.
const LENTO: Duration = Duration::from_millis(40);
const DEMASIADO_LENTO: Duration = Duration::from_millis(700);
/// Cuánto se ve el final de un SVG que termina antes de volver a empezar.
const PAUSA: f64 = 1.0;

/// Una imagen entera, o solo la parte que cambió desde la anterior, con su lugar.
pub struct Cuadro {
    pub mapa: Mapa,
    pub lugar: Option<(usize, usize)>,
}

/// Qué cambió en la imagen que se ve.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cambio {
    Todo,
    /// Desde dónde, y cuánto mide.
    Parte {
        x: usize,
        y: usize,
        ancho: usize,
        alto: usize,
    },
}

impl Cuadro {
    /// Lo pone sobre el que se veía. Nada si no le corresponde.
    pub fn sobre(self, visto: &mut Option<Mapa>) -> Option<Cambio> {
        let Some((x, y)) = self.lugar else {
            *visto = Some(self.mapa);
            return Some(Cambio::Todo);
        };
        let (v, Mapa { ancho, alto, bgrx }) = (visto.as_mut()?, self.mapa);
        if x + ancho > v.ancho || y + alto > v.alto {
            return None;
        }
        let filas = v.bgrx.chunks_exact_mut(v.ancho * 4).skip(y);
        for (destino, origen) in filas.zip(bgrx.chunks_exact(ancho * 4)) {
            destino[x * 4..][..ancho * 4].copy_from_slice(origen);
        }
        Some(Cambio::Parte { x, y, ancho, alto })
    }
}

#[derive(Default)]
struct Estado {
    /// El cuadro que toca ahora, hasta que alguien lo muestre.
    cuadro: Option<Cuadro>,
    /// El lado más largo con el que se la está viendo.
    lado: usize,
    /// Si se repite sin que nadie lo pida. Nada mientras no se sepa que se mueve.
    natural: Option<bool>,
    /// Lo que se eligió, si es otra cosa.
    pedido: Option<bool>,
    parar: bool,
}

impl Estado {
    fn repite(&self) -> bool {
        self.pedido.or(self.natural).unwrap_or(true)
    }
}

#[derive(Default)]
struct Compartido {
    estado: Mutex<Estado>,
    cambio: Condvar,
    /// Para abandonar un dibujo por la mitad.
    cancelar: AtomicBool,
}

impl Compartido {
    fn estado(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Se detiene al soltarla.
pub struct Animacion(Arc<Compartido>);

impl Animacion {
    /// `repetir` es lo que se eligió, si no es lo que cada imagen hace sola. `avisar` se llama, desde
    /// otro hilo, cada vez que hay un cuadro para mostrar.
    pub fn nueva(
        ruta: PathBuf,
        fondo: [u8; 3],
        repetir: Option<bool>,
        avisar: impl Fn() + Send + 'static,
    ) -> Self {
        let c = Arc::new(Compartido::default());
        c.estado().pedido = repetir;
        let suyo = c.clone();
        // La pila larga es para los SVG, que se leen de adentro hacia afuera.
        let hilo = std::thread::Builder::new().stack_size(PILA_LARGA);
        _ = hilo.spawn(move || _ = a_salvo(|| reproducir(&suyo, ruta, fondo, avisar)));
        Self(c)
    }

    /// ¿Se repite? Nada si todavía no se sabe que se mueve, o si resultó estar quieta.
    pub fn repite(&self) -> Option<bool> {
        let e = self.0.estado();
        e.natural.map(|_| e.repite())
    }

    /// Repite si no repetía, y al revés: entonces se detiene al terminar la vuelta. Devuelve lo que
    /// hay que recordar: nada si es lo que la imagen hace sola.
    pub fn alternar_repeticion(&self) -> Option<bool> {
        let mut e = self.0.estado();
        let nuevo = !e.repite();
        e.pedido = (e.natural != Some(nuevo)).then_some(nuevo);
        self.0.cambio.notify_all();
        e.pedido
    }

    /// Pone el cuadro que toca sobre el que se veía, y dice qué cambió. Mientras nadie lo tome, la
    /// animación espera.
    pub fn tomar(&self, visto: &mut Option<Mapa>) -> Option<Cambio> {
        let cuadro = self.0.estado().cuadro.take();
        let cambio = cuadro.and_then(|c| c.sobre(visto));
        self.0.cambio.notify_all();
        cambio
    }

    /// Con qué tamaño se la ve ahora, en píxeles: el lado más largo. Un SVG se dibuja a esa medida;
    /// los demás formatos tienen la suya.
    pub fn mirar(&self, lado: f64) {
        let lado = lado.ceil().clamp(1.0, 65536.0) as usize;
        let mut e = self.0.estado();
        if e.lado != lado {
            e.lado = lado;
            self.0.cambio.notify_all();
        }
    }
}

impl Drop for Animacion {
    fn drop(&mut self) {
        self.0.estado().parar = true;
        self.0.cancelar.store(true, Relaxed);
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
        if validar_dimensiones(w as usize, h as usize).is_err() {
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
    let datos = leer(&ruta, &|_| !c.estado().parar)?;
    if let Ok(texto) = std::str::from_utf8(&datos)
        && let Some(a) = Animado::leer(texto, fondo, &c.cancelar)
    {
        drop(datos);
        return mover(c, &a, avisar);
    }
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
            if !entregar(c, Cuadro { mapa, lugar: None }, &avisar) {
                return Ok(());
            }
            vistos += 1;
            if vistos == 2 {
                c.estado().natural = Some(true);
            }
            // Un atraso chico se recupera; tras una pausa se sigue desde acá, sin correr.
            let ahora = Instant::now();
            toca = if ahora > toca + NORMAL { ahora } else { toca } + dura;
        }
        if vistos < 2 {
            return Ok(()); // era una imagen quieta
        }
        let mut e = c.estado();
        while !e.repite() && !e.parar {
            e = c.cambio.wait(e).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// Deja el cuadro para que lo muestren. `false` si hay que parar.
fn entregar(c: &Compartido, cuadro: Cuadro, avisar: &impl Fn()) -> bool {
    let mut e = c.estado();
    // El anterior sigue sin mostrarse: la ventana está ocupada o minimizada.
    while e.cuadro.is_some() && !e.parar {
        e = c.cambio.wait(e).unwrap_or_else(|e| e.into_inner());
    }
    if e.parar {
        return false;
    }
    e.cuadro = Some(cuadro);
    drop(e);
    avisar();
    true
}

/// Mueve un SVG: lo dibuja como está en cada momento, y cuando se detiene, a la medida justa.
fn mover(c: &Compartido, a: &Animado, avisar: impl Fn()) -> Result<(), Error> {
    let fin = a.fin();
    c.estado().natural = Some(fin.is_infinite());
    // El momento que se ve es `desde` más lo que pasó a partir de `inicio`.
    let (mut inicio, mut desde) = (Instant::now(), 0.0);
    // Dónde se detiene uno que no termina solo.
    let mut corte = None;
    let (mut visto, mut lado_visto) = (String::new(), 0);
    // El último dibujo, para pintar solo lo que cambie; y si desde el último entero hubo partes.
    let (mut previo, mut con_partes) = (None, false);
    // Con qué tamaño se dibujó el final.
    let mut terminado = 0;
    let mut achicar = 1.0;
    // Para un dibujo simple, crear hilos cuesta más que dibujar.
    let mut hilos = 1;
    let mut pesado = false;
    let mut e = c.estado();
    loop {
        if e.parar {
            return Ok(());
        }
        let repite = e.repite() && !pesado;
        let mut t = desde + inicio.elapsed().as_secs_f64();
        let hasta = if fin.is_finite() {
            fin
        } else if repite {
            // Si estaba detenido, sigue desde donde quedó.
            if let Some(c) = corte.take().filter(|c| t >= *c) {
                (inicio, desde, t) = (Instant::now(), c, c);
            }
            f64::INFINITY
        } else {
            *corte.get_or_insert_with(|| a.corte(t))
        };
        let quieto = t >= hasta;
        let otra_vez = quieto && repite && terminado != 0;
        if otra_vez && t >= hasta + PAUSA {
            (inicio, desde, terminado) = (Instant::now(), 0.0, 0);
            continue;
        }
        // Quieto, o sin nadie que lo mire todavía: se espera sin gastar nada.
        if e.lado == 0 || (quieto && e.lado == terminado) {
            e = if otra_vez {
                let falta = Duration::from_secs_f64(hasta + PAUSA - t);
                c.cambio.wait_timeout(e, falta).unwrap_or_else(|e| e.into_inner()).0
            } else {
                c.cambio.wait(e).unwrap_or_else(|e| e.into_inner())
            };
            continue;
        }
        let lado = e.lado;
        drop(e);
        let (medida, momento) = match quieto {
            // Lo que no termina, justo al final de la vuelta ya está como al principio.
            true if fin.is_infinite() => (lado, (hasta - 0.001).max(0.0)),
            true => (lado, hasta),
            false => (((lado.min(LADO_EN_MOVIMIENTO) as f64 * achicar) as usize).max(1), t),
        };
        terminado = if quieto { lado } else { 0 };
        let empezo = Instant::now();
        let texto = a.texto(momento);
        // Al cortar una línea inclinada cambia apenas su borde: lo que queda quieto va de una pieza.
        let entero = medida != lado_visto || (quieto && con_partes);
        if texto != visto || entero {
            let antes = previo.as_ref().filter(|_| !entero);
            let medidas = (medida, medida);
            let (cuadro, arbol) = a.pintar_texto(&texto, antes, medidas, hilos, &c.cancelar)?;
            (visto, lado_visto, previo) = (texto, medida, Some(arbol));
            let costo = empezo.elapsed();
            let parte = cuadro.as_ref().is_none_or(|c| c.lugar.is_some());
            con_partes = parte && (con_partes || cuadro.is_some());
            if let Some(cuadro) = cuadro
                && !entregar(c, cuadro, &avisar)
            {
                return Ok(());
            }
            // Recién con todos los hilos se sabe si es lento.
            let con_todos = hilos >= nucleos();
            if costo > PASO / 2 {
                hilos = nucleos();
            } else if parte && costo < PASO / 8 {
                hilos = 1;
            }
            if con_todos && !quieto && costo > DEMASIADO_LENTO && repite {
                // Ya no hay nada que repetir: llega hasta su final, y si no tiene, queda como está.
                pesado = true;
                c.estado().natural = None;
                if fin.is_infinite() {
                    return Ok(());
                }
            }
            if con_todos && costo > LENTO && medida > 800 {
                achicar *= 0.8;
            }
        }
        // Siempre queda un respiro para los demás programas.
        let descanso = (empezo.elapsed() / 4).max(PASO.saturating_sub(empezo.elapsed()));
        if !quieto && !esperar_hasta(c, Instant::now() + descanso) {
            return Ok(());
        }
        e = c.estado();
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

    fn tomar(a: &Animacion) -> Mapa {
        let mut m = None;
        assert_eq!(a.tomar(&mut m), Some(Cambio::Todo));
        m.unwrap()
    }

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
    fn una_animacion_detenida_no_inicia_la_lectura_de_cuadros() {
        let ruta = poner("detenida.gif", &gif(&[ROJO, VERDE], 40));
        let c = Compartido::default();
        c.estado().parar = true;
        let r = reproducir(&c, ruta.clone(), [0; 3], || panic!("no debe avisar"));
        std::fs::remove_file(ruta).unwrap();
        assert_eq!(r, Err(Error::Cancelada));
    }

    #[test]
    fn repite_los_cuadros_en_orden_y_a_su_ritmo() {
        let ruta = poner("dos.gif", &gif(&[ROJO, VERDE], 40));
        let (tx, rx) = mpsc::channel();
        let a = Animacion::nueva(ruta.clone(), [0; 3], None, move || _ = tx.send(Instant::now()));
        let mut tiempos = Vec::new();
        for i in 0..6 {
            tiempos.push(rx.recv_timeout(Duration::from_secs(5)).unwrap());
            let m = tomar(&a);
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
    fn un_svg_se_mueve_a_la_medida_y_al_terminar_espera() {
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 4 2'><style>\
            @keyframes a{to{fill:#0f0}} rect{fill:red;animation:a .3s linear forwards}</style>\
            <rect width='4' height='2'/></svg>";
        let ruta = poner("mueve.svg", svg.as_bytes());
        let (tx, rx) = mpsc::channel();
        let a = Animacion::nueva(ruta.clone(), [0; 3], None, move || _ = tx.send(()));
        // Hasta que alguien la mire no hace nada.
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
        a.mirar(200.0);
        let (mut vistos, mut ultimo) = (0, None);
        while rx.recv_timeout(Duration::from_millis(500)).is_ok() {
            let m = tomar(&a);
            assert_eq!((m.ancho, m.alto), (200, 100));
            vistos += 1;
            ultimo = Some(m);
        }
        assert!(vistos > 1, "{vistos} cuadros");
        assert_eq!(ultimo.unwrap().bgrx[..4], [0, 255, 0, 255]);
        // Al ampliarla, se dibuja de nuevo con más detalle, y una sola vez.
        a.mirar(400.0);
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(tomar(&a).ancho, 400);
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
        drop(a);
        std::fs::remove_file(ruta).unwrap();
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
        let a = Animacion::nueva(ruta.clone(), [0; 3], None, move || _ = tx.send(()));
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        tomar(&a);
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

    /// Los colores de los cuadros que llegan hasta que se detiene.
    fn ver(a: &Animacion, rx: &mpsc::Receiver<()>, cuantos: usize) -> Vec<[u8; 4]> {
        let mut v = Vec::new();
        while v.len() < cuantos && rx.recv_timeout(Duration::from_millis(600)).is_ok() {
            v.push(tomar(a).bgrx[..4].try_into().unwrap());
        }
        v
    }

    #[test]
    fn un_gif_se_detiene_en_el_ultimo_cuadro_y_vuelve_a_empezar_si_se_pide() {
        const R: [u8; 4] = [0, 0, 255, 255];
        const V: [u8; 4] = [0, 255, 0, 255];
        let ruta = poner("una-vez.gif", &gif(&[ROJO, VERDE], 30));
        let (tx, rx) = mpsc::channel();
        let a = Animacion::nueva(ruta.clone(), [0; 3], Some(false), move || _ = tx.send(()));
        assert_eq!(ver(&a, &rx, 9), [R, V], "una sola vuelta");
        assert_eq!(a.repite(), Some(false));
        // Es lo que un GIF hace solo: no hay nada que recordar.
        assert_eq!(a.alternar_repeticion(), None);
        assert_eq!(a.repite(), Some(true));
        assert_eq!(ver(&a, &rx, 5), [R, V, R, V, R]);
        // Termina la vuelta que estaba.
        assert_eq!(a.alternar_repeticion(), Some(false));
        assert_eq!(ver(&a, &rx, 9), [V]);
        drop(a);
        std::fs::remove_file(ruta).unwrap();
    }

    #[test]
    fn una_imagen_quieta_no_ofrece_repetir() {
        let ruta = poner("quieta.gif", &gif(&[VERDE], 0));
        let (tx, rx) = mpsc::channel();
        let a = Animacion::nueva(ruta.clone(), [0; 3], Some(true), move || _ = tx.send(()));
        assert_eq!(ver(&a, &rx, 9).len(), 1);
        assert_eq!(a.repite(), None);
        std::fs::remove_file(ruta).unwrap();
    }

    fn svg(animacion: &str) -> String {
        format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 4 2'><style>\
            @keyframes a{{to{{fill:#0f0}}}} rect{{fill:red;animation:a {animacion}}}</style>\
            <rect width='4' height='2'/></svg>"
        )
    }

    #[test]
    fn un_svg_que_termina_se_puede_repetir() {
        let ruta = poner("otra-vez.svg", svg(".2s linear forwards").as_bytes());
        let (tx, rx) = mpsc::channel();
        let a = Animacion::nueva(ruta.clone(), [0; 3], None, move || _ = tx.send(()));
        a.mirar(40.0);
        let primera = ver(&a, &rx, 999);
        assert_eq!((a.repite(), primera.last()), (Some(false), Some(&[0, 255, 0, 255])));
        // Terminó hace rato: vuelve a empezar enseguida, y después de cada final hace una pausa.
        let empezo = Instant::now();
        assert_eq!(a.alternar_repeticion(), Some(true));
        let (mut finales, mut antes) = (0, 0);
        while finales < 2 {
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
            let verde = tomar(&a).bgrx[1];
            assert!(verde >= antes || antes == 255, "salta de {antes} a {verde}");
            finales += (verde == 255) as usize;
            antes = verde;
        }
        assert!(empezo.elapsed() >= Duration::from_millis(1350), "{:?}", empezo.elapsed());
        assert_eq!(a.alternar_repeticion(), None);
        std::thread::sleep(Duration::from_millis(1200));
        assert!(rx.try_recv().is_err(), "ya no empieza otra vez");
        drop(a);
        std::fs::remove_file(ruta).unwrap();
    }

    #[test]
    fn un_svg_sin_fin_se_detiene_al_final_de_una_vuelta_y_sigue_si_se_pide() {
        let ruta = poner("sin-fin.svg", svg(".3s linear infinite").as_bytes());
        let (tx, rx) = mpsc::channel();
        let a = Animacion::nueva(ruta.clone(), [0; 3], Some(false), move || _ = tx.send(()));
        a.mirar(40.0);
        let vistos = ver(&a, &rx, 999);
        assert!(vistos.last().unwrap()[1] > 250, "se detuvo en {:?}", vistos.last());
        assert_eq!(a.repite(), Some(false));
        assert_eq!(a.alternar_repeticion(), None);
        assert!(ver(&a, &rx, 40).len() > 1);
        assert_eq!(a.alternar_repeticion(), Some(false));
        assert!(ver(&a, &rx, 999).last().unwrap()[1] > 250);
        drop(a);
        std::fs::remove_file(ruta).unwrap();
    }

    #[test]
    fn lo_que_se_mueve_en_un_rincon_llega_por_partes_y_termina_igual() {
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 50'><style>\
            @keyframes a{to{transform:translate(30px,3px) rotate(20deg)}}\
            .m{animation:a .3s linear forwards}</style><circle cx='50' cy='25' r='24' fill='#36c'/>\
            <rect class='m' width='9' height='9' fill='red'/></svg>";
        let ruta = poner("rincon.svg", svg.as_bytes());
        let (tx, rx) = mpsc::channel();
        let a = Animacion::nueva(ruta.clone(), [9; 3], None, move || _ = tx.send(()));
        a.mirar(800.0);
        let (mut visto, mut cambios) = (None, Vec::new());
        while rx.recv_timeout(Duration::from_millis(500)).is_ok() {
            cambios.push(a.tomar(&mut visto).unwrap());
        }
        std::fs::remove_file(ruta).unwrap();
        assert!(cambios.len() > 3, "{cambios:?}");
        // El primero y el último son enteros; en el medio, un rincón.
        let (medio, final_) = (&cambios[1..cambios.len() - 1], cambios.last());
        assert_eq!((cambios[0], final_), (Cambio::Todo, Some(&Cambio::Todo)));
        for c in medio {
            let Cambio::Parte { ancho, alto, .. } = c else { panic!("{cambios:?}") };
            assert!(ancho * alto < 800 * 400 / 5, "{c:?}");
        }
        let no = AtomicBool::new(false);
        let s = Animado::leer(svg, [9; 3], &no).unwrap();
        let (entero, _) = s.pintar(s.fin(), (800, 800), 1, &no).unwrap();
        assert!(visto.unwrap().bgrx == entero.bgrx);
    }

    #[test]
    fn una_parte_solo_entra_en_su_lugar() {
        let mapa = |ancho, alto, v| Mapa { ancho, alto, bgrx: vec![v; ancho * alto * 4] };
        let parte = |x, y| Cuadro { mapa: mapa(2, 1, 7), lugar: Some((x, y)) };
        let mut m = None;
        assert_eq!(parte(0, 0).sobre(&mut m), None);
        m = Some(mapa(4, 3, 0));
        assert_eq!(parte(3, 0).sobre(&mut m), None);
        assert_eq!(parte(0, 3).sobre(&mut m), None);
        let c = parte(1, 2).sobre(&mut m);
        assert_eq!(c, Some(Cambio::Parte { x: 1, y: 2, ancho: 2, alto: 1 }));
        let unos: Vec<_> = m.unwrap().bgrx.iter().step_by(4).copied().collect();
        assert_eq!(unos, [0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 7, 0]);
    }
}
