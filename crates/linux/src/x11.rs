//! La ventana con X11, o con Wayland a través de Xwayland.

use crate::evento::{
    Borde, Boton, Detras, Evento, LISTA_DE_ARCHIVOS, MAX_LISTA, Medidas, Res, Ventana,
};
use crate::memoria::Lienzo;
use crate::portapapeles::{Imagen, PACIENCIA, PNG};
use crate::{elegir, preferencias, teclado};
use std::os::fd::{AsRawFd, RawFd};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shm::{self, ConnectionExt as _};
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// Cómo se llama en las preferencias.
const LUGAR: &str = "ventana-x11";
const MINIMO: (u16, u16) = (240, 180);
/// Lo que se entrega de una vez al pegar. Más grande va de a pedazos.
const PEDAZO: usize = 256 * 1024;

x11rb::atom_manager! {
    Nombres: PedidoDeNombres {
        WM_PROTOCOLS, WM_DELETE_WINDOW, UTF8_STRING, _NET_WM_NAME, _NET_WM_PID,
        _NET_WM_STATE, _NET_WM_STATE_FULLSCREEN, _NET_WM_STATE_MAXIMIZED_VERT, _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_MOVERESIZE, _NET_FRAME_EXTENTS, _NET_WM_WINDOW_TYPE, _NET_WM_WINDOW_TYPE_NORMAL,
        _NET_ACTIVE_WINDOW, INCR,
        XdndAware, XdndEnter, XdndPosition, XdndStatus, XdndLeave, XdndDrop, XdndFinished,
        XdndSelection, XdndTypeList, XdndActionCopy,
        ARCHIVOS: LISTA_DE_ARCHIVOS.as_bytes(),
        CLIPBOARD, TARGETS, TIMESTAMP,
        IMAGEN: PNG.as_bytes(),
    }
}

/// Lo que Zas ofrece para pegar.
struct Ofrecida {
    desde: u32,
    /// Nada mientras se prepara.
    png: Option<Imagen>,
    /// Quienes ya la pidieron.
    esperan: Vec<SelectionRequestEvent>,
}

/// Una imagen que se está entregando de a pedazos.
struct Entrega {
    a: Window,
    donde: Atom,
    datos: Imagen,
    van: usize,
    hasta: Instant,
}

pub struct X11 {
    con: RustConnection,
    nombres: Nombres,
    raiz: Window,
    ventana: Window,
    gc: Gcontext,
    /// Lo estaba antes de pasar a pantalla completa.
    volver_maximizada: bool,
    /// Al dejar la pantalla completa: ancho, alto, hasta cuándo insistir y cuántas veces.
    pendiente: Option<([i32; 2], Instant, u8)>,
    /// Con 32 bits por píxel se puede ver lo de atrás; con 24, no.
    profundidad: u8,
    /// Quién mezcla las ventanas entre sí.
    mezclador: Atom,
    titulo: String,
    color: [u8; 3],
    /// Izquierda, arriba, ancho y alto del monitor donde está el mouse.
    monitor: [i32; 4],
    medidas: Medidas,
    completa: bool,
    maximizada: bool,
    /// Ya se puede pintar: lo de antes se pierde.
    expuesta: bool,
    /// El servidor todavía está leyendo el último lienzo.
    leyendo: bool,
    /// Los que tiene el servidor, con su número allá.
    lienzos: Vec<(Lienzo, u32)>,
    ultimo: u32,
    con_memoria: bool,
    simbolos: GetKeyboardMappingReply,
    /// La última tecla que se soltó. Al repetir, X11 manda soltar y apretar en el mismo instante.
    soltada: Option<(u8, u32)>,
    /// Dónde está el mouse en la pantalla.
    mouse: (i16, i16),
    /// La ventana desde la que arrastran algo, si trae archivos.
    arrastran: Option<Window>,
    /// La ventana desde la que soltaron archivos, hasta que lleguen, y cuándo fue.
    soltaron: Option<(Window, u32)>,
    /// Cuándo fue lo último que hizo la persona, según el servidor.
    hora: u32,
    /// Una ventana que no se ve, dueña de lo copiado: la otra a veces hay que volver a crearla.
    duena: Window,
    ofrecida: Option<Ofrecida>,
    entregas: Vec<Entrega>,
}

