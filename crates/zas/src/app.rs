//! Estado del visor: qué foto se ve, cómo, y qué falta cargar.

use crate::gpu::{Dispositivos, Escena, Gpu, Textura};
use crate::idioma::{no_se_pudo_abrir, porcentaje, textos};
use crate::portapapeles::Lista;
use crate::preferencias::{self, Aspecto};
use crate::tiempos::{anotar, marcar};
use crate::ventana::{self, Buzon};
use crate::{adelanto, apertura, dinamico, gdi, preparar};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT};
use zas_nucleo::marca::{Pose, pose};
use zas_nucleo::{
    Animacion, Cambio, Cargador, Copia, Foto, Galeria, Mapa, Orientacion, Vista, encajar, nucleos,
};

/// A partir de cuándo se avisa que algo tarda. Antes sería solo ruido.
pub const PACIENCIA: Duration = Duration::from_millis(150);
/// Hasta entonces, la primera foto tiene todo el procesador: en un equipo de dos núcleos, preparar lo
/// demás la demora más de lo que tarda en hacer falta.
const EXCLUSIVA: Duration = Duration::from_millis(850);
/// Con el efecto encendido hay algo por ver al final: conviene aguantar un poco más.
const PACIENCIA_CON_EFECTO: Duration = Duration::from_millis(400);
/// Cuánto puede hacer esperar la GPU a una foto lista, si hace falta para el efecto.
const ESPERA_GPU: Duration = Duration::from_millis(250);
/// Lo mismo para el fondo traslúcido. Es mucho a propósito: mostrarla antes, opaca, haría que el
/// fondo cambie de golpe a la vista. Solo cubre a una GPU que no responde.
const ESPERA_GPU_TRASLUCIDA: Duration = Duration::from_secs(3);
const DURACION_ROTULO: Duration = Duration::from_millis(1400);
const DURACION_AVISO: Duration = Duration::from_secs(5);
/// Lo que se espera, como mucho, a que termine una copia si se cierra la ventana en el medio.
const ESPERA_COPIA: Duration = Duration::from_secs(10);
const PASO_ZOOM: f64 = 1.25;

#[derive(Default)]
pub struct Opciones {
    pub foto: Option<PathBuf>,
    /// Abrir la foto en una ventana y no a pantalla completa.
    pub en_ventana: bool,
    pub tiempos: Option<PathBuf>,
    /// Duración del efecto de apertura y punto de la pantalla del que sale la foto.
    pub efecto: Option<(Duration, POINT)>,
    pub aspecto: Aspecto,
    /// Para las pruebas: hace de cuenta que la tarjeta gráfica tarda esto de más en estar lista.
    pub demora_gpu: Duration,
}

impl Opciones {
    /// La primera foto no se puede mostrar solo con GDI.
    pub fn necesita_compositor(&self) -> bool {
        self.aspecto.transparencia > 0 || self.efecto.is_some()
    }
}

/// Prepara una gráfica en otro hilo; llega como `Mensaje::Gpu`.
pub fn encargar_gpu(buzon: &Buzon, provisional: bool, demora: Duration) {
    let buzon = buzon.clone();
    std::thread::spawn(move || {
        if !provisional {
            std::thread::sleep(demora);
        }
        buzon.enviar(Mensaje::Gpu(Dispositivos::crear(provisional)));
    });
}

/// Lo que los otros hilos le cuentan a la ventana.
pub enum Mensaje {
    FotoLista,
    Carpeta(Galeria),
    Gpu(windows::core::Result<Dispositivos>),
    /// El número es el del pedido.
    Completa(u64, Result<Foto, zas_nucleo::Error>),
    /// La animación tiene un cuadro para mostrar.
    Cuadro,
    /// Terminó de prepararse lo que se pidió copiar.
    Copia,
}

struct Mostrada {
    ruta: PathBuf,
    /// Cuartos de vuelta que tiene `foto`.
    giro: u8,
    foto: Arc<Foto>,
    textura: Option<Textura>,
    completa: Completa,
}

