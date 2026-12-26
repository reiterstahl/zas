//! La ventana, a pantalla completa o con barra de título.

use crate::app::con_app;
use crate::capas::tinta;
use crate::idioma::nombre;
use crate::lienzo::Lienzo;
use crate::preferencias;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::Cell;

/// Por encima de la barra de menú y del Dock.
const ENCIMA: NSWindowLevel = 25;
const COMPLETA: NSWindowStyleMask = NSWindowStyleMask::Borderless;
const MINIMO: NSSize = NSSize::new(240.0, 180.0);

fn con_barra() -> NSWindowStyleMask {
    NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable
}

#[derive(Default)]
pub struct Estado {
    /// Está cambiando de modo: los tamaños intermedios no cuentan.
    cambiando: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSWindow))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Estado]
    pub struct Ventana;

    impl Ventana {
        /// Sin esto, una ventana sin bordes no recibe el teclado.
        #[unsafe(method(canBecomeKeyWindow))]
        fn puede_recibir_teclas(&self) -> bool {
            true
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn puede_ser_principal(&self) -> bool {
            true
        }
    }
);

/// Cómo va a aparecer la ventana. Se sabe antes de crearla, y alcanza para pedir la foto.
pub struct Inicial {
    estilo: NSWindowStyleMask,
    marco: NSRect,
    /// Lugar para la foto, en píxeles.
    pub interior: (usize, usize),
    pub densidad: f64,
}

impl Inicial {
    pub fn elegir(hilo: MainThreadMarker) -> Self {
        let pantalla = NSScreen::mainScreen(hilo).expect("no hay ninguna pantalla");
        let (estilo, marco) = if preferencias::abrir_en_ventana() {
            (con_barra(), lugar_en(hilo, &pantalla))
        } else {
            (COMPLETA, pantalla.frame())
        };
        let densidad = pantalla.backingScaleFactor();
        let interior = NSWindow::contentRectForFrameRect_styleMask(marco, estilo, hilo).size;
        Self { estilo, marco, interior: en_pixeles(interior, densidad), densidad }
    }
}

fn en_pixeles(t: NSSize, densidad: f64) -> (usize, usize) {
    ((t.width * densidad).round() as usize, (t.height * densidad).round() as usize)
}