impl X11 {
    pub fn conectar(en_ventana: bool) -> Res<Self> {
        let (con, pantalla) = x11rb::connect(None)?;
        let raiz = con.setup().roots[pantalla].root;
        let (r, minimo) = (&con.setup().roots[pantalla], con.setup().min_keycode);
        let entera = [0, 0, r.width_in_pixels as i32, r.height_in_pixels as i32];
        // Todas las preguntas juntas, para esperar una sola vez.
        let nombres = Nombres::new(&con)?;
        let mezclador = con.intern_atom(false, format!("_NET_WM_CM_S{pantalla}").as_bytes())?;
        let mouse = con.query_pointer(raiz)?;
        let teclas = con.setup().max_keycode - minimo + 1;
        let simbolos = con.get_keyboard_mapping(minimo, teclas)?;
        let monitores = con.extension_information("RANDR")?;
        let monitores = monitores.map(|_| con.randr_get_monitors(raiz, true)).transpose()?;
        let mouse = mouse.reply()?;
        let monitores =
            monitores.and_then(|m| m.reply().ok()).map(|m| m.monitors).unwrap_or_default();
        let monitores: Vec<_> = monitores
            .iter()
            .map(|m| [m.x as i32, m.y as i32, m.width as i32, m.height as i32])
            .filter(|m| m[2] > 0 && m[3] > 0)
            .collect();
        let adentro = |m: &&[i32; 4]| {
            let (x, y) = (mouse.root_x as i32, mouse.root_y as i32);
            (m[0]..m[0] + m[2]).contains(&x) && (m[1]..m[1] + m[3]).contains(&y)
        };
        let monitor = *monitores.iter().find(adentro).or(monitores.first()).unwrap_or(&entera);
        let mut este = Self {
            nombres: nombres.reply()?,
            mezclador: mezclador.reply()?.atom,
            volver_maximizada: false,
            pendiente: None,
            profundidad: 24,
            titulo: String::new(),
            color: [0; 3],
            simbolos: simbolos.reply()?,
            con_memoria: con.extension_information(shm::X11_EXTENSION_NAME)?.is_some(),
            con,
            raiz,
            ventana: 0,
            gc: 0,
            monitor,
            medidas: Medidas { ancho: 0, alto: 0, barra: 0, densidad: 1.0 },
            completa: !en_ventana,
            maximizada: false,
            expuesta: false,
            leyendo: false,
            lienzos: Vec::new(),
            ultimo: 0,
            soltada: None,
            mouse: (mouse.root_x, mouse.root_y),
            arrastran: None,
            soltaron: None,
            hora: x11rb::CURRENT_TIME,
            duena: 0,
            ofrecida: None,
            entregas: Vec::new(),
        };
        let [_, _, w, h] = if en_ventana { este.lugar() } else { monitor };
        (este.medidas.ancho, este.medidas.alto) = (w as usize, h as usize);
        Ok(este)
    }

    /// Donde quedó la última vez si se alcanza a ver; si no, en el medio del monitor.
    fn lugar(&self) -> [i32; 4] {
        let [mx, my, mw, mh] = self.monitor;
        let se_ve = |l: &[i32; 4]| {
            let medio = l[0] + l[2] / 2;
            l[2] <= mw
                && l[3] <= mh
                && (mx..mx + mw).contains(&medio)
                && (my..my + mh).contains(&(l[1] + 10))
        };
        let medio = [mx + mw / 6, my + mh / 6, mw * 2 / 3, mh * 2 / 3];
        let [x, y, w, h] = preferencias::lugar(LUGAR).filter(se_ve).unwrap_or(medio);
        [x, y, w.max(MINIMO.0 as i32), h.max(MINIMO.1 as i32)]
    }

    /// Un formato de colores directos con esos bits por píxel.
    fn visual(&self, bits: u8) -> Option<Visualid> {
        let raiz = self.con.setup().roots.iter().find(|r| r.root == self.raiz)?;
        let d = raiz.allowed_depths.iter().find(|d| d.depth == bits)?;
        Some(d.visuals.iter().find(|v| v.class == VisualClass::TRUE_COLOR)?.visual_id)
    }

    /// Pide algo a quien maneja las ventanas.
    fn pedir(&self, que: Atom, datos: [u32; 5]) -> Res<()> {
        let e = ClientMessageEvent::new(32, self.ventana, que, datos);
        let a = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.con.send_event(false, self.raiz, a, e)?;
        Ok(())
    }

    /// Puntos por pulgada que eligió la persona, sobre los 96 de siempre.
    fn densidad(&self) -> Option<f64> {
        let p = self.con.get_property(
            false,
            self.raiz,
            AtomEnum::RESOURCE_MANAGER,
            AtomEnum::STRING,
            0,
            1 << 16,
        );
        let p = p.ok()?.reply().ok()?;
        let texto = String::from_utf8_lossy(&p.value).into_owned();
        let dpi = texto.lines().find_map(|r| r.strip_prefix("Xft.dpi:"))?;
        Some((dpi.trim().parse::<f64>().ok()? / 96.0).clamp(1.0, 4.0))
    }

