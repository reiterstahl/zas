//! SVG: no trae píxeles, sino un dibujo descrito con texto. Se dibuja al tamaño justo de la pantalla.
//!
//! Nunca busca nada afuera del archivo, salvo las fuentes instaladas: ni otros archivos, ni Internet,
//! ni programas. Un SVG malicioso puede pedir mucho trabajo con poco texto; por eso, antes de dibujar
//! se calcula cuánta memoria va a hacer falta.

use super::Error;
use crate::{Cuadro, Mapa, Paso, Permiso, encajar};
use cambios::Cambio;
use resvg::tiny_skia::{PixmapMut, Rect, Transform};
use resvg::usvg::{
    self, Group, ImageHrefResolver, ImageKind, Node, Options, Paint, Resolvers, Tree,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, mpsc};
use std::time::{Duration, Instant};

mod animado;
mod cambios;
mod fuentes;
mod propio;
mod revisar;

pub use propio::{Dibujo, escribir, preparar_letras, trazar};

/// A escala real un SVG no tiene tamaño: se elige uno que alcance para ampliarlo con nitidez.
const PIXELES: f64 = 32e6;
const LADO: f64 = 8192.0;

const MAX_TEXTO: usize = 128 << 20;
const MAX_NODOS: u32 = 3_000_000;
/// Memoria para todas las capas intermedias, entre todos los hilos.
const MAX_CAPAS: f64 = 1e9;
/// Píxeles por pintar en capas intermedias: más que esto demoraría minutos.
const MAX_TRABAJO: f64 = 2e11;
/// Lo mismo cuando no se puede repartir, ni abandonar a la mitad.
const MAX_TRABAJO_ENTERO: f64 = 8e9;
const MAX_VISITAS: usize = 4_000_000;
const MAX_NIVELES: usize = 512;
/// Un SVG adentro de otro, y así.
const MAX_INCRUSTADOS: u8 = 3;
const PILA: usize = 16 << 20;
/// Reglas de estilo por piezas: a cada una hay que buscarle las suyas.
const MAX_COMPARACIONES: usize = 150_000_000;
/// Cuánto se puede demorar la apertura por preparar una animación.
const MAX_PREPARAR: Duration = Duration::from_millis(400);
/// Leer es recursivo. Es solo lugar reservado: la memoria se usa si hace falta.
pub(crate) const PILA_LARGA: usize = 128 << 20;

/// Se buscan en el sistema recién con el primer texto.
static FUENTES: LazyLock<usvg::FontdbResolver> =
    LazyLock::new(|| usvg::FontdbResolver::new(fuentes::del_sistema));

/// El contenido empieza como un XML. Si después no resulta un SVG, da error al leerlo.
pub(super) fn es(datos: &[u8]) -> bool {
    let datos = datos.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(datos);
    datos.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'<')
}

/// Dibujado al tamaño con el que entra en `destino`, su tamaño a escala real, y si se mueve.
pub(super) fn abrir(
    datos: &[u8],
    destino: (usize, usize),
    fondo: Option<[u8; 3]>,
    hilos: usize,
    permiso: Permiso,
) -> Result<(Mapa, (usize, usize), bool), Error> {
    if datos.len() > MAX_TEXTO {
        return Err(Error::Danada);
    }
    let texto = std::str::from_utf8(datos).map_err(|_| Error::Danada)?;
    let pixeles =
        (destino.0.min(LADO as usize) * destino.1.min(LADO as usize)).min(PIXELES as usize);
    if !permiso(Paso::Decodificar(pixeles * 4 + texto.len() * 4)) {
        return Err(Error::Cancelada);
    }
    let cancelar = AtomicBool::new(false);
    std::thread::scope(|s| {
        let (tx, rx) = mpsc::channel();
        let cancelar = &cancelar;
        std::thread::Builder::new()
            .stack_size(PILA_LARGA)
            .spawn_scoped(s, move || _ = tx.send(primero(texto, destino, fondo, hilos, cancelar)))
            .map_err(|e| Error::Lectura(e.to_string()))?;
        loop {
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(r) => return r,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(Error::Danada),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if !permiso(Paso::Seguir) {
                        cancelar.store(true, Relaxed);
                    }
                }
            }
        }
    })
}

/// Lo que se puede gastar en leer, entre el dibujo y todo lo que traiga incrustado.
struct Gasto {
    piezas: AtomicU64,
    bytes: AtomicU64,
}

/// Descuenta, si alcanza.
fn gastar(de: &AtomicU64, cuanto: u64) -> bool {
    de.try_update(Relaxed, Relaxed, |queda| queda.checked_sub(cuanto)).is_ok()
}

fn opciones_de_xml<'a>() -> usvg::roxmltree::ParsingOptions<'a> {
    usvg::roxmltree::ParsingOptions {
        allow_dtd: true, // Illustrator lo usa para nombrar sus espacios
        nodes_limit: MAX_NODOS,
        ..Default::default()
    }
}

