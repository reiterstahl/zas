//! El PNG se lee en orden. Mientras el lector llena una franja, otro hilo
//! convierte la anterior a BGRX y la reduce con los mismos pesos que reducir().

use super::{
    Decodificada, Error, Lector, MAX_PIXELES, Mapa, Orientacion, Paso, Permiso, apoyar_filas,
    encajar, paleta_cortada, reservar,
};
use crate::escalar::{Bordes, Reductor};
use std::sync::mpsc;

const FILAS: usize = 64;

pub(super) const FIRMA: [u8; 8] = *b"\x89PNG\r\n\x1a\n";

pub(super) fn abrir(
    datos: &[u8],
    destino: (usize, usize),
    giro: u8,
    fondo: Option<[u8; 3]>,
    permiso: Permiso,
) -> Result<Option<Decodificada>, Error> {
    // Solo RGB/RGBA de 8 bits, sin entrelazar. La cabecera real la valida png.
    if !matches!(datos.get(24..29), Some([8, 2 | 6, 0, 0, 0])) || paleta_cortada(datos) {
        return Ok(None);
    }
    // No abrir dos veces los PNG chicos, donde lanzar el hilo costaría más.
    let dimension = |i: usize| u32::from_be_bytes(datos[i..i + 4].try_into().unwrap()) as u64;
    if dimension(16) * dimension(20) < 256 * 1024 {
        return Ok(None);
    }
    let mut d = png::Decoder::new_with_limits(
        Lector::nuevo(datos, permiso),
        png::Limits { bytes: MAX_PIXELES * 4 },
    );
    d.set_transformations(png::Transformations::EXPAND);
    let error = |_| Error::Danada;
    let mut lector = d.read_info().map_err(error)?;
    let info = lector.info();
    let (w, h) = (info.width as usize, info.height as usize);
    crate::validar_dimensiones(w, h)?;
    let canales = match lector.output_color_type() {
        (png::ColorType::Rgb, png::BitDepth::Eight) => 3,
        (png::ColorType::Rgba, png::BitDepth::Eight) => 4,
        _ => return Ok(None),
    };
    // Con perfil y alfa, el orden de la conversión depende de si TODA la
    // imagen es opaca. En ese caso conservamos el camino de imagen completa.
    if w > 32768
        || h > 32768
        || info.interlaced
        || info.animation_control.is_some()
        || info.frame_control.is_some()
        || info.exif_metadata.is_some()
        || (canales == 4 && info.icc_profile.is_some())
    {
        return Ok(None);
    }
    let max = Orientacion::NORMAL.girar(giro).dimensiones(destino.0, destino.1);
    let (ancho, alto) = encajar(w, h, max.0, max.1);
    let paso = w * canales;
    let tamano = paso * FILAS;
    let auxiliar = if canales == 3 { FILAS * w * 4 } else { 0 };
    let icc = info.icc_profile.as_deref().map(<[u8]>::to_vec);
    reservar(permiso, ancho * alto * 4 + 2 * tamano + auxiliar, (w, h))?;
    let mut mapa = Mapa { ancho, alto, bgrx: vec![0; ancho * alto * 4] };
    std::thread::scope(|s| -> Result<(), Error> {
        // Dos únicos búferes. Dejan de circular si se cancela o hay un error.
        let (devolver, libres) = mpsc::channel();
        let (enviar, llenos) = mpsc::channel::<Vec<u8>>();
        for _ in 0..2 {
            devolver.send(vec![0; tamano]).unwrap();
        }
        let salida = &mut mapa.bgrx;
        s.spawn(move || {
            let reductor =
                (w != ancho || h != alto).then(|| Reductor::nuevo((w, h), (ancho, alto)));
            let bordes = Bordes::default();
            let mut temporal = vec![0; auxiliar];
            for y in (0..h).step_by(FILAS) {
                let Ok(mut franja) = llenos.recv() else { return };
                let n = FILAS.min(h - y) * w;
                let pixeles = if canales == 3 {
                    let bgrx = &mut temporal[..n * 4];
                    for (p, &[r, g, b]) in
                        bgrx.as_chunks_mut::<4>().0.iter_mut().zip(franja.as_chunks::<3>().0)
                    {
                        *p = [b, g, r, 255];
                    }
                    bgrx
                } else {
                    let bgrx = &mut franja[..n * 4];
                    let mut opaca = 255;
                    for p in bgrx.as_chunks_mut::<4>().0 {
                        p.swap(0, 2);
                        opaca &= p[3];
                    }
                    if opaca != 255
                        && let Some(fondo) = fondo
                    {
                        apoyar_filas(bgrx, fondo);
                    }
                    bgrx
                };
                if let Some(r) = &reductor {
                    let inicio = r.filas_antes_de(y) * ancho * 4;
                    r.franja(pixeles, y, &mut salida[inicio..], &bordes);
                } else {
                    let inicio = y * w * 4;
                    salida[inicio..inicio + pixeles.len()].copy_from_slice(pixeles);
                }
                _ = devolver.send(franja);
            }
            if let Some(r) = reductor {
                r.cerrar((0..h).step_by(FILAS), salida, bordes);
            }
        });
        for y in (0..h).step_by(FILAS) {
            if !permiso(Paso::Seguir) {
                return Err(Error::Cancelada);
            }
            let mut v = libres.recv().map_err(|_| Error::Danada)?;
            for fila in v.chunks_exact_mut(paso).take(FILAS.min(h - y)) {
                lector.read_row(fila).map_err(error)?.ok_or(Error::Danada)?;
            }
            enviar.send(v).map_err(|_| Error::Danada)?;
        }
        // Al pedir la siguiente fila se termina de validar el último IDAT.
        if lector.next_row().map_err(error)?.is_some() {
            return Err(Error::Danada);
        }
        Ok(())
    })?;
    Ok(Some((mapa, (w, h), Orientacion::NORMAL, icc)))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::foto::interpretar;
    use crate::permiso::siempre;
    use std::cell::Cell;

    fn muestra(color: png::ColorType) -> Vec<u8> {
        let mut datos = Vec::new();
        let mut e = png::Encoder::new(&mut datos, 777, 513);
        e.set_color(color);
        let pixeles: Vec<u8> =
            (0..777 * 513 * color.samples()).map(|i| (i ^ (i / 731) ^ (i / 4099)) as u8).collect();
        e.write_header().unwrap().write_image_data(&pixeles).unwrap();
        datos
    }

    #[test]
    fn coincide_con_la_imagen_entera_incluso_en_los_bordes() {
        let fondo = [17, 34, 93];
        for color in [png::ColorType::Rgb, png::ColorType::Rgba] {
            let datos = muestra(color);
            for (destino, giro) in [((800, 600), 0), ((329, 257), 0), ((227, 429), 1), ((2, 1), 3)]
            {
                let (m, _, _, _) =
                    abrir(&datos, destino, giro, Some(fondo), &siempre).unwrap().unwrap();
                let original =
                    interpretar(&datos, destino, fondo, giro, true, 1, &siempre).unwrap();
                let m = Orientacion::NORMAL.girar(giro).aplicar(m, 1);
                assert_eq!((m.ancho, m.alto), (original.mapa.ancho, original.mapa.alto));
                assert!(m.bgrx == original.mapa.bgrx);
            }
        }
    }

    #[test]
    fn un_error_o_cancelacion_suelta_al_otro_hilo() {
        let datos = muestra(png::ColorType::Rgb);
        let destino = (200, 200);
        let prueba = |d: &[u8], p: Permiso| abrir(d, destino, 0, Some([0; 3]), p).map(|_| ());
        assert!(prueba(&datos[..datos.len() / 2], &siempre).is_err());
        assert_eq!(
            prueba(&datos, &|paso| !matches!(paso, Paso::Decodificar(_))),
            Err(Error::Cancelada)
        );
        let n = Cell::new(0usize);
        let contar = |_: Paso| {
            n.set(n.get() + 1);
            true
        };
        prueba(&datos, &contar).unwrap();
        let faltan = Cell::new(n.get() / 2);
        assert!(
            prueba(&datos, &|_| {
                faltan.set(faltan.get().saturating_sub(1));
                faltan.get() != 0
            })
            .is_err()
        );
    }
}
