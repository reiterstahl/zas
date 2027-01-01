//! En Linux, lo copiado lo entrega quien lo copió, cada vez que alguien lo pega. Por eso Zas tiene que
//! seguir ahí aunque se cierre la ventana, hasta que se copie otra cosa.

use std::fs::File;
use std::io::{ErrorKind, Write};
use std::os::fd::AsRawFd;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// El formato que entienden todos, con la transparencia incluida.
pub const PNG: &str = "image/png";
pub type Imagen = Arc<Vec<u8>>;

/// Cuánto se espera a quien pidió la imagen y dejó de leerla.
pub const PACIENCIA: Duration = Duration::from_secs(10);

/// Lo que se le está mandando a otro programa por un caño.
pub struct Envio {
    cano: File,
    datos: Imagen,
    van: usize,
    hasta: Instant,
}

impl Envio {
    pub fn nuevo(cano: File, datos: Imagen) -> Self {
        // SAFETY: solo cambia cómo se escribe en un archivo que es nuestro. Si no se puede agrandar, tarda más.
        unsafe {
            let fd = cano.as_raw_fd();
            libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK);
            libc::fcntl(fd, libc::F_SETPIPE_SZ, 1 << 20);
        }
        Self { cano, datos, van: 0, hasta: Instant::now() + PACIENCIA }
    }

    /// Manda lo que entre sin esperar. `false` cuando ya no queda nada por hacer.
    pub fn seguir(&mut self) -> bool {
        while self.van < self.datos.len() {
            match self.cano.write(&self.datos[self.van..]) {
                Ok(0) => return false,
                Ok(n) => (self.van, self.hasta) = (self.van + n, Instant::now() + PACIENCIA),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Instant::now() < self.hasta,
                Err(_) => return false, // del otro lado ya no está
            }
        }
        false
    }
}

/// Desde acá, la memoria que se suelta vuelve enseguida al sistema en vez de guardarse para la próxima
/// foto: si se cierra la ventana, de fondo queda poco más que lo copiado.
pub fn achicarse() {
    // SAFETY: solo cambia un ajuste de la biblioteca de C.
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::mallopt(libc::M_TRIM_THRESHOLD, 128 * 1024);
    }
}

/// Sigue en un proceso aparte, para no dejar esperando a quien abrió Zas.
pub fn quedarse() {
    // Los demás hilos no pasan al otro proceso, pero lo que tengan en la memoria sí: mejor que terminen.
    let hilos = || std::fs::read_dir("/proc/self/task").map_or(1, |t| t.count());
    let hasta = Instant::now() + Duration::from_secs(1);
    while hilos() > 1 && Instant::now() < hasta {
        std::thread::sleep(Duration::from_millis(2));
    }
    // SAFETY: la copia del proceso sigue solo con este hilo, que es el único que usa la conexión.
    unsafe {
        if libc::fork() > 0 {
            libc::_exit(0);
        }
        libc::setsid();
        // Ni la terminal ni el disco de la foto quedan ocupados.
        libc::chdir(c"/".as_ptr());
        let nada = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR);
        if nada >= 0 {
            (0..3).for_each(|fd| _ = libc::dup2(nada, fd));
        }
        #[cfg(target_env = "gnu")]
        libc::malloc_trim(0);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::io::Read;
    use std::os::fd::FromRawFd;

    fn cano() -> (File, File) {
        let mut p = [0; 2];
        assert_eq!(unsafe { libc::pipe2(p.as_mut_ptr(), libc::O_CLOEXEC) }, 0);
        unsafe { (File::from_raw_fd(p[0]), File::from_raw_fd(p[1])) }
    }

    #[test]
    fn manda_entero_lo_que_no_entra_de_una_vez() {
        let datos: Imagen = Arc::new((0..5_000_000u32).map(|i| (i / 7) as u8).collect());
        let (mut lee, escribe) = cano();
        let mut envio = Envio::nuevo(escribe, datos.clone());
        assert!(envio.seguir(), "no entra de una vez, y no se queda esperando");
        let hilo = std::thread::spawn(move || {
            let mut llego = Vec::new();
            lee.read_to_end(&mut llego).unwrap();
            llego
        });
        while envio.seguir() {
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(envio);
        assert!(hilo.join().unwrap() == *datos);
    }

    #[test]
    fn deja_de_mandar_si_ya_nadie_lee() {
        let (lee, escribe) = cano();
        let mut envio = Envio::nuevo(escribe, Arc::new(vec![1; 3 << 20]));
        drop(lee);
        assert!(!envio.seguir());
    }
}
