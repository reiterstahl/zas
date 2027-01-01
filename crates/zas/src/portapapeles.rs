//! Deja la imagen en el portapapeles de Windows, para pegarla en otro programa.

use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::core::w;
use zas_nucleo::Copia;

const CF_DIB: u32 = 8;

/// La imagen ya en memoria de Windows: solo falta entregarla.
pub struct Lista {
    /// Solo si tiene partes transparentes.
    png: Option<Bloque>,
    dib: Bloque,
}

impl Lista {
    pub fn nueva(c: &Copia) -> Option<Self> {
        let dib = Bloque::nuevo(c.largo_dib()?, |d| c.escribir_dib(d))?;
        let png = if c.es_opaca() {
            None
        } else {
            let datos = c.png()?;
            Some(Bloque::nuevo(datos.len(), |d| d.copy_from_slice(&datos))?)
        };
        Some(Self { png, dib })
    }

    /// Queda en manos de Windows: se puede pegar aunque Zas ya esté cerrado.
    pub fn entregar(self, hwnd: HWND) -> bool {
        // Otro programa puede tenerlo tomado un instante, como los que guardan un historial.
        let abierto = (0..10).any(|i| unsafe {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(20));
            }
            OpenClipboard(Some(hwnd)).is_ok()
        });
        if !abierto {
            return false;
        }
        unsafe {
            let puesta = EmptyClipboard().is_ok() && {
                // Primero el que más información lleva: muchos programas toman el primero que conocen.
                if let Some(png) = self.png {
                    png.entregar(RegisterClipboardFormatW(w!("PNG")));
                }
                self.dib.entregar(CF_DIB)
            };
            _ = CloseClipboard();
            puesta
        }
    }
}

/// Memoria que se le puede pasar a Windows.
struct Bloque(HGLOBAL);

// Es de quien la tiene: no depende del hilo que la pidió.
unsafe impl Send for Bloque {}

impl Bloque {
    fn nuevo(largo: usize, llenar: impl FnOnce(&mut [u8])) -> Option<Self> {
        unsafe {
            let b = Self(GlobalAlloc(GHND, largo).ok()?); // viene en cero
            let p = GlobalLock(b.0);
            if p.is_null() {
                return None;
            }
            llenar(std::slice::from_raw_parts_mut(p.cast(), largo));
            _ = GlobalUnlock(b.0);
            Some(b)
        }
    }

    /// Solo con el portapapeles abierto.
    fn entregar(self, formato: u32) -> bool {
        let puesto = unsafe { SetClipboardData(formato, Some(HANDLE(self.0.0))).is_ok() };
        if puesto {
            std::mem::forget(self); // ahora es de Windows
        }
        puesto
    }
}

impl Drop for Bloque {
    fn drop(&mut self) {
        unsafe { _ = GlobalFree(Some(self.0)) };
    }
}
