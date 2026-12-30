//! Memoria compartida con quien maneja la pantalla: la foto se escribe una sola vez.

use crate::evento::Medidas;
use crate::pintar::{Area, Fondo};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::{Condvar, Mutex, MutexGuard};
use zas_nucleo::{Mapa, Parte};

pub struct Lienzo {
    pub archivo: OwnedFd,
    pub ancho: usize,
    pub alto: usize,
    /// Las primeras filas, que son de la barra de título.
    barra: usize,
    fondo: Fondo,
    /// Para que la ventana sepa cuál es.
    pub numero: u32,
    pixeles: *mut u8,
}

impl Lienzo {
    pub fn nuevo(ancho: usize, alto: usize, numero: u32) -> io::Result<Self> {
        let fd = unsafe { libc::memfd_create(c"zas".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let archivo = File::from(unsafe { OwnedFd::from_raw_fd(fd) });
        let bytes = ancho * alto * 4;
        archivo.set_len(bytes as u64)?;
        let uso = libc::PROT_READ | libc::PROT_WRITE;
        // Sin MAP_POPULATE: pedir toda la memoria junta frena a los hilos que decodifican la foto.
        let p = unsafe {
            libc::mmap(std::ptr::null_mut(), bytes, uso, libc::MAP_SHARED, archivo.as_raw_fd(), 0)
        };
        if p == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        let fondo = Fondo::nuevo([0; 3], 1.0);
        Ok(Self {
            archivo: archivo.into(),
            ancho,
            alto,
            barra: 0,
            fondo,
            numero,
            pixeles: p.cast(),
        })
    }

    /// La misma memoria sirve con barra o sin ella, y con cualquier fondo.
    pub fn con(mut self, barra: usize, fondo: Fondo) -> Self {
        (self.barra, self.fondo) = (barra.min(self.alto), fondo);
        self
    }

    pub fn sirve(&self, m: &Medidas, fondo: Fondo) -> bool {
        (self.ancho, self.alto, self.barra, self.fondo) == (m.ancho, m.alto, m.barra, fondo)
    }

    pub fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.pixeles, self.ancho * self.alto * 4) }
    }

    /// Lo que no es igual en los dos: izquierda, arriba, ancho y alto. Nada si son de otra medida.
    pub fn diferencia(&self, otro: &Self) -> Option<[usize; 4]> {
        if (self.ancho, self.alto) != (otro.ancho, otro.alto) {
            return None;
        }
        let paso = self.ancho * 4;
        let filas = || self.bytes().chunks_exact(paso).zip(otro.bytes().chunks_exact(paso));
        let Some(arriba) = filas().position(|(a, b)| a != b) else { return Some([0; 4]) };
        let abajo = self.alto - filas().rev().position(|(a, b)| a != b)?;
        let (mut desde, mut hasta) = (self.ancho, 0);
        for (a, b) in filas().take(abajo).skip(arriba) {
            // Solo importa lo que agrande el rectángulo.
            let (a, b) = (a.as_chunks::<4>().0, b.as_chunks::<4>().0);
            if a[..desde] != b[..desde] {
                desde = a.iter().zip(b).position(|(a, b)| a != b)?;
            }
            if a[hasta..] != b[hasta..] {
                hasta = self.ancho - a.iter().zip(b).rev().position(|(a, b)| a != b)?;
            }
        }
        Some([desde, arriba, hasta - desde, abajo - arriba])
    }

    fn partes(&mut self) -> (&mut [u8], &mut [u8]) {
        let todos =
            unsafe { std::slice::from_raw_parts_mut(self.pixeles, self.ancho * self.alto * 4) };
        todos.split_at_mut(self.barra * self.ancho * 4)
    }

    /// Donde va la foto.
    pub fn interior(&mut self) -> Area<'_> {
        let (ancho, alto, fondo) = (self.ancho, self.alto - self.barra, self.fondo);
        Area { ancho, alto, fondo, pixeles: self.partes().1 }
    }

    pub fn cabecera(&mut self) -> Area<'_> {
        let (ancho, alto, fondo) = (self.ancho, self.barra, self.fondo);
        Area { ancho, alto, fondo, pixeles: self.partes().0 }
    }

    /// Dónde empieza una foto de ese tamaño puesta en el centro, si entra.
    fn lugar(&self, (ancho, alto): (usize, usize)) -> Option<(usize, usize)> {
        let libre = |hay: usize, foto: usize| hay.checked_sub(foto).map(|l| l / 2);
        Some((libre(self.ancho, ancho)?, libre(self.alto - self.barra, alto)?))
    }

    /// Algunas filas de la foto, desde la `y`.
    fn poner(&mut self, foto: (usize, usize), y: usize, pixeles: &[u8]) -> bool {
        let Some((x, arriba)) = self.lugar(foto) else { return false };
        let (bytes, paso, tapar) = (foto.0 * 4, self.ancho * 4, !self.fondo.es_opaco());
        let filas = self.partes().1.chunks_exact_mut(paso).skip(arriba + y);
        for (fila, de) in filas.zip(pixeles.chunks_exact(bytes)) {
            let fila = &mut fila[x * 4..][..bytes];
            fila.copy_from_slice(de);
            if tapar {
                fila.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
            }
        }
        true
    }

    /// El fondo, alrededor de la foto.
    fn rodear(&mut self, foto: (usize, usize)) {
        let Some((x, y)) = self.lugar(foto) else { return };
        let (paso, tinta) = (self.ancho * 4, self.fondo.0);
        for (i, fila) in self.partes().1.chunks_exact_mut(paso).enumerate() {
            let fila = fila.as_chunks_mut::<4>().0;
            if (y..y + foto.1).contains(&i) {
                fila[..x].fill(tinta);
                fila[x + foto.0..].fill(tinta);
            } else {
                fila.fill(tinta);
            }
        }
    }
}

