//! Solo el VP8 opaco y estático. Los demás WebP conservan su decodificador,
//! y la orientación, el perfil y la reducción siguen a cargo de Zas.

use super::{Error, Mapa, Paso, Permiso};
use libwebp_sys::VP8StatusCode::{VP8_STATUS_OK, VP8_STATUS_SUSPENDED};
use libwebp_sys::{
    WEBP_CSP_MODE, WebPDecoderConfig, WebPGetFeatures, WebPIDecode, WebPIDecoder, WebPIDelete,
    WebPIUpdate, WebPRGBABuffer,
};

struct Decoder(*mut WebPIDecoder);

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: el puntero salió de WebPIDecode y esta es su única liberación.
        unsafe { WebPIDelete(self.0) }
    }
}

/// La cabecera ya pasó por image, los límites de tamaño y el permiso de memoria.
/// Devuelve None para que image se ocupe de los casos que no aceleramos.
pub(super) fn decodificar(
    datos: &[u8],
    (ancho, alto): (usize, usize),
    permiso: Permiso,
) -> Result<Option<Mapa>, Error> {
    por_bloques(datos, (ancho, alto), permiso, 32 * 1024)
}

fn por_bloques(
    datos: &[u8],
    (ancho, alto): (usize, usize),
    permiso: Permiso,
    bloque: usize,
) -> Result<Option<Mapa>, Error> {
    let mut config = WebPDecoderConfig::new().map_err(|_| Error::Danada)?;
    // SAFETY: datos es la entrada completa y config.input tiene la versión de la biblioteca.
    let estado = unsafe { WebPGetFeatures(datos.as_ptr(), datos.len(), &mut config.input) };
    let f = config.input;
    if estado != VP8_STATUS_OK || f.format != 1 || f.has_alpha != 0 || f.has_animation != 0 {
        return Ok(None);
    }
    if (f.width as usize, f.height as usize) != (ancho, alto) {
        return Err(Error::Danada);
    }

    let mut bgrx = vec![0; ancho * alto * 4];
    config.options.use_threads = 1;
    config.output.colorspace = WEBP_CSP_MODE::MODE_BGRA;
    config.output.is_external_memory = 1;
    config.output.u.RGBA =
        WebPRGBABuffer { rgba: bgrx.as_mut_ptr(), stride: (ancho * 4) as i32, size: bgrx.len() };
    // SAFETY: la configuración y el búfer externo viven hasta después de soltar
    // el decodificador. No se mueven ni se accede a ellos durante la decodificación.
    let ptr = unsafe { WebPIDecode(datos.as_ptr(), datos.len(), &mut config) };
    if ptr.is_null() {
        return Err(Error::Danada);
    }
    let decoder = Decoder(ptr);
    // WebPIUpdate toma prefijos del mismo archivo sin volver a copiarlos.
    // Entre bloques se puede cancelar incluso si ya se leyó todo el archivo.
    let mut fin = 0;
    while fin < datos.len() {
        if !permiso(Paso::Seguir) {
            return Err(Error::Cancelada);
        }
        fin = (fin + bloque).min(datos.len());
        // SAFETY: los prefijos crecen y datos permanece intacto hasta WebPIDelete.
        match unsafe { WebPIUpdate(decoder.0, datos.as_ptr(), fin) } {
            VP8_STATUS_OK => {
                drop(decoder);
                return Ok(Some(Mapa { ancho, alto, bgrx }));
            }
            VP8_STATUS_SUSPENDED => {}
            _ => return Err(Error::Danada),
        }
    }
    Err(Error::Danada)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::cell::Cell;

    const FOTO: &[u8] = include_bytes!("../../../../fuzz/semillas/abrir/a.webp");

    #[test]
    fn incremental_coincide_con_image() {
        let referencia = image::load_from_memory(FOTO).unwrap().into_rgba8();
        let (esperada, _) = super::super::a_mapa(referencia);
        for bloque in [64, 127, 32768] {
            let mapa = por_bloques(FOTO, (40, 30), &|_| true, bloque).unwrap().unwrap();
            assert_eq!(mapa.bgrx, esperada.bgrx);
        }
    }

    #[test]
    fn respeta_la_reserva_y_cancela_entre_bloques() {
        let negar = |paso: Paso| !matches!(paso, Paso::Decodificar(_));
        let r = super::super::otros_formatos(FOTO, Some([0; 3]), &negar);
        assert_eq!(r.err(), Some(Error::Cancelada));
        let llamadas = Cell::new(0);
        let cancelar = |_: Paso| {
            llamadas.set(llamadas.get() + 1);
            llamadas.get() == 1
        };
        assert_eq!(por_bloques(FOTO, (40, 30), &cancelar, 64).err(), Some(Error::Cancelada));
        assert_eq!(llamadas.get(), 2);
        assert!(decodificar(FOTO, (41, 30), &|_| true).is_err());
    }

    #[test]
    fn conserva_el_decodificador_de_animaciones_y_sin_perdida() {
        for datos in [
            &include_bytes!("../../../../fuzz/semillas/abrir/l.webp")[..],
            &include_bytes!("../../../../fuzz/semillas/abrir/mueve.webp")[..],
        ] {
            assert!(decodificar(datos, (40, 30), &|_| true).unwrap().is_none());
        }
    }
}
