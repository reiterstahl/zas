//! Estado del visor: qué foto se ve, cómo, y qué falta cargar. Vive en un solo hilo; los demás le
//! mandan mensajes.

use crate::elegir::{self, DeColor, Eleccion};
use crate::evento::{Borde, Boton, Detras, Evento, Medidas, Res, Tecla, Ventana};
use crate::idioma::{no_se_pudo_abrir, nombre, porcentaje, textos};
use crate::letras::Letras;
use crate::memoria::Adelanto;
use crate::menu::{self, Accion, Menu, Sigue};
use crate::pintar::{Area, Fondo, Niveles};
use crate::preferencias::Aspecto;
use crate::tiempos::Tiempos;
use crate::{logo, portapapeles, preferencias};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant, SystemTime};
use zas_nucleo::marca::TINTA;
use zas_nucleo::{
    Animacion, Cargador, Copia, Foto, Galeria, Mapa, Orientacion, Vista, encajar, nucleos, reducir,
};

/// A partir de cuándo se avisa que algo tarda. Antes sería solo ruido.
const PACIENCIA: Duration = Duration::from_millis(150);
/// Con el efecto de apertura: apenas se avisa, ya no hay de dónde crecer.
const PACIENCIA_CON_EFECTO: Duration = Duration::from_millis(400);
/// Cuánto dura el efecto, y cada cuánto se dibuja donde la pantalla no marca el ritmo.
const DURACION_EFECTO: Duration = Duration::from_millis(220);
const CUADRO: Duration = Duration::from_millis(8);
/// Alto inicial de la foto, en puntos: más o menos lo que mide una miniatura.
const MINIATURA: f64 = 96.0;
const DURACION_ROTULO: Duration = Duration::from_millis(1400);
/// Lo que se espera, como mucho, a que termine una copia.
const ESPERA_COPIA: Duration = Duration::from_secs(10);
/// Cuánto se espera, al estirar la ventana, para pedir la foto a la medida nueva.
const CALMA: Duration = Duration::from_millis(120);
const DOBLE_CLIC: Duration = Duration::from_millis(400);
const PASO_ZOOM: f64 = 1.25;
const MAX_LADO: usize = 16384;
const LETRA: f64 = 15.0;
/// Cuánto hay que moverse para que deje de ser un clic, y desde dónde se agarra un borde, en puntos.
const TOLERANCIA: f64 = 4.0;
const AGARRE: f64 = 6.0;
/// Cuánto hay que deslizar con dos dedos para pasar de foto, en puntos.
const DESLIZAR: f64 = 60.0;

/// Lo que los otros hilos le cuentan a la ventana.
enum Mensaje {
    FotoLista,
    Carpeta(Galeria),
    /// El número es el del pedido.
    Completa(u64, Result<Niveles, zas_nucleo::Error>),
    /// La animación tiene un cuadro para mostrar.
    Cuadro,
    LetrasListas,
    Eleccion(Eleccion),
    Color(DeColor),
    SinNavegador,
    /// Qué número de copia es, y la imagen si se pudo.
    Copia(u64, Option<portapapeles::Imagen>),
}

/// Manda mensajes y despierta a la ventana.
#[derive(Clone)]
struct Buzon {
    canal: mpsc::Sender<Mensaje>,
    timbre: Arc<OwnedFd>,
}

impl Buzon {
    fn nuevo() -> Res<(Self, mpsc::Receiver<Mensaje>)> {
        let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let (canal, llegan) = mpsc::channel();
        Ok((Self { canal, timbre: Arc::new(unsafe { OwnedFd::from_raw_fd(fd) }) }, llegan))
    }

    fn mandar(&self, m: Mensaje) {
        _ = self.canal.send(m);
        let uno = 1u64.to_ne_bytes();
        unsafe { libc::write(self.timbre.as_raw_fd(), uno.as_ptr().cast(), 8) };
    }

    fn atendido(&self) {
        let mut n = [0u8; 8];
        unsafe { libc::read(self.timbre.as_raw_fd(), n.as_mut_ptr().cast(), 8) };
    }
}

struct Mostrada {
    ruta: PathBuf,
    /// Cuartos de vuelta que tiene `foto`.
    giro: u8,
    foto: Arc<Foto>,
    completa: Completa,
}

/// La versión a escala real solo se carga cuando se hace zoom.
enum Completa {
    No,
    /// Desde cuándo, y con qué número: la respuesta a un pedido anterior ya no sirve.
    Pedida(Instant, u64),
    Lista(Niveles),
    Fallida,
}

/// El efecto opcional: la primera foto crece desde donde está el mouse.
struct Apertura {
    /// Wayland recién dice dónde está el mouse cuando la ventana, vacía, está a la vista.
    a_la_vista: bool,
    /// Cuándo salió y desde dónde.
    sale: Option<(Instant, (f64, f64))>,
    /// Muy achicada, la foto entera titilaría.
    chica: Niveles,
    proximo: Instant,
}

impl Apertura {
    /// De 0 a 1, cada vez más despacio.
    fn avance(&self) -> f64 {
        let t = self.sale.map_or(0.0, |s| s.0.elapsed().div_duration_f64(DURACION_EFECTO));
        1.0 - (1.0 - t.min(1.0)).powi(3)
    }
}

/// Lo que se hace con el botón apretado, siempre en puntos del interior.
#[derive(Clone, Copy, PartialEq)]
enum Arrastre {
    /// La foto ampliada, desde el último punto.
    Foto((f64, f64)),
    /// La ventana entera, desde donde empezó.
    Ventana((f64, f64)),
    /// Clic fuera de la foto a pantalla completa: si se suelta sin moverse, pasa a ventana.
    Salida((f64, f64)),
}

/// Los botones de la barra de título propia, de derecha a izquierda.
#[derive(Clone, Copy, PartialEq, Debug)]
enum DeBarra {
    Cerrar,
    Maximizar,
    Minimizar,
}
const DE_BARRA: [DeBarra; 3] = [DeBarra::Cerrar, DeBarra::Maximizar, DeBarra::Minimizar];

pub struct App {
    ventana: Box<dyn Ventana>,
    medidas: Medidas,
    buzon: Buzon,
    llegan: mpsc::Receiver<Mensaje>,
    tiempos: Tiempos,
    inicio: SystemTime,
    cargador: Cargador,
    /// Escribe la primera foto a medida que sale. Es solo de esa.
    adelanto: Option<Arc<Adelanto>>,
    letras: Letras,
    pidio_letras: bool,

