//! La ventana con Wayland, sin pasar por Xwayland.

use crate::evento::{Borde, Boton, Evento, Medidas, Res, Tecla, Ventana};
use crate::memoria::Lienzo;
use crate::preferencias;
use crate::teclado::Distribucion;
use std::os::fd::{AsFd, AsRawFd, RawFd};
use std::os::unix::fs::FileExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use wayland_client::protocol::*;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop};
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
const MINIMO: (i32, i32) = (240, 180);
/// Alto de la barra de título propia, en las unidades de Wayland.
const BARRA: i32 = 36;
/// Lo que mide un paso de la rueda cuando no viene contado.
const PASO: f64 = 15.0;
/// Dos cuadros más juntos que esto son de algo que se está moviendo.
const SEGUIDO: Duration = Duration::from_millis(200);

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
    mouse: Option<wl_pointer::WlPointer>,
    figura: Option<wp_cursor_shape_device_v1::WpCursorShapeDeviceV1>,
    teclado: Option<wl_keyboard::WlKeyboard>,

    /// En píxeles, ya girada.
    modo: (i32, i32),
    acostada: bool,
    /// En las unidades de Wayland, que no son píxeles si la pantalla tiene escala.
    pantalla_logica: (i32, i32),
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
        let (w, h) = e.pantalla_logica;
        let [_, _, nw, nh] = preferencias::lugar(LUGAR)
            .filter(|l| l[2] <= w && l[3] <= h)
            .unwrap_or([0, 0, w * 2 / 3, h * 2 / 3]);
        e.normal = (nw.max(MINIMO.0), nh.max(MINIMO.1));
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
        })
    }

    fn memoria(&mut self, ancho: usize, alto: usize) -> Res<Memoria> {
        self.contador += 1;
        let l = Lienzo::nuevo(ancho, alto, self.contador)?;
        let (w, h) = (ancho as i32, alto as i32);
        let libre = Arc::new(AtomicBool::new(true));
        let compartida = self.e.memoria.as_ref().ok_or("sin memoria compartida")?;
        let pileta = compartida.create_pool(l.archivo.as_fd(), w * h * 4, &self.q, ());
        let formato = wl_shm::Format::Xrgb8888;
        let cuadro = pileta.create_buffer(0, w, h, w * 4, formato, &self.q, libre.clone());
        pileta.destroy();
        Ok(Memoria { numero: self.contador, cuadro, libre, lienzo: Some(l) })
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

    fn crear(&mut self, titulo: &str) -> Res<()> {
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
        self.e.apretada.filter(|_| self.e.repetir.is_some()).map(|a| a.2)
    }

    fn lista(&self) -> bool {
        self.e.configurada && !self.e.en_camino
    }

    fn lienzo(&mut self) -> Res<Option<Lienzo>> {
        let m = self.medidas();
        let sirve =
            |x: &Memoria| x.lienzo.as_ref().is_none_or(|l| (l.ancho, l.alto) == (m.ancho, m.alto));
        self.memorias.retain(|x| {
            let queda = sirve(x) || !x.libre.load(Relaxed);
            if !queda {
                x.cuadro.destroy();
            }
            queda
        });
        let libre = |x: &Memoria| x.lienzo.is_some() && x.libre.load(Relaxed) && sirve(x);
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
        let antes = self.ultima.and_then(|u| self.memorias.iter().find(|m| m.numero == u.0));
        let cambio = antes.and_then(|m| l.diferencia(m.lienzo.as_ref()?));
        let [x, y, cw, ch] = cambio.map_or([0, 0, w, h], |c| c.map(|v| v as i32));
        self.ultima = Some((l.numero, Instant::now()));
        let m = self.memorias.iter_mut().find(|m| m.numero == l.numero).ok_or("lienzo ajeno")?;
        m.libre.store(false, Relaxed);
        m.lienzo = Some(l);
        // La foto está en píxeles de la pantalla: con esto, la escala no la vuelve borrosa.
        if let Some(r) = &self.recorte {
            r.set_destination(self.e.medida.0.max(1), self.e.medida.1.max(1));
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
        pantalla: wl_output::WlOutput, 1;
        pantallas: zxdg_output_manager_v1::ZxdgOutputManagerV1, 1;
        figuras: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1, 1;
        asiento: wl_seat::WlSeat, 8;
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
                e.ultimo_clic = serial;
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
        T::Key { key, state: WEnum::Value(KeyState::Pressed), .. } => {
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