/// La versión a escala real solo se carga cuando se hace zoom.
enum Completa {
    No,
    /// Desde cuándo, y con qué número: la respuesta a un pedido anterior ya no sirve.
    Pedida(Instant, u64),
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
    /// La que se está reproduciendo, y de qué archivo es.
    animacion: Option<(PathBuf, Animacion)>,
    /// El último cuadro que se mostró, sin girar.
    cuadro: Option<Mapa>,
    /// Cuartos de vuelta que se le dieron a la foto actual. Las demás se ven como vienen.
    giro: u8,
    /// El texto y su motivo.
    error: Option<(String, zas_nucleo::Error)>,
    esperando: Option<Instant>,
    /// Por donde llega lo último que se pidió copiar.
    copia: Option<mpsc::Receiver<Option<Lista>>>,
    /// Cuántas veces se pidió una versión a escala real.
    pedidos: u64,
    vista: Vista,
    tamano: (usize, usize),
    gpu: Option<Gpu>,
    gpu_pedida: bool,
    /// Ya se encargó todo lo que podía esperar a la primera foto.
    preparado: bool,
    fallos_gpu: u32,
    /// Ya se esperó bastante a la GPU: la foto se muestra sin ella.
    sin_esperar: bool,
    /// La foto tardó y había que avisar, pero todavía no hay con qué mostrar el fondo traslúcido.
    aviso_pendiente: bool,
    /// La ventana deja ver lo que hay detrás donde no se pinta nada.
    transparente: bool,
    /// Falta borrar lo que GDI haya dejado debajo del compositor.
    por_vaciar: bool,
    /// Texto y momento en que se va.
    rotulo: Option<(String, Instant)>,
    bienvenida: Option<Instant>,
    visible: bool,
    /// Windows ya la muestra, pero todavía no se ve: se está pintando la foto.
    tapada: bool,
}

