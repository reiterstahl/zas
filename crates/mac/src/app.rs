//! Estado del visor: qué foto se ve, cómo, y qué falta cargar.
//!
//! Vive en el hilo principal. Las ventanas y los menús atienden mensajes por su cuenta y pueden
//! volver a entrar acá, así que se manejan siempre desde afuera, con `App` libre.

use crate::capas::{Altura, Capas, Cuadro};
use crate::idioma::{no_se_pudo_abrir, nombre, porcentaje, textos};
use crate::imagen::{self, Imagen};
use crate::preferencias;
use crate::tiempos::Tiempos;
use crate::ventana::Ventana;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::Retained;
use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG};
use objc2_foundation::{NSData, NSString};
use objc2_quartz_core::CATransaction;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use zas_nucleo::marca::TINTA;
use zas_nucleo::{
    Animacion, Cargador, Copia, Foto, Galeria, Mapa, Orientacion, Vista, encajar, nucleos,
};

/// A partir de cuándo se avisa que algo tarda. Antes sería solo ruido.
const PACIENCIA: Duration = Duration::from_millis(150);
const DURACION_ROTULO: Duration = Duration::from_millis(1400);
/// Lo que se espera, como mucho, a que termine una copia si se cierra Zas en el medio.
const ESPERA_COPIA: Duration = Duration::from_secs(10);
const PASO_ZOOM: f64 = 1.25;
/// Lo más grande que la gráfica de cualquier Mac con Metal toma de una vez.
const MAX_LADO: usize = 16384;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// `None` si todavía no hay `App`, o si se llegó acá desde adentro de ella.
pub fn con_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn instalar(app: App) {
    APP.with(|a| *a.borrow_mut() = Some(app));
}

/// Puede empezar a trabajar antes de que exista `App`.
pub fn cargador() -> Cargador {
    Cargador::nuevo(|| enviar(Mensaje::FotoLista))
}

/// Lo que los otros hilos le cuentan a la ventana.
enum Mensaje {
    FotoLista,
    Carpeta(Galeria),
    /// El número es el del pedido.
    Completa(u64, Result<Foto, zas_nucleo::Error>),
    /// La animación tiene un cuadro para mostrar.
    Cuadro,
    /// Terminó de prepararse lo que se pidió copiar.
    Copia,
}

fn enviar(m: Mensaje) {
    DispatchQueue::main().exec_async(move || {
        con_app(|a| a.recibir(m));
    });
}

fn despertar_en(dentro_de: Duration) {
    if let Ok(cuando) = DispatchTime::try_from(dentro_de) {
        _ = DispatchQueue::main().after(cuando, || {
            con_app(App::vencio);
        });
    }
}

struct Mostrada {
    ruta: PathBuf,
    /// Cuartos de vuelta que tiene `foto`.
    giro: u8,
    foto: Arc<Foto>,
    imagen: Imagen,
    completa: Completa,
}

/// La versión a escala real solo se carga cuando se hace zoom.
enum Completa {
    No,
    /// Desde cuándo, y con qué número: la respuesta a un pedido anterior ya no sirve.
    Pedida(Instant, u64),
    Lista(Imagen),
    Fallida,
}

pub struct App {
    pub ventana: Retained<Ventana>,
    capas: Capas,
    tiempos: Tiempos,
    cargador: Cargador,
    galeria: Option<Galeria>,
    /// Movimiento pedido antes de terminar de leer la carpeta.
    movimiento_pendiente: isize,
    carpeta_leida: bool,
    /// Sentido en el que se viene avanzando: 1 o -1.
    hacia: isize,
    mostrada: Option<Mostrada>,
    animacion: Option<(PathBuf, Animacion)>,
    /// El último cuadro que se mostró, sin girar.
    cuadro: Option<Mapa>,
    /// Cuartos de vuelta que se le dieron a la foto actual. Las demás se ven como vienen.
    giro: u8,
    error: Option<String>,
    esperando: Option<Instant>,
    /// Cuántas veces se pidió una versión a escala real.
    pedidos: u64,
    vista: Vista,
    /// En píxeles.
    tamano: (usize, usize),
    densidad: f64,
    /// Texto y momento en que se va.
    rotulo: Option<(String, Instant)>,
    /// Por donde llega lo último que se pidió copiar, como PNG.
    copia: Option<mpsc::Receiver<Option<Vec<u8>>>>,
    visible: bool,
    /// Ya se encargó todo lo que podía esperar a la primera foto.
    preparado: bool,
}

