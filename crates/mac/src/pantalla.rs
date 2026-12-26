//! Mira la pantalla desde afuera y busca el bloque magenta de las fotos de prueba.

use objc2_core_foundation::*;
use objc2_core_graphics::*;

/// Una franja fina a mitad de altura, de lado a lado.
pub struct Pantalla {
    id: CGDirectDisplayID,
    franja: CGRect,
}

impl Pantalla {
    pub fn nueva() -> Self {
        let id = CGMainDisplayID();
        let todo = CGDisplayBounds(id);
        let franja = CGRect {
            origin: CGPoint { x: 0.0, y: (todo.size.height / 2.0).floor() },
            size: CGSize { width: todo.size.width, height: 2.0 },
        };
        Self { id, franja }
    }

    /// Qué parte del ancho de la pantalla es magenta, de 0 a 1.
    pub fn parte(&self) -> Result<f64, String> {
        let fila = self.fila()?;
        let puntos = fila.as_chunks::<4>().0;
        let magenta = puntos.iter().filter(|p| p[0] > 190 && p[1] < 90 && p[2] > 190).count();
        Ok(magenta as f64 / puntos.len().max(1) as f64)
    }

    /// Los píxeles de la franja, en BGRA.
    #[allow(deprecated)] // ScreenCaptureKit avisa por cuadros; para esto alcanza con mirar.
    pub fn fila(&self) -> Result<Vec<u8>, String> {
        let imagen = CGDisplayCreateImageForRect(self.id, self.franja)
            .ok_or("macOS no deja mirar la pantalla")?;
        let bytes = CGImage::width(Some(&imagen)) * 4;
        CGDataProvider::data(CGImage::data_provider(Some(&imagen)).as_deref())
            .and_then(|d| Some(unsafe { d.as_bytes_unchecked() }.get(..bytes)?.to_vec()))
            .ok_or("la captura vino vacía".into())
    }
}
