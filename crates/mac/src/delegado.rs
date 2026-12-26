//! El arranque y lo que macOS le avisa a la aplicación.

use crate::app::{self, App, con_app};
use crate::capas::Capas;
use crate::lienzo::Lienzo;
use crate::tiempos::Tiempos;
use crate::ventana::Ventana;
use crate::{menu, preferencias};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::Cell;
use std::time::{Duration, Instant};

pub fn ejecutar() {
    let mut tiempos = Tiempos::nuevos();
    tiempos.marcar("inicio");
    let hilo = MainThreadMarker::new().expect("main corre en el hilo principal");
    let app = NSApplication::sharedApplication(hilo);
    tiempos.marcar("app");
    let delegado = Delegado::alloc(hilo).set_ivars(Cell::new(Some(tiempos)));
    let delegado: Retained<Delegado> = unsafe { msg_send![super(delegado), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegado)));
    let variante = variante();
    if variante >= 1 {
        sin_menus_de_texto();
    }
    if variante >= 2 {
        delegado.escuchar();
        atender(&app);
        delegado.preparar();
        atender(&app);
    }
    if variante >= 3 {
        // La foto se muestra antes de que AppKit termine de arrancar.
        let limite = Instant::now() + Duration::from_millis(400);
        while con_app(|a| !a.se_ve()) == Some(true) && Instant::now() < limite {
            let un_rato = NSDate::dateWithTimeIntervalSinceNow(0.1);
            NSRunLoop::currentRunLoop()
                .runMode_beforeDate(unsafe { NSDefaultRunLoopMode }, &un_rato);
            atender(&app);
        }
    }
    app.run();
}

/// Para comparar arranques: `-ZasVariante n`.
fn variante() -> u8 {
    let mut args = std::env::args().skip_while(|a| a != "-ZasVariante");
    args.nth(1).and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// AppKit carga las Herramientas de escritura y el dictado para sumarlos a un menú que Zas no tiene.
fn sin_menus_de_texto() {
    let si = NSNumber::new_bool(true);
    let si: &AnyObject = si.as_ref();
    let claves = [
        ns_string!("NSDisabledDictationMenuItem"),
        ns_string!("NSDisabledCharacterPaletteMenuItem"),
    ];
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .registerDefaults(&NSDictionary::from_slices(&claves, &[si, si]));
    }
}

/// Atiende lo que ya haya llegado, sin esperar.
fn atender(app: &NSApplication) {
    let ya = NSDate::distantPast();
    while let Some(e) = app.nextEventMatchingMask_untilDate_inMode_dequeue(
        NSEventMask::Any,
        Some(&ya),
        unsafe { NSDefaultRunLoopMode },
        true,
    ) {
        app.sendEvent(&e);
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<Option<Tiempos>>]
    struct Delegado;

    unsafe impl NSObjectProtocol for Delegado {}

    unsafe impl NSApplicationDelegate for Delegado {
        #[unsafe(method(applicationWillFinishLaunching:))]
        fn por_arrancar(&self, _: &NSNotification) {
            self.preparar();
        }

        /// La primera vez llega antes de que termine el arranque: es la foto del doble clic.
        #[unsafe(method(application:openURLs:))]
        fn abrir_fotos(&self, app: &NSApplication, urls: &NSArray<NSURL>) {
            if let Some(ruta) = urls.firstObject().and_then(|u| u.path()) {
                abrir(app, &ruta);
            }
        }

        /// El mismo mensaje, leído antes de que AppKit lo atienda por su cuenta.
        #[unsafe(method(zasFotos:respuesta:))]
        fn fotos_antes(&self, mensaje: &NSAppleEventDescriptor, _: &NSAppleEventDescriptor) {
            const OBJETO: u32 = u32::from_be_bytes(*b"----");
            let lista: Option<Retained<NSAppleEventDescriptor>> =
                unsafe { msg_send![mensaje, paramDescriptorForKeyword: OBJETO] };
            let url = lista.and_then(|l| {
                l.descriptorAtIndex(1).and_then(|d| d.fileURLValue()).or(l.fileURLValue())
            });
            self.preparar();
            con_app(|a| a.marcar("mensaje"));
            if let Some(ruta) = url.and_then(|u| u.path()) {
                abrir(NSApplication::sharedApplication(self.mtm()).as_ref(), &ruta);
            }
        }

        #[unsafe(method(applicationDidFinishLaunching:))]
        fn arranco(&self, _: &NSNotification) {
            con_app(|a| a.marcar("arrancada"));
            // Nadie pidió una foto: la bienvenida va siempre en ventana.
            if con_app(|a| a.en_bienvenida()) == Some(true) {
                if let Some(v) = con_app(|a| a.ventana.clone()) {
                    v.poner(false);
                }
                con_app(|a| {
                    a.cambiar_tamano(false);
                    a.presentar();
                });
                #[allow(deprecated)]
                NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
            }
            menu::poner_barra(&NSApplication::sharedApplication(self.mtm()));
        }

        #[unsafe(method(applicationDidBecomeActive:))]
        fn activa(&self, _: &NSNotification) {
            ceder(true);
        }

        #[unsafe(method(applicationDidResignActive:))]
        fn inactiva(&self, _: &NSNotification) {
            ceder(false);
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn por_cerrar(&self, _: &NSNotification) {
            con_app(|a| a.ventana.recordar_lugar());
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn cerrar_con_la_ventana(&self, _: &NSApplication) -> bool {
            true
        }

        #[unsafe(method(applicationSupportsSecureRestorableState:))]
        fn restauracion_segura(&self, _: &NSApplication) -> bool {
            true
        }
    }
);

impl Delegado {
    /// Crea la ventana, todavía sin mostrarla.
    fn preparar(&self) {
        let Some(tiempos) = self.ivars().take() else { return };
        let hilo = self.mtm();
        NSApplication::sharedApplication(hilo)
            .setActivationPolicy(NSApplicationActivationPolicy::Regular);
        let densidad = NSScreen::mainScreen(hilo).map_or(1.0, |p| p.backingScaleFactor());
        let capas = Capas::nuevas(densidad);
        let lienzo = Lienzo::nuevo(hilo, &capas.raiz);
        let ventana = Ventana::nueva(hilo, preferencias::abrir_en_ventana(), &lienzo);
        app::instalar(App::nueva(ventana, capas, tiempos));
        con_app(|a| a.marcar("ventana"));
    }

    fn escuchar(&self) {
        const CLASE: u32 = u32::from_be_bytes(*b"aevt");
        const ABRIR: u32 = u32::from_be_bytes(*b"odoc");
        let mensajes = NSAppleEventManager::sharedAppleEventManager();
        let _: () = unsafe {
            msg_send![
                &mensajes,
                setEventHandler: self,
                andSelector: sel!(zasFotos:respuesta:),
                forEventClass: CLASE,
                andEventID: ABRIR,
            ]
        };
    }
}

fn abrir(app: &NSApplication, ruta: &NSString) {
    con_app(|a| {
        a.marcar("pedido");
        a.abrir(ruta.to_string().into());
    });
    #[allow(deprecated)] // La que la reemplaza existe recién desde macOS 14.
    app.activateIgnoringOtherApps(true);
}

fn ceder(activa: bool) {
    if let Some(v) = con_app(|a| a.ventana.clone()) {
        v.ceder(activa);
    }
}