impl App {
    pub fn nueva(
        ventana: Retained<Ventana>,
        capas: Capas,
        cargador: Cargador,
        tiempos: Tiempos,
    ) -> Self {
        let (tamano, densidad) = ventana.medidas();
        Self {
            ventana,
            capas,
            tiempos,
            cargador,
            galeria: None,
            movimiento_pendiente: 0,
            carpeta_leida: false,
            hacia: 1,
            mostrada: None,
            animacion: None,
            cuadro: None,
            giro: 0,
            error: None,
            esperando: None,
            pedidos: 0,
            vista: Vista::nueva(tamano, (1, 1)),
            tamano,
            densidad,
            rotulo: None,
            copia: None,
            visible: false,
            preparado: false,
        }
    }

    pub fn marcar(&mut self, etapa: &'static str) {
        self.tiempos.marcar(etapa);
    }

    pub fn abrir(&mut self, ruta: PathBuf) {
        self.movimiento_pendiente = 0;
        self.carpeta_leida = false;
        self.hacia = 1;
        self.giro = 0;
        // Puede ser otra foto con el mismo nombre. Si no cambió, la que ya está cargada sirve.
        if self.cargador.revalidar(&ruta) && self.mostrada.as_ref().is_some_and(|m| m.ruta == ruta)
        {
            // También dejan de servir el zoom a escala real y la animación anterior.
            self.mostrada = None;
            self.animar();
        }
        self.galeria = Some(Galeria::de_una(ruta));
        self.pedir();
        // Con la ventana ya abierta no hay primer cuadro que cuidar.
        if self.visible {
            self.leer_carpeta();
        }
    }

    /// Hay una foto pedida y todavía no se ve la ventana.
    pub fn falta_mostrar(&self) -> bool {
        !self.visible && !self.en_bienvenida()
    }

    pub fn en_bienvenida(&self) -> bool {
        self.galeria.is_none()
    }

    // --- Carga ---------------------------------------------------------------------------------

    fn pedir(&mut self) {
        if self.galeria.is_none() {
            return;
        }
        self.encargar();
        self.esperando = Some(Instant::now());
        self.error = None;
        self.revisar();
        if self.esperando.is_some() {
            despertar_en(PACIENCIA);
        }
    }

    /// Le dice al cargador qué fotos hacen falta, y cómo.
    fn encargar(&self) {
        if let Some(g) = &self.galeria {
            self.cargador.pedir(g.cercanas(self.hacia), self.tamano, TINTA, self.giro);
        }
    }

