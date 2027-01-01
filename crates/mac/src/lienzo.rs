//! Lo que ocupa la ventana: recibe el teclado, el mouse y los gestos.

use crate::app::{App, con_app};
use crate::idioma::textos;
use crate::preferencias::{self, MODOS};
use crate::{menu, ventana};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::*;
use objc2_quartz_core::CALayer;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

/// Cuánto hay que moverse, en puntos, para que deje de ser un clic.
const TOLERANCIA: f64 = 4.0;
/// Cuánto hay que deslizar con dos dedos para pasar de foto, en puntos.
const DESLIZAR: f64 = 60.0;
/// Puntos de deslizamiento que equivalen a un paso de zoom.
const POR_PASO: f64 = 30.0;

enum Arrastre {
    /// La foto ampliada. Último punto, en píxeles.
    Foto((f64, f64)),
    /// La ventana entera, desde el clic con el que empezó.
    Ventana(Retained<NSEvent>),
    /// Clic fuera de la foto a pantalla completa: si se suelta sin moverse, pasa a ventana.
    Salida(NSPoint),
}

#[derive(Default)]
pub struct Estado {
    arrastre: RefCell<Option<Arrastre>>,
    /// Lo que se lleva deslizado con dos dedos, o `None` si ese gesto ya pasó de foto.
    deslizado: Cell<Option<(f64, f64)>>,
    /// Cuándo se salió de pantalla completa con un clic.
    salida: Cell<Option<Instant>>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Estado]
    pub struct Lienzo;

    impl Lienzo {
        #[unsafe(method(acceptsFirstResponder))]
        fn recibe_teclas(&self) -> bool {
            true
        }

        /// Un clic en la bienvenida sirve aunque la ventana todavía no esté activa. Con una foto,
        /// ese primer clic solo la activa, como en cualquier programa.
        #[unsafe(method(acceptsFirstMouse:))]
        fn vale_el_primer_clic(&self, _: Option<&NSEvent>) -> bool {
            con_app(|a| a.en_bienvenida()) == Some(true)
        }

        #[unsafe(method(keyDown:))]
        fn tecla(&self, e: &NSEvent) {
            self.atender_tecla(e);
        }

        #[unsafe(method(mouseDown:))]
        fn apretar(&self, e: &NSEvent) {
            let reciente = self.ivars().salida.get().is_some_and(|t| t.elapsed() < Duration::from_millis(600));
            if reciente {
                return; // el segundo clic de un doble clic que ya sirvió para salir
            }
            let p = self.punto(e);
            if e.clickCount() == 2 {
                con_app(|a| a.alternar_escala(p));
                return;
            }
            let completa = self.completa();
            let (fuera, arrastrable) = con_app(|a| {
                (!a.en_bienvenida() && !a.cae_en_la_foto(p), a.arrastrable())
            }).unwrap_or_default();
            *self.ivars().arrastre.borrow_mut() = if completa && fuera {
                Some(Arrastre::Salida(e.locationInWindow()))
            } else if arrastrable {
                Some(Arrastre::Foto(p))
            } else if !completa {
                Some(Arrastre::Ventana(e.retain()))
            } else {
                None
            };
        }

        #[unsafe(method(mouseDragged:))]
        fn arrastrar(&self, e: &NSEvent) {
            let p = self.punto(e);
            let mut arrastre = self.ivars().arrastre.borrow_mut();
            match &mut *arrastre {
                Some(Arrastre::Foto(antes)) => {
                    let (dx, dy) = (p.0 - antes.0, p.1 - antes.1);
                    *antes = p;
                    con_app(|a| a.arrastrar(dx, dy));
                }
                Some(Arrastre::Ventana(inicio)) if lejos(inicio.locationInWindow(), e) => {
                    let inicio = inicio.clone();
                    drop(arrastre.take());
                    drop(arrastre);
                    if let Some(v) = self.window() {
                        v.performWindowDragWithEvent(&inicio);
                    }
                }
                // Si se mueve ya no es un clic, y desde ahí también se puede correr la foto.
                Some(Arrastre::Salida(inicio)) if lejos(*inicio, e) => {
                    let ampliada = con_app(|a| a.arrastrable()) == Some(true);
                    *arrastre = ampliada.then_some(Arrastre::Foto(p));
                }
                _ => {}
            }
        }

        #[unsafe(method(mouseUp:))]
        fn soltar(&self, _: &NSEvent) {
            let arrastre = self.ivars().arrastre.take();
            if let Some(Arrastre::Salida(_)) = arrastre {
                self.ivars().salida.set(Some(Instant::now()));
                ventana::alternar();
            } else if arrastre.is_some() && con_app(|a| a.en_bienvenida()) == Some(true) {
                ventana::elegir(self.mtm());
            }
        }

        /// Los botones laterales del mouse.
        #[unsafe(method(otherMouseDown:))]
        fn otro_boton(&self, e: &NSEvent) {
            match e.buttonNumber() {
                3 => con_app(|a| a.mover(-1, false)),
                4 => con_app(|a| a.mover(1, false)),
                _ => None,
            };
        }

        #[unsafe(method(rightMouseDown:))]
        fn menu(&self, e: &NSEvent) {
            let como_esta = con_app(|a| (!a.en_bienvenida(), a.repite()));
            let (hay_foto, repite) = como_esta.unwrap_or_default();
            menu::mostrar(self, e, hay_foto, repite);
        }

        /// Con la rueda, zoom. Con dos dedos, correr la foto ampliada o pasar a la siguiente.
        #[unsafe(method(scrollWheel:))]
        fn deslizar(&self, e: &NSEvent) {
            let (dx, dy) = (e.scrollingDeltaX(), e.scrollingDeltaY());
            let p = self.punto(e);
            // Rueda hacia adelante es acercar, aunque macOS tenga el desplazamiento invertido.
            let sentido = if e.isDirectionInvertedFromDevice() { -1.0 } else { 1.0 };
            if !e.hasPreciseScrollingDeltas() {
                if dy != 0.0 {
                    con_app(|a| a.zoom(dy.signum() * sentido, Some(p)));
                }
                return;
            }
            if e.modifierFlags().contains(NSEventModifierFlags::Command) {
                con_app(|a| a.zoom(dy * sentido / POR_PASO, Some(p)));
                return;
            }
            if con_app(|a| a.arrastrable()) == Some(true) {
                let k = self.densidad();
                con_app(|a| a.arrastrar(dx * k, dy * k));
                self.ivars().deslizado.set(None);
                return;
            }
            if e.phase().contains(NSEventPhase::Began) {
                self.ivars().deslizado.set(Some((0.0, 0.0)));
            }
            if !e.momentumPhase().is_empty() {
                return;
            }
            let Some((x, y)) = self.ivars().deslizado.get() else { return };
            let (x, y) = (x + dx, y + dy);
            let paso = x.abs() >= DESLIZAR && x.abs() > 2.0 * y.abs();
            self.ivars().deslizado.set((!paso).then_some((x, y)));
            if paso {
                con_app(|a| a.mover(if x < 0.0 { 1 } else { -1 }, false));
            }
        }

        #[unsafe(method(magnifyWithEvent:))]
        fn pellizcar(&self, e: &NSEvent) {
            let p = self.punto(e);
            // El factor llega en partes: 0,1 es un 10 % más grande.
            let factor = (1.0 + e.magnification()).max(0.1);
            con_app(|a| a.zoom(factor.ln() / 1.25f64.ln(), Some(p)));
        }

        /// Doble toque con dos dedos.
        #[unsafe(method(smartMagnifyWithEvent:))]
        fn doble_toque(&self, e: &NSEvent) {
            let p = self.punto(e);
            con_app(|a| a.alternar_escala(p));
        }

        #[unsafe(method(setFrameSize:))]
        fn cambio_de_tamano(&self, nuevo: NSSize) {
            let _: () = unsafe { msg_send![super(self), setFrameSize: nuevo] };
            let cambiando = con_app(|a| a.ventana.esta_cambiando()).unwrap_or(true);
            if !cambiando {
                con_app(|a| a.cambiar_tamano(!self.inLiveResize()));
            }
        }

        #[unsafe(method(viewDidEndLiveResize))]
        fn fin_del_cambio(&self) {
            let _: () = unsafe { msg_send![super(self), viewDidEndLiveResize] };
            con_app(|a| a.cambiar_tamano(true));
        }

        /// Pasó a una pantalla con otra densidad.
        #[unsafe(method(viewDidChangeBackingProperties))]
        fn cambio_de_densidad(&self) {
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            con_app(|a| a.cambiar_tamano(true));
        }

        // --- Soltar una foto encima ---

        #[unsafe(method(draggingEntered:))]
        fn traen_algo(&self, que: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            if archivo(que).is_some() { NSDragOperation::Copy } else { NSDragOperation::None }
        }

        #[unsafe(method(performDragOperation:))]
        fn soltaron(&self, que: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            let sirve = archivo(que).zip(self.window());
            if let Some((ruta, v)) = &sirve {
                ventana::abrir(v, ruta);
                #[allow(deprecated)] // La que la reemplaza existe recién desde macOS 14.
                NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
            }
            sirve.is_some()
        }

        // --- Menús ---

        #[unsafe(method(zasAbrir:))]
        fn abrir_otra(&self, _: &NSMenuItem) {
            ventana::elegir(self.mtm());
        }

        #[unsafe(method(zasAlternar:))]
        fn alternar(&self, _: &NSMenuItem) {
            ventana::alternar();
        }

        #[unsafe(method(zasCopiar:))]
        fn copiar(&self, _: &NSMenuItem) {
            con_app(App::copiar);
        }

        #[unsafe(method(zasGirar:))]
        fn girar(&self, _: &NSMenuItem) {
            con_app(App::girar);
        }

        #[unsafe(method(zasRepetir:))]
        fn repetir(&self, _: &NSMenuItem) {
            con_app(App::alternar_repeticion);
        }

        #[unsafe(method(zasModo:))]
        fn modo(&self, renglon: &NSMenuItem) {
            if let Some(m) = MODOS.get(renglon.tag() as usize) {
                preferencias::guardar_al_abrir(*m);
            }
        }

        #[unsafe(method(zasVersion:))]
        fn ver_version(&self, _: &NSMenuItem) {
            // Zas no se conecta: la página la abre el navegador, y ahí se comparan las versiones.
            let t = textos();
            let pagina = NSURL::URLWithString(&NSString::from_str(t.pagina_version));
            if !pagina.is_some_and(|p| NSWorkspace::sharedWorkspace().openURL(&p)) {
                con_app(|a| a.avisar(t.sin_navegador));
            }
        }

        #[unsafe(method(zasCerrar:))]
        fn cerrar_desde_menu(&self, _: &NSMenuItem) {
            self.cerrar();
        }
    }
);

