//! Estado del visor: qué foto se ve, cómo, y qué falta cargar.

use crate::gpu::{Dispositivos, Escena, Gpu, Textura};
use crate::tiempos::{anotar, marcar};
use crate::ventana::{self, Buzon};
use crate::{apertura, dinamico, gdi};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT};
use zas_nucleo::marca::{Pose, TINTA, pose};
use zas_nucleo::{Cargador, Foto, Galeria, Vista, abrir_completa, encajar};

/// A partir de cuándo se avisa que algo tarda. Antes sería solo ruido.
pub const PACIENCIA: Duration = Duration::from_millis(150);
/// Con el efecto encendido hay algo por ver al final: conviene aguantar un poco más.
const PACIENCIA_CON_EFECTO: Duration = Duration::from_millis(400);
const DURACION_ROTULO: Duration = Duration::from_millis(1400);
const PASO_ZOOM: f64 = 1.25;

#[derive(Default)]
pub struct Opciones {
    pub foto: Option<PathBuf>,
    pub esperar_gpu: bool,
    pub tiempos: Option<PathBuf>,
    /// Duración del efecto de apertura y punto de la pantalla del que sale la foto.
    pub efecto: Option<(Duration, POINT)>,
}

/// Lo que los otros hilos le cuentan a la ventana.
pub enum Mensaje {
    FotoLista,
    Carpeta(Galeria),
    Gpu(windows::core::Result<Dispositivos>),
    Completa(PathBuf, Result<Foto, String>),
}

struct Mostrada {
    ruta: PathBuf,
    foto: Arc<Foto>,
    textura: Option<Textura>,
    completa: Completa,
}

/// La versión a escala real solo se carga cuando se hace zoom.
enum Completa {
    No,
    Pedida(Instant),
    Lista(Textura),
    Fallida,
}

pub struct App {
    hwnd: HWND,
    buzon: Buzon,
    opciones: Opciones,
    cargador: Cargador,
    galeria: Option<Galeria>,
    /// Movimiento pedido antes de terminar de leer la carpeta.
    movimiento_pendiente: isize,
    carpeta_leida: bool,
    /// Sentido en el que se viene avanzando: 1 o -1.
    hacia: isize,
    mostrada: Option<Mostrada>,
    error: Option<String>,
    esperando: Option<Instant>,
    vista: Vista,
    tamano: (usize, usize),
    gpu: Option<Gpu>,
    gpu_pedida: bool,
    fallos_gpu: u32,
    rotulo: Option<(String, Instant)>,
    bienvenida: Option<Instant>,
    visible: bool,
}

impl App {
    pub fn nueva(hwnd: HWND, buzon: Buzon, cargador: Cargador, opciones: Opciones) -> Self {
        let tamano = ventana::tamano(hwnd);
        Self {
            hwnd,
            buzon,
            opciones,
            cargador,
            galeria: None,
            movimiento_pendiente: 0,
            carpeta_leida: false,
            hacia: 1,
            mostrada: None,
            error: None,
            esperando: None,
            vista: Vista::nueva(tamano, (1, 1)),
            tamano,
            gpu: None,
            gpu_pedida: false,
            fallos_gpu: 0,
            rotulo: None,
            bienvenida: None,
            visible: false,
        }
    }

    pub fn empezar(&mut self) {
        if let Some(foto) = self.opciones.foto.clone() {
            if self.opciones.esperar_gpu {
                self.pedir_gpu();
            }
            self.abrir(foto);
        } else {
            self.mostrar_ventana();
            self.preparar_lo_demas();
        }
    }

    pub fn abrir(&mut self, ruta: PathBuf) {
        self.bienvenida = None;
        self.movimiento_pendiente = 0;
        self.carpeta_leida = false;
        self.hacia = 1;
        self.galeria = Some(Galeria::de_una(ruta));
        self.pedir();
        // Con la ventana ya abierta no hay primer cuadro que cuidar.
        if self.visible {
            self.leer_carpeta();
        }
    }

    pub fn en_bienvenida(&self) -> bool {
        self.galeria.is_none()
    }

    // --- Carga ---------------------------------------------------------------------------------