fn leer(texto: &str, nivel: u8, gasto: &Gasto) -> Result<Tree, Error> {
    // Hay programas que dejan un renglón vacío al comienzo.
    let texto = texto.strip_prefix('\u{feff}').unwrap_or(texto).trim_start();
    let xml = usvg::roxmltree::Document::parse_with_options(texto, opciones_de_xml())
        .map_err(|_| Error::Danada)?;
    let estilos = xml.descendants().filter(|n| n.tag_name().name() == "style");
    let textos = estilos.flat_map(|n| n.children()).filter_map(|t| t.text());
    let reglas: usize =
        textos.map(|t| memchr::memchr2_iter(b'{', b',', t.as_bytes()).count()).sum();
    if reglas > 0 && reglas.saturating_mul(xml.descendants().count()) > MAX_COMPARACIONES {
        return Err(Error::Danada);
    }
    let piezas = revisar::piezas(&xml).ok_or(Error::Danada)?;
    if !gastar(&gasto.piezas, piezas) {
        return Err(Error::Danada);
    }
    let fuera = Resolvers {
        image_href: ImageHrefResolver {
            resolve_data: Box::new(|tipo, datos, opciones, fuera| {
                if !gastar(&gasto.bytes, datos.len() as u64) {
                    return None;
                }
                if !es(&datos) {
                    return (ImageHrefResolver::default_data_resolver())(
                        tipo, datos, opciones, fuera,
                    );
                }
                if nivel == MAX_INCRUSTADOS {
                    return None;
                }
                let texto = std::str::from_utf8(&datos).ok()?;
                leer(texto, nivel + 1, gasto).ok().map(ImageKind::SVG)
            }),
            // Nada de abrir otros archivos.
            resolve_string: Box::new(|_, _, _| None),
        },
        font: &*FUENTES,
    };
    Tree::from_xmltree(&xml, &Options::default(), &fuera).map_err(|_| Error::Danada)
}

fn arbol(texto: &str) -> Result<Tree, Error> {
    leer(texto, 0, &Gasto { piezas: 3_000_000.into(), bytes: (1 << 30).into() })
}

/// Lo primero que se ve: el dibujo, o el comienzo de su animación.
fn primero(
    texto: &str,
    destino: (usize, usize),
    fondo: Option<[u8; 3]>,
    hilos: usize,
    cancelar: &AtomicBool,
) -> Result<(Mapa, (usize, usize), bool), Error> {
    let Some(fondo) = fondo else {
        let (mapa, original) = pintar(&arbol(texto)?, destino, hilos, cancelar, Papel::Ninguno)?;
        return Ok((mapa, original, false));
    };
    if let Some(a) = Animado::leer(texto, fondo, cancelar)
        && let Ok((mapa, original)) = a.pintar(0.0, destino, hilos, cancelar)
    {
        return Ok((mapa, original, a.fin() > 0.0));
    }
    let (mapa, original) =
        pintar(&arbol(texto)?, destino, hilos, cancelar, Papel::Segun(&mut |t| t.papel(fondo)))?;
    Ok((mapa, original, false))
}

/// Un SVG que se mueve.
pub(crate) struct Animado {
    guion: animado::Guion,
    papel: [u8; 3],
}

impl Animado {
    /// Nada si está quieto, o si algo no se puede dibujar: entonces se lo ve quieto.
    pub fn leer(texto: &str, fondo: [u8; 3], cancelar: &AtomicBool) -> Option<Self> {
        if !animado::puede_moverse(texto) {
            return None;
        }
        let empezo = Instant::now();
        // Los lugares se cuentan desde donde empieza el XML.
        let texto = texto.strip_prefix('\u{feff}').unwrap_or(texto).trim_start();
        let guion = {
            let opciones = opciones_de_xml();
            let xml = usvg::roxmltree::Document::parse_with_options(texto, opciones).ok()?;
            revisar::piezas(&xml)?;
            animado::Guion::leer(texto, &xml, |t| arbol(t).ok())?
        };
        // El fondo no puede cambiar en el camino: se elige mirando unos cuadros chiquitos.
        let dura = if guion.fin.is_finite() { guion.fin } else { 4.0 };
        let mut tinta = Tinta::default();
        for t in [None, Some(0.0), Some(dura / 2.0), Some(dura)] {
            if empezo.elapsed() > MAX_PREPARAR {
                return None;
            }
            let mut contar = |t: Tinta| {
                tinta.sumar(t);
                fondo
            };
            let papel = Papel::Segun(&mut contar);
            pintar(&arbol(&guion.en(t)).ok()?, (96, 96), 1, cancelar, papel).ok()?;
        }
        Some(Self { papel: tinta.papel(fondo), guion })
    }

    /// Cuándo queda quieto, en segundos. Infinito si no termina nunca.
    pub fn fin(&self) -> f64 {
        self.guion.fin
    }

    /// El próximo final de una vuelta, si no termina nunca.
    pub fn corte(&self, t: f64) -> f64 {
        self.guion.corte(t)
    }

    /// El dibujo en ese instante. Si no cambia, el texto es el mismo.
    pub fn texto(&self, t: f64) -> String {
        self.guion.en(Some(t))
    }

