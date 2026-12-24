//! HEIC y AVIF, con los decodificadores de Windows: son los que pagan sus patentes y aprovechan la
//! tarjeta gráfica. Se cargan recién con la primera foto que los necesita.

use crate::{dinamico, ventana};
use std::ffi::c_void;
use windows::Win32::Foundation::{
    WINCODEC_ERR_COMPONENTINITIALIZEFAILURE, WINCODEC_ERR_COMPONENTNOTFOUND,
};
use windows::Win32::Graphics::Imaging::*;
use windows::core::{GUID, HRESULT, Interface, Result, s, w};
use zas_nucleo::{Error, Formato, Mapa, Permiso, reservar};

/// Está la extensión de HEIF, pero no el códec de video que usa por dentro.
const SIN_TRANSFORMADOR: HRESULT = HRESULT(0xC00D_5212_u32 as i32);
const MAX_PIXELES: u64 = 256 * 1024 * 1024;

/// Windows la entrega ya derecha, pero con los colores del archivo.
pub fn abrir(datos: &[u8], permiso: Permiso) -> std::result::Result<Mapa, Error> {
    let formato = formato(datos).ok_or(Error::Danada)?;
    decodificar(datos, permiso).map_err(|f| match f {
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
    })
}

/// Las marcas al comienzo del archivo dicen qué hay adentro.
fn formato(datos: &[u8]) -> Option<Formato> {
    let largo = u32::from_be_bytes(datos.get(..4)?.try_into().ok()?) as usize;
    if datos.get(4..8)? != b"ftyp" {
        return None;
    }
    let marcas = datos.get(8..largo.clamp(8, 256).min(datos.len()))?;
    let tiene = |m: &[&[u8; 4]]| marcas.as_chunks::<4>().0.iter().any(|x| m.contains(&x));
    if tiene(&[b"avif", b"avis"]) {
        Some(Formato::Avif)
    } else if tiene(&[b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1"]) {
        Some(Formato::Heic)
    } else {
        None
    }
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
