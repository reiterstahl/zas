//! Memoria compartida con quien maneja la pantalla: la foto se escribe una sola vez.

use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use zas_nucleo::{Mapa, marca};

pub struct Lienzo {
    pub archivo: OwnedFd,
    pub ancho: usize,
    pub alto: usize,
    pixeles: *mut u8,
}

impl Lienzo {
    pub fn nuevo(ancho: usize, alto: usize) -> io::Result<Self> {
        let fd = unsafe { libc::memfd_create(c"zas".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let archivo = File::from(unsafe { OwnedFd::from_raw_fd(fd) });
        let bytes = ancho * alto * 4;
        archivo.set_len(bytes as u64)?;
        let uso = libc::PROT_READ | libc::PROT_WRITE;
        let p = unsafe {
            libc::mmap(std::ptr::null_mut(), bytes, uso, libc::MAP_SHARED, archivo.as_raw_fd(), 0)
        };
        if p == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { archivo: archivo.into(), ancho, alto, pixeles: p.cast() })
    }

    pub fn bytes(&self) -> usize {
        self.ancho * self.alto * 4
    }

    /// La foto en el centro y, alrededor, el fondo.
    pub fn pintar(&mut self, foto: &Mapa) {
        let destino = unsafe { std::slice::from_raw_parts_mut(self.pixeles, self.bytes()) };
        let (ancho, alto) = (foto.ancho.min(self.ancho), foto.alto.min(self.alto));
        let (x, y) = ((self.ancho - ancho) / 2, (self.alto - alto) / 2);
        let [r, g, b] = marca::TINTA;
        for (i, fila) in destino.chunks_exact_mut(self.ancho * 4).enumerate() {
            let (izquierda, resto) = fila.split_at_mut(x * 4);
            let (medio, derecha) = resto.split_at_mut(ancho * 4);
            izquierda.as_chunks_mut::<4>().0.fill([b, g, r, 255]);
            derecha.as_chunks_mut::<4>().0.fill([b, g, r, 255]);
            if (y..y + alto).contains(&i) {
                medio.copy_from_slice(&foto.bgrx[(i - y) * foto.ancho * 4..][..ancho * 4]);
            } else {
                medio.as_chunks_mut::<4>().0.fill([b, g, r, 255]);
            }
        }
    }
}

impl Drop for Lienzo {
    fn drop(&mut self) {
        unsafe { libc::munmap(self.pixeles.cast(), self.bytes()) };
    }
}