    pub fn pintar(
        &self,
        t: f64,
        destino: (usize, usize),
        hilos: usize,
        cancelar: &AtomicBool,
    ) -> Result<(Mapa, (usize, usize)), Error> {
        pintar(&arbol(&self.texto(t))?, destino, hilos, cancelar, Papel::Dado(self.papel))
    }

    /// Solo lo que cambió desde `antes`, si se puede saber. Sin cuadro si se ve igual.
    pub fn pintar_texto(
        &self,
        texto: &str,
        antes: Option<&Tree>,
        destino: (usize, usize),
        hilos: usize,
        cancelar: &AtomicBool,
    ) -> Result<(Option<Cuadro>, Tree), Error> {
        let arbol = arbol(texto)?;
        let zona = match antes.map_or(Cambio::Todo, |a| Cambio::entre(a, &arbol)) {
            Cambio::Nada => return Ok((None, arbol)),
            Cambio::Parte(r) => Some(r),
            Cambio::Todo => None,
        };
        let papel = Papel::Dado(self.papel);
        let (cuadro, _) = pintar_zona(&arbol, zona, destino, hilos, cancelar, papel)?;
        Ok((cuadro, arbol))
    }
}

/// Sobre qué se apoya un dibujo.
enum Papel<'a> {
    /// Queda transparente.
    Ninguno,
    Dado([u8; 3]),
    /// Se elige según lo que tenga dibujado.
    Segun(&'a mut dyn FnMut(Tinta) -> [u8; 3]),
}

fn pintar(
    arbol: &Tree,
    destino: (usize, usize),
    hilos: usize,
    cancelar: &AtomicBool,
    papel: Papel,
) -> Result<(Mapa, (usize, usize)), Error> {
    let (cuadro, original) = pintar_zona(arbol, None, destino, hilos, cancelar, papel)?;
    Ok((cuadro.ok_or(Error::Danada)?.mapa, original))
}

/// Pinta todo, o nada más que `zona`, que viene en las medidas del dibujo.
fn pintar_zona(
    arbol: &Tree,
    zona: Option<Rect>,
    destino: (usize, usize),
    hilos: usize,
    cancelar: &AtomicBool,
    papel: Papel,
) -> Result<(Option<Cuadro>, (usize, usize)), Error> {
    let (w, h) = (arbol.size().width() as f64, arbol.size().height() as f64);
    let escala = (LADO / w).min(LADO / h).min((PIXELES / (w * h)).sqrt());
    let medida = |x: f64| (x * escala).round().clamp(1.0, LADO) as usize;
    let original = (medida(w), medida(h));
    let (ancho, alto) = encajar(original.0, original.1, destino.0, destino.1);
    let ts = Transform::from_scale((ancho as f64 / w) as f32, (alto as f64 / h) as f32);

    // Un filtro mezcla píxeles vecinos, y las imágenes se decodifican de nuevo en cada parte: esos
    // dibujos se hacen de una vez.
    let mut medir = Medir::default();
    medir.capas(arbol.root(), ts, (ancho as f64, alto as f64), 0)?;
    let zona = zona.filter(|_| !medir.entero).map(|r| {
        // El suavizado de los bordes se sale apenas de la caja.
        let desde = |v: f32, k: f32| ((v * k).floor() as f64 - 2.0).max(0.0) as usize;
        let hasta =
            |v: f32, k: f32, tope| (((v * k).ceil() as f64 + 2.0).max(0.0) as usize).min(tope);
        let (x, y) = (desde(r.left(), ts.sx), desde(r.top(), ts.sy));
        let (x1, y1) = (hasta(r.right(), ts.sx, ancho), hasta(r.bottom(), ts.sy, alto));
        (x, y, x1.saturating_sub(x), y1.saturating_sub(y))
    });
    // Si es casi todo, partirlo no ahorra nada.
    let zona = zona.filter(|(_, _, w, h)| w * h * 4 < ancho * alto * 3);
    let lugar = zona.map(|(x, y, ..)| (x, y));
    let (zx, zy, ancho, alto) = zona.unwrap_or((0, 0, ancho, alto));
    if ancho * alto == 0 {
        return Ok((None, original)); // cambió algo que queda afuera
    }
    let filas = if medir.entero { alto } else { (alto / (hilos * 4).max(1)).clamp(64, 512) };
    let hilos = if medir.entero {
        1
    } else {
        let mut parte = Medir::default();
        parte.capas(arbol.root(), ts, (ancho as f64, filas as f64), 0)?;
        ((MAX_CAPAS / parte.pico.max(1.0)) as usize)
            .clamp(1, hilos.max(1))
            .min(alto.div_ceil(filas))
    };

    let mut mapa = Mapa { ancho, alto, bgrx: vec![0; ancho * alto * 4] };
    let tinta = Mutex::new(Tinta::default());
    let elige = matches!(papel, Papel::Segun(_));
    por_partes(&mut mapa, filas, hilos, |y, pixeles| {
        if cancelar.load(Relaxed) {
            return;
        }
        let filas = pixeles.len() / ancho / 4;
        let mut lienzo = PixmapMut::from_bytes(pixeles, ancho as u32, filas as u32).unwrap();
        resvg::render(arbol, ts.post_translate(-(zx as f32), -((zy + y) as f32)), &mut lienzo);
        if elige {
            let t = Tinta::contar(pixeles);
            tinta.lock().unwrap().sumar(t);
        }
    });
    if cancelar.load(Relaxed) {
        return Err(Error::Cancelada);
    }
    let fondo = match papel {
        Papel::Ninguno => {
            por_partes(&mut mapa, filas, hilos, |_, pixeles| soltar(pixeles));
            return Ok((Some(Cuadro { mapa, lugar }), original));
        }
        Papel::Dado(p) => p,
        Papel::Segun(elegir) => elegir(tinta.into_inner().unwrap()),
    };
    por_partes(&mut mapa, filas, hilos, |_, pixeles| apoyar(pixeles, fondo));
    Ok((Some(Cuadro { mapa, lugar }), original))
}