    galeria: Option<Galeria>,
    /// Movimiento pedido antes de terminar de leer la carpeta.
    movimiento_pendiente: isize,
    carpeta_leida: bool,
    /// Sentido en el que se viene avanzando: 1 o -1.
    hacia: isize,
    mostrada: Option<Mostrada>,
    animacion: Option<(PathBuf, Animacion)>,
    /// El último cuadro que se mostró, sin girar.
    cuadro: Option<Arc<Mapa>>,
    /// Hay otro cuadro listo. Se lo toma recién cuando se puede mostrar: con la ventana minimizada o la
    /// pantalla apagada, la animación espera sin gastar nada.
    hay_cuadro: bool,
    /// Cuartos de vuelta que se le dieron a la foto actual. Las demás se ven como vienen.
    giro: u8,
    error: Option<String>,
    esperando: Option<Instant>,
    /// De qué demora ya se ve el aviso.
    aviso_puesto: Option<Instant>,
    /// Cuántas veces se pidió una versión a escala real.
    pedidos: u64,
    vista: Vista,
    aspecto: Aspecto,
    /// La próxima foto que se estrene lo hace con el efecto.
    con_efecto: bool,
    apertura: Option<Apertura>,
    /// Texto y momento en que se va.
    rotulo: Option<(String, Instant)>,
    /// Cuándo pedir la foto a la medida nueva de la ventana.
    recargar: Option<Instant>,
    /// Desde cuándo se ve el logo, si todavía se mueve.
    bienvenida: Option<Instant>,
    menu: Option<Menu>,
    eligiendo: bool,
    /// Cuántas veces se copió, y si la última todavía se está preparando.
    copias: u64,
    copiando: bool,

    mouse: (f64, f64),
    arrastre: Option<Arrastre>,
    ultimo_clic: Option<(Instant, (f64, f64))>,
    /// Cuándo se salió de pantalla completa con un clic.
    salida: Option<Instant>,
    /// Lo que se lleva deslizado con dos dedos, o `None` si ese gesto ya pasó de foto.
    deslizado: Option<(f64, f64)>,

    /// Hay algo nuevo para pintar.
    sucia: bool,
    /// Ya se encargó todo lo que podía esperar a la primera foto.
    preparado: bool,
    cerrar: bool,
}

/// Abre la ventana, con la foto o con la bienvenida, y la atiende hasta que se cierra.
pub fn correr(ventana: Box<dyn Ventana>, foto: Option<PathBuf>, tiempos: Tiempos) -> Res<()> {
    let (buzon, llegan) = Buzon::nuevo()?;
    let con_efecto = foto.is_some() && preferencias::efecto();
    let adelanto = (foto.is_some() && !con_efecto).then(Arc::<Adelanto>::default);
    let avisa = buzon.clone();
    let avisar = move || avisa.mandar(Mensaje::FotoLista);
    let cargador = match adelanto.clone() {
        Some(a) => Cargador::con_adelanto(avisar, move |p| a.parte(p)),
        None => Cargador::nuevo(avisar),
    };
    let medidas = ventana.medidas();
    let mut app = App {
        ventana,
        medidas,
        buzon,
        llegan,
        tiempos,
        inicio: SystemTime::now(),
        cargador,
        adelanto,
        letras: Letras::default(),
        pidio_letras: false,
        galeria: None,
        movimiento_pendiente: 0,
        carpeta_leida: false,
        hacia: 1,
        mostrada: None,
        animacion: None,
        cuadro: None,
        hay_cuadro: false,
        giro: 0,
        error: None,
        esperando: None,
        aviso_puesto: None,
        pedidos: 0,
        vista: Vista::nueva(medidas.interior(), (1, 1)),
        aspecto: preferencias::aspecto(),
        con_efecto,
        apertura: None,
        rotulo: None,
        recargar: None,
        bienvenida: None,
        menu: None,
        eligiendo: false,
        copias: 0,
        copiando: false,
        mouse: (-1.0, -1.0),
        arrastre: None,
        ultimo_clic: None,
        salida: None,
        deslizado: Some((0.0, 0.0)),
        sucia: false,
        preparado: false,
        cerrar: false,
    };
    app.arrancar(foto)?;
    app.atender_todo()?;
    app.dejar_lo_copiado()
}

impl App {
    fn arrancar(&mut self, foto: Option<PathBuf>) -> Res<()> {
        let titulo = foto.as_deref().map_or("Zas".into(), nombre);
        // La foto se empieza a leer antes de crear la ventana.
        match foto {
            Some(f) => {
                self.galeria = Some(Galeria::de_una(f));
                self.pedir();
            }
            None => self.pedir_letras(),
        }
        self.ventana.traslucir(self.se_trasluce())?;
        let color = if self.en_bienvenida() { TINTA } else { self.aspecto.color };
        self.ventana.crear(&titulo, color)?;
        self.tiempos.marcar("ventana");
        if let Some(a) = &self.adelanto {
            let lienzo = self.ventana.lienzo()?.map(|l| l.con(self.medidas.barra, self.fondo()));
            a.empezar(lienzo);
        }
        self.medidas = self.ventana.medidas();
        self.sucia = self.en_bienvenida();
        Ok(())
    }

    fn atender_todo(&mut self) -> Res<()> {
        let mut llegaron = Vec::new();
        while !self.cerrar {
            self.ventana.eventos(&mut llegaron)?;
            let mut hubo = !llegaron.is_empty();
            for e in llegaron.drain(..) {
                self.atender(e)?;
            }
            while let Ok(m) = self.llegan.try_recv() {
                self.recibir(m);
                hubo = true;
            }
            self.vencer();
            if self.hay_cuadro && self.ventana.lista() {
                self.hay_cuadro = false;
                self.avanzar();
            }
            if self.sucia && self.ventana.lista() {
                hubo |= self.pintar()?;
            }
            // Lo que se le pide a la ventana puede traer más eventos: recién sin ninguno se espera.
            if !hubo && !self.cerrar {
                self.esperar();
            }
        }
        self.ventana.recordar();
        Ok(())
    }

    /// Ya sin ventana, entrega lo copiado a quien lo pegue, hasta que se copie otra cosa.
    fn dejar_lo_copiado(mut self) -> Res<()> {
        if self.copias == 0 {
            return Ok(());
        }
        // Puede ser de hace un instante, y que todavía falte la respuesta del escritorio.
        self.ventana.asegurar()?;
        if !self.ventana.ofrece() {
            return Ok(());
        }
        self.ventana.esconder()?;
        let hasta = Instant::now() + ESPERA_COPIA;
        while self.copiando {
            match self.llegan.recv_timeout(hasta.saturating_duration_since(Instant::now())) {
                Ok(m @ Mensaje::Copia(..)) => self.recibir(m),
                Ok(_) => {}
                Err(_) => {
                    self.copiando = false;
                    self.ventana.entregar(None)?;
                }
            }
        }
        // Las fotos y todo lo demás ya no hacen falta.
        let mut ventana = self.solo_la_ventana();
        if ventana.ofrece() {
            portapapeles::quedarse();
        }
        let mut llegaron = Vec::new();
        loop {
            ventana.eventos(&mut llegaron)?;
            llegaron.clear();
            if !ventana.ofrece() {
                return Ok(());
            }
            dormir([ventana.fd()], ventana.plazo());
        }
    }