    fn pedir(&mut self) {
        let Some(g) = &self.galeria else { return };
        self.cargador.pedir(g.cercanas(self.hacia), self.tamano);
        self.esperando = Some(Instant::now());
        self.error = None;
        self.revisar();
        if self.esperando.is_some() {
            let con_efecto = !self.visible && self.opciones.efecto.is_some();
            let paciencia = if con_efecto { PACIENCIA_CON_EFECTO } else { PACIENCIA };
            ventana::temporizar(self.hwnd, ventana::T_ESPERA, paciencia);
        }
    }

    /// Muestra la foto actual si ya terminó de cargar.
    fn revisar(&mut self) {
        let Some(g) = &self.galeria else { return };
        let ruta = g.actual();
        let Some(resultado) = self.cargador.obtener(ruta) else { return };
        match resultado {
            Ok(foto) => {
                let misma = self.mostrada.as_ref().is_some_and(|m| m.ruta == ruta);
                if misma && self.mostrada.as_ref().is_some_and(|m| Arc::ptr_eq(&m.foto, &foto)) {
                    self.esperando = None;
                    return;
                }
                let ruta = ruta.to_path_buf();
                if !misma {
                    self.vista = Vista::nueva(self.tamano, foto.original);
                    ventana::titular(self.hwnd, &ruta);
                }
                // Si solo cambió el tamaño de la ventana, la versión completa sigue sirviendo.
                let completa = match self.mostrada.take() {
                    Some(m) if misma => m.completa,
                    _ => Completa::No,
                };
                self.mostrada = Some(Mostrada { ruta, foto, textura: None, completa });
                self.error = None;
            }
            Err(e) => {
                self.error = Some(format!("No se pudo abrir {}: {e}", nombre(ruta)));
                self.mostrada = None;
                ventana::titular(self.hwnd, ruta);
            }
        }
        self.esperando = None;
        self.presentar();
    }

    pub fn recibir(&mut self, m: Mensaje) {
        match m {
            Mensaje::FotoLista => self.revisar(),
            Mensaje::Carpeta(g) => {
                // Pudo abrirse otra foto mientras se leía la carpeta.
                if self.galeria.as_ref().is_some_and(|a| a.actual() == g.actual()) {
                    self.galeria = Some(g);
                    self.carpeta_leida = true;
                    let pasos = std::mem::take(&mut self.movimiento_pendiente);
                    if pasos != 0 {
                        self.mover(pasos, false);
                    } else if let Some(g) = &self.galeria {
                        self.cargador.pedir(g.cercanas(self.hacia), self.tamano);
                    }
                }
            }
            Mensaje::Gpu(r) => {
                self.gpu_pedida = false;
                match r.and_then(|d| Gpu::nueva(d, self.hwnd, self.tamano)) {
                    Ok(g) => {
                        self.gpu = Some(g);
                        marcar("gpu");
                        if self.en_bienvenida() {
                            self.bienvenida = Some(Instant::now());
                        }
                    }
                    Err(e) => {
                        ventana::registrar(&format!("sin GPU: {e}"));
                        self.opciones.esperar_gpu = false;
                    }
                }
                self.presentar();
            }
            Mensaje::Completa(ruta, r) => {
                let (Some(m), Some(gpu)) = (&mut self.mostrada, &self.gpu) else { return };
                if m.ruta == ruta {
                    let textura = r.ok().and_then(|f| gpu.subir(&f.mapa).ok());
                    m.completa = textura.map_or(Completa::Fallida, Completa::Lista);
                    self.pintar();
                }
            }
        }
    }

    fn pedir_gpu(&mut self) {
        if self.gpu.is_some() || self.gpu_pedida || self.fallos_gpu >= 3 {
            return;
        }
        self.gpu_pedida = true;
        let buzon = self.buzon.clone();
        std::thread::spawn(move || buzon.enviar(Mensaje::Gpu(Dispositivos::crear())));
    }

    fn leer_carpeta(&self) {
        let Some(g) = &self.galeria else { return };
        let (ruta, buzon) = (g.actual().to_path_buf(), self.buzon.clone());
        std::thread::spawn(move || buzon.enviar(Mensaje::Carpeta(Galeria::de_carpeta(&ruta))));
    }