impl Ventana {
    pub fn nueva(hilo: MainThreadMarker, inicial: &Inicial, lienzo: &Lienzo) -> Retained<Self> {
        let Inicial { estilo, marco, .. } = *inicial;
        let este = Self::alloc(hilo).set_ivars(Estado::default());
        let v: Retained<Self> = unsafe {
            msg_send![
                super(este),
                initWithContentRect: marco,
                styleMask: estilo,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        unsafe { v.setReleasedWhenClosed(false) };
        v.setRestorable(false);
        v.setAnimationBehavior(NSWindowAnimationBehavior::None);
        // F ya hace lo que haría el botón verde, sin la animación de macOS.
        v.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenNone);
        v.setBackgroundColor(Some(&tinta(1.0)));
        // La barra de título acompaña al fondo, aunque macOS esté en modo claro.
        v.setAppearance(
            NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref(),
        );
        v.setMinSize(MINIMO);
        v.setContentView(Some(lienzo));
        v.setFrame_display(marco, false);
        v.setLevel(if estilo == COMPLETA { ENCIMA } else { NSNormalWindowLevel });
        v.makeFirstResponder(Some(lienzo));
        v
    }

    pub fn es_completa(&self) -> bool {
        !self.styleMask().contains(NSWindowStyleMask::Titled)
    }

    pub fn esta_cambiando(&self) -> bool {
        self.ivars().cambiando.get()
    }

    /// Tamaño del interior en píxeles, y cuántos hay por punto.
    pub fn medidas(&self) -> ((usize, usize), f64) {
        let k = self.backingScaleFactor();
        let t = self.contentView().map_or(NSSize::ZERO, |v| v.frame().size);
        (en_pixeles(t, k), k)
    }

    /// Al pasar a otra aplicación no puede quedarse tapándola.
    pub fn ceder(&self, activa: bool) {
        let encima = activa && self.es_completa();
        self.setLevel(if encima { ENCIMA } else { NSNormalWindowLevel });
    }

    pub fn recordar_lugar(&self) {
        if !self.es_completa() && !self.isMiniaturized() {
            preferencias::guardar_lugar(self.frame());
        }
    }

    pub fn poner(&self, completa: bool) {
        if completa == self.es_completa() {
            return;
        }
        self.recordar_lugar();
        let hilo = self.mtm();
        let Some(pantalla) = self.screen().or_else(|| NSScreen::mainScreen(hilo)) else { return };
        self.ivars().cambiando.set(true);
        self.setStyleMask(if completa { COMPLETA } else { con_barra() });
        self.setFrame_display(
            if completa { pantalla.frame() } else { lugar_en(hilo, &pantalla) },
            true,
        );
        self.ceder(NSApplication::sharedApplication(hilo).isActive());
        self.makeFirstResponder(self.contentView().as_deref().map(|v| v as &NSResponder));
        self.ivars().cambiando.set(false);
    }
}

/// Pasa de pantalla completa a ventana y al revés, y lo recuerda para la próxima foto.
pub fn alternar() {
    let Some((ventana, bienvenida)) = con_app(|a| (a.ventana.clone(), a.en_bienvenida())) else {
        return;
    };
    let completa = !ventana.es_completa();
    ventana.poner(completa);
    if !bienvenida {
        preferencias::guardar_modo_ventana(!completa);
    }
    con_app(|a| a.cambiar_tamano(true));
}

/// El diálogo atiende mensajes por su cuenta, así que corre con `App` libre.
pub fn elegir(hilo: MainThreadMarker) {
    let Some(ventana) = con_app(|a| a.ventana.clone()) else { return };
    let panel = NSOpenPanel::openPanel(hilo);
    let tipos: Vec<_> = zas_nucleo::EXTENSIONES.iter().map(|e| NSString::from_str(e)).collect();
    #[allow(deprecated)] // La que la reemplaza necesita otra biblioteca del sistema.
    panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&tipos)));
    // A pantalla completa, la ventana taparía el diálogo.
    ventana.ceder(false);
    crate::app::diario("runModal empieza".into());
    let elegido = panel.runModal() == NSModalResponseOK;
    crate::app::diario("runModal termina".into());
    ventana.ceder(true);
    ventana.makeKeyAndOrderFront(None);
    if let Some(ruta) = panel.URL().filter(|_| elegido).and_then(|u| u.path()) {
        abrir(&ventana, &ruta);
    }
}

pub fn abrir(ventana: &NSWindow, ruta: &NSString) {
    let ruta = std::path::PathBuf::from(ruta.to_string());
    ventana.setTitle(&NSString::from_str(&nombre(&ruta)));
    con_app(|a| a.abrir(ruta));
}

/// Donde quedó la última vez si se alcanza a ver en esta pantalla; si no, centrada.
fn lugar_en(hilo: MainThreadMarker, pantalla: &NSScreen) -> NSRect {
    let area = pantalla.visibleFrame();
    let se_alcanza = |r: &NSRect| {
        // El medio de la barra de título, que es de donde se agarra.
        let (x, y) = (r.origin.x + r.size.width / 2.0, r.origin.y + r.size.height - 10.0);
        let dentro = |a: NSRect| {
            (a.origin.x..a.origin.x + a.size.width).contains(&x)
                && (a.origin.y..a.origin.y + a.size.height).contains(&y)
        };
        dentro(area) || NSScreen::screens(hilo).iter().any(|p| dentro(p.visibleFrame()))
    };
    preferencias::lugar().filter(se_alcanza).unwrap_or_else(|| {
        let (mx, my) = (area.size.width / 6.0, area.size.height / 6.0);
        NSRect::new(
            NSPoint::new((area.origin.x + mx).round(), (area.origin.y + my).round()),
            NSSize::new(
                (area.size.width - 2.0 * mx).round(),
                (area.size.height - 2.0 * my).round(),
            ),
        )
    })
}