impl App {
    /// `gpu_pedida`: ya se encargó la provisional.
    pub fn nueva(
        hwnd: HWND,
        buzon: Buzon,
        cargador: Cargador,
        opciones: Opciones,
        gpu_pedida: bool,
    ) -> Self {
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
            animacion: None,
            cuadro: None,
            giro: 0,
            error: None,
            esperando: None,
            copia: None,
            pedidos: 0,
            vista: Vista::nueva(tamano, (1, 1)),
            tamano,
            gpu: None,
            gpu_pedida,
            fallos_gpu: 0,
            sin_esperar: false,
            aviso_pendiente: false,
            transparente: false,
            por_vaciar: true,
            preparado: false,
            rotulo: None,
            bienvenida: None,
            visible: false,
            tapada: false,
        }
    }

    pub fn empezar(&mut self) {
        if let Some(foto) = self.opciones.foto.clone() {
            // Si la foto va por GDI, se pinta a medida que sale. El compositor la necesita entera.
            self.tapada =
                !self.opciones.necesita_compositor() && ventana::mostrar_tapada(self.hwnd);
            marcar("tapada");
            adelanto::empezar(self.tapada.then_some((self.hwnd, self.tamano)));
            self.abrir_ruta(foto);
            adelanto::estrenar();
        } else {
            adelanto::empezar(None);
            self.mostrar_ventana();
            self.preparar_lo_demas();
        }
    }

    /// Pedido explícito desde el diálogo o al soltar un archivo, nunca en el arranque.
    pub fn abrir(&mut self, ruta: PathBuf) {
        if self.galeria.is_some()
            && self.cargador.revalidar(&ruta)
            && let Some(m) = self.mostrada.as_mut().filter(|m| m.ruta == ruta)
        {
            // Se descartan también la textura a escala real y su pedido si seguía en curso.
            m.completa = Completa::No;
            if m.foto.animada {
                self.mostrada = None;
                self.animar();
            }
        }
        self.abrir_ruta(ruta);
    }

    fn abrir_ruta(&mut self, ruta: PathBuf) {
        self.bienvenida = None;
        self.movimiento_pendiente = 0;
        self.carpeta_leida = false;
        self.hacia = 1;
        self.giro = 0;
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

    /// Color y opacidad del fondo. La bienvenida es siempre la de la marca.
    fn fondo(&self) -> ([u8; 3], f32) {
        let a = if self.en_bienvenida() { Aspecto::default() } else { self.opciones.aspecto };
        (a.color, 1.0 - a.transparencia as f32 / 100.0)
    }

    fn necesita_compositor(&self) -> bool {
        self.opciones.aspecto.transparencia > 0 || (!self.visible && self.opciones.efecto.is_some())
    }

    pub fn aspecto(&self) -> Aspecto {
        self.opciones.aspecto
    }

    pub fn cambiar_aspecto(&mut self, nuevo: Aspecto) {
        let antes = std::mem::replace(&mut self.opciones.aspecto, nuevo);
        if !preferencias::guardar_aspecto(&nuevo) {
            self.rotular(textos().sin_guardar.into());
        }
        if self.gpu.as_ref().is_some_and(|g| !g.es_compuesta()) && self.necesita_compositor() {
            // La actual sigue pintando hasta que llegue la que sale por el compositor.
            self.pedir_otra_gpu();
        }
        if antes.color != nuevo.color && self.galeria.is_some() {
            // Las imágenes con partes transparentes se apoyan sobre el color nuevo.
            if let Some(m) = &mut self.mostrada {
                m.completa = Completa::No;
            }
            self.animacion = None;
            self.pedir();
            self.completar();
        }
        self.pintar();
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
            let con_efecto = !self.visible && self.opciones.efecto.is_some();
            let paciencia = if con_efecto { PACIENCIA_CON_EFECTO } else { PACIENCIA };
            ventana::temporizar(self.hwnd, ventana::T_ESPERA, paciencia);
        }
    }

    /// Le dice al cargador qué fotos hacen falta, y cómo.
    fn encargar(&self) {
        let Some(g) = &self.galeria else { return };
        let color = self.opciones.aspecto.color;
        self.cargador.pedir(g.cercanas(self.hacia), self.tamano, color, self.giro);
    }

    /// Muestra la foto actual si ya terminó de cargar.
    fn revisar(&mut self) {
        let Some(g) = &self.galeria else { return };
        let ruta = g.actual();
        let Some(resultado) = self.cargador.obtener(ruta) else { return };
        match resultado {
            Ok(foto) => {
                let misma = self.mostrada.as_ref().is_some_and(|m| {
                    m.ruta == ruta && m.giro == self.giro && m.foto.original == foto.original
                });
                if misma && self.mostrada.as_ref().is_some_and(|m| Arc::ptr_eq(&m.foto, &foto)) {
                    self.esperando = None;
                    // Pudo cancelarse mientras se miraba otra.
                    self.completar();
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
                self.mostrada =
                    Some(Mostrada { ruta, giro: self.giro, foto, textura: None, completa });
                self.error = None;
                if misma {
                    // Si se reabrió ampliada, conservar el encuadre y renovar la escala real.
                    self.completar();
                }
            }
            Err(e) => {
                self.error = Some((no_se_pudo_abrir(ruta, &e), e));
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
                    } else {
                        self.encargar();
                    }
                }
            }
            Mensaje::Gpu(r) => {
                self.gpu_pedida = false;
                let compuesta = self.necesita_compositor();
                let habia = self.gpu.is_some();
                let lista = r.and_then(|d| match &mut self.gpu {
                    Some(g) if g.es_compuesta() => g.relevar(d, self.tamano).map(|_| None),
                    _ => Gpu::nueva(d, self.hwnd, self.tamano, compuesta).map(Some),
                });
                match lista {
                    Ok(nueva) => {
                        let nueva_opaca = nueva.as_ref().is_some_and(|g| !g.es_compuesta());
                        if compuesta && nueva_opaca && self.fondo().1 < 1.0 && self.visible {
                            self.rotular(textos().sin_translucido.into());
                        }
                        let _anterior = nueva.and_then(|g| self.gpu.replace(g));
                        marcar("gpu");
                        if habia {
                            // Se suelta después de pintar con la nueva, para que no se note.
                            self.soltar_texturas();
                            self.completar();
                            self.pintar();
                        }
                        if self.en_bienvenida() {
                            self.bienvenida = Some(Instant::now());
                        }
                    }
                    Err(e) => {
                        ventana::registrar(&format!("sin GPU: {e}"));
                    }
                }
                self.avanzar(); // si se había perdido, la animación quedó esperando
                self.avisar_espera();
                self.presentar();
            }
            Mensaje::Completa(pedido, r) => {
                let (Some(m), Some(gpu)) = (&mut self.mostrada, &self.gpu) else { return };
                if !matches!(m.completa, Completa::Pedida(_, p) if p == pedido) {
                    return;
                }
                m.completa = match r {
                    Err(zas_nucleo::Error::Cancelada) => Completa::No,
                    r => r
                        .ok()
                        .and_then(|f| gpu.subir(&f.mapa).ok())
                        .map_or(Completa::Fallida, Completa::Lista),
                };
                self.completar();
                self.pintar();
            }
            Mensaje::Cuadro => self.avanzar(),
            Mensaje::Copia => self.recibir_copia(),
        }
    }

    /// Arranca o suelta la animación, según la foto que se ve.
    fn animar(&mut self) {
        let ruta = self.mostrada.as_ref().filter(|m| m.foto.animada).map(|m| &m.ruta);
        if self.animacion.as_ref().map(|a| &a.0) == ruta {
            return;
        }
        self.cuadro = None;
        self.animacion = ruta.cloned().map(|ruta| {
            let buzon = self.buzon.clone();
            let avisar = move || buzon.enviar(Mensaje::Cuadro);
            let (fondo, repetir) = (self.opciones.aspecto.color, preferencias::repetir());
            (ruta.clone(), Animacion::nueva(ruta, fondo, repetir, avisar))
        });
    }

    /// Pone el cuadro que toca. Minimizada no lo toma, y así la animación queda en pausa.
    fn avanzar(&mut self) {
        if ventana::tamano(self.hwnd).0 == 0 {
            return;
        }
        let (Some((ruta, a)), Some(m), Some(gpu)) =
            (&self.animacion, &mut self.mostrada, &self.gpu)
        else {
            return;
        };
        // El aviso pudo ser de una animación anterior, que ya no está.
        if m.ruta == *ruta
            && let Some(cambio) = a.tomar(&mut self.cuadro)
            && let Some(cuadro) = &self.cuadro
        {
            let retocada = match (&m.completa, cambio) {
                (Completa::Lista(t), Cambio::Parte { x, y, ancho, alto }) if m.giro == 0 => {
                    gpu.retocar(t, cuadro, (x, y, ancho, alto)).is_ok()
                }
                _ => false,
            };
            if !retocada {
                // Si falla, la textura vieja tampoco sirve: le faltaría esta parte.
                m.completa =
                    subir_girado(gpu, cuadro, m.giro).map_or(Completa::No, Completa::Lista);
            }
            self.pintar();
        }
    }

    fn pedir_gpu(&mut self) {
        if self.gpu.as_ref().is_none_or(Gpu::es_provisional) {
            self.pedir_otra_gpu();
        }
    }

    fn pedir_otra_gpu(&mut self) {
        if self.gpu_pedida || self.fallos_gpu >= 3 {
            return;
        }
        self.gpu_pedida = true;
        encargar_gpu(&self.buzon, false, self.opciones.demora_gpu);
    }

    fn leer_carpeta(&self) {
        let Some(g) = &self.galeria else { return };
        let (ruta, buzon) = (g.actual().to_path_buf(), self.buzon.clone());
        std::thread::spawn(move || buzon.enviar(Mensaje::Carpeta(Galeria::de_carpeta(&ruta))));
    }

    /// Pide la versión a escala real, si se está mirando ampliada y todavía falta.
    fn completar(&mut self) {
        if self.vista.esta_ajustada() {
            return;
        }
        let (Some(m), Some(gpu)) = (&mut self.mostrada, &self.gpu) else { return };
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
        let (pedido, buzon) = (self.pedidos, self.buzon.clone());
        m.completa = Completa::Pedida(Instant::now(), pedido);
        self.cargador.completa(m.ruta.clone(), gpu.max_lado(), move |r| {
            buzon.enviar(Mensaje::Completa(pedido, r))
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
            let vueltas = (self.giro + 4 - m.giro) % 4;
            let o = Orientacion::NORMAL.girar(vueltas);
            m.foto = Arc::new(Foto {
                mapa: o.copiar(&m.foto.mapa, nucleos()),
                original: o.dimensiones(m.foto.original.0, m.foto.original.1),
                ..*m.foto
            });
            m.giro = self.giro;
            m.textura = None;
            let cuadro = self.cuadro.as_ref().filter(|_| m.foto.animada).zip(self.gpu.as_ref());
            m.completa = cuadro
                .and_then(|(c, gpu)| subir_girado(gpu, c, m.giro))
                .map_or(Completa::No, Completa::Lista);
            self.vista = Vista::nueva(self.tamano, m.foto.original);
        }
        self.pedir();
        self.pintar();
    }

    /// Copia la imagen que se ve, entera aunque esté ampliada. De una animación, el cuadro del momento.
    pub fn copiar(&mut self) {
        let Some(m) = &self.mostrada else { return };
        let (ruta, giro) = (m.ruta.clone(), m.giro);
        let cuadro = self.cuadro.clone().filter(|_| m.foto.animada);
        let (entregar, copia) = mpsc::channel();
        let buzon = self.buzon.clone();
        std::thread::spawn(move || {
            let copia = match cuadro {
                Some(c) => Some(Copia::de_mapa(c, giro)),
                None => Copia::del_archivo(&ruta, giro).ok(),
            };
            _ = entregar.send(copia.and_then(|c| Lista::nueva(&c)));
            buzon.enviar(Mensaje::Copia);
        });
        // Si había otra en camino, ya no llega a ningún lado.
        self.copia = Some(copia);
        self.rotular_por(textos().copiando.into(), ESPERA_COPIA);
        self.pintar();
    }

    fn recibir_copia(&mut self) {
        let lista = match self.copia.as_ref().map(mpsc::Receiver::try_recv) {
            Some(Ok(lista)) => lista,
            Some(Err(mpsc::TryRecvError::Disconnected)) => None,
            // El aviso es de una anterior.
            Some(Err(mpsc::TryRecvError::Empty)) | None => return,
        };
        self.copia = None;
        let puesta = lista.is_some_and(|l| l.entregar(self.hwnd));
        let t = textos();
        self.rotular(if puesta { t.copiada } else { t.sin_copiar }.into());
        self.pintar();
    }

    /// La ventana se está cerrando: lo que se pidió copiar tiene que llegar igual.
    pub fn terminar_de_copiar(&mut self) {
        if let Some(copia) = self.copia.take()
            && let Ok(Some(lista)) = copia.recv_timeout(ESPERA_COPIA)
        {
            lista.entregar(self.hwnd);
        }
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

    pub fn arrastrar(&mut self, dx: i32, dy: i32) {
        self.vista.arrastrar(dx as f64, dy as f64);
        match &self.gpu {
            Some(g) => g.repintar(),
            None => ventana::repintar(self.hwnd),
        }
    }

    pub fn rotular(&mut self, texto: String) {
        self.rotular_por(texto, DURACION_ROTULO);
    }

    fn rotular_por(&mut self, texto: String, dura: Duration) {
        self.rotulo = Some((texto, Instant::now() + dura));
        ventana::temporizar(self.hwnd, ventana::T_ROTULO, dura);
    }

    /// Ajusta todo al tamaño actual de la ventana. Con `recargar`, pide la foto a la medida.
    pub fn cambiar_tamano(&mut self, recargar: bool) {
        let nuevo = ventana::tamano(self.hwnd);
        if nuevo.0 == 0 || nuevo.1 == 0 {
            return; // minimizada
        }
        self.avanzar(); // por si una animación quedó en pausa
        if nuevo != self.tamano {
            self.tamano = nuevo;
            self.vista.cambiar_ventana(nuevo);
            self.por_vaciar = true;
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
                self.aviso_pendiente = true;
                self.avisar_espera();
            }
            ventana::T_ESPERA if self.visible => self.preparar_lo_demas(),
            ventana::T_GPU if !self.visible => {
                self.sin_esperar = true;
                self.avisar_espera();
                self.presentar();
            }
            ventana::T_ROTULO => self.rotulo = None,
            _ => {}
        }
        self.pintar();
    }

    /// Muestra la ventana sin la foto, porque está tardando.
    fn avisar_espera(&mut self) {
        if self.visible || !self.aviso_pendiente || self.esperando.is_none() {
            return;
        }
        if self.esperar_gpu_traslucida() {
            return;
        }
        self.mostrar_ventana();
        // Con esto ya se puede pasar a otra, si esta tarda demasiado.
        self.leer_carpeta();
        ventana::temporizar(self.hwnd, ventana::T_ESPERA, EXCLUSIVA - PACIENCIA);
    }

    /// `true` si la ventana todavía no se puede mostrar traslúcida, pero falta poco para eso.
    fn esperar_gpu_traslucida(&self) -> bool {
        let esperar = self.opciones.aspecto.transparencia > 0
            && self.gpu.is_none()
            && self.gpu_pedida
            && !self.sin_esperar;
        if esperar {
            ventana::temporizar(self.hwnd, ventana::T_GPU, ESPERA_GPU_TRASLUCIDA);
        }
        esperar
    }

    // --- Pintura -------------------------------------------------------------------------------

    fn presentar(&mut self) {
        if self.visible {
            self.pintar();
            if self.mostrada.is_some() || self.error.is_some() {
                self.tras_presentar();
            }
            return;
        }
        if self.mostrada.is_none() && self.error.is_none() {
            return;
        }
        if self.esperar_gpu_traslucida() {
            return;
        }
        if self.necesita_compositor() && self.gpu.is_none() && self.gpu_pedida && !self.sin_esperar
        {
            return ventana::temporizar(self.hwnd, ventana::T_GPU, ESPERA_GPU);
        }
        marcar("foto");
        if let Some(dura) = self.despegar() {
            // El compositor ya tiene su propia foto. Mientras la anima hay tiempo
            // para preparar el cuadro definitivo, que queda oculto hasta el relevo.
            self.visible = true;
            self.transparente = true;
            ventana::transparentar(self.hwnd, true);
            gdi::vaciar(self.hwnd, self.tamano);
            // Si el vuelo empieza con la ventana oculta se puede perder la miniatura.
            // Activarla después de Commit permite solapar el foco con la composición.
            ventana::mostrar_para_efecto(self.hwnd);
            marcar("inicio_efecto");
            let fallo = self.gpu.as_ref().is_some_and(|g| g.iniciar_vuelo().is_err());
            ventana::activar(self.hwnd);
            let fondo = self.fondo();
            if fallo || self.gpu.as_ref().is_some_and(|g| g.esperar_vuelo().is_err()) {
                self.perder_gpu();
            }
            let comienzo = Instant::now();
            self.pintar();
            let falta = dura.saturating_sub(comienzo.elapsed());
            if self.gpu.as_mut().is_some_and(|g| g.terminar_vuelo(falta, fondo).is_err()) {
                self.perder_gpu();
            }
            if self.gpu.is_none() {
                // Se perdió durante el dibujo o el relevo. Cubrir la espera con GDI.
                self.pintar();
            }
            marcar("vuelo_compositor");
        } else {
            // Se suelta al final, cuando la ventana ya está pintada debajo.
            let _apertura = self.volar_sin_gpu();
            self.mostrar_ventana();
        }
        marcar("pintado");
        self.tras_presentar();
    }

    fn tras_presentar(&mut self) {
        if self.terminar_medicion() {
            return;
        }
        self.preparar_lo_demas();
        // El temporizador puede preparar las vecinas antes de que termine una foto lenta.
        // Esperar al dibujo de la foto, incluso si la ventana ya estaba visible.
        if let Some(ruta) = self.opciones.foto.take()
            && let Some(m) = &self.mostrada
            && m.ruta == ruta
            && let Some(inicio) = crate::tiempos::inicio()
        {
            self.cargador.registrar_adelanto(&ruta, &m.foto, inicio);
        }
    }

    /// Con `--tiempos`, anota y cierra apenas se ve la foto. También si tardó tanto que la ventana
    /// se mostró antes que ella.
    fn terminar_medicion(&mut self) -> bool {
        if self.mostrada.is_none() && self.error.is_none() {
            return false;
        }
        // Una sola vez: hasta que se cierre pueden llegar más avisos.
        let Some(archivo) = self.opciones.tiempos.take() else { return false };
        ventana::esperar_composicion();
        marcar("compuesto");
        let pintor = if self.gpu.is_some() { "compositor" } else { "gdi" };
        _ = anotar(&archivo, pintor, self.mostrada.as_ref().map(|m| m.foto.etapas));
        ventana::terminar();
        true
    }

    fn vuelo(&self, dura: Duration, desde: POINT) -> apertura::Vuelo {
        apertura::Vuelo {
            area: ventana::interior(self.hwnd),
            desde,
            densidad: ventana::densidad(self.hwnd),
            dura,
        }
    }

    /// Deja listo el efecto para que lo haga el compositor, si puede.
    fn despegar(&mut self) -> Option<Duration> {
        let (dura, desde) = self.opciones.efecto?;
        let vuelo = self.vuelo(dura, desde).en_ventana();
        let fondo = self.fondo();
        let mapa = &self.mostrada.as_ref()?.foto.mapa;
        self.gpu.as_mut()?.despegar(&vuelo, mapa, fondo).then_some(dura)
    }

    /// El mismo efecto, cuadro por cuadro con el procesador.
    fn volar_sin_gpu(&self) -> Option<apertura::Apertura> {
        let (dura, desde) = self.opciones.efecto?;
        let mapa = &self.mostrada.as_ref()?.foto.mapa;
        let a = apertura::volar(&self.vuelo(dura, desde), mapa, self.fondo().0)
            .inspect_err(|e| ventana::registrar(&format!("sin efecto de apertura: {e}")))
            .ok()?;
        marcar("vuelo_procesador");
        Some(a)
    }

    /// Rehace lo que está escrito en pantalla.
    pub fn cambiar_idioma(&mut self, guardado: bool) {
        if let (Some((_, e)), Some(g)) = (&self.error, &self.galeria) {
            self.error = Some((no_se_pudo_abrir(g.actual(), e), e.clone()));
        }
        self.rotulo = None;
        if !guardado {
            self.rotular(textos().sin_guardar.into());
        }
        self.pintar();
    }

    /// Nada si la imagen no se mueve.
    pub fn repite(&self) -> Option<bool> {
        self.animacion.as_ref()?.1.repite()
    }

    pub fn alternar_repeticion(&mut self) {
        let Some((_, a)) = &self.animacion else { return };
        let guardado = preferencias::guardar_repetir(a.alternar_repeticion());
        self.rotular(match a.repite() {
            _ if !guardado => textos().sin_guardar.into(),
            Some(true) => textos().repite_si.into(),
            _ => textos().repite_no.into(),
        });
        self.pintar();
    }

    pub fn alternar_efecto(&mut self) {
        let si = !preferencias::efecto();
        self.rotular(match (preferencias::guardar_efecto(si), si) {
            (true, true) => textos().efecto_si.into(),
            (true, false) => textos().efecto_no.into(),
            (false, _) => textos().sin_guardar.into(),
        });
        self.pintar();
    }

    pub fn alternar_preparar(&mut self) {
        let si = !preferencias::preparar();
        let hecho = preparar::poner(si) && preferencias::guardar_preparar(si);
        self.rotular(match (hecho, si) {
            (true, true) => textos().prepara_si.into(),
            (true, false) => textos().prepara_no.into(),
            (false, _) => textos().sin_tarea.into(),
        });
        self.pintar();
    }

    fn mostrar_ventana(&mut self) {
        self.visible = true;
        if std::mem::take(&mut self.tapada) {
            let mapa = self.mostrada.as_ref().map(|m| &m.foto.mapa);
            if adelanto::terminar(mapa, self.tamano)
                && let Some(m) = mapa
            {
                gdi::pintar_barras(self.hwnd, self.tamano, (m.ancho, m.alto), self.fondo().0);
                marcar("barras");
            } else {
                self.pintar();
            }
            return ventana::destapar(self.hwnd);
        }
        // Aparece ya dibujada y transparente: al revés se vería un instante en negro.
        let presentada = self.gpu.as_ref().is_some_and(Gpu::es_compuesta) && self.pintar_cuadro();
        ventana::mostrar(self.hwnd);
        if presentada && ventana::tamano(self.hwnd) == self.tamano {
            // Mostrar puede ensuciar el fondo de GDI, pero el compositor conserva el cuadro.
            // Otro Present del mismo dibujo puede esperar un refresco entero.
            gdi::vaciar(self.hwnd, self.tamano);
        } else {
            self.por_vaciar = true;
            self.pintar();
        }
    }

    /// Todo lo que puede esperar a que la primera foto esté en pantalla.
    fn preparar_lo_demas(&mut self) {
        if std::mem::replace(&mut self.preparado, true) {
            return;
        }
        self.pedir_gpu();
        if !self.carpeta_leida {
            self.leer_carpeta();
        }
        self.cargador.adelantar_vecinas();
        dinamico::aceptar_arrastre(self.hwnd);
        if self.galeria.is_some() && preferencias::estrenar() {
            self.rotular_por(textos().aviso_menu.into(), DURACION_AVISO);
        }
    }

    /// Windows pide repintar. `borrada`: se perdió algo de lo que había.
    pub fn repintar(&mut self, borrada: bool) {
        self.por_vaciar |= borrada;
        self.pintar();
    }

    pub fn pintar(&mut self) {
        self.pintar_cuadro();
    }

    /// Devuelve true si la GPU aceptó el cuadro con la foto y no estaba tapada.
    fn pintar_cuadro(&mut self) -> bool {
        if !self.visible {
            return false;
        }
        let compuesta = self.gpu.as_ref().is_some_and(Gpu::es_compuesta);
        if self.transparente != compuesta {
            self.transparente = compuesta;
            self.por_vaciar = true;
            ventana::transparentar(self.hwnd, compuesta);
        }
        if self.gpu.is_some() {
            self.animar();
        }
        let fondo = self.fondo();
        let Some(gpu) = &mut self.gpu else {
            let mapa = self.mostrada.as_ref().map(|m| &m.foto.mapa);
            // Tras achicar la ventana, el mapa viejo no entra: espera al nuevo.
            let mapa = mapa.filter(|m| m.ancho <= self.tamano.0 && m.alto <= self.tamano.1);
            gdi::pintar(self.hwnd, self.tamano, mapa, fondo.0);
            return false;
        };

        if let Some((_, a)) = &self.animacion {
            let (_, _, w, h) = self.vista.rectangulo();
            a.mirar(w.max(h).min(gpu.max_lado() as f64));
        }
        let completa = match &self.mostrada {
            Some(Mostrada { completa: Completa::Pedida(desde, _), .. }) => Some(*desde),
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
                let textura = match &m.completa {
                    Completa::Lista(t) if m.foto.animada => Some(t),
                    _ => m.textura.as_ref(),
                };
                textura.map(|t| (t, (x as f64, y as f64, w as f64, h as f64)))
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
            fondo,
            foto,
            logo: en_bienvenida.then_some(animada.unwrap_or(Pose::QUIETA)),
            mensaje: if en_bienvenida {
                Some(textos().invitacion)
            } else {
                self.error.as_ref().map(|e| &*e.0)
            },
            rotulo: self.rotulo.as_ref().filter(|r| Instant::now() < r.1).map(|r| &*r.0),
            cargando,
            densidad: ventana::densidad(self.hwnd),
        };
        let sigue = cargando.is_some() || animada.is_some();
        let presentada = match gpu.dibujar(&escena) {
            Ok(presentada) => presentada,
            Err(e) => {
                ventana::registrar(&format!("se perdió la GPU: {e}"));
                self.perder_gpu();
                return false;
            }
        };
        if sigue {
            if presentada {
                gpu.repintar();
            } else {
                // Tapada, Present no espera al monitor: sin esta pausa giraría en vacío.
                ventana::temporizar(self.hwnd, ventana::T_CUADRO, Duration::from_millis(100));
            }
        }
        if compuesta && std::mem::take(&mut self.por_vaciar) {
            gdi::vaciar(self.hwnd, self.tamano);
        }
        presentada && foto.is_some()
    }

    /// El controlador se reinició o cambió la tarjeta: se empieza de nuevo.
    fn perder_gpu(&mut self) {
        self.gpu = None;
        self.fallos_gpu += 1;
        self.soltar_texturas();
        self.pedir_gpu();
    }

    fn soltar_texturas(&mut self) {
        if let Some(m) = &mut self.mostrada {
            m.textura = None;
            m.completa = Completa::No;
        }
    }
}

fn subir_girado(gpu: &Gpu, m: &Mapa, giro: u8) -> Option<Textura> {
    if giro == 0 {
        return gpu.subir(m).ok();
    }
    gpu.subir(&Orientacion::NORMAL.girar(giro).copiar(m, nucleos())).ok()
}

fn nombre(ruta: &Path) -> String {
    ruta.file_name().unwrap_or(ruta.as_os_str()).to_string_lossy().into_owned()
}
