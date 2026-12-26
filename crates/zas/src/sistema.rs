//! HEIC y AVIF, con los decodificadores de Windows: son los que pagan sus patentes y aprovechan la
//! tarjeta gráfica. Se cargan recién con la primera foto que los necesita.

use crate::{dinamico, ventana};
use std::ffi::c_void;
use windows::Win32::Foundation::{
    WINCODEC_ERR_COMPONENTINITIALIZEFAILURE, WINCODEC_ERR_COMPONENTNOTFOUND,
};
use windows::Win32::Graphics::Imaging::*;
use windows::core::{GUID, HRESULT, Interface, Result, s, w};
use zas_nucleo::{DelSistema, Error, Formato, Mapa, Orientacion, Permiso, icc_de_heif, reservar};

/// Está la extensión de HEIF, pero no el códec de video que usa por dentro.
const SIN_TRANSFORMADOR: HRESULT = HRESULT(0xC00D_5212_u32 as i32);
const MAX_PIXELES: u64 = 256 * 1024 * 1024;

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
        let fabrica = fabrica()?;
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
        if w as u64 * h as u64 > MAX_PIXELES {
            return Err(Fallo::Zas(Error::MuyGrande(w as usize, h as usize)));
        }
        let (ancho, alto) = (w as usize, h as usize);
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

unsafe fn fabrica() -> Result<IWICImagingFactory> {
    type Iniciar = unsafe extern "system" fn(*const c_void, u32) -> HRESULT;
    type Crear = unsafe extern "system" fn(
        *const GUID,
        *mut c_void,
        u32,
        *const GUID,
        *mut *mut c_void,
    ) -> HRESULT;
    const EN_CUALQUIER_HILO: u32 = 0; // COINIT_MULTITHREADED
    const EN_EL_PROCESO: u32 = 1; // CLSCTX_INPROC_SERVER
    unsafe {
        let iniciar: Iniciar =
            std::mem::transmute(dinamico::funcion(w!("ole32.dll"), s!("CoInitializeEx"))?);
        let crear: Crear =
            std::mem::transmute(dinamico::funcion(w!("ole32.dll"), s!("CoCreateInstance"))?);
        // Repetirlo en el mismo hilo no hace nada.
        _ = iniciar(std::ptr::null(), EN_CUALQUIER_HILO);
        let mut p = std::ptr::null_mut();
        let que = &CLSID_WICImagingFactory;
        crear(que, std::ptr::null_mut(), EN_EL_PROCESO, &IWICImagingFactory::IID, &mut p).ok()?;
        Ok(IWICImagingFactory::from_raw(p))
    }
}
