//! Con X11, o con Wayland a través de Xwayland.

use crate::memoria::Lienzo;
use crate::tiempos::Tiempos;
use std::error::Error;
use std::path::PathBuf;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::shm::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};
use zas_nucleo::{abrir, marca, nucleos};

const ESC: u8 = 9;

x11rb::atom_manager! {
    Nombres: PedidoDeNombres {
        WM_PROTOCOLS, WM_DELETE_WINDOW, UTF8_STRING,
        _NET_WM_NAME, _NET_WM_STATE, _NET_WM_STATE_FULLSCREEN,
    }
}

pub fn mostrar(ruta: PathBuf, mut tiempos: Tiempos) -> Result<(), Box<dyn Error>> {
    let (con, pantalla) = x11rb::connect(None)?;
    let nombres = Nombres::new(&con)?;
    let raiz = &con.setup().roots[pantalla];
    if raiz.root_depth != 24 {
        return Err(format!("la pantalla usa {} bits por color", raiz.root_depth).into());
    }
    let (ancho, alto) = (raiz.width_in_pixels, raiz.height_in_pixels);
    let destino = (ancho as usize, alto as usize);
    tiempos.marcar("conectado");
    let titulo = ruta.file_name().unwrap_or_default().to_string_lossy().into_owned() + " - Zas";
    let foto = std::thread::spawn(move || abrir(&ruta, destino, marca::TINTA, nucleos()));

    let (ventana, gc, memoria) = (con.generate_id()?, con.generate_id()?, con.generate_id()?);
    let [r, g, b] = marca::TINTA.map(u32::from);
    let opciones = CreateWindowAux::new()
        .background_pixel(r << 16 | g << 8 | b)
        .event_mask(EventMask::EXPOSURE | EventMask::KEY_PRESS | EventMask::STRUCTURE_NOTIFY);
    con.create_window(
        COPY_DEPTH_FROM_PARENT,
        ventana,
        raiz.root,
        0,
        0,
        ancho,
        alto,
        0,
        WindowClass::INPUT_OUTPUT,
        COPY_FROM_PARENT,
        &opciones,
    )?;
    con.create_gc(gc, ventana, &CreateGCAux::new().graphics_exposures(0))?;
    let nombres = nombres.reply()?;
    let modo = PropMode::REPLACE;
    con.change_property8(modo, ventana, AtomEnum::WM_CLASS, AtomEnum::STRING, b"zas\0Zas\0")?;
    con.change_property8(
        modo,
        ventana,
        nombres._NET_WM_NAME,
        nombres.UTF8_STRING,
        titulo.as_bytes(),
    )?;
    let completa = [nombres._NET_WM_STATE_FULLSCREEN];
    con.change_property32(modo, ventana, nombres._NET_WM_STATE, AtomEnum::ATOM, &completa)?;
    let cerrar = [nombres.WM_DELETE_WINDOW];
    con.change_property32(modo, ventana, nombres.WM_PROTOCOLS, AtomEnum::ATOM, &cerrar)?;
    con.map_window(ventana)?;
    con.flush()?;
    tiempos.marcar("ventana");

    let mut lienzo = Lienzo::nuevo(destino.0, destino.1)?;
    con.shm_attach_fd(memoria, lienzo.archivo.try_clone()?, true)?;
    let foto = foto.join().map_err(|_| "la lectura falló")?.map_err(|e| format!("{e:?}"))?;
    tiempos.marcar("foto");
    lienzo.pintar(&foto.mapa);
    tiempos.marcar("copiada");

    let (mut medida, mut entregada) = ((ancho, alto), false);
    loop {
        match con.wait_for_event()? {
            Event::ConfigureNotify(e) => medida = (e.width, e.height),
            Event::Expose(e) if e.count == 0 => {
                let centro = |ventana: u16, foto: u16| (ventana as i32 - foto as i32) / 2;
                con.shm_put_image(
                    ventana,
                    gc,
                    ancho,
                    alto,
                    0,
                    0,
                    ancho,
                    alto,
                    centro(medida.0, ancho) as i16,
                    centro(medida.1, alto) as i16,
                    24,
                    ImageFormat::Z_PIXMAP.into(),
                    false,
                    memoria,
                    0,
                )?;
                con.sync()?;
                if !entregada {
                    tiempos.marcar("entregada");
                    tiempos.guardar();
                    entregada = true;
                }
            }
            Event::KeyPress(e) if e.detail == ESC => return Ok(()),
            Event::ClientMessage(e) if e.data.as_data32()[0] == nombres.WM_DELETE_WINDOW => {
                return Ok(());
            }
            Event::Error(e) => return Err(format!("{e:?}").into()),
            _ => {}
        }
    }
}
