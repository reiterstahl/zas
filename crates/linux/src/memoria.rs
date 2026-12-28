//! Memoria compartida con quien maneja la pantalla: la foto se escribe una sola vez.

use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, mpsc};
use zas_nucleo::{Cargador, Error, Mapa, Parte, Resultado, marca};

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
        // Sin MAP_POPULATE: pedir toda la memoria junta frena a los hilos que decodifican la foto.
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

    fn filas(&mut self) -> std::slice::ChunksExactMut<'_, u8> {
        let (ancho, bytes) = (self.ancho, self.bytes());
        unsafe { std::slice::from_raw_parts_mut(self.pixeles, bytes) }.chunks_exact_mut(ancho * 4)
    }

    /// Dónde empieza una foto de ese tamaño, puesta en el centro.
    fn lugar(&self, (ancho, alto): (usize, usize)) -> (usize, usize) {
        ((self.ancho - ancho) / 2, (self.alto - alto) / 2)
    }

    /// Algunas filas de la foto, desde la `y`.
    fn poner(&mut self, foto: (usize, usize), y: usize, pixeles: &[u8]) {
        let (x, arriba) = self.lugar(foto);
        let bytes = foto.0 * 4;
        for (fila, de) in self.filas().skip(arriba + y).zip(pixeles.chunks_exact(bytes)) {
            fila[x * 4..][..bytes].copy_from_slice(de);
        }
    }

    /// El fondo, alrededor de la foto.
    fn rodear(&mut self, foto: (usize, usize)) {
        let (x, y) = self.lugar(foto);
        let [r, g, b] = marca::TINTA;
        let tinta = |p: &mut [u8]| p.as_chunks_mut::<4>().0.fill([b, g, r, 255]);
        for (i, fila) in self.filas().enumerate() {
            if (y..y + foto.1).contains(&i) {
                tinta(&mut fila[..x * 4]);
                tinta(&mut fila[(x + foto.0) * 4..]);
            } else {
                tinta(fila);
            }
        }
    }
}

// La memoria es suya: el puntero solo la señala.
unsafe impl Send for Lienzo {}

impl Drop for Lienzo {
    fn drop(&mut self) {
        unsafe { libc::munmap(self.pixeles.cast(), self.bytes()) };
    }
}

/// Escribe la primera foto en el lienzo mientras se termina de decodificar. Nadie la ve hasta que está entera.
#[derive(Default)]
pub struct Adelanto {
    estado: Mutex<Estado>,
    hay_lienzo: Condvar,
}

#[derive(Default)]
struct Estado {
    lienzo: Option<Lienzo>,
    /// Tamaño de la foto que se viene escribiendo, y cuántas filas van.
    foto: (usize, usize),
    filas: usize,
}

impl Adelanto {
    fn tomar(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Hasta que se llama, las partes esperan.
    pub fn empezar(&self, lienzo: Lienzo) {
        self.tomar().lienzo = Some(lienzo);
        self.hay_lienzo.notify_all();
    }

    pub fn parte(&self, p: Parte) {
        let mut e = self
            .hay_lienzo
            .wait_while(self.tomar(), |e| e.lienzo.is_none())
            .unwrap_or_else(|e| e.into_inner());
        let foto = (p.ancho, p.alto);
        let Some(l) = e.lienzo.as_mut().filter(|l| foto.0 <= l.ancho && foto.1 <= l.alto) else {
            return;
        };
        l.poner(foto, p.y, p.pixeles);
        e.foto = foto;
        e.filas += p.pixeles.len() / (p.ancho * 4);
    }

    /// Completa lo que falte: solo el fondo, si la foto ya llegó entera por partes. Devuelve cuántas filas ahorró.
    pub fn terminar(&self, m: &Mapa) -> usize {
        let mut e = self.tomar();
        let foto = (m.ancho, m.alto);
        let entera = e.foto == foto && e.filas == m.alto;
        let Some(l) = e.lienzo.as_mut().filter(|l| foto.0 <= l.ancho && foto.1 <= l.alto) else {
            return 0;
        };
        if !entera {
            l.poner(foto, 0, &m.bgrx);
        }
        l.rodear(foto);
        if entera { m.alto } else { 0 }
    }
}

/// Empieza a leer la foto. Las partes van al adelanto y, cuando está, llega entera por el canal.
pub fn leer(ruta: PathBuf, tamano: (usize, usize)) -> (Arc<Adelanto>, impl FnOnce() -> Resultado) {
    let adelanto = Arc::new(Adelanto::default());
    let (tx, rx) = mpsc::channel();
    let a = adelanto.clone();
    let cargador = Cargador::con_adelanto(move || _ = tx.send(()), move |p| a.parte(p));
    cargador.pedir(vec![ruta.clone()], tamano, marca::TINTA, 0);
    let esperar = move || {
        _ = rx.recv();
        cargador.obtener(&ruta).unwrap_or(Err(Error::Danada))
    };
    (adelanto, esperar)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn pixeles(l: &mut Lienzo) -> Vec<u8> {
        l.filas().flat_map(|f| f.to_vec()).collect()
    }

    #[test]
    fn por_partes_desordenadas_queda_igual_que_de_una_vez() {
        let foto = Mapa { ancho: 5, alto: 7, bgrx: (0..140).collect() };
        for (ancho, alto) in [(5, 7), (8, 7), (5, 12), (16, 9)] {
            let final_de = |partes: &[(usize, usize)]| {
                let a = Adelanto::default();
                a.empezar(Lienzo::nuevo(ancho, alto).unwrap());
                for &(y, hasta) in partes {
                    a.parte(Parte {
                        ancho: 5,
                        alto: 7,
                        y,
                        pixeles: &foto.bgrx[y * 20..hasta * 20],
                    });
                }
                let ahorradas = a.terminar(&foto);
                (pixeles(a.tomar().lienzo.as_mut().unwrap()), ahorradas)
            };
            let (bien, _) = final_de(&[]);
            assert_eq!(final_de(&[(4, 7), (0, 2), (2, 4)]), (bien.clone(), 7));
            assert_eq!(final_de(&[(4, 7), (0, 2)]), (bien.clone(), 0), "faltan filas");
            let tinta = bien
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] == 255 && p[0] == marca::TINTA[2])
                .count();
            assert!(tinta >= ancho * alto - 35);
        }
    }

    #[test]
    fn una_foto_que_no_entra_no_se_escribe() {
        let a = Adelanto::default();
        a.empezar(Lienzo::nuevo(4, 4).unwrap());
        a.parte(Parte { ancho: 5, alto: 1, y: 0, pixeles: &[9; 20] });
        assert_eq!(a.terminar(&Mapa { ancho: 5, alto: 1, bgrx: vec![9; 20] }), 0);
        assert!(pixeles(a.tomar().lienzo.as_mut().unwrap()).iter().all(|&b| b == 0));
    }
}