impl Lienzo {
    pub fn nuevo(hilo: MainThreadMarker, capa: &CALayer) -> Retained<Self> {
        let este = Self::alloc(hilo).set_ivars(Estado::default());
        let este: Retained<Self> = unsafe { msg_send![super(este), init] };
        // En este orden, la capa es nuestra y macOS no la dibuja por su cuenta.
        este.setLayer(Some(capa));
        este.setWantsLayer(true);
        este
    }

    fn densidad(&self) -> f64 {
        self.window().map_or(1.0, |v| v.backingScaleFactor())
    }

    /// Dónde ocurrió, en píxeles desde arriba a la izquierda.
    fn punto(&self, e: &NSEvent) -> (f64, f64) {
        let p = self.convertPoint_fromView(e.locationInWindow(), None);
        let k = self.densidad();
        (p.x * k, (self.bounds().size.height - p.y) * k)
    }

    pub fn completa(&self) -> bool {
        con_app(|a| a.ventana.es_completa()) == Some(true)
    }

    fn cerrar(&self) {
        if let Some(v) = self.window() {
            v.close();
        }
    }

    fn atender_tecla(&self, e: &NSEvent) {
        const RETORNO: u16 = 36;
        const ESPACIO: u16 = 49;
        const BORRAR: u16 = 51;
        const ESC: u16 = 53;
        const INICIO: u16 = 115;
        const ANTERIOR: u16 = 116;
        const FIN: u16 = 119;
        const SIGUIENTE: u16 = 121;
        const IZQUIERDA: u16 = 123;
        const DERECHA: u16 = 124;
        let repetida = e.isARepeat();
        match e.keyCode() {
            ESC => self.cerrar(),
            DERECHA | SIGUIENTE | ESPACIO => _ = con_app(|a| a.mover(1, repetida)),
            IZQUIERDA | ANTERIOR | BORRAR => _ = con_app(|a| a.mover(-1, repetida)),
            INICIO => _ = con_app(|a| a.ir_al_extremo(false)),
            FIN => _ = con_app(|a| a.ir_al_extremo(true)),
            RETORNO if con_app(|a| a.en_bienvenida()) == Some(true) => ventana::elegir(self.mtm()),
            _ => {
                // Por letra y no por lugar, para que valga en cualquier distribución de teclado.
                let texto = e.charactersIgnoringModifiers().map(|t| t.to_string().to_lowercase());
                match texto.as_deref() {
                    Some("+" | "=") => _ = con_app(|a| a.zoom(1.0, None)),
                    Some("-") => _ = con_app(|a| a.zoom(-1.0, None)),
                    Some("0") => _ = con_app(App::ajustar),
                    Some("1") => _ = con_app(|a| a.escala_real(None)),
                    Some("r") if !repetida => _ = con_app(App::girar),
                    Some("f") if !repetida => ventana::alternar(),
                    _ => {}
                }
            }
        }
    }
}

/// Aparte de `Lienzo::nuevo` para no demorar la primera foto.
pub fn aceptar_archivos(lienzo: &NSView) {
    lienzo.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));
}

/// El primero de los archivos que están arrastrando.
fn archivo(que: &ProtocolObject<dyn NSDraggingInfo>) -> Option<Retained<NSString>> {
    let texto = que.draggingPasteboard().stringForType(unsafe { NSPasteboardTypeFileURL })?;
    // Viene como un número de archivo: hay que pedir la ruta.
    NSURL::URLWithString(&texto)?.filePathURL()?.path()
}

fn lejos(inicio: NSPoint, e: &NSEvent) -> bool {
    let p = e.locationInWindow();
    (p.x - inicio.x).hypot(p.y - inicio.y) >= TOLERANCIA
}