    /// Muestra la foto actual si ya terminó de cargar.
    fn revisar(&mut self) {
        let Some(g) = &self.galeria else { return };
        let ruta = g.actual();
        let Some(resultado) = self.cargador.obtener(ruta) else { return };
        // Al cambiar de tamaño se sigue viendo la anterior hasta que llegue la nueva.
        // También avisan las vecinas. Si la actual no cambió, no hay que volver a pintarla.
        if self.esperando.is_none() {
            match (&resultado, &self.mostrada) {
                (Ok(foto), Some(m)) if Arc::ptr_eq(foto, &m.foto) => return,
                (Err(_), None) => return,
                _ => {}
            }
        }
        let ruta = ruta.to_path_buf();
        let imagen = resultado.map_err(|e| no_se_pudo_abrir(&ruta, &e)).and_then(|foto| {
            let misma = self.mostrada.as_ref().filter(|m| Arc::ptr_eq(&m.foto, &foto));
            let imagen = match misma {
                Some(m) => Some(m.imagen.clone()),
                None => imagen::crear(foto.clone(), |f| &f.mapa),
            };
            let danada = || no_se_pudo_abrir(&ruta, &zas_nucleo::Error::Danada);
            Ok((foto, imagen.ok_or_else(danada)?))
        });
        match imagen {
            Ok((foto, imagen)) => {
                let misma =
                    self.mostrada.as_ref().is_some_and(|m| m.ruta == ruta && m.giro == self.giro);
                if !misma {
                    self.vista = Vista::nueva(self.tamano, foto.original);
                }
                // Si solo cambió el tamaño de la ventana, la versión completa sigue sirviendo.
                let completa = match self.mostrada.take() {
                    Some(m) if misma => m.completa,
                    _ => Completa::No,
                };
                self.ventana.setTitle(&NSString::from_str(&nombre(&ruta)));
                self.mostrada = Some(Mostrada { ruta, giro: self.giro, foto, imagen, completa });
                self.error = None;
            }
            Err(e) => {
                self.ventana.setTitle(&NSString::from_str(&nombre(&ruta)));
                self.error = Some(e);
                self.mostrada = None;
            }
        }
        self.esperando = None;
        self.animar();
        // Pudo cancelarse mientras se miraba otra.
        self.completar();
        self.presentar();
    }

    fn recibir(&mut self, m: Mensaje) {
        match m {
            Mensaje::FotoLista => self.revisar(),
            Mensaje::Carpeta(g) => {
                // Pudo abrirse otra foto mientras se leía la carpeta.
                if self.galeria.as_ref().is_some_and(|a| a.actual() == g.actual()) {
                    self.galeria = Some(g);
                    self.carpeta_leida = true;
                    match std::mem::take(&mut self.movimiento_pendiente) {
                        0 => self.encargar(),
                        pasos => self.mover(pasos, false),
                    }
                }
            }
            Mensaje::Completa(pedido, r) => {
                let Some(m) = &mut self.mostrada else { return };
                if !matches!(m.completa, Completa::Pedida(_, p) if p == pedido) {
                    return;
                }
                m.completa = match r {
                    Err(zas_nucleo::Error::Cancelada) => Completa::No,
                    r => r
                        .ok()
                        .and_then(|f| imagen::crear(Arc::new(f), |f| &f.mapa))
                        .map_or(Completa::Fallida, Completa::Lista),
                };
                self.completar();
                self.pintar();
            }
            Mensaje::Cuadro => self.avanzar(),
            Mensaje::Copia => self.recibir_copia(),
        }
    }

    fn leer_carpeta(&self) {
        let Some(g) = &self.galeria else { return };
        let ruta = g.actual().to_path_buf();
        std::thread::spawn(move || enviar(Mensaje::Carpeta(Galeria::de_carpeta(&ruta))));
    }

    /// Pide la versión a escala real, si se está mirando ampliada y todavía falta.
    fn completar(&mut self) {
        if self.vista.esta_ajustada() {
            return;
        }
        let Some(m) = &mut self.mostrada else { return };
        // Puede seguir a la vista la anterior, mientras carga otra.
        if self.galeria.as_ref().is_none_or(|g| g.actual() != m.ruta) || m.giro != self.giro {
            return;
        }
        let entera = (m.foto.mapa.ancho, m.foto.mapa.alto) == m.foto.original;
        // Los cuadros de una animación ya vienen a escala real.
        if entera || m.foto.animada || !matches!(m.completa, Completa::No) {
            return;
        }
        self.pedidos += 1;
        let pedido = self.pedidos;
        m.completa = Completa::Pedida(Instant::now(), pedido);
        self.cargador
            .completa(m.ruta.clone(), MAX_LADO, move |r| enviar(Mensaje::Completa(pedido, r)));
        despertar_en(PACIENCIA);
    }

    /// Arranca o suelta la animación, según la foto que se ve.
    fn animar(&mut self) {
        let ruta = self.mostrada.as_ref().filter(|m| m.foto.animada).map(|m| &m.ruta);
        if self.animacion.as_ref().map(|a| &a.0) == ruta {
            return;
        }
        self.cuadro = None;
        self.animacion = ruta.cloned().map(|ruta| {
            (
                ruta.clone(),
                Animacion::nueva(ruta, TINTA, preferencias::repetir(), || enviar(Mensaje::Cuadro)),
            )
        });
    }

