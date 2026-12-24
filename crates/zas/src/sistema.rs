//! HEIC y AVIF, con los decodificadores de Windows: son los que pagan sus patentes y aprovechan la
//! tarjeta gráfica. Se cargan recién con la primera foto que los necesita.

use crate::{dinamico, ventana};
use std::ffi::c_void;
use windows::Win32::Foundation::{
    WINCODEC_ERR_COMPONENTINITIALIZEFAILURE, WINCODEC_ERR_COMPONENTNOTFOUND,
};
use windows::Win32::Graphics::Imaging::*;
use windows::core::{GUID, HRESULT, Interface, Result, s, w};
use zas_nucleo::{Error, Formato, Mapa};

/// Está la extensión de HEIF, pero no el códec de video que usa por dentro.
const SIN_TRANSFORMADOR: HRESULT = HRESULT(0xC00D_5212_u32 as i32);
const MAX_PIXELES: u64 = 256 * 1024 * 1024;

/// Windows la entrega ya derecha, pero con los colores del archivo.
pub fn abrir(datos: &[u8], fondo: [u8; 3]) -> std::result::Result<Mapa, Error> {
    let formato = formato(datos).ok_or(Error::Danada)?;
    decodificar(datos, fondo).map_err(|f| match f {
        Fallo::MuyGrande(w, h) => Error::MuyGrande(w as usize, h as usize),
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
    MuyGrande(u32, u32),
    Windows(windows::core::Error),
}

impl From<windows::core::Error> for Fallo {
    fn from(e: windows::core::Error) -> Self {
        Self::Windows(e)
    }
}

fn decodificar(datos: &[u8], fondo: [u8; 3]) -> std::result::Result<Mapa, Fallo> {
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
            return Err(Fallo::MuyGrande(w, h));
        }
        let c = fabrica.CreateFormatConverter()?;
        c.Initialize(
            &cuadro,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let (ancho, alto) = (w as usize, h as usize);
        let mut bgrx = vec![0u8; ancho * alto * 4];
        c.CopyPixels(std::ptr::null(), w * 4, &mut bgrx)?;
        apoyar(&mut bgrx, fondo);
        Ok(Mapa { ancho, alto, bgrx })
    }
}

/// Apoya sobre el fondo las partes transparentes. Los colores ya vienen multiplicados por su alfa.
fn apoyar(bgrx: &mut [u8], [r, g, b]: [u8; 3]) {
    for p in bgrx.as_chunks_mut::<4>().0 {
        let falta = 255 - p[3] as u32;
        if falta > 0 {
            for (c, f) in p.iter_mut().zip([b, g, r]) {
                *c = (*c as u32 + (f as u32 * falta + 127) / 255).min(255) as u8;
            }
            p[3] = 255;
        }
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