    fn leer_estado(&mut self) -> Res<()> {
        let n = &self.nombres;
        let p = self
            .con
            .get_property(false, self.ventana, n._NET_WM_STATE, AtomEnum::ATOM, 0, 64)?
            .reply()?;
        let puestos: Vec<u32> = p.value32().map(|v| v.collect()).unwrap_or_default();
        self.completa = puestos.contains(&n._NET_WM_STATE_FULLSCREEN);
        self.maximizada = puestos.contains(&n._NET_WM_STATE_MAXIMIZED_VERT)
            && puestos.contains(&n._NET_WM_STATE_MAXIMIZED_HORZ);
        Ok(())
    }

    /// GNOME vuelve a poner la barra de título después de dar el tamaño, y se lo descuenta.
    fn insistir(&mut self) -> Res<()> {
        let Some(([w, h], hasta, veces)) = self.pendiente else { return Ok(()) };
        if self.completa || self.maximizada || veces == 0 || Instant::now() > hasta {
            self.pendiente = None;
        } else if (w as usize, h as usize) != (self.medidas.ancho, self.medidas.alto) {
            self.pendiente = Some(([w, h], hasta, veces - 1));
            let l = ConfigureWindowAux::new().width(w as u32).height(h as u32);
            self.con.configure_window(self.ventana, &l)?;
        }
        Ok(())
    }

    fn tecla(&self, codigo: u8, estado: u16) -> Option<crate::evento::Tecla> {
        let codigo = codigo as u32;
        if let Some(t) = teclado::numerico(codigo.checked_sub(8)?) {
            return Some(t);
        }
        let por_tecla = self.simbolos.keysyms_per_keycode as usize;
        let desde =
            (codigo as usize).checked_sub(self.con.setup().min_keycode as usize)? * por_tecla;
        let s = self.simbolos.keysyms.get(desde..desde + por_tecla)?;
        let (grupo, mayusculas) = ((estado >> 13 & 3) as usize, (estado & 1) as usize);
        // Si en este idioma no hay nada que sirva, vale lo que tenga la tecla en el primero.
        [grupo * 2 + mayusculas, grupo * 2, mayusculas, 0]
            .into_iter()
            .find_map(|i| teclado::por_numero(*s.get(i)?))
    }

    /// Lo que cuenta quien arrastra algo sobre la ventana, según el protocolo XDND.
    fn arrastrar(&mut self, que: Atom, d: [u32; 5]) -> Res<()> {
        let n = &self.nombres;
        let desde = d[0];
        if que == n.XdndEnter {
            // Hasta tres tipos vienen en el mensaje; si hay más, están en la otra ventana.
            let trae = if d[1] & 1 == 0 {
                d[2..].contains(&n.ARCHIVOS)
            } else {
                let p =
                    self.con.get_property(false, desde, n.XdndTypeList, AtomEnum::ATOM, 0, 1024)?;
                // Pudo cerrarse en el medio.
                p.reply().is_ok_and(|p| p.value32().is_some_and(|mut v| v.any(|t| t == n.ARCHIVOS)))
            };
            self.arrastran = trae.then_some(desde);
        } else if que == n.XdndPosition {
            let acepta = self.arrastran == Some(desde);
            let accion = if acepta { n.XdndActionCopy } else { 0 };
            self.contestar(desde, n.XdndStatus, [self.ventana, acepta.into(), 0, 0, accion])?;
        } else if que == n.XdndLeave {
            self.arrastran = None;
        } else if que == n.XdndDrop {
            // Algunos escritorios avisan además que se fue: lo que ya se soltó no se pierde.
            if self.arrastran.take() == Some(desde) {
                self.soltaron = Some((desde, d[2]));
                let (v, cual) = (self.ventana, n.XdndSelection);
                self.con.convert_selection(v, cual, n.ARCHIVOS, n.ARCHIVOS, d[2])?;
            } else {
                self.contestar(desde, n.XdndFinished, [self.ventana, 0, 0, 0, 0])?;
            }
        }
        Ok(())
    }

    fn contestar(&self, a: Window, que: Atom, datos: [u32; 5]) -> Res<()> {
        let e = ClientMessageEvent::new(32, a, que, datos);
        self.con.send_event(false, a, EventMask::NO_EVENT, e)?;
        Ok(())
    }