/// Reparte las filas del mapa entre los hilos. `hacer` recibe el lugar de la primera y los píxeles.
fn por_partes(m: &mut Mapa, filas: usize, hilos: usize, hacer: impl Fn(usize, &mut [u8]) + Sync) {
    let partes = Mutex::new(m.bgrx.chunks_mut(filas * m.ancho * 4).enumerate());
    let trabajar = || {
        loop {
            let Some((i, pixeles)) = partes.lock().unwrap().next() else { return };
            hacer(i * filas, pixeles);
        }
    };
    std::thread::scope(|s| {
        for _ in 1..hilos {
            // Si no hay otro hilo, alcanza con este.
            _ = std::thread::Builder::new().stack_size(PILA).spawn_scoped(s, trabajar);
        }
        trabajar();
    });
}

/// Cuánto cubre el dibujo y de qué color es, para elegir sobre qué se apoya.
#[derive(Default)]
struct Tinta {
    transparente: bool,
    total: u64,
    blanca: u64,
}

impl Tinta {
    fn contar(pixeles: &[u8]) -> Self {
        let mut t = Self::default();
        // En un dibujo, casi todos los píxeles son iguales al anterior.
        let (mut ultimo, mut cubre, mut blanco) = ([0; 4], 0, 0);
        t.transparente = pixeles.first_chunk() == Some(&ultimo);
        for p in pixeles.as_chunks::<4>().0 {
            if *p != ultimo {
                ultimo = *p;
                cubre = p[3] as u64;
                t.transparente |= cubre != 255;
                // Los colores ya vienen multiplicados por la opacidad.
                let es = p[..3].iter().all(|&c| c as u64 * 255 >= cubre * 225);
                blanco = if es { cubre } else { 0 };
            }
            t.total += cubre;
            t.blanca += blanco;
        }
        t
    }

    fn sumar(&mut self, otra: Self) {
        self.transparente |= otra.transparente;
        self.total += otra.total;
        self.blanca += otra.blanca;
    }

    /// Quien dibuja un SVG lo ve sobre blanco, como en un navegador: sobre negro, sus líneas negras
    /// desaparecen. Al revés, un dibujo casi todo blanco necesita algo oscuro.
    fn papel(&self, fondo: [u8; 3]) -> [u8; 3] {
        if !self.transparente || self.total == 0 {
            fondo
        } else if self.blanca * 10 < self.total * 7 {
            [255; 3]
        } else if fondo.iter().all(|&c| c < 96) {
            fondo
        } else {
            [32; 3]
        }
    }
}

/// De RGBA ya multiplicado por la opacidad a BGRA sin multiplicar.
fn soltar(pixeles: &mut [u8]) {
    for p in pixeles.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        let sin = |c: u8| (c as u32 * 255 + a / 2).checked_div(a).map_or(0, |c| c.min(255) as u8);
        *p = [sin(p[2]), sin(p[1]), sin(p[0]), p[3]];
    }
}

/// De RGBA ya multiplicado por la opacidad a BGRX, sobre el fondo.
fn apoyar(pixeles: &mut [u8], [r, g, b]: [u8; 3]) {
    let (mut ultimo, mut queda) = ([0; 4], [b, g, r, 255]);
    for p in pixeles.as_chunks_mut::<4>().0 {
        if *p != ultimo {
            ultimo = *p;
            let falta = 255 - p[3] as u32;
            queda = [p[2], p[1], p[0], 255];
            for (c, f) in queda.iter_mut().zip([b, g, r]) {
                *c = (*c as u32 + (f as u32 * falta + 127) / 255).min(255) as u8;
            }
        }
        *p = queda;
    }
}

/// Lo que va a costar dibujar, siguiendo los mismos pasos que `resvg` pero sin pintar.
#[derive(Default)]
struct Medir {
    /// Bytes de las capas que van a estar vivas a la vez, en el peor momento.
    pico: f64,
    trabajo: f64,
    visitas: usize,
    vivos: f64,
    entero: bool,
}

type Lienzo = (f64, f64);

impl Medir {
    /// Suma una capa de `pixeles` mientras dura `adentro`.
    fn con_capa(
        &mut self,
        pixeles: f64,
        adentro: impl FnOnce(&mut Self) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.vivos += pixeles * 4.0;
        self.trabajo += pixeles;
        self.pico = self.pico.max(self.vivos);
        // Así escrito, también frena lo que no es un número.
        if !(self.vivos <= MAX_CAPAS && self.trabajo <= MAX_TRABAJO)
            || (self.entero && self.trabajo > MAX_TRABAJO_ENTERO)
        {
            return Err(Error::Danada);
        }
        adentro(self)?;
        self.vivos -= pixeles * 4.0;
        Ok(())
    }

