use objc2_core_foundation::CFRetained;
use objc2_core_graphics::*;
use std::ffi::c_void;
use std::ptr::{NonNull, null};
use std::sync::Arc;
use zas_nucleo::Mapa;

pub type Imagen = CFRetained<CGImage>;

/// La foto para Core Animation, sin copiar los píxeles: `dueno` vive hasta que macOS la suelta.
pub fn crear<T: Send + Sync + 'static>(dueno: Arc<T>, mapa: fn(&T) -> &Mapa) -> Option<Imagen> {
    let Mapa { ancho, alto, ref bgrx } = *mapa(&dueno);
    let (datos, bytes) = (bgrx.as_ptr(), bgrx.len());
    let info = Arc::into_raw(dueno).cast_mut();
    let proveedor =
        unsafe { CGDataProvider::with_data(info.cast(), datos.cast(), bytes, Some(soltar::<T>)) }?;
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
            true,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

unsafe extern "C-unwind" fn soltar<T>(info: *mut c_void, _: NonNull<c_void>, _: usize) {
    drop(unsafe { Arc::from_raw(info.cast_const().cast::<T>()) });
}