    /// Lee la lista de archivos que soltaron. `hay`: pudieron entregarla.
    fn recibir(&mut self, hay: bool, llegaron: &mut Vec<Evento>) -> Res<()> {
        let (v, n) = (self.ventana, &self.nombres);
        let mut ruta = None;
        if hay {
            let largo = MAX_LISTA as u32 / 4;
            let p = self.con.get_property(false, v, n.ARCHIVOS, AtomEnum::ANY, 0, largo)?;
            let p = p.reply()?;
            // Todavía no llegó. Borrarla ahora podría llevarse lo que esté por llegar.
            if p.type_ == x11rb::NONE {
                return Ok(());
            }
            // Al borrarla, el otro programa sabe que puede mandar otro pedazo. Se reciben todos, aunque
            // alcance con el primero.
            self.con.delete_property(v, n.ARCHIVOS)?;
            if p.type_ == n.INCR {
                return Ok(());
            }
            ruta = elegir::de_lista(&p.value);
        }
        let Some((desde, cuando)) = self.soltaron.take() else { return Ok(()) };
        let (sirvio, accion) = if ruta.is_some() { (1, n.XdndActionCopy) } else { (0, 0) };
        self.contestar(desde, n.XdndFinished, [v, sirvio, accion, 0, 0])?;
        if ruta.is_some() {
            // Para que las flechas anden sin tener que hacer clic.
            self.pedir(n._NET_ACTIVE_WINDOW, [1, cuando, 0, 0, 0])?;
        }
        llegaron.extend(ruta.map(Evento::Archivo));
        Ok(())
    }

