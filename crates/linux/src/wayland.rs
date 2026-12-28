//! Con Wayland, sin pasar por Xwayland.

use crate::memoria::Lienzo;
use crate::tiempos::Tiempos;
use std::error::Error;
use std::os::fd::AsFd;
use std::path::PathBuf;
use wayland_client::protocol::*;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols::xdg::xdg_output::zv1::client::{zxdg_output_manager_v1, zxdg_output_v1};
use zas_nucleo::{abrir, marca, nucleos};

const ESC: u32 = 1; // KEY_ESC, de linux/input-event-codes.h

#[derive(Default)]
struct Estado {
    compositor: Option<wl_compositor::WlCompositor>,
    memoria: Option<wl_shm::WlShm>,
    ventanas: Option<xdg_wm_base::XdgWmBase>,
    recortes: Option<wp_viewporter::WpViewporter>,
    pantalla: Option<wl_output::WlOutput>,
    medidas: Option<zxdg_output_manager_v1::ZxdgOutputManagerV1>,
    /// En píxeles, y si está girada.
    modo: Option<(usize, usize)>,
    acostada: bool,
    /// La pantalla y la ventana en las unidades de Wayland, que no son píxeles si hay escala.
    pantalla_logica: (i32, i32),
    medida: (i32, i32),
    configurada: bool,
    cerrar: bool,
}

impl Estado {
    /// Lo que ocupa la ventana. Sway no lo dice hasta después del primer cuadro: mientras tanto, vale la pantalla entera.
    fn destino(&self) -> Option<(i32, i32)> {
        [self.medida, self.pantalla_logica].into_iter().find(|&(w, h)| w > 0 && h > 0)
    }
}

pub fn mostrar(ruta: PathBuf, mut tiempos: Tiempos) -> Result<(), Box<dyn Error>> {
    let con = Connection::connect_to_env()?;
    let mut cola = con.new_event_queue();
    let q = cola.handle();
    con.display().get_registry(&q, ());
    let mut e = Estado::default();
    cola.roundtrip(&mut e)?;
    tiempos.marcar("conectado");
    let falta = |que: &str| format!("la sesión de Wayland no ofrece {que}");
    let superficie = e.compositor.as_ref().ok_or_else(|| falta("ventanas"))?.create_surface(&q, ());
    let ventanas = e.ventanas.as_ref().ok_or_else(|| falta("xdg-shell"))?;
    let marco = ventanas.get_xdg_surface(&superficie, &q, ());
    let ventana = marco.get_toplevel(&q, ());
    ventana.set_app_id("zas".into());
    let nombre = ruta.file_name().unwrap_or_default().to_string_lossy();
    ventana.set_title(format!("{nombre} - Zas"));
    ventana.set_fullscreen(None);
    superficie.commit();
    let recorte = e.recortes.as_ref().map(|r| r.get_viewport(&superficie, &q, ()));
    if let (Some(m), Some(p)) = (&e.medidas, &e.pantalla) {
        m.get_xdg_output(p, &q, ());
    }
    cola.roundtrip(&mut e)?;
    let (w, h) = e.modo.ok_or("no hay ninguna pantalla")?;
    let (ancho, alto) = if e.acostada { (h, w) } else { (w, h) };
    tiempos.marcar("ventana");

    let foto = std::thread::spawn(move || abrir(&ruta, (ancho, alto), marca::TINTA, nucleos()));
    let mut lienzo = Lienzo::nuevo(ancho, alto)?;
    let memoria = e.memoria.as_ref().ok_or_else(|| falta("memoria compartida"))?;
    let (w, h) = (ancho as i32, alto as i32);
    let pileta = memoria.create_pool(lienzo.archivo.as_fd(), w * h * 4, &q, ());
    let cuadro = pileta.create_buffer(0, w, h, w * 4, wl_shm::Format::Xrgb8888, &q, ());
    while !e.configurada {
        cola.blocking_dispatch(&mut e)?;
    }
    let foto = foto.join().map_err(|_| "la lectura falló")?.map_err(|e| format!("{e:?}"))?;
    tiempos.marcar("foto");
    lienzo.pintar(&foto.mapa);
    tiempos.marcar("copiada");
    // La foto está en píxeles de la pantalla: con esto, la escala no la vuelve borrosa.
    let mut puesto = e.destino();
    if let (Some(r), Some((w, h))) = (&recorte, puesto) {
        r.set_destination(w, h);
    }
    superficie.attach(Some(&cuadro), 0, 0);
    superficie.damage_buffer(0, 0, w, h);
    superficie.commit();
    cola.roundtrip(&mut e)?;
    tiempos.marcar("entregada");
    tiempos.guardar();
    while !e.cerrar {
        if let (Some(r), Some((w, h))) = (&recorte, e.destino())
            && puesto != Some((w, h))
        {
            r.set_destination(w, h);
            superficie.commit();
            puesto = Some((w, h));
        }
        cola.blocking_dispatch(&mut e)?;
    }
    Ok(())
}