    fn solo_la_ventana(self) -> Box<dyn Ventana> {
        self.ventana
    }

    /// Hasta que llegue algo, o hasta que haya que hacer algo.
    fn esperar(&self) {
        let mut plazos = vec![self.ventana.plazo(), self.recargar];
        plazos.push(self.rotulo.as_ref().map(|r| r.1));
        plazos.push(self.demora().map(|t| t + self.paciencia()).filter(|t| *t > Instant::now()));
        plazos.push(self.apertura.as_ref().filter(|_| self.ventana.lista()).map(|a| a.proximo));
        if self.bienvenida.is_some() && !self.sucia {
            plazos.push(Some(Instant::now() + CUADRO));
        }
        let plazo = plazos.into_iter().flatten().min();
        if dormir([self.ventana.fd(), self.buzon.timbre.as_raw_fd()], plazo)[1] {
            self.buzon.atendido();
        }
    }

    /// Desde cuándo se espera lo que falta cargar.
    fn demora(&self) -> Option<Instant> {
        let completa = self.mostrada.as_ref().and_then(|m| match m.completa {
            Completa::Pedida(desde, _) => Some(desde),
            _ => None,
        });
        self.esperando.or(completa)
    }

    fn paciencia(&self) -> Duration {
        if self.con_efecto && !self.preparado { PACIENCIA_CON_EFECTO } else { PACIENCIA }
    }

    /// Lo que ya tocaba hacer.
    fn vencer(&mut self) {
        let ahora = Instant::now();
        if self.rotulo.as_ref().is_some_and(|r| ahora >= r.1) {
            self.rotulo = None;
            self.sucia = true;
        }
        if self.recargar.is_some_and(|t| ahora >= t) {
            self.recargar = None;
            self.pedir();
        }
        if self.demora().is_some_and(|t| ahora >= t + self.paciencia()) {
            if self.esperando.is_some() && !self.carpeta_leida && !self.preparado {
                // Con esto ya se puede pasar a otra, si esta tarda demasiado.
                self.preparar();
            }
            self.pedir_letras();
            // Se pinta una sola vez: el aviso no cambia mientras se espera.
            if !self.avisando() {
                self.sucia = true;
            }
        }
        let vuela = self.apertura.as_ref().is_some_and(|a| ahora >= a.proximo);
        if (vuela || self.bienvenida.is_some()) && self.ventana.lista() {
            self.sucia = true;
        }
    }

    /// ¿Ya se ve el aviso de que algo tarda?
    fn avisando(&self) -> bool {
        self.aviso_puesto == self.demora() && self.demora().is_some()
    }

    fn pedir_letras(&mut self) {
        if !std::mem::replace(&mut self.pidio_letras, true) {
            let b = self.buzon.clone();
            std::thread::spawn(move || {
                zas_nucleo::preparar_letras();
                b.mandar(Mensaje::LetrasListas);
            });
        }
    }

    fn en_bienvenida(&self) -> bool {
        self.galeria.is_none()
    }

    fn interior(&self) -> (usize, usize) {
        self.medidas.interior()
    }

    /// Lo que se pide tener detrás de la foto, se pueda o no.
    fn se_trasluce(&self) -> bool {
        // Para el efecto alcanza con que sea un momento.
        let un_momento = self.con_efecto || self.apertura.is_some();
        self.aspecto.transparencia > 0 || (un_momento && self.ventana.cambia_facil())
    }

    fn fondo(&self) -> Fondo {
        if self.en_bienvenida() {
            return Fondo::nuevo(TINTA, 1.0);
        }
        let mut opacidad = 1.0;
        if self.ventana.es_traslucida() {
            let avance = self.apertura.as_ref().map_or(1.0, |a| a.avance());
            opacidad = (1.0 - self.aspecto.transparencia as f64 / 100.0) * avance;
        }
        Fondo::nuevo(self.aspecto.color, opacidad)
    }

    // --- Carga ---------------------------------------------------------------------------------

    pub fn abrir(&mut self, ruta: PathBuf) -> Res<()> {
        self.movimiento_pendiente = 0;
        self.carpeta_leida = false;
        self.hacia = 1;
        self.giro = 0;
        self.bienvenida = None;
        self.ventana.titular(&nombre(&ruta))?;
        // Puede ser otra foto con el mismo nombre. Si no cambió, la que ya está cargada sirve.
        if self.cargador.revalidar(&ruta) && self.mostrada.as_ref().is_some_and(|m| m.ruta == ruta)
        {
            // También dejan de servir el zoom a escala real y la animación anterior.
            self.mostrada = None;
            self.animar();
        }
        self.galeria = Some(Galeria::de_una(ruta));
        self.pedir();
        self.leer_carpeta();
        self.sucia = true;
        Ok(())
    }

    fn pedir(&mut self) {
        if self.galeria.is_none() {
            return;
        }
        self.encargar();
        self.esperando = Some(Instant::now());
        self.error = None;
        self.revisar();
    }

    /// Le dice al cargador qué fotos hacen falta, y cómo.
    fn encargar(&self) {
        if let Some(g) = &self.galeria {
            self.cargador.pedir(
                g.cercanas(self.hacia),
                self.interior(),
                self.aspecto.color,
                self.giro,
            );
        }
    }