    fn avanzar(&mut self) {
        let (Some((ruta, a)), Some(m)) = (&self.animacion, &mut self.mostrada) else { return };
        // El aviso pudo ser de una animación anterior, que ya no está.
        if m.ruta == *ruta
            && a.tomar(&mut self.cuadro).is_some()
            && let Some(i) = self.cuadro.as_ref().and_then(|c| girado(c, m.giro))
        {
            m.completa = Completa::Lista(i);
            self.pintar();
        }
    }

    /// Nada si la imagen no se mueve.
    pub fn repite(&self) -> Option<bool> {
        self.animacion.as_ref()?.1.repite()
    }

    pub fn alternar_repeticion(&mut self) {
        let Some((_, a)) = &self.animacion else { return };
        preferencias::guardar_repetir(a.alternar_repeticion());
        let t = textos();
        let texto = if a.repite() == Some(true) { t.repite_si } else { t.repite_no };
        self.avisar(texto);
    }

    // --- Acciones ------------------------------------------------------------------------------

    /// `repetida`: la tecla sigue apretada. En ese caso no se saltea ninguna foto.
    pub fn mover(&mut self, pasos: isize, repetida: bool) {
        if repetida && self.esperando.is_some() {
            return;
        }
        if !self.carpeta_leida {
            self.movimiento_pendiente = pasos;
            return;
        }
        self.hacia = pasos.signum();
        let movio = self.galeria.as_mut().is_some_and(|g| g.mover(pasos));
        self.tras_mover(movio);
    }

    pub fn ir_al_extremo(&mut self, final_: bool) {
        self.hacia = if final_ { -1 } else { 1 };
        let movio = self.galeria.as_mut().is_some_and(|g| g.ir_al_extremo(final_));
        self.tras_mover(movio);
    }

    fn tras_mover(&mut self, movio: bool) {
        let Some(g) = &self.galeria else { return };
        let (n, total) = g.posicion();
        self.rotular(format!("{}  ·  {n} / {total}", nombre(g.actual())));
        if movio {
            self.giro = 0;
            self.pedir();
        }
        self.pintar();
    }

    /// Un cuarto de vuelta en el sentido de las agujas del reloj. Solo para verla: el archivo no cambia.
    pub fn girar(&mut self) {
        let Some(g) = &self.galeria else { return };
        if self.error.is_some() {
            return;
        }
        self.giro = (self.giro + 1) % 4;
        if let Some(m) = self.mostrada.as_mut().filter(|m| m.ruta == g.actual()) {
            // Se gira ya mismo lo que está a la vista; la versión a la medida justa llega enseguida.
            let o = Orientacion::NORMAL.girar((self.giro + 4 - m.giro) % 4);
            let foto = Arc::new(Foto {
                mapa: o.copiar(&m.foto.mapa, nucleos()),
                original: o.dimensiones(m.foto.original.0, m.foto.original.1),
                ..*m.foto
            });
            if let Some(imagen) = imagen::crear(foto.clone(), |f| &f.mapa) {
                (m.foto, m.imagen, m.giro) = (foto, imagen, self.giro);
                let cuadro = self.cuadro.as_ref().filter(|_| m.foto.animada);
                m.completa =
                    cuadro.and_then(|c| girado(c, m.giro)).map_or(Completa::No, Completa::Lista);
                self.vista = Vista::nueva(self.tamano, m.foto.original);
            }
        }
        self.pedir();
        self.pintar();
    }

    pub fn zoom(&mut self, pasos: f64, punto: Option<(f64, f64)>) {
        self.escalar(self.vista.escala() * PASO_ZOOM.powf(pasos), punto);
    }

    pub fn escala_real(&mut self, punto: Option<(f64, f64)>) {
        self.escalar(1.0, punto);
    }