    /// Alguien quiere pegar.
    fn dar(&mut self, p: SelectionRequestEvent) -> Res<()> {
        let n = &self.nombres;
        // Los programas muy viejos no dicen dónde dejarlo.
        let donde = if p.property == x11rb::NONE { p.target } else { p.property };
        let (con, modo, atomo) = (&self.con, PropMode::REPLACE, AtomEnum::ATOM);
        let mut puesto = false;
        if let Some(o) = self.ofrecida.as_mut().filter(|_| p.selection == n.CLIPBOARD) {
            puesto = true;
            if p.target == n.TARGETS {
                let hay = [n.TARGETS, n.TIMESTAMP, n.IMAGEN];
                con.change_property32(modo, p.requestor, donde, atomo, &hay)?;
            } else if p.target == n.TIMESTAMP {
                con.change_property32(modo, p.requestor, donde, AtomEnum::INTEGER, &[o.desde])?;
            } else if p.target != n.IMAGEN {
                puesto = false;
            } else if let Some(png) = &o.png {
                if png.len() <= PEDAZO {
                    con.change_property8(modo, p.requestor, donde, n.IMAGEN, png)?;
                } else {
                    // Avisa cuando se llevan cada pedazo.
                    let a = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
                    con.change_window_attributes(p.requestor, &a)?;
                    con.change_property32(modo, p.requestor, donde, n.INCR, &[png.len() as u32])?;
                    self.entregas.retain(|e| (e.a, e.donde) != (p.requestor, donde));
                    let hasta = Instant::now() + PACIENCIA;
                    let (a, datos) = (p.requestor, png.clone());
                    self.entregas.push(Entrega { a, donde, datos, van: 0, hasta });
                }
            } else {
                o.esperan.push(p);
                return Ok(());
            }
        }
        let e = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: p.time,
            requestor: p.requestor,
            selection: p.selection,
            target: p.target,
            property: if puesto { donde } else { x11rb::NONE },
        };
        con.send_event(false, p.requestor, EventMask::NO_EVENT, e)?;
        Ok(())
    }

    /// Se llevaron un pedazo: va el que sigue. Uno vacío dice que no hay más.
    fn seguir_dando(&mut self, a: Window, donde: Atom) -> Res<()> {
        let Some(i) = self.entregas.iter().position(|e| (e.a, e.donde) == (a, donde)) else {
            return Ok(());
        };
        let e = &mut self.entregas[i];
        let hasta = (e.van + PEDAZO).min(e.datos.len());
        let pedazo = &e.datos[e.van..hasta];
        self.con.change_property8(PropMode::REPLACE, a, donde, self.nombres.IMAGEN, pedazo)?;
        let termino = pedazo.is_empty();
        (e.van, e.hasta) = (hasta, Instant::now() + PACIENCIA);
        if termino {
            self.entregas.remove(i);
        }
        Ok(())
    }

    fn atender(&mut self, e: Event, llegaron: &mut Vec<Evento>) -> Res<()> {
        let boton = |b: u8| match b {
            1 => Some(Boton::Izquierdo),
            3 => Some(Boton::Derecho),
            8 => Some(Boton::Atras),
            9 => Some(Boton::Adelante),
            _ => None,
        };
        match e {
            Event::SelectionRequest(p) => self.dar(p)?,
            // Otro programa copió algo.
            Event::SelectionClear(e) if e.selection == self.nombres.CLIPBOARD => {
                self.ofrecida = None;
            }
            Event::PropertyNotify(e) if e.window != self.ventana && e.state == Property::DELETE => {
                self.seguir_dando(e.window, e.atom)?;
            }
            // De la ventana anterior, si hubo que hacer otra.
            Event::Expose(e) if e.window != self.ventana => {}
            Event::PropertyNotify(e) if e.window != self.ventana => {}
            Event::Expose(e) if e.count == 0 => {
                self.expuesta = true;
                llegaron.push(Evento::Pintar);
            }
            Event::ShmCompletion(_) => self.leyendo = false,
            Event::ConfigureNotify(e) if e.window == self.ventana => {
                let nueva = (e.width.max(1) as usize, e.height.max(1) as usize);
                if nueva != (self.medidas.ancho, self.medidas.alto) {
                    (self.medidas.ancho, self.medidas.alto) = nueva;
                    llegaron.push(Evento::Medidas);
                }
                self.insistir()?;
            }
            Event::PropertyNotify(e) if e.atom == self.nombres._NET_WM_STATE => {
                self.leer_estado()?;
                llegaron.push(Evento::Medidas);
            }
            Event::MappingNotify(_) => {
                let (min, max) = (self.con.setup().min_keycode, self.con.setup().max_keycode);
                self.simbolos = self.con.get_keyboard_mapping(min, max - min + 1)?.reply()?;
            }
            Event::KeyPress(e) => {
                self.hora = e.time;
                let repetida = self.soltada.take() == Some((e.detail, e.time));
                let ctrl = e.state.contains(KeyButMask::CONTROL);
                if let Some(tecla) = self.tecla(e.detail, e.state.into()) {
                    llegaron.push(Evento::Tecla { tecla, ctrl, repetida });
                }
            }
            Event::KeyRelease(e) => self.soltada = Some((e.detail, e.time)),
            Event::ButtonPress(e) => {
                (self.mouse, self.hora) = ((e.root_x, e.root_y), e.time);
                llegaron.push(Evento::Mover((e.event_x as f64, e.event_y as f64)));
                llegaron.extend(match e.detail {
                    4 => Some(Evento::Rueda(1.0)),
                    5 => Some(Evento::Rueda(-1.0)),
                    b => boton(b).map(Evento::Apretar),
                });
            }
            Event::ButtonRelease(e) => {
                llegaron.push(Evento::Mover((e.event_x as f64, e.event_y as f64)));
                llegaron.extend(boton(e.detail).map(Evento::Soltar));
            }
            Event::MotionNotify(e) => {
                self.mouse = (e.root_x, e.root_y);
                llegaron.push(Evento::Mover((e.event_x as f64, e.event_y as f64)));
            }
            Event::LeaveNotify(_) => llegaron.push(Evento::Salir),
            Event::ClientMessage(e)
                if e.type_ == self.nombres.WM_PROTOCOLS
                    && e.data.as_data32()[0] == self.nombres.WM_DELETE_WINDOW =>
            {
                llegaron.push(Evento::Cerrar);
            }
            Event::ClientMessage(e) if e.format == 32 => {
                self.arrastrar(e.type_, e.data.as_data32())?;
            }
            // La lista de lo que soltaron ya está, o no hay ninguna.
            Event::SelectionNotify(e) if e.selection == self.nombres.XdndSelection => {
                self.recibir(e.property != x11rb::NONE, llegaron)?;
            }
            // Las largas llegan de a pedazos.
            Event::PropertyNotify(e)
                if e.atom == self.nombres.ARCHIVOS && e.state == Property::NEW_VALUE =>
            {
                self.recibir(true, llegaron)?;
            }
            // Nada de lo que falla después de crear la ventana impide seguir viendo fotos.
            Event::Error(e)
                if self.leyendo && e.extension_name.as_deref() == Some(shm::X11_EXTENSION_NAME) =>
            {
                eprintln!("X11: {e:?}");
                (self.leyendo, self.con_memoria) = (false, false);
                llegaron.push(Evento::Pintar);
            }
            _ => {}
        }
        Ok(())
    }
}

impl Ventana for X11 {
    fn medidas(&self) -> Medidas {
        self.medidas
    }

    fn es_completa(&self) -> bool {
        self.completa
    }

    fn esta_maximizada(&self) -> bool {
        self.maximizada
    }

