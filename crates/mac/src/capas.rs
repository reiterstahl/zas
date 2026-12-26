//! Lo que se ve: el fondo, la foto y un texto encima. Lo compone la tarjeta gráfica.

use crate::imagen::Imagen;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::*;
use objc2_core_foundation::{CFRetained, CFType};
use objc2_core_graphics::CGImage;
use objc2_foundation::*;
use objc2_quartz_core::*;
use zas_nucleo::Rectangulo;
use zas_nucleo::marca::TINTA;

const LETRA: f64 = 15.0;
/// Aire alrededor del texto.
const MARGEN: (f64, f64) = (14.0, 8.0);

pub struct Capas {
    pub raiz: Retained<CALayer>,
    foto: Retained<CALayer>,
    globo: Retained<CALayer>,
    texto: Retained<CATextLayer>,
    puesta: Option<Imagen>,
    escrito: String,
}

/// Una foto y dónde va, en píxeles desde arriba a la izquierda.
pub struct Cuadro<'a> {
    pub imagen: &'a Imagen,
    pub lugar: Rectangulo,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Altura {
    Centro,
    Abajo,
}

impl Capas {
    pub fn nuevas(densidad: f64) -> Self {
        let raiz = CALayer::layer();
        raiz.setBackgroundColor(Some(&tinta(1.0).CGColor()));
        raiz.setMasksToBounds(true);
        let foto = CALayer::layer();
        let globo = CALayer::layer();
        globo.setBackgroundColor(Some(&tinta(0.82).CGColor()));
        globo.setCornerRadius(9.0);
        globo.setHidden(true);
        let texto = CATextLayer::new();
        unsafe {
            foto.setMagnificationFilter(kCAFilterLinear);
            // NSFont y CTFont son el mismo objeto con dos nombres.
            texto.setFont(Some(&*Retained::as_ptr(&letra()).cast::<CFType>()));
            texto.setAlignmentMode(kCAAlignmentCenter);
        }
        texto.setFontSize(LETRA);
        texto.setForegroundColor(Some(&NSColor::whiteColor().CGColor()));
        texto.setContentsScale(densidad);
        raiz.addSublayer(&foto);
        raiz.addSublayer(&globo);
        globo.addSublayer(&texto);
        Self { raiz, foto, globo, texto, puesta: None, escrito: String::new() }
    }

    pub fn cambiar_densidad(&self, densidad: f64) {
        self.texto.setContentsScale(densidad);
    }

    /// `tamano` es el de la ventana en píxeles, y `densidad`, cuántos hay por punto.
    pub fn pintar(
        &mut self,
        (tamano, densidad): ((usize, usize), f64),
        cuadro: Option<Cuadro>,
        escrito: Option<(&str, Altura)>,
    ) {
        let (ancho, alto) = (tamano.0 as f64 / densidad, tamano.1 as f64 / densidad);
        CATransaction::begin();
        // Sin esto, macOS anima cada cambio de lugar.
        CATransaction::setDisableActions(true);
        self.foto.setHidden(cuadro.is_none());
        if let Some(Cuadro { imagen, lugar: (x, y, w, h) }) = cuadro {
            if self
                .puesta
                .as_ref()
                .is_none_or(|p| CFRetained::as_ptr(p) != CFRetained::as_ptr(imagen))
            {
                let objeto: &AnyObject = (**imagen).as_ref();
                unsafe { self.foto.setContents(Some(objeto)) };
                self.puesta = Some(imagen.clone());
            }
            let escala = w / CGImage::width(Some(imagen)) as f64;
            unsafe {
                // Muy de cerca interesa ver los píxeles.
                let cerca = escala >= 3.0 || (escala - 1.0).abs() < 1e-6;
                self.foto.setMagnificationFilter(if cerca {
                    kCAFilterNearest
                } else {
                    kCAFilterLinear
                });
                // Achicada más de la mitad, sin escalones intermedios se vería dentada.
                self.foto.setMinificationFilter(if escala < 0.5 {
                    kCAFilterTrilinear
                } else {
                    kCAFilterLinear
                });
            }
            // En macOS el eje vertical va de abajo hacia arriba.
            let (x, y, w, h) = (x / densidad, y / densidad, w / densidad, h / densidad);
            self.foto.setFrame(rect(x, alto - y - h, w, h));
        } else {
            unsafe { self.foto.setContents(None) };
            self.puesta = None;
        }

        self.globo.setHidden(escrito.is_none());
        if let Some((texto, altura)) = escrito {
            let cadena = NSString::from_str(texto);
            if self.escrito != texto {
                unsafe { self.texto.setString(Some(&cadena)) };
                self.escrito = texto.into();
            }
            let medida = medir(&cadena);
            let (w, h) =
                (medida.width.ceil() + 2.0 * MARGEN.0, medida.height.ceil() + 2.0 * MARGEN.1);
            let y = if altura == Altura::Centro { (alto - h) / 2.0 } else { 28.0 };
            self.globo.setFrame(rect(((ancho - w) / 2.0).floor(), y.floor(), w, h));
            self.texto.setFrame(rect(0.0, MARGEN.1, w, medida.height.ceil()));
        }
        CATransaction::commit();
    }
}

fn letra() -> Retained<NSFont> {
    NSFont::systemFontOfSize(LETRA)
}

fn medir(texto: &NSString) -> NSSize {
    let letra = letra();
    let atributos = NSDictionary::<NSString, AnyObject>::from_slices(
        &[unsafe { NSFontAttributeName }],
        &[letra.as_ref()],
    );
    unsafe { texto.sizeWithAttributes(Some(&atributos)) }
}

pub fn tinta(opacidad: f64) -> Retained<NSColor> {
    let [r, g, b] = TINTA.map(|c| c as f64 / 255.0);
    NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, opacidad)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
