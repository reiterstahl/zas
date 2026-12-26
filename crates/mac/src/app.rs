use crate::imagen;
use crate::tiempos::Tiempos;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_core_graphics::*;
use objc2_foundation::*;
use objc2_quartz_core::*;
use std::cell::{OnceCell, RefCell};
use std::path::PathBuf;
use zas_nucleo::{abrir, marca, nucleos};

/// Por encima de la barra de menú y del Dock.
const NIVEL: NSWindowLevel = 25;
const ESC: u16 = 53;

pub fn ejecutar() {
    let mut tiempos = Tiempos::nuevos();
    tiempos.marcar("inicio");
    let hilo = MainThreadMarker::new().expect("main corre en el hilo principal");
    let app = NSApplication::sharedApplication(hilo);
    tiempos.marcar("app");
    let delegado = Delegado::nuevo(hilo, tiempos);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegado)));
    app.run();
}

struct Estado {
    tiempos: RefCell<Tiempos>,
    ventana: OnceCell<(Retained<Ventana>, Retained<CALayer>)>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Estado]
    struct Delegado;

    unsafe impl NSObjectProtocol for Delegado {}

    unsafe impl NSApplicationDelegate for Delegado {
        #[unsafe(method(applicationWillFinishLaunching:))]
        fn por_arrancar(&self, _: &NSNotification) {
            let hilo = self.mtm();
            NSApplication::sharedApplication(hilo)
                .setActivationPolicy(NSApplicationActivationPolicy::Regular);
            _ = self.ivars().ventana.set(crear_ventana(hilo));
            self.ivars().tiempos.borrow_mut().marcar("ventana");
        }

        /// Llega antes de que termine el arranque: es la foto del doble clic.
        #[unsafe(method(application:openURLs:))]
        fn abrir_fotos(&self, _: &NSApplication, urls: &NSArray<NSURL>) {
            if let Some(ruta) = urls.firstObject().and_then(|u| u.path()) {
                self.mostrar(ruta.to_string().into());
            }
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn cerrar_con_la_ventana(&self, _: &NSApplication) -> bool {
            true
        }
    }
);

impl Delegado {
    fn nuevo(hilo: MainThreadMarker, tiempos: Tiempos) -> Retained<Self> {
        let estado = Estado { tiempos: RefCell::new(tiempos), ventana: OnceCell::new() };
        let este = Self::alloc(hilo).set_ivars(estado);
        unsafe { msg_send![super(este), init] }
    }

    fn mostrar(&self, ruta: PathBuf) {
        let mut tiempos = self.ivars().tiempos.borrow_mut();
        tiempos.marcar("pedido");
        let Some((ventana, capa)) = self.ivars().ventana.get() else { return };
        let modo = CGDisplayCopyDisplayMode(CGMainDisplayID());
        let pantalla = (
            CGDisplayMode::pixel_width(modo.as_deref()),
            CGDisplayMode::pixel_height(modo.as_deref()),
        );
        // Todavía no hay nada que atender: se puede esperar la foto acá mismo.
        let foto = match abrir(&ruta, pantalla, marca::TINTA, nucleos()) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("{}: {e:?}", ruta.display());
                return;
            }
        };
        tiempos.marcar("foto");
        let imagen = imagen::crear(foto.mapa);
        unsafe { capa.setContents(imagen.as_deref().map(|i| i.as_ref())) };
        ventana.makeKeyAndOrderFront(None);
        CATransaction::flush();
        tiempos.marcar("entregada");
        #[allow(deprecated)] // La que la reemplaza existe recién desde macOS 14.
        NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
        tiempos.guardar();
    }
}

define_class!(
    #[unsafe(super(NSWindow))]
    #[thread_kind = MainThreadOnly]
    struct Ventana;

    impl Ventana {
        /// Sin esto, una ventana sin bordes no recibe el teclado.
        #[unsafe(method(canBecomeKeyWindow))]
        fn puede_recibir_teclas(&self) -> bool {
            true
        }

        #[unsafe(method(keyDown:))]
        fn tecla(&self, evento: &NSEvent) {
            if evento.keyCode() == ESC {
                self.close();
            }
        }
    }
);

fn crear_ventana(hilo: MainThreadMarker) -> (Retained<Ventana>, Retained<CALayer>) {
    let pantalla = NSScreen::mainScreen(hilo).expect("no hay ninguna pantalla");
    let marco = pantalla.frame();
    let este = Ventana::alloc(hilo).set_ivars(());
    let ventana: Retained<Ventana> = unsafe {
        msg_send![
            super(este),
            initWithContentRect: marco,
            styleMask: NSWindowStyleMask::Borderless,
            backing: NSBackingStoreType::Buffered,
            defer: false,
        ]
    };
    unsafe { ventana.setReleasedWhenClosed(false) };
    ventana.setLevel(NIVEL);
    ventana.setAnimationBehavior(NSWindowAnimationBehavior::None);
    let [r, g, b] = marca::TINTA.map(|c| c as f64 / 255.0);
    ventana.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0)));

    let capa = CALayer::layer();
    capa.setContentsScale(pantalla.backingScaleFactor());
    capa.setContentsGravity(unsafe { kCAGravityCenter });
    let vista = NSView::initWithFrame(NSView::alloc(hilo), marco);
    vista.setLayer(Some(&capa));
    vista.setWantsLayer(true);
    ventana.setContentView(Some(&vista));
    (ventana, capa)
}