    pub fn alternar_escala(&mut self, punto: (f64, f64)) {
        if self.vista.esta_ajustada() { self.escala_real(Some(punto)) } else { self.ajustar() }
    }

    pub fn ajustar(&mut self) {
        self.escalar(0.0, None);
    }

    fn escalar(&mut self, escala: f64, punto: Option<(f64, f64)>) {
        if self.mostrada.is_none() {
            return;
        }
        let centro = (self.tamano.0 as f64 / 2.0, self.tamano.1 as f64 / 2.0);
        self.vista.escalar_en(punto.unwrap_or(centro), escala);
        self.completar();
        self.rotular(porcentaje(self.vista.escala()));
        self.pintar();
    }

    pub fn cae_en_la_foto(&self, punto: (f64, f64)) -> bool {
        self.mostrada.is_some() && self.vista.cae_en_la_foto(punto)
    }

    /// `true` si hay algo que arrastrar.
    pub fn arrastrable(&self) -> bool {
        self.mostrada.is_some() && !self.vista.esta_ajustada()
    }

    pub fn arrastrar(&mut self, dx: f64, dy: f64) {
        self.vista.arrastrar(dx, dy);
        self.pintar();
    }

    /// Copia la imagen que se ve, entera aunque esté ampliada. De una animación, el cuadro del momento.
    pub fn copiar(&mut self) {
        let Some(m) = &self.mostrada else { return };
        let (ruta, giro) = (m.ruta.clone(), m.giro);
        let cuadro = self.cuadro.clone().filter(|_| m.foto.animada);
        let (entregar, copia) = mpsc::channel();
        std::thread::spawn(move || {
            let copia = match cuadro {
                Some(c) => Some(Copia::de_mapa(c, giro)),
                None => Copia::del_archivo(&ruta, giro).ok(),
            };
            _ = entregar.send(copia.and_then(|c| c.png()));
            enviar(Mensaje::Copia);
        });
        // Si había otra en camino, ya no llega a ningún lado.
        self.copia = Some(copia);
        self.rotular_por(textos().copiando.into(), ESPERA_COPIA);
        self.pintar();
    }

    fn recibir_copia(&mut self) {
        let png = match self.copia.as_ref().map(mpsc::Receiver::try_recv) {
            Some(Ok(png)) => png,
            Some(Err(mpsc::TryRecvError::Disconnected)) => None,
            // El aviso es de una anterior.
            Some(Err(mpsc::TryRecvError::Empty)) | None => return,
        };
        self.copia = None;
        let t = textos();
        let puesta = png.is_some_and(|p| al_portapapeles(&p));
        self.avisar(if puesta { t.copiada } else { t.sin_copiar });
    }

    /// Zas se está cerrando: lo que se pidió copiar tiene que llegar igual.
    pub fn terminar_de_copiar(&mut self) {
        if let Some(copia) = self.copia.take()
            && let Ok(Some(png)) = copia.recv_timeout(ESPERA_COPIA)
        {
            al_portapapeles(&png);
        }
    }

    fn rotular(&mut self, texto: String) {
        self.rotular_por(texto, DURACION_ROTULO);
    }

    fn rotular_por(&mut self, texto: String, cuanto: Duration) {
        self.rotulo = Some((texto, Instant::now() + cuanto));
        despertar_en(cuanto);
    }

    pub fn avisar(&mut self, texto: &str) {
        self.rotular(texto.into());
        self.pintar();
    }

    /// Ajusta todo al tamaño actual de la ventana. Con `recargar`, pide la foto a la medida.
    pub fn cambiar_tamano(&mut self, recargar: bool) {
        let (tamano, densidad) = self.ventana.medidas();
        if tamano.0 == 0 || tamano.1 == 0 {
            return;
        }
        if (tamano, densidad) != (self.tamano, self.densidad) {
            (self.tamano, self.densidad) = (tamano, densidad);
            self.capas.cambiar_densidad(densidad);
            self.vista.cambiar_ventana(tamano);
            self.pintar();
        }
        if recargar {
            self.pedir();
        }
    }