    fn pedir_completa(&mut self) {
        let (Some(m), Some(gpu)) = (&mut self.mostrada, &self.gpu) else { return };
        let entera = (m.foto.mapa.ancho, m.foto.mapa.alto) == m.foto.original;
        if entera || !matches!(m.completa, Completa::No) {
            return;
        }
        m.completa = Completa::Pedida(Instant::now());
        let (ruta, buzon, max) = (m.ruta.clone(), self.buzon.clone(), gpu.max_lado());
        std::thread::spawn(move || {
            let r = abrir_completa(&ruta, max, TINTA);
            buzon.enviar(Mensaje::Completa(ruta, r));
        });
        ventana::temporizar(self.hwnd, ventana::T_ESPERA, PACIENCIA);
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
            self.pedir();
        }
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
        if !self.vista.esta_ajustada() {
            self.pedir_completa();
        }
        self.rotular(format!("{:.0} %", self.vista.escala() * 100.0));
        self.pintar();
    }

    /// `true` si hay algo que arrastrar.
    pub fn arrastrable(&self) -> bool {
        self.mostrada.is_some() && !self.vista.esta_ajustada()
    }

    pub fn arrastrar(&mut self, dx: i32, dy: i32) {
        self.vista.arrastrar(dx as f64, dy as f64);
        ventana::repintar(self.gpu.as_ref().map_or(self.hwnd, Gpu::lienzo));
    }

    fn rotular(&mut self, texto: String) {
        self.rotulo = Some((texto, Instant::now()));
        ventana::temporizar(self.hwnd, ventana::T_ROTULO, DURACION_ROTULO);
    }

    /// Ajusta todo al tamaño actual de la ventana. Con `recargar`, pide la foto a la medida.
    pub fn cambiar_tamano(&mut self, recargar: bool) {
        let nuevo = ventana::tamano(self.hwnd);
        if nuevo.0 == 0 || nuevo.1 == 0 {
            return; // minimizada
        }
        if nuevo != self.tamano {
            self.tamano = nuevo;
            self.vista.cambiar_ventana(nuevo);
            if self.gpu.as_mut().is_some_and(|g| g.redimensionar(nuevo).is_err()) {
                self.perder_gpu();
            }
            self.pintar();
        }
        if recargar && self.galeria.is_some() {
            self.pedir();
        }
    }

    pub fn vencio(&mut self, temporizador: usize) {
        match temporizador {
            ventana::T_ESPERA if !self.visible && self.esperando.is_some() => {
                self.mostrar_ventana();
                self.preparar_lo_demas();
            }
            ventana::T_ROTULO => self.rotulo = None,
            _ => {}
        }
        self.pintar();
    }

    // --- Pintura -------------------------------------------------------------------------------

    fn presentar(&mut self) {
        if self.visible {
            return self.pintar();
        }
        if self.opciones.esperar_gpu && self.gpu.is_none() {
            return;
        }
        if self.mostrada.is_none() && self.error.is_none() {
            return;
        }
        marcar("foto");
        // Se suelta al final, cuando la ventana ya está pintada debajo.
        let _apertura = self.volar();
        self.mostrar_ventana();
        marcar("pintado");
        if let Some(archivo) = &self.opciones.tiempos {
            ventana::esperar_composicion();
            marcar("compuesto");
            let pintor = if self.gpu.is_some() { "d3d11" } else { "gdi" };
            _ = anotar(archivo, pintor, self.mostrada.as_ref().map(|m| m.foto.etapas));
            return ventana::terminar();
        }
        self.preparar_lo_demas();
    }

    fn volar(&mut self) -> Option<apertura::Apertura> {
        let (dura, desde) = self.opciones.efecto?;
        self.pedir_gpu(); // aprovecha el vuelo para prepararse
        let mapa = &self.mostrada.as_ref()?.foto.mapa;
        let (marco, densidad) = (ventana::marco(self.hwnd), ventana::densidad(self.hwnd));
        apertura::volar(marco, desde, mapa, densidad, dura)
            .inspect_err(|e| ventana::registrar(&format!("sin efecto de apertura: {e}")))
            .ok()
    }

    pub fn alternar_efecto(&mut self) {
        let si = !dinamico::leer_efecto();
        self.rotular(match (dinamico::guardar_efecto(si), si) {
            (true, true) => "Efecto de apertura: activado".into(),
            (true, false) => "Efecto de apertura: desactivado".into(),
            (false, _) => "No se pudo guardar la preferencia".into(),
        });
        self.pintar();
    }

    fn mostrar_ventana(&mut self) {
        self.visible = true;
        ventana::mostrar(self.hwnd);
        self.pintar();
    }

    /// Todo lo que puede esperar a que la primera foto esté en pantalla.
    fn preparar_lo_demas(&mut self) {
        self.pedir_gpu();
        self.leer_carpeta();
        self.cargador.adelantar_vecinas();
        dinamico::aceptar_arrastre(self.hwnd);
    }

    pub fn pintar(&mut self) {
        if !self.visible {
            return;
        }
        let Some(gpu) = &mut self.gpu else {
            let mapa = self.mostrada.as_ref().map(|m| &m.foto.mapa);
            // Tras achicar la ventana, el mapa viejo no entra: espera al nuevo.
            let mapa = mapa.filter(|m| m.ancho <= self.tamano.0 && m.alto <= self.tamano.1);
            return gdi::pintar(self.hwnd, self.tamano, mapa);
        };

        let completa = match &self.mostrada {
            Some(Mostrada { completa: Completa::Pedida(desde), .. }) => Some(*desde),
            _ => None,
        };
        let mut foto = None;
        if let Some(m) = &mut self.mostrada {
            if m.textura.is_none() {
                m.textura = gpu.subir(&m.foto.mapa).ok();
            }
            let mapa = &m.foto.mapa;
            let (w, h) = (mapa.ancho, mapa.alto);
            let a_medida = (w, h)
                == encajar(m.foto.original.0, m.foto.original.1, self.tamano.0, self.tamano.1);
            foto = if self.vista.esta_ajustada() && a_medida {
                // Píxel por píxel, en el mismo lugar donde la dejó GDI.
                let x = (self.tamano.0 - w) / 2;
                let y = (self.tamano.1 - h) / 2;
                m.textura.as_ref().map(|t| (t, (x as f64, y as f64, w as f64, h as f64)))
            } else {
                let textura = match &m.completa {
                    Completa::Lista(t) => Some(t),
                    _ => m.textura.as_ref(),
                };
                let mut r = self.vista.rectangulo();
                if self.vista.escala() == 1.0 {
                    (r.0, r.1) = (r.0.round(), r.1.round());
                }
                textura.map(|t| (t, r))
            };
        }

        let cargando = self
            .esperando
            .or(completa)
            .map(|t| t.elapsed())
            .filter(|t| *t >= PACIENCIA)
            .map(|t| t.as_secs_f64());

        let en_bienvenida = self.galeria.is_none();
        let animada = self
            .bienvenida
            .filter(|_| en_bienvenida && ventana::con_animaciones())
            .and_then(|t| pose(t.elapsed().as_secs_f64()));
        let escena = Escena {
            foto,
            logo: en_bienvenida.then_some(animada.unwrap_or(Pose::QUIETA)),
            mensaje: if en_bienvenida {
                Some("Soltá una imagen acá, o hacé clic para elegirla")
            } else {
                self.error.as_deref()
            },
            rotulo: self.rotulo.as_ref().filter(|r| r.1.elapsed() < DURACION_ROTULO).map(|r| &*r.0),
            cargando,
            densidad: ventana::densidad(self.hwnd),
        };
        let sigue = cargando.is_some() || animada.is_some();
        match gpu.dibujar(&escena) {
            Ok(true) if sigue => ventana::repintar(gpu.lienzo()),
            // Tapada, Present no espera al monitor: sin esta pausa giraría en vacío.
            Ok(false) if sigue => {
                ventana::temporizar(self.hwnd, ventana::T_CUADRO, Duration::from_millis(100))
            }
            Ok(_) => {}
            Err(e) => {
                ventana::registrar(&format!("se perdió la GPU: {e}"));
                self.perder_gpu();
            }
        }
    }

    /// El controlador se reinició o cambió la tarjeta: se empieza de nuevo.
    fn perder_gpu(&mut self) {
        self.gpu = None;
        self.fallos_gpu += 1;
        if let Some(m) = &mut self.mostrada {
            m.textura = None;
            m.completa = Completa::No;
        }
        self.pedir_gpu();
    }
}

fn nombre(ruta: &Path) -> String {
    ruta.file_name().unwrap_or(ruta.as_os_str()).to_string_lossy().into_owned()
}