// La memoria es suya: el puntero solo la señala.
unsafe impl Send for Lienzo {}

impl Drop for Lienzo {
    fn drop(&mut self) {
        unsafe { libc::munmap(self.pixeles.cast(), self.ancho * self.alto * 4) };
    }
}

/// Escribe la primera foto en el lienzo mientras se termina de decodificar. Nadie la ve hasta que está
/// entera.
#[derive(Default)]
pub struct Adelanto {
    estado: Mutex<Estado>,
    hay_lugar: Condvar,
}

#[derive(Default)]
struct Estado {
    lugar: Lugar,
    /// Tamaño de la foto que se viene escribiendo, y cuántas filas van.
    foto: (usize, usize),
    filas: usize,
}

#[derive(Default)]
enum Lugar {
    /// La foto suele empezar a salir antes de que haya dónde ponerla.
    #[default]
    Falta,
    En(Lienzo),
    Cerrado,
}

impl Adelanto {
    fn tomar(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Hay que llamarla siempre, aunque no haya lienzo: hasta entonces, la foto espera.
    pub fn empezar(&self, lienzo: Option<Lienzo>) {
        self.tomar().lugar = lienzo.map_or(Lugar::Cerrado, Lugar::En);
        self.hay_lugar.notify_all();
    }

    pub fn parte(&self, p: Parte) {
        let mut e = self
            .hay_lugar
            .wait_while(self.tomar(), |e| matches!(e.lugar, Lugar::Falta))
            .unwrap_or_else(|e| e.into_inner());
        let foto = (p.ancho, p.alto);
        if let Lugar::En(l) = &mut e.lugar
            && l.poner(foto, p.y, p.pixeles)
        {
            e.foto = foto;
            e.filas += p.pixeles.len() / (p.ancho * 4);
        }
    }

    /// Devuelve el lienzo. Con una foto que entre, ya terminado: si llegó toda por partes, solo le falta
    /// el fondo.
    pub fn terminar(&self, foto: Option<&Mapa>) -> Option<(Lienzo, bool)> {
        let mut e = self.tomar();
        let Lugar::En(mut l) = std::mem::replace(&mut e.lugar, Lugar::Cerrado) else { return None };
        let Some(m) = foto else { return Some((l, false)) };
        let medida = (m.ancho, m.alto);
        let entera = e.foto == medida && e.filas == m.alto;
        let lista = entera || l.poner(medida, 0, &m.bgrx);
        if lista {
            l.rodear(medida);
        }
        Some((l, lista))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const FONDO: Fondo = Fondo([9, 8, 7, 100]);

    #[test]
    fn por_partes_desordenadas_queda_igual_que_de_una_vez() {
        let foto = Mapa { ancho: 5, alto: 7, bgrx: (0..140).collect() };
        for (ancho, alto, barra) in [(5, 7, 0), (8, 7, 0), (5, 12, 3), (16, 9, 1)] {
            let final_de = |partes: &[(usize, usize)]| {
                let a = Adelanto::default();
                a.empezar(Some(Lienzo::nuevo(ancho, alto, 0).unwrap().con(barra, FONDO)));
                for &(y, hasta) in partes {
                    a.parte(Parte {
                        ancho: 5,
                        alto: 7,
                        y,
                        pixeles: &foto.bgrx[y * 20..hasta * 20],
                    });
                }
                let (l, lista) = a.terminar(Some(&foto)).unwrap();
                assert!(lista && a.terminar(None).is_none());
                l.bytes().to_vec()
            };
            let bien = final_de(&[]);
            assert_eq!(final_de(&[(4, 7), (0, 2), (2, 4)]), bien);
            assert_eq!(final_de(&[(4, 7), (0, 2)]), bien, "faltan filas");
            assert!(bien[..barra * ancho * 4].iter().all(|&b| b == 0), "la barra no se toca");
            let tinta = bien.as_chunks::<4>().0.iter().filter(|p| **p == FONDO.0).count();
            assert_eq!(tinta, ancho * (alto - barra) - 35);
        }
    }

    #[test]
    fn encuentra_lo_que_cambio() {
        let nuevo = || Lienzo::nuevo(9, 6, 0).unwrap();
        let (a, mut b) = (nuevo(), nuevo());
        assert_eq!(a.diferencia(&b), Some([0; 4]));
        assert_eq!(a.diferencia(&Lienzo::nuevo(6, 9, 0).unwrap()), None);
        for (cambian, esperado) in [
            (vec![(4, 3)], [4, 3, 1, 1]),
            (vec![(0, 0)], [0, 0, 1, 1]),
            (vec![(8, 5)], [8, 5, 1, 1]),
            (vec![(6, 1), (2, 3), (4, 4)], [2, 1, 5, 4]),
            (vec![(0, 0), (8, 5)], [0, 0, 9, 6]),
        ] {
            b.partes().1.fill(0);
            cambian.iter().for_each(|(x, y)| b.partes().1[(y * 9 + x) * 4 + 1] = 7);
            assert_eq!(b.diferencia(&a), Some(esperado), "{cambian:?}");
            assert_eq!(a.diferencia(&b), Some(esperado), "{cambian:?}");
        }
    }

    #[test]
    fn una_foto_que_no_entra_no_se_escribe() {
        let a = Adelanto::default();
        a.empezar(Some(Lienzo::nuevo(4, 4, 0).unwrap()));
        a.parte(Parte { ancho: 5, alto: 1, y: 0, pixeles: &[9; 20] });
        let (l, lista) = a.terminar(Some(&Mapa { ancho: 5, alto: 1, bgrx: vec![9; 20] })).unwrap();
        assert!(!lista && l.bytes().iter().all(|&b| b == 0));
        a.parte(Parte { ancho: 1, alto: 1, y: 0, pixeles: &[9; 4] });
    }
}
