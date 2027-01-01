//! El arranque y lo que macOS le avisa a la aplicación.

use crate::app::{self, App, con_app};
use crate::capas::Capas;
use crate::lienzo::{self, Lienzo};
use crate::menu;
use crate::tiempos::Tiempos;
use crate::ventana::{Inicial, Ventana};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::Cell;
use std::time::{Duration, Instant};
use zas_nucleo::marca::TINTA;

/// Cuánto se demora el resto del arranque para mostrar antes la foto.
const PACIENCIA_INICIAL: Duration = Duration::from_millis(400);

pub fn ejecutar() {
    let mut tiempos = Tiempos::nuevos();
    tiempos.marcar("inicio");
    let hilo = MainThreadMarker::new().expect("main corre en el hilo principal");
    let app = NSApplication::sharedApplication(hilo);
    tiempos.marcar("app");
    let delegado = Delegado::alloc(hilo).set_ivars(Cell::new(Some(tiempos)));
    let delegado: Retained<Delegado> = unsafe { msg_send![super(delegado), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegado)));
    // El mensaje con la foto ya suele estar esperando. AppKit lo leería recién al final de su
    // arranque, después de cargar menús y servicios que para verla no hacen falta.
    delegado.escuchar();
    asomarse(&app);
    let limite = Instant::now() + PACIENCIA_INICIAL;
    while con_app(|a| a.falta_mostrar()) == Some(true) && Instant::now() < limite {
        let un_rato = NSDate::dateWithTimeIntervalSinceNow(0.1);
        NSRunLoop::currentRunLoop().runMode_beforeDate(unsafe { NSDefaultRunLoopMode }, &un_rato);
        atender(&app);
    }
    app.run();
}

/// Deja que AppKit entregue la foto que ya haya llegado, sin sacar nada de la cola: si no hay foto y
/// se atiende algo antes de que AppKit termine su arranque, en macOS 26 la ventana queda sin mouse
/// ni teclado.
fn asomarse(app: &NSApplication) {
    let ya = NSDate::distantPast();
    let modo = unsafe { NSDefaultRunLoopMode };
    let nada = NSEventMask::empty();
    app.nextEventMatchingMask_untilDate_inMode_dequeue(nada, Some(&ya), modo, false);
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
            self.preparar(None);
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
            if let Some(ruta) = url.and_then(|u| u.path()) {
                self.preparar(Some(&ruta));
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
            if let Some(l) = con_app(|a| a.ventana.contentView()).flatten() {
                lienzo::aceptar_archivos(&l);
            }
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
            con_app(App::terminar_de_copiar);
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
    /// Crea la ventana, todavía sin mostrarla. `foto` se empieza a abrir enseguida, mientras se crea la ventana.
    fn preparar(&self, foto: Option<&NSString>) {
        let Some(mut tiempos) = self.ivars().take() else { return };
        let hilo = self.mtm();
        let inicial = Inicial::elegir(hilo);
        let cargador = app::cargador();
        if let Some(foto) = foto {
            tiempos.marcar("mensaje");
            cargador.pedir(vec![foto.to_string().into()], inicial.interior, TINTA, 0);
        }
        NSApplication::sharedApplication(hilo)
            .setActivationPolicy(NSApplicationActivationPolicy::Regular);
        let capas = Capas::nuevas(inicial.densidad);
        let lienzo = Lienzo::nuevo(hilo, &capas.raiz);
        let ventana = Ventana::nueva(hilo, &inicial, &lienzo);
        app::instalar(App::nueva(ventana, capas, cargador, tiempos));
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
    if let Some(v) = con_app(|a| a.ventana.clone()).filter(|v| v.isMiniaturized()) {
        v.deminiaturize(None);
    }
    #[allow(deprecated)] // La que la reemplaza existe recién desde macOS 14.
    app.activateIgnoringOtherApps(true);
}

fn ceder(activa: bool) {
    if let Some(v) = con_app(|a| a.ventana.clone()) {
        v.ceder(activa);
    }
}