    fn crear(&mut self, titulo: &str, color: [u8; 3]) -> Res<()> {
        let [x, y, ..] = if self.completa { self.monitor } else { self.lugar() };
        let (w, h) = (self.medidas.ancho as u16, self.medidas.alto as u16);
        (self.ventana, self.gc) = (self.con.generate_id()?, self.con.generate_id()?);
        let (con, n) = (&self.con, &self.nombres);
        let raiz =
            con.setup().roots.iter().find(|r| r.root == self.raiz).ok_or("no hay pantalla")?;
        self.color = color;
        // Si es traslúcida, hasta el primer cuadro no se ve nada.
        let [r, g, b] = color.map(u32::from);
        let fondo = if self.profundidad == 32 { 0 } else { r << 16 | g << 8 | b };
        let mut opciones =
            CreateWindowAux::new().background_pixel(fondo).border_pixel(0).event_mask(
                EventMask::EXPOSURE
                    | EventMask::KEY_PRESS
                    | EventMask::KEY_RELEASE
                    | EventMask::BUTTON_PRESS
                    | EventMask::BUTTON_RELEASE
                    | EventMask::POINTER_MOTION
                    | EventMask::LEAVE_WINDOW
                    | EventMask::PROPERTY_CHANGE
                    | EventMask::STRUCTURE_NOTIFY,
            );
        let mut visual = raiz.root_visual;
        // Con 30 bits por color hay que pedir aparte una de 24.
        if raiz.root_depth != self.profundidad {
            visual =
                self.visual(self.profundidad).ok_or("la pantalla no tiene color de 24 bits")?;
            let mapa = con.generate_id()?;
            con.create_colormap(ColormapAlloc::NONE, mapa, self.raiz, visual)?;
            opciones = opciones.colormap(mapa);
        }
        let clase = WindowClass::INPUT_OUTPUT;
        con.create_window(
            self.profundidad,
            self.ventana,
            self.raiz,
            x as i16,
            y as i16,
            w,
            h,
            0,
            clase,
            visual,
            &opciones,
        )?;
        con.create_gc(self.gc, self.ventana, &CreateGCAux::new().graphics_exposures(0))?;
        let modo = PropMode::REPLACE;
        let (v, atomo) = (self.ventana, AtomEnum::ATOM);
        con.change_property8(modo, v, AtomEnum::WM_CLASS, AtomEnum::STRING, b"zas\0Zas\0")?;
        con.change_property32(modo, v, n.WM_PROTOCOLS, atomo, &[n.WM_DELETE_WINDOW])?;
        const VERSION: u32 = 5;
        con.change_property32(modo, v, n.XdndAware, atomo, &[VERSION])?;
        con.change_property32(modo, v, n._NET_WM_PID, AtomEnum::CARDINAL, &[std::process::id()])?;
        con.change_property32(
            modo,
            v,
            n._NET_WM_WINDOW_TYPE,
            atomo,
            &[n._NET_WM_WINDOW_TYPE_NORMAL],
        )?;
        let mut estado = Vec::new();
        if self.completa {
            estado.push(n._NET_WM_STATE_FULLSCREEN);
        }
        if self.maximizada {
            estado.extend([n._NET_WM_STATE_MAXIMIZED_VERT, n._NET_WM_STATE_MAXIMIZED_HORZ]);
        }
        con.change_property32(modo, v, n._NET_WM_STATE, atomo, &estado)?;
        // Lugar y tamaño elegidos por la persona, y el mínimo.
        let mut medidas = [0u32; 18];
        medidas[0] = 1 | 2 | 16;
        (medidas[5], medidas[6]) = (MINIMO.0 as u32, MINIMO.1 as u32);
        con.change_property32(
            modo,
            v,
            AtomEnum::WM_NORMAL_HINTS,
            AtomEnum::WM_SIZE_HINTS,
            &medidas,
        )?;
        self.titular(titulo)?;
        self.con.map_window(self.ventana)?;
        self.con.flush()?;
        self.medidas.densidad = self.densidad().unwrap_or(1.0);
        Ok(())
    }

    fn traslucir(&mut self, si: bool) -> Res<()> {
        let bits = if si && self.detras() == Detras::Si { 32 } else { 24 };
        if std::mem::replace(&mut self.profundidad, bits) == bits || self.ventana == 0 {
            return Ok(());
        }
        // En X11 eso se decide al crear la ventana: hay que hacer otra, en el mismo lugar.
        self.recordar();
        let titulo = self.titulo.clone();
        self.con.free_gc(self.gc)?;
        self.con.destroy_window(self.ventana)?;
        (self.expuesta, self.leyendo, self.arrastran, self.soltaron) = (false, false, None, None);
        self.crear(&titulo, self.color)
    }

    fn es_traslucida(&self) -> bool {
        self.profundidad == 32
    }

    fn detras(&self) -> Detras {
        let quien = || self.con.get_selection_owner(self.mezclador).ok()?.reply().ok();
        let hay = self.visual(32).is_some() && quien().is_some_and(|q| q.owner != x11rb::NONE);
        if hay { Detras::Si } else { Detras::Nunca }
    }

