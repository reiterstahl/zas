//! HEIC y AVIF, con los decodificadores de Windows: son los que pagan sus patentes y aprovechan la
//! tarjeta gráfica. Se cargan recién con la primera foto que los necesita.

use crate::{dinamico, ventana};
use windows::Win32::Foundation::{
    WINCODEC_ERR_COMPONENTINITIALIZEFAILURE, WINCODEC_ERR_COMPONENTNOTFOUND,
};
use windows::Win32::Graphics::Imaging::*;
use windows::core::HRESULT;
use zas_nucleo::{DelSistema, Error, Formato, Mapa, Orientacion, Permiso, icc_de_heif, reservar};

/// Está la extensión de HEIF, pero no el códec de video que usa por dentro.
const SIN_TRANSFORMADOR: HRESULT = HRESULT(0xC00D_5212_u32 as i32);

/// Windows la entrega ya derecha, pero con los colores del archivo.
pub fn abrir(
    datos: &[u8],
    formato: Formato,
    permiso: Permiso,
) -> std::result::Result<DelSistema, Error> {
    let mapa = decodificar(datos, permiso).map_err(|f| match f {
        Fallo::Zas(e) => e,
        Fallo::Windows(e) => {
            ventana::registrar(&format!("{formato:?}: {e}"));
            match e.code() {
                WINCODEC_ERR_COMPONENTINITIALIZEFAILURE
                | WINCODEC_ERR_COMPONENTNOTFOUND
                | SIN_TRANSFORMADOR => Error::FaltaCodec(formato),
                _ => Error::Danada,
            }
        }
    })?;
    let opaca = mapa.bgrx.as_chunks::<4>().0.iter().fold(255, |o, p| o & p[3]) == 255;
    Ok(DelSistema { mapa, orientacion: Orientacion::NORMAL, icc: icc_de_heif(datos), opaca })
}

enum Fallo {
    Zas(Error),
    Windows(windows::core::Error),
}

impl From<windows::core::Error> for Fallo {
    fn from(e: windows::core::Error) -> Self {
        Self::Windows(e)
    }
}

fn decodificar(datos: &[u8], permiso: Permiso) -> std::result::Result<Mapa, Fallo> {
    // SAFETY: `datos` vive más que el flujo que lo lee, y `CopyPixels` recibe el largo del búfer.
    unsafe {
        let fabrica: IWICImagingFactory = dinamico::crear(&CLSID_WICImagingFactory)?;
        let flujo = fabrica.CreateStream()?;
        flujo.InitializeFromMemory(datos)?;
        let lector = fabrica.CreateDecoderFromStream(
            &flujo,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let cuadro = lector.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        cuadro.GetSize(&mut w, &mut h)?;
        let (ancho, alto) = (w as usize, h as usize);
        zas_nucleo::validar_dimensiones(ancho, alto).map_err(Fallo::Zas)?;
        reservar(permiso, ancho * alto * 4, (ancho, alto)).map_err(Fallo::Zas)?;
        let c = fabrica.CreateFormatConverter()?;
        c.Initialize(
            &cuadro,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut bgrx = vec![0u8; ancho * alto * 4];
        c.CopyPixels(std::ptr::null(), w * 4, &mut bgrx)?;
        Ok(Mapa { ancho, alto, bgrx })
    }
}
