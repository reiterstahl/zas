//! La ventana con Wayland, sin pasar por Xwayland.

use crate::evento::{
    Borde, Boton, Detras, Evento, LISTA_DE_ARCHIVOS, MAX_LISTA, Medidas, Res, Tecla, Ventana,
};
use crate::memoria::Lienzo;
use crate::portapapeles::{Envio, Imagen, PNG};
use crate::teclado::Distribucion;
use crate::{elegir, preferencias};
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::FileExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use wayland_client::protocol::wl_data_device_manager::DndAction;
use wayland_client::protocol::*;
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child,
};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1,
};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::decoration::zv1::client::{
    zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols::xdg::xdg_output::zv1::client::{zxdg_output_manager_v1, zxdg_output_v1};

/// Cómo se llama en las preferencias. En las unidades de Wayland.
const LUGAR: &str = "ventana-wayland";
const MINIMO: (i32, i32) = (240, 184);
/// Alto de la barra de título propia, en las unidades de Wayland.
const BARRA: i32 = 36;
/// Lo que mide un paso de la rueda cuando no viene contado.
const PASO: f64 = 15.0;
/// Dos cuadros más juntos que esto son de algo que se está moviendo.
const SEGUIDO: Duration = Duration::from_millis(200);
/// Cuánto se espera la lista de lo que soltaron.
const PACIENCIA: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Estado {
    compositor: Option<wl_compositor::WlCompositor>,
    memoria: Option<wl_shm::WlShm>,
    ventanas: Option<xdg_wm_base::XdgWmBase>,
    recortes: Option<wp_viewporter::WpViewporter>,
    escalas: Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
    marcos: Option<zxdg_decoration_manager_v1::ZxdgDecorationManagerV1>,
    pantalla: Option<wl_output::WlOutput>,
    pantallas: Option<zxdg_output_manager_v1::ZxdgOutputManagerV1>,
    figuras: Option<wp_cursor_shape_manager_v1::WpCursorShapeManagerV1>,
    asiento: Option<wl_seat::WlSeat>,
    traslados: Option<wl_data_device_manager::WlDataDeviceManager>,
    mouse: Option<wl_pointer::WlPointer>,
    figura: Option<wp_cursor_shape_device_v1::WpCursorShapeDeviceV1>,
    teclado: Option<wl_keyboard::WlKeyboard>,

    /// En píxeles, ya girada.
    modo: (i32, i32),
    acostada: bool,
    /// En las unidades de Wayland, que no son píxeles si la pantalla tiene escala.
    pantalla_logica: (i32, i32),
    /// La que dice el monitor: solo números enteros, redondeada para arriba.
    escala_entera: i32,
    medida: (i32, i32),
    /// Tamaño al que vuelve al dejar la pantalla completa.
    normal: (i32, i32),
    /// En 120 avos, como lo cuenta Wayland.
    escala: u32,
    completa: bool,
    maximizada: bool,
    /// El escritorio no pone barra de título: la dibuja Zas.
    con_barra: bool,
    configurada: bool,
    /// Hay un cuadro en camino a la pantalla.
    en_camino: bool,
    llegaron: Vec<Evento>,

    /// Los permisos para mover la ventana y para cambiar el cursor.
    ultimo_clic: u32,
    entrada: u32,
    sobre: Option<Borde>,
    rueda: Rueda,

    distribucion: Option<Distribucion>,
    /// Todavía sin leer: hace falta recién con la primera tecla.
    mapa: Option<(std::fs::File, usize)>,
    ctrl: bool,
    mayusculas: bool,
    grupo: u32,
    /// Cada cuánto se repite una tecla y cuánto espera para empezar.
    repetir: Option<(Duration, Duration)>,
    apretada: Option<(u32, Tecla, Instant)>,

    /// Lo que están arrastrando sobre la ventana, si trae archivos.
    arrastran: Option<wl_data_offer::WlDataOffer>,
    /// Lo que acaban de soltar.
    soltaron: Option<wl_data_offer::WlDataOffer>,

    /// El portapapeles, y el permiso para usarlo: la última tecla o el último clic.
    portapapeles: Option<wl_data_device::WlDataDevice>,
    permiso: u32,
    /// Lo que Zas ofrece para pegar, y si el escritorio lo aceptó.
    fuente: Option<wl_data_source::WlDataSource>,
    aceptada: bool,
    /// Por dónde mandarles la imagen a quienes la pidieron.
    piden: Vec<File>,
}

/// Qué ofrece quien arrastra algo, o quien copió algo.
#[derive(Default)]
struct Oferta {
    archivos: AtomicBool,
    /// Lo que acordó el escritorio: 0 es nada.
    accion: AtomicU32,
}

/// La lista de los archivos que soltaron, mientras llega.
struct Lista {
    de: wl_data_offer::WlDataOffer,
    cano: std::fs::File,
    datos: Vec<u8>,
    hasta: Instant,
}

/// Lo que se juntó hasta el próximo `frame`.
#[derive(Default)]
struct Rueda {
    x: f64,
    y: f64,
    pasos: f64,
    contados: bool,
    dedos: bool,
    termino: bool,
}

impl Estado {
    fn medidas(&self) -> Medidas {
        let densidad = self.escala as f64 / 120.0;
        let px = |x: i32| ((x.max(1) as f64 * densidad).round() as usize).max(1);
        let barra = if self.con_barra && !self.completa { px(BARRA) } else { 0 };
        let (ancho, alto) = (px(self.medida.0), px(self.medida.1));
        Medidas { ancho, alto, barra: barra.min(alto - 1), densidad }
    }

    fn cambiar(&mut self, que: impl FnOnce(&mut Self)) {
        let antes = (self.medidas(), self.completa, self.maximizada);
        que(self);
        if antes != (self.medidas(), self.completa, self.maximizada) {
            self.llegaron.push(Evento::Medidas);
        }
    }

    fn tecla(&mut self, codigo: u32) -> Option<Tecla> {
        if let Some((archivo, largo)) = self.mapa.take() {
            let mut datos = vec![0; largo];
            _ = archivo.read_exact_at(&mut datos, 0);
            self.distribucion = Some(Distribucion::leer(&String::from_utf8_lossy(&datos)));
        }
        self.distribucion.as_ref()?.tecla(codigo + 8, self.grupo, self.mayusculas)
    }

    fn poner_cursor(&self) {
        use wp_cursor_shape_device_v1::Shape as F;
        if let Some(f) = &self.figura {
            f.set_shape(
                self.entrada,
                match self.sobre {
                    None => F::Default,
                    Some(Borde::Arriba | Borde::Abajo) => F::NsResize,
                    Some(Borde::Izquierda | Borde::Derecha) => F::EwResize,
                    Some(Borde::ArribaIzquierda | Borde::AbajoDerecha) => F::NwseResize,
                    Some(Borde::ArribaDerecha | Borde::AbajoIzquierda) => F::NeswResize,
                },
            );
        }
    }
}

struct Memoria {
    numero: u32,
    cuadro: wl_buffer::WlBuffer,
    /// Quien maneja la pantalla ya no lo está leyendo.
    libre: Arc<AtomicBool>,
    /// `None` mientras se está pintando.
    lienzo: Option<Lienzo>,
    /// Si no lo es, el escritorio ni mira la opacidad, y le cuesta menos.
    traslucida: bool,
}

pub struct Wayland {
    con: Connection,
    cola: EventQueue<Estado>,
    q: QueueHandle<Estado>,
    e: Estado,
    superficie: wl_surface::WlSurface,
    recorte: Option<wp_viewport::WpViewport>,
    ventana: Option<xdg_toplevel::XdgToplevel>,
    memorias: Vec<Memoria>,
    /// La que se está viendo, y desde cuándo.
    ultima: Option<(u32, Instant)>,
    contador: u32,
    /// El cursor, donde el escritorio no tiene los suyos para prestar.
    flecha: Option<(wl_surface::WlSurface, u32)>,
    /// Lo pidieron, pero puede que ahora no se pueda.
    traslucir: bool,
    /// Cómo fue el último cuadro.
    era_traslucida: bool,
    lista: Option<Lista>,
    /// La imagen copiada. Nada mientras se prepara.
    png: Option<Imagen>,
    envios: Vec<Envio>,
}

impl Wayland {
    pub fn conectar(en_ventana: bool) -> Res<Self> {
        let con = Connection::connect_to_env()?;
        let mut cola = con.new_event_queue();
        let q = cola.handle();
        con.display().get_registry(&q, ());
        let mut e = Estado { escala: 120, ..Default::default() };
        cola.roundtrip(&mut e)?;
        if let (Some(m), Some(p)) = (&e.pantallas, &e.pantalla) {
            m.get_xdg_output(p, &q, ());
        }
        cola.roundtrip(&mut e)?;
        if e.acostada {
            e.modo = (e.modo.1, e.modo.0);
        }
        if e.modo.0 < 1 || e.modo.1 < 1 {
            e.modo = (1280, 720);
        }
        if e.pantalla_logica.0 < 1 || e.pantalla_logica.1 < 1 {
            e.pantalla_logica = e.modo;
        }
        if e.pantalla_logica == e.modo && e.escala_entera > 1 {
            // GNOME al 200 %, con sus ajustes de fábrica, da la pantalla en píxeles y las ventanas no.
            let k = e.escala_entera;
            e.pantalla_logica = (e.modo.0 / k, e.modo.1 / k);
        }
        let falta = |que: &str| format!("la sesión de Wayland no ofrece {que}");
        e.ventanas.as_ref().ok_or_else(|| falta("xdg-shell"))?;
        e.memoria.as_ref().ok_or_else(|| falta("memoria compartida"))?;
        let superficie =
            e.compositor.as_ref().ok_or_else(|| falta("ventanas"))?.create_surface(&q, ());
        let recorte = e.recortes.as_ref().map(|r| r.get_viewport(&superficie, &q, ()));
        if recorte.is_some() {
            // La escala exacta llega cuando la ventana ya se ve. Hasta entonces, la que se deduce.
            let k = e.modo.0 as f64 / e.pantalla_logica.0 as f64;
            e.escala = ((k * 120.0).round() as u32).clamp(60, 1200);
            if let Some(m) = &e.escalas {
                m.get_fractional_scale(&superficie, &q, ());
            }
        }
        if let (Some(t), Some(a)) = (&e.traslados, &e.asiento) {
            e.portapapeles = Some(t.get_data_device(a, &q, ()));
        }
        let (w, h) = e.pantalla_logica;
        let [_, _, nw, nh] = preferencias::lugar(LUGAR)
            .filter(|l| l[2] <= w && l[3] <= h)
            .unwrap_or([0, 0, w * 2 / 3, h * 2 / 3]);
        // Múltiplos de 8, para que al 125, 150 o 175 % la ventana mida píxeles enteros. Con medio de más,
        // el escritorio tiene que estirarla, y la foto pierde nitidez.
        e.normal = (nw.max(MINIMO.0) & !7, nh.max(MINIMO.1) & !7);
        e.completa = !en_ventana;
        e.con_barra = e.marcos.is_none();
        e.medida = if en_ventana { e.normal } else { (w, h) };
        Ok(Self {
            con,
            cola,
            q,
            e,
            superficie,
            recorte,
            ventana: None,
            memorias: Vec::new(),
            ultima: None,
            contador: 0,
            flecha: None,
            traslucir: false,
            era_traslucida: false,
            lista: None,
            png: None,
            envios: Vec::new(),
        })
    }

    fn memoria(&mut self, ancho: usize, alto: usize) -> Res<Memoria> {
        self.contador += 1;
        let l = Lienzo::nuevo(ancho, alto, self.contador)?;
        let traslucida = self.es_traslucida();
        // Mientras los cuadros midan lo mismo, KDE los copia sobre el primero, y si aquel era opaco se
        // pierde la opacidad de los demás. Con una fila de más, que no se muestra, empieza de nuevo.
        let filas = alto + usize::from(traslucida && self.recorte.is_some());
        if filas > alto {
            File::from(l.archivo.try_clone()?).set_len((ancho * filas * 4) as u64)?;
        }
        let (w, h) = (ancho as i32, filas as i32);
        let libre = Arc::new(AtomicBool::new(true));
        let compartida = self.e.memoria.as_ref().ok_or("sin memoria compartida")?;
        let pileta = compartida.create_pool(l.archivo.as_fd(), w * h * 4, &self.q, ());
        let formato = if traslucida { wl_shm::Format::Argb8888 } else { wl_shm::Format::Xrgb8888 };
        let cuadro = pileta.create_buffer(0, w, h, w * 4, formato, &self.q, libre.clone());
        pileta.destroy();
        Ok(Memoria { numero: self.contador, cuadro, libre, lienzo: Some(l), traslucida })
    }

    /// Le pide la lista de archivos a quien los soltó.
    fn pedir_lista(&mut self, de: wl_data_offer::WlDataOffer) -> Res<()> {
        let mut p = [0; 2];
        // SAFETY: si anduvo, son dos archivos recién abiertos, y de nadie más.
        let (cano, escribe) = unsafe {
            if libc::pipe2(p.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) != 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            // Del otro lado pueden no esperar que se llene.
            libc::fcntl(p[1], libc::F_SETFL, 0);
            (OwnedFd::from_raw_fd(p[0]), OwnedFd::from_raw_fd(p[1]))
        };
        de.receive(LISTA_DE_ARCHIVOS.into(), escribe.as_fd());
        self.con.flush()?;
        let hasta = Instant::now() + PACIENCIA;
        self.lista = Some(Lista { de, cano: cano.into(), datos: Vec::new(), hasta });
        Ok(())
    }

    /// Lo que haya llegado de la lista. Se lee toda, para no cortarle el envío a la mitad, pero se
    /// guarda solo el comienzo.
    fn leer_lista(&mut self) {
        let Some(l) = &mut self.lista else { return };
        let mut parte = [0; 16 * 1024];
        while Instant::now() < l.hasta {
            match l.cano.read(&mut parte) {
                Ok(0) => break,
                Ok(n) => {
                    let entran = n.min(MAX_LISTA - l.datos.len());
                    l.datos.extend_from_slice(&parte[..entran]);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        if let Some(l) = self.lista.take() {
            if l.de.version() >= 3 {
                l.de.finish();
            }
            l.de.destroy();
            self.e.llegaron.extend(elegir::de_lista(&l.datos).map(Evento::Archivo));
        }
    }

    /// Una flecha propia: sin esto quedaría el cursor del programa de al lado.
    fn dibujar_flecha(&mut self) -> Res<()> {
        let Some(mouse) = &self.e.mouse else { return Ok(()) };
        if let Some((s, ultima)) = &mut self.flecha {
            if std::mem::replace(ultima, self.e.entrada) != self.e.entrada {
                mouse.set_cursor(self.e.entrada, Some(s), 1, 1);
            }
            return Ok(());
        }
        const LADO: usize = 24;
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'><path d='M1.5 1.5V17L5.5 13.5L8.2 \
                   19.8L11 18.6L8.3 12.4H13.5Z' stroke='#fff' stroke-width='1.2'/></svg>";
        let dibujo = zas_nucleo::trazar(svg, LADO, LADO).ok_or("sin cursor")?;
        let compartida = self.e.memoria.as_ref().ok_or("sin memoria compartida")?;
        let l = Lienzo::nuevo(LADO, LADO, 0)?;
        std::fs::File::from(l.archivo.try_clone()?).write_all_at(&dibujo.bgra, 0)?;
        let n = LADO as i32;
        let pileta = compartida.create_pool(l.archivo.as_fd(), n * n * 4, &self.q, ());
        let formato = wl_shm::Format::Argb8888;
        let cuadro = pileta.create_buffer(0, n, n, n * 4, formato, &self.q, Arc::default());
        pileta.destroy();
        let s = self.e.compositor.as_ref().ok_or("sin ventanas")?.create_surface(&self.q, ());
        s.attach(Some(&cuadro), 0, 0);
        s.damage_buffer(0, 0, n, n);
        s.commit();
        mouse.set_cursor(self.e.entrada, Some(&s), 1, 1);
        self.flecha = Some((s, self.e.entrada));
        Ok(())
    }

    /// La ventana y el permiso para que el escritorio la agarre.
    fn agarre(&self) -> Option<(&xdg_toplevel::XdgToplevel, &wl_seat::WlSeat, u32)> {
        Some((self.ventana.as_ref()?, self.e.asiento.as_ref()?, self.e.ultimo_clic))
    }
}

impl Ventana for Wayland {
    fn medidas(&self) -> Medidas {
        self.e.medidas()
    }

    fn es_completa(&self) -> bool {
        self.e.completa
    }

    fn esta_maximizada(&self) -> bool {
        self.e.maximizada
    }

    fn crear(&mut self, titulo: &str, _: [u8; 3]) -> Res<()> {
        let ventanas = self.e.ventanas.as_ref().ok_or("sin ventanas")?;
        let marco = ventanas.get_xdg_surface(&self.superficie, &self.q, ());
        let v = marco.get_toplevel(&self.q, ());
        // El nombre del archivo .desktop: de ahí salen el ícono y el grupo en la barra de tareas.
        v.set_app_id("zas".into());
        v.set_title(titulo.into());
        v.set_min_size(MINIMO.0, MINIMO.1);
        if self.e.completa {
            v.set_fullscreen(None);
        }
        if let Some(m) = &self.e.marcos {
            let d = m.get_toplevel_decoration(&v, &self.q, ());
            d.set_mode(zxdg_toplevel_decoration_v1::Mode::ServerSide);
        }
        self.superficie.commit();
        self.ventana = Some(v);
        self.con.flush()?;
        Ok(())
    }

    fn traslucir(&mut self, si: bool) -> Res<()> {
        self.traslucir = si;
        Ok(())
    }

    /// A pantalla completa no: por norma, el escritorio pone negro detrás.
    fn es_traslucida(&self) -> bool {
        self.traslucir && !self.e.completa
    }

    fn detras(&self) -> Detras {
        if self.e.completa { Detras::EnVentana } else { Detras::Si }
    }

    fn cambia_facil(&self) -> bool {
        true
    }

    fn mouse_al_abrir(&self) -> Option<(f64, f64)> {
        None
    }

    fn eventos(&mut self, llegaron: &mut Vec<Evento>) -> Res<()> {
        self.cola.dispatch_pending(&mut self.e)?;
        self.con.flush()?;
        if let Some(g) = self.cola.prepare_read() {
            match g.read() {
                Ok(_) => {}
                Err(wayland_client::backend::WaylandError::Io(e))
                    if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            }
        }
        self.cola.dispatch_pending(&mut self.e)?;
        if let (Some((_, tecla, cuando)), Some((cada, _))) = (&mut self.e.apretada, self.e.repetir)
        {
            let ahora = Instant::now();
            if ahora >= *cuando {
                *cuando = ahora + cada;
                let evento = Evento::Tecla { tecla: *tecla, ctrl: self.e.ctrl, repetida: true };
                self.e.llegaron.push(evento);
            }
        }
        if let Some(de) = self.e.soltaron.take() {
            self.pedir_lista(de)?;
        }
        self.leer_lista();
        if let Some(png) = &self.png {
            self.envios.extend(self.e.piden.drain(..).map(|c| Envio::nuevo(c, png.clone())));
        }
        self.envios.retain_mut(Envio::seguir);
        if self.e.figuras.is_none() && self.e.entrada != 0 {
            _ = self.dibujar_flecha();
        }
        llegaron.append(&mut self.e.llegaron);
        Ok(())
    }

    fn fd(&self) -> RawFd {
        self.con.as_fd().as_raw_fd()
    }

    fn plazo(&self) -> Option<Instant> {
        let tecla = self.e.apretada.filter(|_| self.e.repetir.is_some()).map(|a| a.2);
        let pasando = self.lista.is_some() || !self.envios.is_empty();
        let lista = pasando.then(|| Instant::now() + Duration::from_millis(4));
        tecla.into_iter().chain(lista).min()
    }

    fn lista(&self) -> bool {
        self.e.configurada && !self.e.en_camino
    }

    fn lienzo(&mut self) -> Res<Option<Lienzo>> {
        let m = self.medidas();
        let traslucida = self.es_traslucida();
        // Sin lienzo, el suyo se descartó: nunca se pide otro con uno a medio pintar.
        let sirve = |x: &Memoria| {
            let mide = |l: &Lienzo| (l.ancho, l.alto) == (m.ancho, m.alto);
            x.traslucida == traslucida && x.lienzo.as_ref().is_some_and(mide)
        };
        self.memorias.retain(|x| {
            let queda = sirve(x) || !x.libre.load(Relaxed);
            if !queda {
                x.cuadro.destroy();
            }
            queda
        });
        let libre = |x: &Memoria| x.libre.load(Relaxed) && sirve(x);
        // Con otra más se puede comparar con lo que se ve. Solo vale la pena si algo se está moviendo.
        let quieta = self.ultima.is_none_or(|u| u.1.elapsed() > SEGUIDO);
        let otra = |x: &Memoria| self.ultima.is_none_or(|u| u.0 != x.numero);
        let sola = self.memorias.iter().filter(|x| sirve(x)).count() < 2;
        let i = match self
            .memorias
            .iter()
            .position(|x| libre(x) && otra(x))
            .or_else(|| self.memorias.iter().position(libre).filter(|_| quieta || !sola))
        {
            Some(i) => i,
            // Con dos alcanza casi siempre; algún escritorio retiene una más.
            None if self.memorias.iter().filter(|x| sirve(x)).count() < 3 => {
                let nueva = self.memoria(m.ancho, m.alto)?;
                self.memorias.push(nueva);
                self.memorias.len() - 1
            }
            None => return Ok(None),
        };
        Ok(self.memorias[i].lienzo.take())
    }

    fn presentar(&mut self, l: Lienzo) -> Res<()> {
        let (w, h) = (l.ancho as i32, l.alto as i32);
        // Si se dice qué cambió, el escritorio no tiene que volver a dibujar todo.
        let de = |numero| self.memorias.iter().find(|m: &&Memoria| m.numero == numero);
        let traslucida = de(l.numero).is_some_and(|m| m.traslucida);
        let antes = self.ultima.and_then(|u| de(u.0)).filter(|m| m.traslucida == traslucida);
        let cambio = antes.and_then(|m| l.diferencia(m.lienzo.as_ref()?));
        let [x, y, cw, ch] = cambio.map_or([0, 0, w, h], |c| c.map(|v| v as i32));
        self.ultima = Some((l.numero, Instant::now()));
        let m = self.memorias.iter_mut().find(|m| m.numero == l.numero).ok_or("lienzo ajeno")?;
        m.libre.store(false, Relaxed);
        m.lienzo = Some(l);
        // La foto está en píxeles de la pantalla: con esto, la escala no la vuelve borrosa.
        if let Some(r) = &self.recorte {
            r.set_destination(self.e.medida.0.max(1), self.e.medida.1.max(1));
            if traslucida {
                r.set_source(0.0, 0.0, w as f64, h as f64);
            } else if self.era_traslucida {
                r.set_source(-1.0, -1.0, -1.0, -1.0); // entera
            }
            self.era_traslucida = traslucida;
        }
        self.superficie.attach(Some(&m.cuadro), 0, 0);
        self.superficie.damage_buffer(x, y, cw.max(1), ch.max(1));
        self.superficie.frame(&self.q, ());
        self.superficie.commit();
        self.e.en_camino = true;
        self.con.flush()?;
        Ok(())
    }

    fn asegurar(&mut self) -> Res<()> {
        self.cola.roundtrip(&mut self.e)?;
        Ok(())
    }

    fn titular(&mut self, titulo: &str) -> Res<()> {
        if let Some(v) = &self.ventana {
            // Un mensaje de Wayland no puede pasar de 4096 bytes.
            v.set_title(titulo.chars().take(500).collect());
        }
        Ok(())
    }

    fn poner_completa(&mut self, completa: bool) -> Res<()> {
        self.recordar();
        if let Some(v) = &self.ventana {
            if completa { v.set_fullscreen(None) } else { v.unset_fullscreen() }
        }
        Ok(())
    }

    fn alternar_maximizada(&mut self) -> Res<()> {
        if let Some(v) = &self.ventana {
            if self.e.maximizada { v.unset_maximized() } else { v.set_maximized() }
        }
        Ok(())
    }

    fn minimizar(&mut self) -> Res<()> {
        if let Some(v) = &self.ventana {
            v.set_minimized();
        }
        Ok(())
    }

    fn mover(&mut self) -> Res<()> {
        if let Some((v, asiento, permiso)) = self.agarre() {
            v._move(asiento, permiso);
        }
        Ok(())
    }

    fn estirar(&mut self, borde: Borde) -> Res<()> {
        use xdg_toplevel::ResizeEdge as R;
        let lado = match borde {
            Borde::Arriba => R::Top,
            Borde::Abajo => R::Bottom,
            Borde::Izquierda => R::Left,
            Borde::Derecha => R::Right,
            Borde::ArribaIzquierda => R::TopLeft,
            Borde::ArribaDerecha => R::TopRight,
            Borde::AbajoIzquierda => R::BottomLeft,
            Borde::AbajoDerecha => R::BottomRight,
        };
        if let Some((v, asiento, permiso)) = self.agarre() {
            v.resize(asiento, permiso, lado);
        }
        Ok(())
    }

    fn cursor(&mut self, borde: Option<Borde>) {
        if self.e.sobre != borde {
            self.e.sobre = borde;
            self.e.poner_cursor();
        }
    }

    fn ofrecer(&mut self) -> Res<()> {
        let (Some(t), Some(p)) = (&self.e.traslados, &self.e.portapapeles) else { return Ok(()) };
        let f = t.create_data_source(&self.q, ());
        f.offer(PNG.into());
        p.set_selection(Some(&f), self.e.permiso);
        // El escritorio avisa que la anterior ya no va, y ahí se descarta.
        self.e.fuente = Some(f);
        self.e.aceptada = false;
        self.e.piden.clear();
        self.png = None;
        self.con.flush()?;
        Ok(())
    }

    fn entregar(&mut self, png: Option<Imagen>) -> Res<()> {
        if png.is_none() {
            self.e.piden.clear();
            if let Some(f) = self.e.fuente.take() {
                f.destroy();
            }
        }
        self.png = png;
        // Recién con esto se sabe si el escritorio la aceptó.
        self.cola.roundtrip(&mut self.e)?;
        Ok(())
    }

    fn ofrece(&self) -> bool {
        (self.e.fuente.is_some() && self.e.aceptada) || !self.envios.is_empty()
    }

    fn esconder(&mut self) -> Res<()> {
        self.superficie.attach(None, 0, 0);
        self.superficie.commit();
        self.cola.roundtrip(&mut self.e)?;
        Ok(())
    }

    fn recordar(&self) {
        if !self.e.completa && !self.e.maximizada && self.ventana.is_some() {
            // Wayland no cuenta dónde está la ventana.
            preferencias::guardar_lugar(LUGAR, [0, 0, self.e.medida.0, self.e.medida.1]);
        }
    }

    fn nombre(&self) -> String {
        String::new()
    }
}

// --- Lo que manda el escritorio ----------------------------------------------------------------

/// Los objetos que Zas usa y no le cuentan nada que necesite.
macro_rules! callados {
    ($($t:ty),* $(,)?) => { $(delegate_noop!(Estado: ignore $t);)* };
}
callados!(
    wl_compositor::WlCompositor,
    wl_shm::WlShm,
    wl_shm_pool::WlShmPool,
    wl_surface::WlSurface,
    wp_viewporter::WpViewporter,
    wp_viewport::WpViewport,
    wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
    zxdg_output_manager_v1::ZxdgOutputManagerV1,
    zxdg_decoration_manager_v1::ZxdgDecorationManagerV1,
    wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
    wp_cursor_shape_device_v1::WpCursorShapeDeviceV1,
    wl_data_device_manager::WlDataDeviceManager,
);

/// Cada objeto atiende sus mensajes; lo demás que trae la función es siempre igual.
macro_rules! atender {
    ($t:ty, $dato:ty, |$e:ident, $objeto:ident, $evento:ident, $extra:ident, $q:ident| $cuerpo:block) => {
        impl Dispatch<$t, $dato> for Estado {
            fn event(
                $e: &mut Self,
                $objeto: &$t,
                $evento: <$t as Proxy>::Event,
                $extra: &$dato,
                _: &Connection,
                $q: &QueueHandle<Self>,
            ) $cuerpo
        }
    };
}

atender!(wl_registry::WlRegistry, (), |e, registro, evento, _extra, q| {
    let wl_registry::Event::Global { name, interface, version } = evento else { return };
    /// Pide el objeto si es de ese tipo, hasta la versión que Zas entiende.
    macro_rules! pedir {
        ($($campo:ident: $t:ty, $hasta:expr;)*) => {
            $(if interface == <$t>::interface().name {
                if e.$campo.is_none() {
                    e.$campo = Some(registro.bind::<$t, _, _>(name, version.min($hasta), q, ()));
                }
                return;
            })*
        };
    }
    pedir! {
        compositor: wl_compositor::WlCompositor, 4;
        memoria: wl_shm::WlShm, 1;
        ventanas: xdg_wm_base::XdgWmBase, 1;
        recortes: wp_viewporter::WpViewporter, 1;
        escalas: wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, 1;
        marcos: zxdg_decoration_manager_v1::ZxdgDecorationManagerV1, 1;
        pantalla: wl_output::WlOutput, 2;
        pantallas: zxdg_output_manager_v1::ZxdgOutputManagerV1, 1;
        figuras: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1, 1;
        asiento: wl_seat::WlSeat, 8;
        traslados: wl_data_device_manager::WlDataDeviceManager, 3;
    }
});

atender!(wl_output::WlOutput, (), |e, _objeto, evento, _extra, _q| {
    use wl_output::Transform as T;
    match evento {
        wl_output::Event::Mode { flags: WEnum::Value(f), width, height, .. }
            if f.contains(wl_output::Mode::Current) =>
        {
            e.modo = (width, height);
        }
        wl_output::Event::Scale { factor } => e.escala_entera = factor,
        wl_output::Event::Geometry { transform: WEnum::Value(t), .. } => {
            e.acostada = matches!(t, T::_90 | T::_270 | T::Flipped90 | T::Flipped270);
        }
        _ => {}
    }
});

atender!(zxdg_output_v1::ZxdgOutputV1, (), |e, _objeto, evento, _extra, _q| {
    if let zxdg_output_v1::Event::LogicalSize { width, height } = evento {
        e.pantalla_logica = (width, height);
    }
});

atender!(xdg_wm_base::XdgWmBase, (), |_e, base, evento, _extra, _q| {
    if let xdg_wm_base::Event::Ping { serial } = evento {
        base.pong(serial);
    }
});

atender!(xdg_surface::XdgSurface, (), |e, marco, evento, _extra, _q| {
    if let xdg_surface::Event::Configure { serial } = evento {
        marco.ack_configure(serial);
        e.configurada = true;
    }
});

atender!(xdg_toplevel::XdgToplevel, (), |e, _objeto, evento, _extra, _q| {
    match evento {
        xdg_toplevel::Event::Configure { width, height, states } => {
            let puestos: Vec<u32> =
                states.as_chunks::<4>().0.iter().map(|b| u32::from_ne_bytes(*b)).collect();
            let tiene = |s: xdg_toplevel::State| puestos.contains(&(s as u32));
            let pedida = (width > 0 && height > 0).then_some((width, height));
            // Antes del primer cuadro, algunos escritorios todavía no dicen nada.
            if !e.configurada && pedida.is_none() {
                return;
            }
            e.cambiar(|e| {
                e.completa = tiene(xdg_toplevel::State::Fullscreen);
                e.maximizada = tiene(xdg_toplevel::State::Maximized);
                e.medida = pedida.unwrap_or(if e.completa { e.pantalla_logica } else { e.normal });
                if !e.completa && !e.maximizada {
                    e.normal = e.medida;
                }
            });
        }
        xdg_toplevel::Event::Close => e.llegaron.push(Evento::Cerrar),
        _ => {}
    }
});

atender!(
    zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1,
    (),
    |e, _objeto, evento, _extra, _q| {
        if let zxdg_toplevel_decoration_v1::Event::Configure { mode: WEnum::Value(m) } = evento {
            e.cambiar(|e| e.con_barra = m == zxdg_toplevel_decoration_v1::Mode::ClientSide);
        }
    }
);

atender!(wp_fractional_scale_v1::WpFractionalScaleV1, (), |e, _objeto, evento, _extra, _q| {
    if let wp_fractional_scale_v1::Event::PreferredScale { scale } = evento {
        e.cambiar(|e| e.escala = scale.clamp(60, 1200));
    }
});

atender!(wl_callback::WlCallback, (), |e, _objeto, evento, _extra, _q| {
    if let wl_callback::Event::Done { .. } = evento {
        e.en_camino = false;
    }
});

atender!(wl_buffer::WlBuffer, Arc<AtomicBool>, |_e, _objeto, evento, libre, _q| {
    if let wl_buffer::Event::Release = evento {
        libre.store(true, Relaxed);
    }
});

atender!(wl_seat::WlSeat, (), |e, asiento, evento, _extra, q| {
    let wl_seat::Event::Capabilities { capabilities: WEnum::Value(c) } = evento else { return };
    if c.contains(wl_seat::Capability::Keyboard) && e.teclado.is_none() {
        e.teclado = Some(asiento.get_keyboard(q, ()));
    }
    if c.contains(wl_seat::Capability::Pointer) && e.mouse.is_none() {
        let mouse = asiento.get_pointer(q, ());
        e.figura = e.figuras.as_ref().map(|f| f.get_pointer(&mouse, q, ()));
        e.mouse = Some(mouse);
    }
});

atender!(wl_pointer::WlPointer, (), |e, objeto, evento, _extra, _q| {
    use wl_pointer::{Axis, AxisSource, ButtonState, Event as P};
    let k = e.escala as f64 / 120.0;
    let vertical = |a: WEnum<Axis>| a == WEnum::Value(Axis::VerticalScroll);
    let es_cierre = matches!(evento, P::Frame);
    match evento {
        P::Enter { serial, surface_x, surface_y, .. } => {
            (e.entrada, e.sobre) = (serial, None);
            e.poner_cursor();
            e.llegaron.push(Evento::Mover((surface_x * k, surface_y * k)));
        }
        P::Leave { .. } => e.llegaron.push(Evento::Salir),
        P::Motion { surface_x, surface_y, .. } => {
            e.llegaron.push(Evento::Mover((surface_x * k, surface_y * k)));
        }
        P::Button { serial, button, state, .. } => {
            // Los números son los del kernel.
            let boton = match button {
                0x110 => Boton::Izquierdo,
                0x111 => Boton::Derecho,
                0x113 | 0x116 => Boton::Atras,
                0x114 | 0x115 => Boton::Adelante,
                _ => return,
            };
            if state == WEnum::Value(ButtonState::Pressed) {
                (e.ultimo_clic, e.permiso) = (serial, serial);
                e.llegaron.push(Evento::Apretar(boton));
            } else {
                e.llegaron.push(Evento::Soltar(boton));
            }
        }
        P::AxisSource { axis_source: WEnum::Value(s) } => {
            e.rueda.dedos = matches!(s, AxisSource::Finger | AxisSource::Continuous);
        }
        P::Axis { axis, value, .. } => {
            if vertical(axis) {
                e.rueda.y += value
            } else {
                e.rueda.x += value
            }
        }
        P::AxisDiscrete { axis, discrete } if vertical(axis) => {
            e.rueda.pasos += discrete as f64;
            e.rueda.contados = true;
        }
        P::AxisValue120 { axis, value120 } if vertical(axis) => {
            e.rueda.pasos += value120 as f64 / 120.0;
            e.rueda.contados = true;
        }
        P::AxisStop { .. } => e.rueda.termino = true,
        P::Frame => {}
        _ => return,
    }
    // Antes de la versión 5 no hay `frame`: cada mensaje viene solo.
    if !es_cierre && objeto.version() >= 5 {
        return;
    }
    let r = std::mem::take(&mut e.rueda);
    if r.dedos {
        if (r.x, r.y) != (0.0, 0.0) {
            e.llegaron.push(Evento::Deslizar(-r.x * k, -r.y * k));
        }
    } else {
        let pasos = if r.contados { r.pasos } else { r.y / PASO };
        if pasos != 0.0 {
            e.llegaron.push(Evento::Rueda(-pasos));
        }
    }
    if r.termino {
        e.llegaron.push(Evento::FinDeslizar);
    }
});

atender!(wl_keyboard::WlKeyboard, (), |e, _objeto, evento, _extra, _q| {
    use wl_keyboard::{Event as T, KeyState, KeymapFormat};
    match evento {
        T::Keymap { format: WEnum::Value(KeymapFormat::XkbV1), fd, size } => {
            // Ninguna distribución pasa de unos cientos de KB.
            e.mapa = (size < 4 << 20).then(|| (fd.into(), size as usize));
        }
        T::Key { serial, key, state: WEnum::Value(KeyState::Pressed), .. } => {
            e.permiso = serial;
            let Some(tecla) = e.tecla(key) else {
                e.apretada = None;
                return;
            };
            let espera = e.repetir.map_or(Duration::ZERO, |r| r.1);
            e.apretada = Some((key, tecla, Instant::now() + espera));
            e.llegaron.push(Evento::Tecla { tecla, ctrl: e.ctrl, repetida: false });
        }
        T::Key { key, .. } if e.apretada.is_some_and(|a| a.0 == key) => e.apretada = None,
        T::Leave { .. } => e.apretada = None,
        T::Modifiers { mods_depressed, mods_locked, mods_latched, group, .. } => {
            let puestos = mods_depressed | mods_latched | mods_locked;
            (e.mayusculas, e.ctrl, e.grupo) = (puestos & 1 != 0, puestos & 4 != 0, group);
        }
        T::RepeatInfo { rate, delay } => {
            e.repetir = (rate > 0).then(|| {
                let cada = Duration::from_secs_f64(1.0 / rate as f64);
                (cada, Duration::from_millis(delay.max(0) as u64))
            });
        }
        _ => {}
    }
});

// --- Soltar archivos encima --------------------------------------------------------------------

impl Dispatch<wl_data_device::WlDataDevice, ()> for Estado {
    fn event(
        e: &mut Self,
        _: &wl_data_device::WlDataDevice,
        evento: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_data_device::Event as T;
        let oferta = |o: &wl_data_offer::WlDataOffer, que: fn(&Oferta) -> bool| {
            o.data::<Oferta>().is_some_and(que)
        };
        match evento {
            // Lo que haya en el portapapeles no se usa. Pero si avisan, es que aceptaron lo de Zas.
            T::Selection { id: Some(o) } => {
                e.aceptada = true;
                o.destroy();
            }
            T::Enter { serial, id: Some(o), .. } => {
                let sirve = oferta(&o, |o| o.archivos.load(Relaxed));
                o.accept(serial, sirve.then(|| LISTA_DE_ARCHIVOS.into()));
                if o.version() >= 3 {
                    // Nunca mover: quien los arrastra borraría los originales.
                    let copiar = if sirve { DndAction::Copy } else { DndAction::None };
                    o.set_actions(copiar, copiar);
                }
                if let Some(antes) = e.arrastran.replace(o) {
                    antes.destroy();
                }
            }
            T::Leave => {
                if let Some(o) = e.arrastran.take() {
                    o.destroy();
                }
            }
            T::Drop => {
                let Some(o) = e.arrastran.take() else { return };
                // Sin un acuerdo, pedir la lista es un error que cierra la conexión.
                let acordado = o.version() < 3 || oferta(&o, |o| o.accion.load(Relaxed) != 0);
                if acordado && oferta(&o, |o| o.archivos.load(Relaxed)) {
                    e.soltaron = Some(o);
                } else {
                    o.destroy();
                }
            }
            _ => {}
        }
    }

    event_created_child!(Estado, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, Oferta::default()),
    ]);
}

atender!(wl_data_source::WlDataSource, (), |e, fuente, evento, _extra, _q| {
    let es_la_ultima = e.fuente.as_ref() == Some(fuente);
    match evento {
        // Si es por otra cosa, al soltarlo ahí mismo se enteran de que no hay nada.
        wl_data_source::Event::Send { mime_type, fd } if mime_type == PNG && es_la_ultima => {
            e.piden.push(fd.into());
        }
        // Otro programa copió algo.
        wl_data_source::Event::Cancelled => {
            fuente.destroy();
            if es_la_ultima {
                e.fuente = None;
            }
        }
        _ => {}
    }
});

atender!(wl_data_offer::WlDataOffer, Oferta, |_e, _objeto, evento, oferta, _q| {
    match evento {
        wl_data_offer::Event::Offer { mime_type } if mime_type == LISTA_DE_ARCHIVOS => {
            oferta.archivos.store(true, Relaxed);
        }
        wl_data_offer::Event::Action { dnd_action } => {
            oferta.accion.store(dnd_action.into(), Relaxed);
        }
        _ => {}
    }
});