    fn capas(&mut self, g: &Group, ts: Transform, l: Lienzo, nivel: usize) -> Result<(), Error> {
        if nivel > MAX_NIVELES {
            return Err(Error::Danada);
        }
        for nodo in g.children() {
            self.visitas += 1;
            if self.visitas > MAX_VISITAS {
                return Err(Error::Danada);
            }
            match nodo {
                Node::Group(g) => {
                    self.grupo(g, ts, l, nivel + 1)?;
                    if !g.filters().is_empty() {
                        // Un filtro también puede dibujar.
                        let mut r = Ok(());
                        let l = (l.0 * 5.0, l.1 * 5.0);
                        nodo.subroots(|g| {
                            if r.is_ok() {
                                r = self.capas(g, ts, l, nivel + 1);
                            }
                        });
                        r?;
                    }
                }
                Node::Text(t) => self.grupo(t.flattened(), ts, l, nivel + 1)?,
                Node::Path(p) => {
                    let pinturas = [p.fill().map(|f| f.paint()), p.stroke().map(|s| s.paint())];
                    for pintura in pinturas.into_iter().flatten() {
                        let Paint::Pattern(patron) = pintura else { continue };
                        let (sx, sy) = ts.pre_concat(patron.transform()).get_scale();
                        let r = patron.rect();
                        let w = (r.width() as f64 * sx as f64).round().max(1.0);
                        let h = (r.height() as f64 * sy as f64).round().max(1.0);
                        let adentro = Transform::from_scale(sx, sy);
                        self.con_capa(w * h, |m| {
                            m.capas(patron.root(), adentro, (w, h), nivel + 1)
                        })?;
                    }
                }
                Node::Image(i) => {
                    self.entero = true;
                    let s = i.size();
                    match i.kind() {
                        ImageKind::SVG(t) => {
                            self.con_capa(l.0 * l.1, |m| m.capas(t.root(), ts, l, nivel + 1))?
                        }
                        // Decodificada y convertida.
                        _ => {
                            self.con_capa(s.width() as f64 * s.height() as f64 * 2.0, |_| Ok(()))?
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn grupo(&mut self, g: &Group, ts: Transform, l: Lienzo, nivel: usize) -> Result<(), Error> {
        let ts = ts.pre_concat(g.transform());
        if !g.should_isolate() {
            return self.capas(g, ts, l, nivel);
        }
        let filtros = !g.filters().is_empty();
        self.entero |= filtros;
        // Las capas con filtros pueden salirse del lienzo hasta cinco veces para cada lado.
        let tope = if filtros { (l.0 * 5.0, l.1 * 5.0) } else { l };
        let caja = g.layer_bounding_box().and_then(|c| c.transform(ts));
        let lado = |x: f32, tope: f64| (x as f64 + 4.0).min(tope).max(1.0);
        let capa = caja.map_or(tope, |c| (lado(c.width(), tope.0), lado(c.height(), tope.1)));
        let pixeles = capa.0 * capa.1;
        let pasos: usize = g.filters().iter().map(|f| f.nodes().len() + 2).sum();
        self.con_capa(pixeles * (1 + pasos * 2) as f64, |m| {
            m.capas(g, ts, capa, nivel)?;
            if let Some(c) = g.clip_path() {
                m.recorte(c, ts, pixeles, capa, nivel + 1)?;
            }
            let mut mascara = g.mask();
            let mut niveles = nivel;
            while let Some(k) = mascara {
                niveles += 1;
                if niveles > MAX_NIVELES {
                    return Err(Error::Danada);
                }
                m.vivos += pixeles * 8.0; // se sueltan recién al terminar la cadena
                m.con_capa(pixeles, |m| m.capas(k.root(), ts, capa, niveles))?;
                mascara = k.mask();
            }
            m.vivos -= (niveles - nivel) as f64 * pixeles * 8.0;
            Ok(())
        })
    }

    fn recorte(
        &mut self,
        c: &usvg::ClipPath,
        ts: Transform,
        pixeles: f64,
        l: Lienzo,
        nivel: usize,
    ) -> Result<(), Error> {
        if nivel > MAX_NIVELES {
            return Err(Error::Danada);
        }
        self.con_capa(pixeles * 2.0, |m| {
            m.capas(c.root(), ts.pre_concat(c.transform()), l, nivel)?;
            c.clip_path().map_or(Ok(()), |c| m.recorte(c, ts, pixeles, l, nivel + 1))
        })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::foto::{a_salvo, interpretar};
    use crate::permiso::siempre;
    use std::cell::Cell;

    const NEGRO: [u8; 3] = [0; 3];

    fn ver(svg: &str, destino: (usize, usize), hilos: usize) -> Result<crate::Foto, Error> {
        let d = svg.as_bytes();
        a_salvo(|| interpretar(d, destino, NEGRO, 0, true, hilos, &siempre))
    }

    fn pixel(m: &Mapa, x: usize, y: usize) -> [u8; 3] {
        let p = &m.bgrx[(y * m.ancho + x) * 4..][..3];
        [p[2], p[1], p[0]]
    }

    fn con(adentro: &str) -> String {
        format!(
            "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' \
             viewBox='0 0 100 50'>{adentro}</svg>"
        )
    }

    #[test]
    fn llena_la_pantalla_aunque_diga_ser_chico() {
        let svg = "\u{feff}\n<?xml version='1.0'?><!-- hola --><svg xmlns='http://www.w3.org/2000/svg' \
                   width='24' height='12'><path fill='red' d='M0 0h12v12h-12z'/>\
                   <path fill='#00f' d='M12 0h12v12h-12z'/></svg>";
        let f = ver(svg, (1000, 1000), 4).unwrap();
        assert_eq!((f.mapa.ancho, f.mapa.alto), (1000, 500));
        assert_eq!(f.original, (8000, 4000));
        assert_eq!(
            (pixel(&f.mapa, 498, 250), pixel(&f.mapa, 502, 250)),
            ([255, 0, 0], [0, 0, 255])
        );
        // Un cuarto de vuelta: el rojo de la izquierda queda arriba.
        let d = svg.as_bytes();
        let f = interpretar(d, (1000, 1000), NEGRO, 1, true, 4, &siempre).unwrap();
        assert_eq!((f.mapa.ancho, f.mapa.alto, f.original), (500, 1000, (4000, 8000)));
        assert_eq!(pixel(&f.mapa, 250, 10), [255, 0, 0]);
    }

    #[test]
    fn a_escala_real_respeta_el_tope_y_la_proporcion() {
        for (medida, esperada) in
            [("100 100", (5657, 5657)), ("1 5000", (2, 8192)), ("9 0.001", (8192, 1))]
        {
            let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {medida}'/>");
            let d = svg.as_bytes();
            let f = interpretar(d, (16384, 16384), NEGRO, 0, false, 4, &siempre).unwrap();
            assert_eq!((f.original, (f.mapa.ancho, f.mapa.alto)), (esperada, esperada));
        }
    }

    #[test]
    fn repartido_entre_hilos_da_lo_mismo() {
        let mut formas = String::from(
            "<defs><linearGradient id='g'><stop stop-color='red'/><stop offset='1' stop-color='blue'/>\
             </linearGradient><clipPath id='c'><circle cx='50' cy='25' r='20'/></clipPath>\
             <pattern id='p' width='5' height='5' patternUnits='userSpaceOnUse'><circle r='2'/></pattern></defs>\
             <g clip-path='url(#c)' opacity='.6'><rect width='100' height='50' fill='url(#g)'/></g>\
             <path d='M0 0L100 50' stroke='url(#p)' stroke-width='9'/>",
        );
        for i in 0..60 {
            let (x, y) = (i * 37 % 100, i * 23 % 50);
            formas += &format!("<path d='M{x} {y}q9 30 -20 7z' fill='#0a{i}' stroke='#222'/>");
        }
        let formas = con(&formas);
        let arbol = Tree::from_str(&formas, &Options::default(), &Resolvers::default()).unwrap();
        let mut de_una = resvg::tiny_skia::Pixmap::new(1500, 750).unwrap();
        resvg::render(&arbol, Transform::from_scale(15.0, 15.0), &mut de_una.as_mut());
        let mut de_una = de_una.take();
        apoyar(&mut de_una, [255; 3]);
        for hilos in [1, 3, 8] {
            let f = ver(&formas, (1500, 750), hilos).unwrap();
            // Al cortar una línea inclinada cambia apenas el suavizado de su borde.
            let difieren = |mas_de| {
                let pares = f.mapa.bgrx.iter().zip(&de_una);
                pares.filter(|(a, b)| a.abs_diff(**b) > mas_de).count() / 3
            };
            let (algo, mucho) = (difieren(4), difieren(64));
            println!("{hilos} hilos: {algo} píxeles difieren, {mucho} mucho");
            assert!(algo < 1500 * 750 / 100 && mucho == 0, "{hilos} hilos: {algo} y {mucho}");
        }
    }

    #[test]
    fn lo_transparente_se_apoya_donde_se_vea() {
        let esquina = |color: &str, fondo| {
            let svg = con(&format!("<circle cx='50' cy='25' r='20' fill='{color}'/>"));
            let f = interpretar(svg.as_bytes(), (200, 100), fondo, 0, true, 1, &siempre).unwrap();
            pixel(&f.mapa, 0, 0)
        };
        assert_eq!(esquina("black", [20; 3]), [255; 3]);
        assert_eq!(esquina("#f80", [20; 3]), [255; 3]);
        assert_eq!(esquina("white", [20; 3]), [20; 3]);
        assert_eq!(esquina("white", [255; 3]), [32; 3]);
    }

    #[test]
    fn no_abre_nada_de_afuera() {
        let secreto = std::env::temp_dir().join(format!("zas-secreto-{}.svg", std::process::id()));
        std::fs::write(&secreto, con("<rect width='100' height='50' fill='red'/>")).unwrap();
        let ruta = secreto.display();
        for svg in [
            con(&format!("<image href='{ruta}' width='100' height='50'/>")),
            con(&format!("<image xlink:href='file://{ruta}' width='100' height='50'/>")),
            con(&format!(
                "<use href='{ruta}'/><rect width='100' height='50' fill='url({ruta}#a)'/>"
            )),
            con(&format!("<style>@import url('{ruta}');</style><script>1</script>")),
            format!("<!DOCTYPE svg [<!ENTITY x SYSTEM '{ruta}'>]>{}", con("&x;")),
        ] {
            // Puede verse vacío o dar error, pero nunca aparece lo rojo.
            if let Ok(f) = ver(&svg, (100, 50), 2) {
                assert!(f.mapa.bgrx.as_chunks::<4>().0.iter().all(|p| p[2] == p[1]), "{svg}");
            }
        }
        std::fs::remove_file(secreto).unwrap();
    }

    #[test]
    fn muestra_las_imagenes_que_trae_adentro() {
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";
        let svg = con(&format!(
            "<image href='data:image/png;base64,{png}' width='100' height='50' \
                                preserveAspectRatio='none'/>"
        ));
        let f = ver(&svg, (200, 100), 4).unwrap();
        let [r, g, b] = pixel(&f.mapa, 100, 50);
        assert!(r > 200 && g < 60 && b < 60, "{r} {g} {b}");
    }

    #[test]
    fn los_maliciosos_dan_error_o_se_dibujan_sin_agotar_nada() {
        let cadena = |n: usize, tipo: &str, atributo: &str| {
            let mut s = String::from("<defs>");
            for i in 0..n {
                s += &format!(
                    "<{tipo} id='a{i}' width='9' height='9' patternUnits='userSpaceOnUse' \
                    {atributo}='url(#a{})'><rect width='9' height='9' {atributo}='url(#a{})'/></{tipo}>",
                    i + 1,
                    i + 1
                );
            }
            con(&format!("{s}</defs><rect width='100' height='50' {atributo}='url(#a0)'/>"))
        };
        let anidado = |n: usize, abre: &str| {
            con(&(abre.repeat(n) + "<rect width='100' height='50'/>" + &"</g>".repeat(n)))
        };
        let mut patrones = String::from("<defs>");
        for i in 0..12 {
            let p = format!("<rect width='9' height='9' fill='url(#a{})'/>", i + 1).repeat(10);
            patrones += &format!(
                "<pattern id='a{i}' width='9' height='9' \
                patternUnits='userSpaceOnUse'>{p}</pattern>"
            );
        }
        let mut bomba = String::from("<defs><rect id='a0' width='9' height='9'/>");
        for i in 1..9 {
            let usos = format!("<use xlink:href='#a{}'/>", i - 1).repeat(10);
            bomba += &format!("<g id='a{i}'>{usos}</g>");
        }
        let gigante = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAA//8AAP//CAYAAAA=";
        let entidades: String = (1..12)
            .map(|i| format!("<!ENTITY e{i} '{}'>", format!("&e{};", i - 1).repeat(10)))
            .collect();
        for (nombre, svg) in [
            ("máscaras", cadena(3000, "mask", "mask")),
            ("recortes", cadena(3000, "clipPath", "clip-path")),
            ("patrones", cadena(3000, "pattern", "fill")),
            ("filtros", cadena(3000, "filter", "filter")),
            ("grupos", anidado(200_000, "<g opacity='.9'>")),
            ("grupos justos", anidado(1000, "<g opacity='.9'>")),
            (
                "patrones multiplicados",
                con(&format!("{patrones}</defs><rect width='100' height='50' fill='url(#a0)'/>")),
            ),
            ("usos multiplicados", con(&format!("{bomba}</defs><use xlink:href='#a8'/>"))),
            (
                "patrón enorme",
                con("<pattern id='p' width='1e9' height='1e9' \
                patternUnits='userSpaceOnUse'><rect width='1' height='1'/></pattern>\
                <rect width='100' height='50' fill='url(#p)'/>"),
            ),
            (
                "filtro enorme",
                con(&format!(
                    "<filter id='f' x='-1e6' y='-1e6' width='1e9' height='1e9'>{}\
                </filter><rect width='100' height='50' filter='url(#f)'/>",
                    "<feGaussianBlur stdDeviation='900'/>".repeat(300)
                )),
            ),
            (
                "imagen enorme",
                con(&format!("<image href='{gigante}' width='9' height='9'/>").repeat(50)),
            ),
            ("guiones", con("<path d='M0 0H1e7' stroke='red' stroke-dasharray='1e-6'/>")),
            (
                "entidades",
                format!("<!DOCTYPE svg [<!ENTITY e0 'aaaaaaaaaa'>{entidades}]>{}", con("&e11;")),
            ),
            ("medidas imposibles", con("").replace("0 0 100 50", "0 0 1e30 1e-30")),
            ("se usa a sí mismo", con("<g id='a'><use xlink:href='#a'/></g>")),
            ("cortado", "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 9 9'><path".into()),
            ("html", "<!doctype html><p>hola</p>".into()),
            (
                "muchas piezas y reglas animadas",
                con(&format!(
                    "<style>@keyframes a{{to{{opacity:0}}}}{}</style>{}",
                    "g g g .a, g > g + .a{animation:a 1s,a 2s,a 3s}".repeat(3000),
                    "<g><path class='a' d='M0 0h9v9z'/></g>".repeat(20_000)
                )),
            ),
            (
                "animaciones con miles de momentos",
                con(&format!(
                    "<style>@keyframes a{{{}}}.a{{animation:a 1s infinite}}</style>{}",
                    "0%,50%,to{transform:rotate(1deg) scale(2);d:x}".repeat(9000),
                    "<rect class='a' width='9' height='9'/>".repeat(900)
                )),
            ),
            (
                "agranda hasta el infinito",
                con("<style>@keyframes a{to{transform:scale(1e300) translate(1e300px,1e300%);\
                stroke-dasharray:1e-300;font-size:1e300px}}rect{animation:a 1e-9s infinite}</style>\
                <rect width='9' height='9' stroke='red'><animate attributeName='width' dur='1e-300s' \
                repeatCount='1e300' values='1e308;-1e308'/></rect>"),
            ),
            (
                "se llaman entre ellas",
                con(&(0..400)
                    .map(|i| {
                        format!(
                            "<rect width='1' height='1'><animate id='n{i}' attributeName='x' to='9' \
                             dur='1ms' begin='0;n{}.end;n{}.begin+1ms'/></rect>",
                            (i + 1) % 400,
                            (i * 7) % 400
                        )
                    })
                    .collect::<String>()),
            ),
        ] {
            let t = std::time::Instant::now();
            let r = ver(&svg, (1920, 1080), 4).map(|f| (f.mapa.ancho, f.mapa.alto));
            println!("{nombre}: {r:?} en {:?}", t.elapsed());
            assert!(t.elapsed() < Duration::from_secs(20), "{nombre}");
        }
    }

    #[test]
    fn muestra_el_comienzo_de_la_animacion() {
        let svg = con(
            "<style>@keyframes a{from{transform:translate(50px)}} rect{fill:red;animation:a 1s}\
             </style><rect width='50' height='50'/>",
        );
        let f = ver(&svg, (200, 100), 2).unwrap();
        assert!(f.animada);
        assert_eq!((pixel(&f.mapa, 50, 50), pixel(&f.mapa, 150, 50)), ([255; 3], [255, 0, 0]));
        let a = Animado::leer(&svg, NEGRO, &AtomicBool::new(false)).unwrap();
        assert_eq!(a.fin(), 1.0);
        let (m, _) = a.pintar(1.0, (200, 100), 2, &AtomicBool::new(false)).unwrap();
        assert_eq!((pixel(&m, 50, 50), pixel(&m, 150, 50)), ([255, 0, 0], [255; 3]));
        // Lo que no se mueve sigue igual que siempre.
        assert!(!ver(&svg.replace("1s", "0q"), (200, 100), 2).unwrap().animada);
    }

    /// Para comparar con un navegador: `ZAS_CUADROS=carpeta`, con los `.svg` y `momentos.txt`.
    #[test]
    #[ignore]
    fn cuadros_para_comparar() {
        let carpeta = std::path::PathBuf::from(std::env::var_os("ZAS_CUADROS").unwrap());
        let momentos = std::fs::read_to_string(carpeta.join("momentos.txt")).unwrap();
        for e in std::fs::read_dir(&carpeta).unwrap() {
            let ruta = e.unwrap().path();
            if ruta.extension().is_none_or(|e| e != "svg") {
                continue;
            }
            let texto = std::fs::read_to_string(&ruta).unwrap();
            let t = std::time::Instant::now();
            let Some(a) = Animado::leer(&texto, [255; 3], &AtomicBool::new(false)) else {
                println!("{}: quieto", ruta.display());
                continue;
            };
            let leer = t.elapsed();
            let t = std::time::Instant::now();
            for m in momentos.split_whitespace() {
                let nada = AtomicBool::new(false);
                let (mut f, _) = a.pintar(m.parse().unwrap(), (600, 600), 4, &nada).unwrap();
                f.bgrx.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
                let png = image::RgbaImage::from_raw(f.ancho as u32, f.alto as u32, f.bgrx);
                png.unwrap().save(ruta.with_extension(format!("{m}.zas.png"))).unwrap();
            }
            println!(
                "{}: leer {leer:?}, cuadros {:?}, fin {}",
                ruta.display(),
                t.elapsed(),
                a.fin()
            );
        }
    }

    #[test]
    fn se_abandona_si_deja_de_hacer_falta() {
        let formas = "<path d='M0 0L100 50L30 9L80 44z' />".repeat(100_000);
        let n = Cell::new(0);
        let permiso = |_: Paso| {
            n.set(n.get() + 1);
            n.get() < 3
        };
        let r = abrir(con(&formas).as_bytes(), (1920, 1080), Some(NEGRO), 2, &permiso);
        assert_eq!(r.err(), Some(Error::Cancelada));
    }
}