    /// Muestra la foto actual si ya terminó de cargar.
    fn revisar(&mut self) {
        let Some(g) = &self.galeria else { return };
        let ruta = g.actual();
        let Some(resultado) = self.cargador.obtener(ruta) else { return };
        // También avisan las vecinas. Si la actual no cambió, no hay que volver a pintarla.
        if self.esperando.is_none() {
            match (&resultado, &self.mostrada) {
                (Ok(foto), Some(m)) if Arc::ptr_eq(foto, &m.foto) => return,
                (Err(_), None) => return,
                _ => {}
            }
        }
        let ruta = ruta.to_path_buf();
        match resultado {
            Ok(foto) => {
                let misma =
                    self.mostrada.as_ref().is_some_and(|m| m.ruta == ruta && m.giro == self.giro);
                if !misma {
                    self.vista = Vista::nueva(self.interior(), foto.original);
                }
                // Si solo cambió el tamaño de la ventana, la versión completa sigue sirviendo.
                let completa = match self.mostrada.take() {
                    Some(m) if misma => m.completa,
                    _ => Completa::No,
                };
                if !self.preparado {
                    self.cargador.registrar_adelanto(&ruta, &foto, self.inicio);
                }
                self.mostrada = Some(Mostrada { ruta, giro: self.giro, foto, completa });
                self.error = None;
            }
            Err(e) => {
                self.error = Some(no_se_pudo_abrir(&ruta, &e));
                self.mostrada = None;
                self.pedir_letras();
            }
        }
        self.esperando = None;
        self.animar();
        // Pudo cancelarse mientras se miraba otra.
        self.completar();
        self.sucia = true;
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
                    r => r.map_or(Completa::Fallida, Completa::Lista),
                };
                self.completar();
                self.sucia = true;
            }
            Mensaje::Cuadro => self.hay_cuadro = true,
            Mensaje::LetrasListas => {
                self.letras.listas = true;
                self.sucia = true;
            }
            Mensaje::Eleccion(e) => {
                self.eligiendo = false;
                match e {
                    Eleccion::Foto(ruta) => _ = self.abrir(ruta),
                    Eleccion::Ninguna => {}
                    Eleccion::SinDialogo => self.rotular(textos().sin_dialogo.into()),
                }
            }
            Mensaje::Color(c) => {
                self.eligiendo = false;
                match c {
                    DeColor::Elegido(color) => self.vestir(Aspecto { color, ..self.aspecto }),
                    DeColor::Ninguno => {}
                    DeColor::SinDialogo => self.rotular(textos().sin_colores.into()),
                }
            }
            Mensaje::SinNavegador => self.rotular(textos().sin_navegador.into()),
            // Si se copió de nuevo, la anterior ya no sirve.
            Mensaje::Copia(cual, png) => {
                if cual == self.copias {
                    self.copiando = false;
                    let hay = png.is_some();
                    let puesta = self.ventana.entregar(png).is_ok() && hay && self.ventana.ofrece();
                    let t = textos();
                    self.rotular(if puesta { t.copiada } else { t.sin_copiar }.into());
                }
            }
        }
    }

    fn leer_carpeta(&self) {
        let Some(g) = &self.galeria else { return };
        let (ruta, b) = (g.actual().to_path_buf(), self.buzon.clone());
        std::thread::spawn(move || b.mandar(Mensaje::Carpeta(Galeria::de_carpeta(&ruta))));
    }

    /// Lo que podía esperar a que se viera la primera foto.
    fn preparar(&mut self) {
        if !std::mem::replace(&mut self.preparado, true) {
            self.leer_carpeta();
            self.cargador.adelantar_vecinas();
            self.pedir_letras();
        }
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
        let (pedido, b) = (self.pedidos, self.buzon.clone());
        m.completa = Completa::Pedida(Instant::now(), pedido);
        self.cargador.completa(m.ruta.clone(), MAX_LADO, move |r| {
            b.mandar(Mensaje::Completa(pedido, r.map(|f| Niveles::nuevos(f.mapa))));
        });
    }

    /// Arranca o suelta la animación, según la foto que se ve.
    fn animar(&mut self) {
        let ruta = self.mostrada.as_ref().filter(|m| m.foto.animada).map(|m| &m.ruta);
        if self.animacion.as_ref().map(|a| &a.0) == ruta {
            return;
        }
        let color = self.aspecto.color;
        self.cuadro = None;
        self.animacion = ruta.cloned().map(|ruta| {
            let b = self.buzon.clone();
            let avisar = move || b.mandar(Mensaje::Cuadro);
            (ruta.clone(), Animacion::nueva(ruta, color, preferencias::repetir(), avisar))
        });
    }

    /// Le dice a la animación con qué tamaño se la ve.
    fn mirar(&self) {
        if let Some((_, a)) = &self.animacion {
            let (_, _, w, h) = self.vista.rectangulo();
            a.mirar(w.max(h));
        }
    }

    fn avanzar(&mut self) {
        let (Some((ruta, a)), Some(m)) = (&self.animacion, &mut self.mostrada) else { return };
        // El aviso pudo ser de una animación anterior, que ya no está.
        if m.ruta != *ruta {
            return;
        }
        // Lo que está a la vista es el mismo mapa: se lo suelta para retocarlo sin copiarlo.
        if self.cuadro.is_some() {
            m.completa = Completa::No;
        }
        let mut visto = self.cuadro.take().map(Arc::unwrap_or_clone);
        a.tomar(&mut visto);
        if let Some(cuadro) = visto {
            let cuadro = Arc::new(cuadro);
            m.completa = Completa::Lista(girado(&cuadro, m.giro, self.vista.rectangulo().2));
            self.cuadro = Some(cuadro);
            self.sucia = true;
        }
    }

    /// Nada si la imagen no se mueve.
    fn repite(&self) -> Option<bool> {
        self.animacion.as_ref()?.1.repite()
    }

    fn alternar_repeticion(&mut self) {
        let Some((_, a)) = &self.animacion else { return };
        preferencias::guardar_repetir(a.alternar_repeticion());
        let t = textos();
        let texto = if a.repite() == Some(true) { t.repite_si } else { t.repite_no };
        self.rotular(texto.into());
    }

    // --- Acciones ------------------------------------------------------------------------------

    /// `repetida`: la tecla sigue apretada. En ese caso no se saltea ninguna foto.
    fn mover(&mut self, pasos: isize, repetida: bool) {
        if self.en_bienvenida() || (repetida && self.esperando.is_some()) {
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

    fn ir_al_extremo(&mut self, final_: bool) {
        self.hacia = if final_ { -1 } else { 1 };
        let movio = self.galeria.as_mut().is_some_and(|g| g.ir_al_extremo(final_));
        self.tras_mover(movio);
    }

    fn tras_mover(&mut self, movio: bool) {
        let Some(g) = &self.galeria else { return };
        let ((n, total), nombre) = (g.posicion(), nombre(g.actual()));
        self.rotular(format!("{nombre}  ·  {n} / {total}"));
        _ = self.ventana.titular(&nombre);
        if movio {
            self.giro = 0;
            self.pedir();
        }
    }

    /// Un cuarto de vuelta en el sentido de las agujas del reloj. Solo para verla: el archivo no cambia.
    fn girar(&mut self) {
        let Some(g) = &self.galeria else { return };
        if self.error.is_some() {
            return;
        }
        self.giro = (self.giro + 1) % 4;
        if let Some(m) = self.mostrada.as_mut().filter(|m| m.ruta == g.actual()) {
            // Se gira ya mismo lo que está a la vista; la versión a la medida justa llega enseguida.
            let o = Orientacion::NORMAL.girar((self.giro + 4 - m.giro) % 4);
            m.foto = Arc::new(Foto {
                mapa: o.copiar(&m.foto.mapa, nucleos()),
                original: o.dimensiones(m.foto.original.0, m.foto.original.1),
                ..*m.foto
            });
            m.giro = self.giro;
            let cuadro = self.cuadro.as_ref().filter(|_| m.foto.animada);
            m.completa = cuadro.map_or(Completa::No, |c| Completa::Lista(girado(c, m.giro, 0.0)));
            self.vista = Vista::nueva(self.medidas.interior(), m.foto.original);
        }
        self.pedir();
        self.sucia = true;
    }

    fn zoom(&mut self, pasos: f64, punto: Option<(f64, f64)>) {
        self.escalar(self.vista.escala() * PASO_ZOOM.powf(pasos), punto);
    }

    fn escalar(&mut self, escala: f64, punto: Option<(f64, f64)>) {
        if self.mostrada.is_none() {
            return;
        }
        let (w, h) = self.interior();
        self.vista.escalar_en(punto.unwrap_or((w as f64 / 2.0, h as f64 / 2.0)), escala);
        self.completar();
        self.rotular(porcentaje(self.vista.escala()));
    }

    /// Copia la imagen que se ve, entera aunque esté ampliada. De una animación, el cuadro del momento.
    fn copiar(&mut self) -> Res<()> {
        let Some(m) = &self.mostrada else { return Ok(()) };
        let (ruta, giro) = (m.ruta.clone(), m.giro);
        let cuadro = self.cuadro.clone().filter(|_| m.foto.animada);
        portapapeles::achicarse();
        self.ventana.ofrecer()?;
        self.copias += 1;
        self.copiando = true;
        let (cual, b) = (self.copias, self.buzon.clone());
        std::thread::spawn(move || {
            let copia = match cuadro {
                Some(c) => Some(Copia::de_mapa(Arc::unwrap_or_clone(c), giro)),
                None => Copia::del_archivo(&ruta, giro).ok(),
            };
            b.mandar(Mensaje::Copia(cual, copia.and_then(|c| c.png()).map(Arc::new)));
        });
        self.rotular_por(textos().copiando.into(), ESPERA_COPIA);
        Ok(())
    }

    fn rotular(&mut self, texto: String) {
        self.rotular_por(texto, DURACION_ROTULO);
    }

    fn rotular_por(&mut self, texto: String, cuanto: Duration) {
        self.pedir_letras();
        self.rotulo = Some((texto, Instant::now() + cuanto));
        self.sucia = true;
    }

    /// Pasa de pantalla completa a ventana y al revés, y lo recuerda para la próxima foto.
    fn alternar(&mut self) -> Res<()> {
        let completa = !self.ventana.es_completa();
        self.ventana.poner_completa(completa)?;
        if !self.en_bienvenida() {
            preferencias::guardar_modo_ventana(!completa);
        }
        Ok(())
    }

    fn elegir(&mut self) {
        if !std::mem::replace(&mut self.eligiendo, true) {
            let (b, de) = (self.buzon.clone(), self.ventana.nombre());
            // El diálogo se abre en la carpeta de la foto que se está viendo.
            let carpeta = self.galeria.as_ref().and_then(|g| g.actual().parent());
            let carpeta = carpeta.map(PathBuf::from);
            std::thread::spawn(move || {
                b.mandar(Mensaje::Eleccion(elegir::elegir(&de, carpeta.as_deref())));
            });
        }
    }

    fn elegir_color(&mut self) {
        if !std::mem::replace(&mut self.eligiendo, true) {
            let (b, de, actual) = (self.buzon.clone(), self.ventana.nombre(), self.aspecto.color);
            std::thread::spawn(move || b.mandar(Mensaje::Color(elegir::color(&de, actual))));
        }
    }

    /// Cambia lo que hay alrededor de la foto, y lo recuerda.
    fn vestir(&mut self, a: Aspecto) {
        let antes = std::mem::replace(&mut self.aspecto, a);
        preferencias::guardar_aspecto(a);
        self.sucia = true;
        if antes.color != a.color {
            // También se ve a través de las fotos con transparencia: hay que volver a cargarlas.
            if let Some(m) = &mut self.mostrada {
                m.completa = Completa::No;
            }
            self.animacion = None;
            self.pedir();
            self.animar();
            self.completar();
        }
    }

    fn traslucir(&mut self, transparencia: u8) -> Res<()> {
        self.vestir(Aspecto { transparencia, ..self.aspecto });
        self.ventana.traslucir(self.se_trasluce())?;
        if transparencia > 0 {
            match self.ventana.detras() {
                Detras::Si => {}
                Detras::EnVentana => self.rotular(textos().solo_en_ventana.into()),
                Detras::Nunca => self.rotular(textos().sin_traslucido.into()),
            }
        }
        Ok(())
    }

    fn alternar_efecto(&mut self) {
        let (si, t) = (!preferencias::efecto(), textos());
        preferencias::guardar_efecto(si);
        self.rotular(if si { t.efecto_si } else { t.efecto_no }.into());
    }

    fn hacer(&mut self, a: Accion) -> Res<()> {
        match a {
            Accion::Alternar => self.alternar()?,
            Accion::Abrir => self.elegir(),
            Accion::Copiar => self.copiar()?,
            Accion::Girar => self.girar(),
            Accion::Repetir => self.alternar_repeticion(),
            Accion::Transparencia(t) => self.traslucir(t)?,
            Accion::Color(color) => self.vestir(Aspecto { color, ..self.aspecto }),
            Accion::OtroColor => self.elegir_color(),
            Accion::Efecto => self.alternar_efecto(),
            Accion::Modo(i) => preferencias::guardar_al_abrir(preferencias::MODOS[i].0),
            Accion::Cerrar => self.cerrar = true,
            Accion::Version => {
                // Zas no se conecta: la página la abre el navegador, y ahí se comparan las versiones.
                let b = self.buzon.clone();
                std::thread::spawn(move || {
                    if !elegir::navegar(textos().pagina_version) {
                        b.mandar(Mensaje::SinNavegador);
                    }
                });
            }
        }
        Ok(())
    }

    // --- Lo que hace la persona ----------------------------------------------------------------

    fn atender(&mut self, e: Evento) -> Res<()> {
        if !matches!(e, Evento::Mover(_) | Evento::Salir | Evento::Pintar | Evento::Soltar(_)) {
            // Quien ya quiere hacer algo no tiene por qué esperar al efecto.
            let salio = |a: &mut Apertura| a.sale.is_some() || e != Evento::Medidas;
            self.sucia |= self.apertura.take_if(salio).is_some();
        }
        match e {
            Evento::Cerrar => self.cerrar = true,
            Evento::Pintar => self.sucia |= self.preparado || self.en_bienvenida(),
            Evento::Medidas => self.cambiar_tamano(),
            Evento::Tecla { tecla, ctrl, repetida } => self.tecla(tecla, ctrl, repetida)?,
            Evento::Mover(p) => self.mover_mouse(p)?,
            Evento::Salir => {
                self.mover_mouse((-1.0, -1.0))?;
            }
            Evento::Apretar(b) => self.apretar(b)?,
            Evento::Soltar(Boton::Izquierdo) => {
                let arrastre = self.arrastre.take();
                if let Some(Arrastre::Salida(_)) = arrastre {
                    self.salida = Some(Instant::now());
                    self.alternar()?;
                } else if arrastre.is_some() && self.en_bienvenida() {
                    self.elegir();
                }
            }
            Evento::Soltar(_) => {}
            Evento::Rueda(pasos) => {
                let p = self.adentro(self.mouse);
                self.zoom(pasos, Some(p));
            }
            Evento::Deslizar(dx, dy) => self.deslizar(dx, dy),
            Evento::FinDeslizar => self.deslizado = Some((0.0, 0.0)),
            Evento::Archivo(ruta) => {
                self.menu = None;
                self.abrir(ruta)?;
            }
        }
        Ok(())
    }

    fn tecla(&mut self, tecla: Tecla, ctrl: bool, repetida: bool) -> Res<()> {
        if let Some(m) = &mut self.menu {
            self.sucia = true;
            let sigue = m.tecla(tecla);
            return self.seguir(sigue);
        }
        match tecla {
            Tecla::Escape => self.cerrar = true,
            Tecla::Letra('q' | 'w') if ctrl => self.cerrar = true,
            Tecla::Letra('o') if ctrl => self.elegir(),
            Tecla::Letra('c') if ctrl && !repetida => self.copiar()?,
            Tecla::Siguiente => self.mover(1, repetida),
            Tecla::Anterior => self.mover(-1, repetida),
            Tecla::Inicio => self.ir_al_extremo(false),
            Tecla::Fin => self.ir_al_extremo(true),
            Tecla::Entrar if self.en_bienvenida() => self.elegir(),
            Tecla::Letra('+' | '=') => self.zoom(1.0, None),
            Tecla::Letra('-') => self.zoom(-1.0, None),
            Tecla::Letra('0') => self.escalar(0.0, None),
            Tecla::Letra('1') => self.escalar(1.0, None),
            Tecla::Letra('r') if !ctrl && !repetida => self.girar(),
            Tecla::Letra('f') if !ctrl && !repetida => self.alternar()?,
            Tecla::Letra('e') if !ctrl && !repetida => self.alternar_efecto(),
            Tecla::F11 if !repetida => self.alternar()?,
            _ => {}
        }
        Ok(())
    }

    /// Lo que pidió el menú.
    fn seguir(&mut self, s: Sigue) -> Res<()> {
        self.sucia = true;
        if s != Sigue::Abierto {
            self.menu = None;
        }
        if let Sigue::Hacer(a) = s { self.hacer(a) } else { Ok(()) }
    }

    /// De un punto de la ventana a uno del lugar de la foto.
    fn adentro(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (x, y - self.medidas.barra as f64)
    }

    /// Qué borde se puede agarrar ahí. Solo cuando la ventana no tiene los del escritorio.
    fn borde(&self, (x, y): (f64, f64)) -> Option<Borde> {
        let m = &self.medidas;
        if m.barra == 0 || self.ventana.esta_maximizada() || x < 0.0 || y < 0.0 {
            return None;
        }
        let a = AGARRE * m.densidad;
        let (izquierda, derecha) = (x < a, x >= m.ancho as f64 - a);
        let (arriba, abajo) = (y < a, y >= m.alto as f64 - a);
        Some(match (izquierda, derecha, arriba, abajo) {
            (true, _, true, _) => Borde::ArribaIzquierda,
            (_, true, true, _) => Borde::ArribaDerecha,
            (true, _, _, true) => Borde::AbajoIzquierda,
            (_, true, _, true) => Borde::AbajoDerecha,
            (true, ..) => Borde::Izquierda,
            (_, true, ..) => Borde::Derecha,
            (_, _, true, _) => Borde::Arriba,
            (_, _, _, true) => Borde::Abajo,
            _ => return None,
        })
    }

    fn de_barra(&self, (x, y): (f64, f64)) -> Option<DeBarra> {
        let (barra, ancho) = (self.medidas.barra as f64, self.medidas.ancho as f64);
        if !(0.0..barra).contains(&y) || x < 0.0 {
            return None;
        }
        DE_BARRA.get(((ancho - x) / (barra * 1.25)) as usize).copied()
    }

    fn mover_mouse(&mut self, p: (f64, f64)) -> Res<()> {
        let antes = std::mem::replace(&mut self.mouse, p);
        if self.medidas.barra > 0 {
            self.sucia |= self.de_barra(antes) != self.de_barra(p);
        }
        let interior = self.adentro(p);
        if let Some(m) = &mut self.menu {
            self.sucia |= m.mouse(interior);
            self.ventana.cursor(None);
            return Ok(());
        }
        let lejos = |a: (f64, f64)| {
            (interior.0 - a.0).hypot(interior.1 - a.1) >= TOLERANCIA * self.medidas.densidad
        };
        match self.arrastre {
            Some(Arrastre::Foto(a)) => {
                self.arrastre = Some(Arrastre::Foto(interior));
                self.vista.arrastrar(interior.0 - a.0, interior.1 - a.1);
                self.sucia = true;
            }
            Some(Arrastre::Ventana(a)) if lejos(a) => {
                self.arrastre = None;
                self.ventana.mover()?;
            }
            // Si se mueve ya no es un clic, y desde ahí también se puede correr la foto.
            Some(Arrastre::Salida(a)) if lejos(a) => {
                self.arrastre = self.arrastrable().then_some(Arrastre::Foto(interior));
            }
            None => {
                let borde = self.borde(p);
                self.ventana.cursor(borde);
            }
            _ => {}
        }
        Ok(())
    }

    /// `true` si hay algo que arrastrar.
    fn arrastrable(&self) -> bool {
        self.mostrada.is_some() && !self.vista.esta_ajustada()
    }

    fn apretar(&mut self, b: Boton) -> Res<()> {
        let (en_ventana, p) = (self.mouse, self.adentro(self.mouse));
        if let Some(m) = &mut self.menu {
            // Con cualquier botón: afuera, solo se cierra.
            let sigue = m.clic();
            return self.seguir(sigue);
        }
        match b {
            Boton::Atras => self.mover(-1, false),
            Boton::Adelante => self.mover(1, false),
            Boton::Derecho => {
                self.pedir_letras();
                let completa = self.ventana.es_completa();
                let estado = menu::Estado {
                    hay_foto: !self.en_bienvenida(),
                    repite: self.repite(),
                    completa,
                    aspecto: self.aspecto,
                    efecto: preferencias::efecto(),
                };
                self.menu = Some(Menu::nuevo((p.0, p.1.max(0.0)), &estado));
                self.sucia = true;
            }
            Boton::Izquierdo => {
                let ahora = Instant::now();
                let doble = self.ultimo_clic.take().is_some_and(|(t, a)| {
                    let d = (en_ventana.0 - a.0).hypot(en_ventana.1 - a.1);
                    ahora - t < DOBLE_CLIC && d < 2.0 * TOLERANCIA * self.medidas.densidad
                });
                if !doble {
                    self.ultimo_clic = Some((ahora, en_ventana));
                }
                if let Some(borde) = self.borde(en_ventana) {
                    return self.ventana.estirar(borde);
                }
                if en_ventana.1 < self.medidas.barra as f64 {
                    return match self.de_barra(en_ventana) {
                        Some(DeBarra::Cerrar) => {
                            self.cerrar = true;
                            Ok(())
                        }
                        Some(DeBarra::Maximizar) => self.ventana.alternar_maximizada(),
                        Some(DeBarra::Minimizar) => self.ventana.minimizar(),
                        None if doble => self.ventana.alternar_maximizada(),
                        None => self.ventana.mover(),
                    };
                }
                if self.salida.take().is_some_and(|t| t.elapsed() < Duration::from_millis(600)) {
                    return Ok(()); // el segundo clic de un doble clic que ya sirvió para salir
                }
                if doble {
                    if self.vista.esta_ajustada() {
                        self.escalar(1.0, Some(p));
                    } else {
                        self.escalar(0.0, None);
                    }
                    return Ok(());
                }
                let completa = self.ventana.es_completa();
                let en_la_foto = self.mostrada.is_some() && self.vista.cae_en_la_foto(p);
                self.arrastre = if completa && !self.en_bienvenida() && !en_la_foto {
                    Some(Arrastre::Salida(p))
                } else if self.arrastrable() {
                    Some(Arrastre::Foto(p))
                } else if !completa {
                    Some(Arrastre::Ventana(p))
                } else {
                    None
                };
            }
        }
        Ok(())
    }

    fn deslizar(&mut self, dx: f64, dy: f64) {
        if self.arrastrable() {
            self.vista.arrastrar(dx, dy);
            self.deslizado = None;
            self.sucia = true;
            return;
        }
        let Some((x, y)) = self.deslizado else { return };
        let (x, y) = (x + dx, y + dy);
        let paso = x.abs() >= DESLIZAR * self.medidas.densidad && x.abs() > 2.0 * y.abs();
        self.deslizado = (!paso).then_some((x, y));
        if paso {
            self.mover(if x < 0.0 { 1 } else { -1 }, false);
        }
    }

    fn cambiar_tamano(&mut self) {
        let antes = std::mem::replace(&mut self.medidas, self.ventana.medidas());
        if antes != self.medidas {
            self.menu = None;
            self.vista.cambiar_ventana(self.interior());
            if antes.interior() != self.interior() {
                self.recargar = Some(Instant::now() + CALMA);
            }
        }
        self.sucia |= self.preparado || self.en_bienvenida();
    }

    // --- Pintura -------------------------------------------------------------------------------

    /// `false` si todavía no se podía.
    fn pintar(&mut self) -> Res<bool> {
        let estreno = !self.preparado && (self.mostrada.is_some() || self.en_bienvenida());
        if self.volar(estreno)? {
            return Ok(true);
        }
        if estreno {
            self.tiempos.marcar("foto");
        }
        let ajustada = self.mostrada.as_ref().filter(|m| self.a_medida(m)).map(|m| &m.foto.mapa);
        let sola = self.menu.is_none() && self.rotulo.is_none() && self.recargar.is_none();
        // La primera foto ya está escrita, o casi.
        let mut hecho = None;
        if let Some((l, lista)) =
            self.adelanto.take().and_then(|a| a.terminar(ajustada.filter(|_| sola)))
        {
            hecho = Some((l, lista));
        }
        let (mut l, lista) = match hecho.filter(|(l, _)| l.sirve(&self.medidas, self.fondo())) {
            Some(h) => h,
            None => match self.ventana.lienzo()? {
                Some(l) => (l.con(self.medidas.barra, self.fondo()), false),
                None => return Ok(false),
            },
        };
        self.sucia = false;
        self.mirar();
        self.aviso_puesto = self.demora().filter(|t| t.elapsed() >= self.paciencia());
        if !lista {
            self.dibujar_foto(&mut l.interior());
        }
        self.dibujar_encima(&mut l.interior());
        if self.medidas.barra > 0 {
            self.dibujar_barra(&mut l.cabecera());
        }
        if estreno {
            self.tiempos.marcar("copiada");
        }
        self.ventana.presentar(l)?;
        if estreno {
            if self.tiempos.archivo.is_some() {
                self.ventana.asegurar()?;
                self.tiempos.marcar("entregada");
                self.tiempos.guardar();
            }
            if self.en_bienvenida() {
                self.bienvenida.get_or_insert_with(Instant::now);
            }
        }
        if (estreno || self.error.is_some()) && !self.en_bienvenida() {
            self.preparar();
        }
        Ok(true)
    }

    /// Un cuadro del efecto de apertura. `false` si no hay, o si ya terminó.
    fn volar(&mut self, estreno: bool) -> Res<bool> {
        if std::mem::take(&mut self.con_efecto) && estreno {
            let m = self.mostrada.as_ref().filter(|m| self.a_medida(m)).map(|m| &m.foto.mapa);
            self.apertura = m.map(|m| Apertura {
                a_la_vista: self.ventana.mouse_al_abrir().is_some(),
                sale: None,
                chica: Niveles::nuevos(reducir(m, m.ancho.div_ceil(2), m.alto.div_ceil(2))),
                proximo: Instant::now(),
            });
        }
        let empieza = self.apertura.as_ref().is_some_and(|a| a.sale.is_none());
        if empieza || self.apertura.as_ref().is_some_and(|a| a.avance() < 1.0) {
            let Some(l) = self.ventana.lienzo()? else { return Ok(true) };
            let mut l = l.con(self.medidas.barra, self.fondo());
            self.dibujar_vuelo(&mut l.interior());
            if self.medidas.barra > 0 {
                self.dibujar_barra(&mut l.cabecera());
            }
            self.ventana.presentar(l)?;
            self.sucia = false;
            if let Some(a) = &mut self.apertura {
                a.proximo = Instant::now() + CUADRO;
            }
            return Ok(true);
        }
        self.apertura = None;
        if self.ventana.cambia_facil() {
            self.ventana.traslucir(self.se_trasluce())?;
        }
        Ok(false)
    }

    fn dibujar_vuelo(&mut self, a: &mut Area) {
        let (Some(v), Some(m)) = (&mut self.apertura, &self.mostrada) else { return a.vaciar() };
        if !std::mem::replace(&mut v.a_la_vista, true) {
            return a.vaciar();
        }
        let (ancho, alto) = (a.ancho as f64, a.alto as f64);
        let foto = &m.foto.mapa;
        let (w, h) = (foto.ancho as f64, foto.alto as f64);
        let mouse =
            if self.mouse.0 >= 0.0 { Some(self.mouse) } else { self.ventana.mouse_al_abrir() };
        let desde = mouse.map_or((ancho / 2.0, alto / 2.0), |(x, y)| {
            (x.clamp(0.0, ancho), (y - self.medidas.barra as f64).clamp(0.0, alto))
        });
        let desde = v.sale.get_or_insert((Instant::now(), desde)).1;
        let avance = v.avance();
        let entre = |de: f64, a: f64| de + (a - de) * avance;
        let escala = entre((MINIATURA * self.medidas.densidad / h).min(0.4), 1.0);
        // Llega al mismo píxel donde se queda.
        let fin = (((ancho - w) / 2.0).floor() + w / 2.0, ((alto - h) / 2.0).floor() + h / 2.0);
        let (x, y) = (entre(desde.0, fin.0), entre(desde.1, fin.1));
        let (w, h) = (w * escala, h * escala);
        let mapa = if escala > 0.5 { foto } else { v.chica.para(w) };
        a.foto(mapa, (x - w / 2.0, y - h / 2.0, w, h));
    }

    /// ¿Se ve entera, y ya tiene el tamaño justo?
    fn a_medida(&self, m: &Mostrada) -> bool {
        let ((w, h), (ow, oh)) = (self.interior(), m.foto.original);
        self.vista.esta_ajustada() && (m.foto.mapa.ancho, m.foto.mapa.alto) == encajar(ow, oh, w, h)
    }

    fn dibujar_foto(&self, a: &mut Area) {
        let Some(m) = &self.mostrada else { return a.vaciar() };
        let completa = match &m.completa {
            Completa::Lista(n) => Some(n),
            _ => None,
        };
        let mut lugar = self.vista.rectangulo();
        let justo = (m.foto.mapa.ancho, m.foto.mapa.alto);
        let cuadro = completa.filter(|_| m.foto.animada).map(|n| n.para(lugar.2));
        if self.a_medida(m) && cuadro.is_none_or(|c| (c.ancho, c.alto) == justo) {
            // Píxel por píxel.
            let (w, h) = justo;
            let centro = |hay: usize, foto: usize| ((hay - foto) / 2) as f64;
            lugar = (centro(a.ancho, w), centro(a.alto, h), w as f64, h as f64);
            return a.foto(cuadro.unwrap_or(&m.foto.mapa), lugar);
        }
        if self.vista.escala() == 1.0 {
            (lugar.0, lugar.1) = (lugar.0.round(), lugar.1.round());
        }
        a.foto(completa.map_or(&m.foto.mapa, |n| n.para(lugar.2)), lugar);
    }

    fn dibujar_encima(&mut self, a: &mut Area) {
        let (t, k) = (textos(), self.medidas.densidad);
        let letra = LETRA * k;
        let (ancho, alto) = (a.ancho as f64, a.alto as f64);
        let abajo = alto - 46.0 * k;
        if self.en_bienvenida() {
            let (w, h, texto) = logo::medida(a.ancho, k);
            let desde = self.bienvenida.map(|b| b.elapsed().as_secs_f64());
            let (dibujo, sigue) =
                logo::dibujar(desde.unwrap_or(if self.preparado { 9.0 } else { 0.0 }), w, h);
            let medio = alto * 0.44;
            if let Some(d) = dibujo {
                let (x, y) = ((ancho - w as f64) / 2.0, medio - h as f64 / 2.0);
                a.apoyar(&d, x.round() as isize, y.round() as isize);
            }
            if !sigue {
                (self.bienvenida, self.preparado) = (None, true);
            }
            self.letras.globo(a, t.invitacion, letra, medio + texto);
        } else if let Some(e) = &self.error {
            self.letras.globo(a, e, letra, alto / 2.0);
        }
        if let Some((r, _)) = &self.rotulo {
            self.letras.globo(a, r, letra, abajo);
        } else if self.aviso_puesto.is_some() && self.error.is_none() {
            self.letras.globo(a, t.abriendo, letra, abajo);
        }
        if let Some(m) = &mut self.menu {
            m.pintar(a, &mut self.letras, k);
        }
    }

    fn dibujar_barra(&mut self, a: &mut Area) {
        let (k, alto) = (self.medidas.densidad, a.alto as f64);
        a.pixeles.as_chunks_mut::<4>().0.fill([0x2b, 0x26, 0x23, 255]);
        let boton = alto * 1.25;
        let titulo = self.galeria.as_ref().map_or("Zas".into(), |g| nombre(g.actual()));
        let lugar = a.ancho as f64 - 6.4 * boton;
        if lugar > boton {
            let color = [0xe6, 0xe8, 0xec];
            self.letras.acortado(a, &titulo, 13.5 * k, color, alto / 2.0, lugar as usize);
        }
        let sobre = self.de_barra(self.mouse);
        for (i, b) in DE_BARRA.into_iter().enumerate() {
            let x = a.ancho as f64 - (i + 1) as f64 * boton;
            if x < 0.0 {
                break;
            }
            if sobre == Some(b) {
                let color = if b == DeBarra::Cerrar { [0xc4, 0x2b, 0x1c] } else { [255; 3] };
                let opacidad = if b == DeBarra::Cerrar { 1.0 } else { 0.06 };
                a.caja((x as isize, 0, boton.ceil() as usize, a.alto), 0.0, color, opacidad);
            }
            let figura = match b {
                DeBarra::Cerrar => "M1 1L9 9M9 1L1 9",
                DeBarra::Maximizar if self.ventana.esta_maximizada() => {
                    "M1 3.5H6.5V9H1ZM3.5 3.5V1H9V6.5H6.5"
                }
                DeBarra::Maximizar => "M1 1H9V9H1Z",
                DeBarra::Minimizar => "M1 5H9",
            };
            let lado = (12.0 * k).round() as usize;
            let svg = format!(
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='-1 -1 12 12'><path d='{figura}' \
                 fill='none' stroke='#fff' stroke-width='1.1'/></svg>"
            );
            if let Some(d) = zas_nucleo::trazar(&svg, lado, lado) {
                let (dx, dy) = ((boton - lado as f64) / 2.0, (alto - lado as f64) / 2.0);
                a.apoyar(&d, (x + dx).round() as isize, dy.round() as isize);
            }
        }
    }
}

/// Hasta que llegue algo por uno de los canales, o hasta el plazo. Dice por cuáles llegó.
fn dormir<const N: usize>(canales: [RawFd; N], plazo: Option<Instant>) -> [bool; N] {
    let falta = plazo.map(|t| t.saturating_duration_since(Instant::now()));
    // Se redondea para arriba: despertarse antes de tiempo sería dar vueltas en vano.
    let falta = falta.map_or(-1, |f| f.as_micros().div_ceil(1000).min(60_000) as i32);
    let mut de = canales.map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 });
    unsafe { libc::poll(de.as_mut_ptr(), N as libc::nfds_t, falta) };
    de.map(|d| d.revents != 0)
}

/// `visible`: el ancho con el que se lo va a ver.
fn girado(m: &Arc<Mapa>, giro: u8, visible: f64) -> Niveles {
    let m = match giro {
        0 => m.clone(),
        _ => Orientacion::NORMAL.girar(giro).copiar(m, nucleos()).into(),
    };
    // Un SVG ya viene a la medida: no hace falta tenerlo en varios tamaños.
    if m.ancho as f64 <= visible * 1.5 { Niveles::uno(m) } else { Niveles::nuevos(m) }
}
