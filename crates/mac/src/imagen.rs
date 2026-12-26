use objc2_core_foundation::CFRetained;
use objc2_core_graphics::*;
use std::ffi::c_void;
use std::ptr::{NonNull, null};
use zas_nucleo::Mapa;

/// La foto para Core Animation, sin copiar los píxeles: se liberan cuando macOS la suelta.
pub fn crear(mapa: Mapa) -> Option<CFRetained<CGImage>> {
    let Mapa { ancho, alto, bgrx } = mapa;
    let bytes = bgrx.len();
    let datos = bgrx.as_ptr();
    let info = Box::into_raw(Box::new(bgrx));
    let proveedor =
        unsafe { CGDataProvider::with_data(info.cast(), datos.cast(), bytes, Some(soltar)) }?;
    let srgb = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let formato =
        CGBitmapInfo(CGImageAlphaInfo::NoneSkipFirst.0 | CGImageByteOrderInfo::Order32Little.0);
    unsafe {
        CGImage::new(
            ancho,
            alto,
            8,
            32,
            ancho * 4,
            Some(&srgb),
            formato,
            Some(&proveedor),
            null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

unsafe extern "C-unwind" fn soltar(info: *mut c_void, _: NonNull<c_void>, _: usize) {
    drop(unsafe { Box::from_raw(info.cast::<Vec<u8>>()) });
}