    fn cambia_facil(&self) -> bool {
        false
    }

    fn mouse_al_abrir(&self) -> Option<(f64, f64)> {
        let [x, y, ..] = if self.completa { self.monitor } else { self.lugar() };
        Some(((self.mouse.0 as i32 - x) as f64, (self.mouse.1 as i32 - y) as f64))
    }

    fn eventos(&mut self, llegaron: &mut Vec<Evento>) -> Res<()> {
        self.con.flush()?;
        while let Some(e) = self.con.poll_for_event()? {
            self.atender(e, llegaron)?;
        }
        let ahora = Instant::now();
        self.entregas.retain(|e| ahora < e.hasta);
        self.con.flush()?;
        Ok(())
    }

    fn fd(&self) -> RawFd {
        self.con.stream().as_raw_fd()
    }

    fn plazo(&self) -> Option<Instant> {
        self.entregas.iter().map(|e| e.hasta).min()
    }

    fn lista(&self) -> bool {
        self.expuesta && !self.leyendo
    }

    fn lienzo(&mut self) -> Res<Option<Lienzo>> {
        let m = self.medidas;
        // Solo se pide cuando el servidor ya terminó con el anterior.
        while let Some((l, memoria)) = self.lienzos.pop() {
            if (l.ancho, l.alto) == (m.ancho, m.alto) {
                self.ultimo = memoria;
                return Ok(Some(l));
            }
            if memoria != 0 {
                self.con.shm_detach(memoria)?;
            }
        }
        let l = Lienzo::nuevo(m.ancho, m.alto, 0)?;
        self.ultimo = 0;
        if self.con_memoria {
            let memoria = self.con.generate_id()?;
            // En un servidor de otra computadora no se puede compartir memoria.
            let pedido = self.con.shm_attach_fd(memoria, l.archivo.try_clone()?, false);
            let anda = match pedido {
                Ok(p) if self.expuesta => p.check().is_ok(),
                p => p.is_ok(),
            };
            if anda {
                self.ultimo = memoria;
            } else {
                self.con_memoria = false;
            }
        }
        Ok(Some(l))
    }

    fn presentar(&mut self, l: Lienzo) -> Res<()> {
        let (w, h) = (l.ancho as u16, l.alto as u16);
        let formato = ImageFormat::Z_PIXMAP;
        if self.con_memoria && self.ultimo != 0 {
            self.con.shm_put_image(
                self.ventana,
                self.gc,
                w,
                h,
                0,
                0,
                w,
                h,
                0,
                0,
                self.profundidad,
                formato.into(),
                true,
                self.ultimo,
                0,
            )?;
            self.leyendo = true;
        } else {
            // De a pedazos: hay un tope para lo que se manda de una vez.
            let filas = ((self.con.maximum_request_bytes() - 64) / (l.ancho * 4)).max(1);
            for (i, p) in l.bytes().chunks(filas * l.ancho * 4).enumerate() {
                let alto = (p.len() / (l.ancho * 4)) as u16;
                let y = (i * filas) as i16;
                let (v, bits) = (self.ventana, self.profundidad);
                self.con.put_image(formato, v, self.gc, w, alto, 0, y, 0, bits, p)?;
            }
        }
        self.lienzos.push((l, self.ultimo));
        self.con.flush()?;
        Ok(())
    }

    fn asegurar(&mut self) -> Res<()> {
        Ok(self.con.sync()?)
    }

    fn titular(&mut self, titulo: &str) -> Res<()> {
        self.titulo = titulo.into();
        let (n, modo) = (&self.nombres, PropMode::REPLACE);
        self.con.change_property8(
            modo,
            self.ventana,
            n._NET_WM_NAME,
            n.UTF8_STRING,
            titulo.as_bytes(),
        )?;
        self.con.change_property8(
            modo,
            self.ventana,
            AtomEnum::WM_NAME,
            n.UTF8_STRING,
            titulo.as_bytes(),
        )?;
        Ok(())
    }

