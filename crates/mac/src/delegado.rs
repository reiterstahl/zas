//! El arranque y lo que macOS le avisa a la aplicación.

use crate::app::{self, App, con_app};
use crate::capas::Capas;
use crate::lienzo::Lienzo;
use crate::tiempos::Tiempos;
use crate::ventana::Ventana;
use crate::{menu, preferencias};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::Cell;

pub fn ejecutar() {
    let mut tiempos = Tiempos::nuevos();
    tiempos.marcar("inicio");
    let hilo = MainThreadMarker::new().expect("main corre en el hilo principal");
    let app = NSApplication::sharedApplication(hilo);
    tiempos.marcar("app");
    let delegado = Delegado::alloc(hilo).set_ivars(Cell::new(Some(tiempos)));
    let delegado: Retained<Delegado> = unsafe { msg_send![super(delegado), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegado)));
    app.run();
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

        /// La primera vez llega antes de que termine el arranque: es la foto del doble clic.
        #[unsafe(method(application:openURLs:))]
        fn abrir_fotos(&self, app: &NSApplication, urls: &NSArray<NSURL>) {
            if let Some(ruta) = urls.firstObject().and_then(|u| u.path()) {
                con_app(|a| {
                    a.marcar("pedido");
                    a.abrir(ruta.to_string().into());
                });
                #[allow(deprecated)] // La que la reemplaza existe recién desde macOS 14.
                app.activateIgnoringOtherApps(true);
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

fn ceder(activa: bool) {
    if let Some(v) = con_app(|a| a.ventana.clone()) {
        v.ceder(activa);
    }
}