impl Dispatch<wl_registry::WlRegistry, ()> for Estado {
    fn event(
        e: &mut Self,
        registro: &wl_registry::WlRegistry,
        evento: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global { name, interface, version } = evento else { return };
        if interface == wl_compositor::WlCompositor::interface().name {
            e.compositor = Some(registro.bind(name, version.min(4), q, ()));
        } else if interface == wl_shm::WlShm::interface().name {
            e.memoria = Some(registro.bind(name, 1, q, ()));
        } else if interface == xdg_wm_base::XdgWmBase::interface().name {
            e.ventanas = Some(registro.bind(name, 1, q, ()));
        } else if interface == wp_viewporter::WpViewporter::interface().name {
            e.recortes = Some(registro.bind(name, 1, q, ()));
        } else if interface == zxdg_output_manager_v1::ZxdgOutputManagerV1::interface().name {
            e.medidas = Some(registro.bind(name, 1, q, ()));
        } else if interface == wl_seat::WlSeat::interface().name {
            registro.bind::<wl_seat::WlSeat, _, _>(name, 1, q, ());
        } else if interface == wl_output::WlOutput::interface().name && e.pantalla.is_none() {
            e.pantalla = Some(registro.bind(name, 1, q, ()));
        }
    }
}

impl Dispatch<wl_output::WlOutput, ()> for Estado {
    fn event(
        e: &mut Self,
        _: &wl_output::WlOutput,
        evento: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_output::Transform as T;
        match evento {
            wl_output::Event::Mode { flags: WEnum::Value(f), width, height, .. }
                if f.contains(wl_output::Mode::Current) =>
            {
                e.modo = Some((width.max(1) as usize, height.max(1) as usize));
            }
            wl_output::Event::Geometry { transform: WEnum::Value(t), .. } => {
                e.acostada = matches!(t, T::_90 | T::_270 | T::Flipped90 | T::Flipped270);
            }
            _ => {}
        }
    }
}

impl Dispatch<zxdg_output_v1::ZxdgOutputV1, ()> for Estado {
    fn event(
        e: &mut Self,
        _: &zxdg_output_v1::ZxdgOutputV1,
        evento: zxdg_output_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zxdg_output_v1::Event::LogicalSize { width, height } = evento {
            e.pantalla_logica = (width, height);
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Estado {
    fn event(
        _: &mut Self,
        base: &xdg_wm_base::XdgWmBase,
        evento: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = evento {
            base.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for Estado {
    fn event(
        e: &mut Self,
        marco: &xdg_surface::XdgSurface,
        evento: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = evento {
            marco.ack_configure(serial);
            e.configurada = true;
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for Estado {
    fn event(
        e: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        evento: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match evento {
            xdg_toplevel::Event::Configure { width, height, .. } => e.medida = (width, height),
            xdg_toplevel::Event::Close => e.cerrar = true,
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for Estado {
    fn event(
        _: &mut Self,
        asiento: &wl_seat::WlSeat,
        evento: wl_seat::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(c) } = evento
            && c.contains(wl_seat::Capability::Keyboard)
        {
            asiento.get_keyboard(q, ());
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for Estado {
    fn event(
        e: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        evento: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        e.cerrar |= matches!(evento, wl_keyboard::Event::Key { key: ESC, .. });
    }
}

delegate_noop!(Estado: wl_compositor::WlCompositor);
delegate_noop!(Estado: wl_shm_pool::WlShmPool);
delegate_noop!(Estado: wp_viewporter::WpViewporter);
delegate_noop!(Estado: zxdg_output_manager_v1::ZxdgOutputManagerV1);
delegate_noop!(Estado: wp_viewport::WpViewport);
delegate_noop!(Estado: ignore wl_shm::WlShm);
delegate_noop!(Estado: ignore wl_surface::WlSurface);
delegate_noop!(Estado: ignore wl_buffer::WlBuffer);