    fn poner_completa(&mut self, completa: bool) -> Res<()> {
        let n = &self.nombres;
        let agrandada = [n._NET_WM_STATE_MAXIMIZED_VERT, n._NET_WM_STATE_MAXIMIZED_HORZ];
        self.pedir(n._NET_WM_STATE, [completa.into(), n._NET_WM_STATE_FULLSCREEN, 0, 1, 0])?;
        if completa {
            self.recordar();
            self.volver_maximizada = self.maximizada;
            self.pendiente = None;
        } else {
            if self.maximizada && !self.volver_maximizada {
                // KDE agranda por su cuenta las ventanas que nacen del tamaño de la pantalla.
                self.pedir(self.nombres._NET_WM_STATE, [0, agrandada[0], agrandada[1], 1, 0])?;
            }
            // Si se abrió a pantalla completa, el escritorio no sabe a qué tamaño volver.
            let [x, y, w, h] = self.lugar();
            let l = ConfigureWindowAux::new().x(x).y(y).width(w as u32).height(h as u32);
            self.con.configure_window(self.ventana, &l)?;
            self.pendiente = Some(([w, h], Instant::now() + Duration::from_secs(1), 3));
        }
        self.completa = completa;
        Ok(())
    }

    fn alternar_maximizada(&mut self) -> Res<()> {
        let n = &self.nombres;
        self.pedir(
            n._NET_WM_STATE,
            [2, n._NET_WM_STATE_MAXIMIZED_VERT, n._NET_WM_STATE_MAXIMIZED_HORZ, 1, 0],
        )
    }

    fn minimizar(&mut self) -> Res<()> {
        Ok(())
    }

    fn mover(&mut self) -> Res<()> {
        const MOVER: u32 = 8;
        self.con.ungrab_pointer(x11rb::CURRENT_TIME)?;
        let (x, y) = (self.mouse.0 as i32 as u32, self.mouse.1 as i32 as u32);
        self.pedir(self.nombres._NET_WM_MOVERESIZE, [x, y, MOVER, 1, 1])
    }

    // La barra y los bordes los pone el escritorio.
    fn estirar(&mut self, _: Borde) -> Res<()> {
        Ok(())
    }

    fn cursor(&mut self, _: Option<Borde>) {}

    fn ofrecer(&mut self) -> Res<()> {
        if self.duena == 0 {
            self.duena = self.con.generate_id()?;
            let (clase, opciones) = (WindowClass::INPUT_ONLY, CreateWindowAux::new());
            let igual = x11rb::COPY_FROM_PARENT;
            self.con.create_window(
                0, self.duena, self.raiz, -1, -1, 1, 1, 0, clase, igual, &opciones,
            )?;
        }
        let (cual, desde) = (self.nombres.CLIPBOARD, self.hora);
        self.con.set_selection_owner(self.duena, cual, desde)?;
        let es_de_zas = self.con.get_selection_owner(cual)?.reply()?.owner == self.duena;
        self.ofrecida = es_de_zas.then_some(Ofrecida { desde, png: None, esperan: Vec::new() });
        Ok(())
    }

    fn entregar(&mut self, png: Option<Imagen>) -> Res<()> {
        let Some(o) = &mut self.ofrecida else { return Ok(()) };
        let esperan = std::mem::take(&mut o.esperan);
        if png.is_some() {
            o.png = png;
        } else {
            self.con.set_selection_owner(x11rb::NONE, self.nombres.CLIPBOARD, o.desde)?;
            self.ofrecida = None;
        }
        for p in esperan {
            self.dar(p)?;
        }
        Ok(())
    }

    fn ofrece(&self) -> bool {
        self.ofrecida.is_some() || !self.entregas.is_empty()
    }

    fn esconder(&mut self) -> Res<()> {
        // Todavía pueden llegar avisos sobre ella: con otro número, se ignoran.
        self.con.destroy_window(std::mem::take(&mut self.ventana))?;
        for (_, memoria) in self.lienzos.drain(..).filter(|l| l.1 != 0) {
            self.con.shm_detach(memoria)?;
        }
        self.con.flush()?;
        Ok(())
    }

    fn recordar(&self) {
        if self.completa || self.maximizada || self.ventana == 0 {
            return;
        }
        let lugar = || -> Res<(i32, i32)> {
            let p = self.con.translate_coordinates(self.ventana, self.raiz, 0, 0)?;
            let n = &self.nombres;
            let marco = self.con.get_property(
                false,
                self.ventana,
                n._NET_FRAME_EXTENTS,
                AtomEnum::CARDINAL,
                0,
                4,
            )?;
            let (p, marco) = (p.reply()?, marco.reply()?);
            let marco: Vec<u32> = marco.value32().map(|v| v.collect()).unwrap_or_default();
            let borde = |i: usize| marco.get(i).map_or(0, |b| *b as i32);
            Ok((p.dst_x as i32 - borde(0), p.dst_y as i32 - borde(2)))
        };
        if let Ok((x, y)) = lugar() {
            let m = self.medidas;
            preferencias::guardar_lugar(LUGAR, [x, y, m.ancho as i32, m.alto as i32]);
        }
    }

    fn nombre(&self) -> String {
        format!("x11:{:x}", self.ventana)
    }
}