    /// Pasó el tiempo de algo: de avisar que la foto tarda, o de sacar un texto.
    fn vencio(&mut self) {
        if self.rotulo.as_ref().is_some_and(|r| Instant::now() >= r.1) {
            self.rotulo = None;
        }
        if !self.visible && self.esperando.is_some_and(|t| t.elapsed() >= PACIENCIA) {
            // Con esto ya se puede pasar a otra, si esta tarda demasiado.
            self.mostrar_ventana();
            self.leer_carpeta();
        }
        self.pintar();
    }

    // --- Pintura -------------------------------------------------------------------------------

    /// Muestra lo que haya, y la ventana si todavía no se veía.
    pub fn presentar(&mut self) {
        let estreno = !self.preparado && (self.mostrada.is_some() || self.en_bienvenida());
        if estreno {
            self.marcar("foto");
        }
        if self.visible {
            self.pintar();
        } else {
            self.mostrar_ventana();
        }
        if !estreno && self.error.is_none() {
            return;
        }
        if estreno {
            CATransaction::flush();
            self.marcar("entregada");
            self.tiempos.guardar();
        }
        if !std::mem::replace(&mut self.preparado, true) {
            if !self.carpeta_leida {
                self.leer_carpeta();
            }
            self.cargador.adelantar_vecinas();
        }
    }

    fn mostrar_ventana(&mut self) {
        self.visible = true;
        self.pintar();
        self.ventana.makeKeyAndOrderFront(None);
    }

    fn pintar(&mut self) {
        if !self.visible {
            return;
        }
        if let Some((_, a)) = &self.animacion {
            let (_, _, w, h) = self.vista.rectangulo();
            a.mirar(w.max(h));
        }
        let mut cargando = self.esperando;
        let mut cuadro = None;
        if let Some(m) = &self.mostrada {
            let (w, h) = (m.foto.mapa.ancho, m.foto.mapa.alto);
            let original = m.foto.original;
            let a_medida = (w, h) == encajar(original.0, original.1, self.tamano.0, self.tamano.1);
            if let Completa::Pedida(desde, _) = m.completa {
                cargando = cargando.or(Some(desde));
            }
            let completa = match &m.completa {
                Completa::Lista(i) => Some(i),
                _ => None,
            };
            cuadro = Some(if self.vista.esta_ajustada() && a_medida {
                // Píxel por píxel.
                let (x, y) = ((self.tamano.0 - w) / 2, (self.tamano.1 - h) / 2);
                Cuadro {
                    imagen: completa.filter(|_| m.foto.animada).unwrap_or(&m.imagen),
                    lugar: (x as f64, y as f64, w as f64, h as f64),
                }
            } else {
                let mut lugar = self.vista.rectangulo();
                if self.vista.escala() == 1.0 {
                    (lugar.0, lugar.1) = (lugar.0.round(), lugar.1.round());
                }
                Cuadro { imagen: completa.unwrap_or(&m.imagen), lugar }
            });
        }
        let t = textos();
        let escrito = if self.en_bienvenida() {
            Some((t.invitacion, Altura::Logo))
        } else if let Some(e) = &self.error {
            Some((&**e, Altura::Centro))
        } else if let Some((r, _)) = &self.rotulo {
            Some((&**r, Altura::Abajo))
        } else {
            cargando.filter(|t| t.elapsed() >= PACIENCIA).map(|_| (t.abriendo, Altura::Abajo))
        };
        self.capas.pintar((self.tamano, self.densidad), cuadro, escrito);
    }
}

/// Queda en manos de macOS, que se la da a cada programa en el formato que pida, aunque Zas ya esté cerrado.
fn al_portapapeles(png: &[u8]) -> bool {
    let p = NSPasteboard::generalPasteboard();
    p.clearContents();
    p.setData_forType(Some(&NSData::with_bytes(png)), unsafe { NSPasteboardTypePNG })
}

fn girado(m: &Mapa, giro: u8) -> Option<Imagen> {
    let mapa = Orientacion::NORMAL.girar(giro).copiar(m, nucleos());
    imagen::crear(Arc::new(mapa), |m| m)
}
