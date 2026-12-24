//! Decodifica en segundo plano la foto actual y sus vecinas.

use crate::{Error, Foto, abrir, nucleos};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

pub type Resultado = Result<Arc<Foto>, Error>;
type Tamano = (usize, usize);
/// Lo que hay que rehacer si cambia: el tamaño y el fondo sobre el que se apoya lo transparente.
type Destino = (Tamano, [u8; 3]);

#[derive(Default)]
struct Estado {
    /// Por orden de urgencia; la primera es la que se está mirando.
    deseadas: Vec<PathBuf>,
    destino: Destino,
    en_curso: HashSet<PathBuf>,
    listas: HashMap<PathBuf, (Destino, Resultado)>,
    cerrar: bool,
}

impl Estado {
    fn pendiente(&self, cuantas: usize) -> Option<PathBuf> {
        self.deseadas
            .iter()
            .take(cuantas)
            .find(|p| {
                !self.en_curso.contains(*p)
                    && self.listas.get(*p).is_none_or(|l| l.0 != self.destino)
            })
            .cloned()
    }
}

struct Compartido {
    estado: Mutex<Estado>,
    trabajo: Condvar,
    avisar: Box<dyn Fn() + Send + Sync>,
}

impl Compartido {
    fn estado(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub struct Cargador(Arc<Compartido>);

impl Cargador {
    /// `avisar` se llama desde otro hilo cada vez que hay una foto lista.
    ///
    /// Arranca con un único hilo, dedicado a la foto actual: las vecinas nunca la hacen esperar.
    pub fn nuevo(avisar: impl Fn() + Send + Sync + 'static) -> Self {
        let c = Self(Arc::new(Compartido {
            estado: Mutex::default(),
            trabajo: Condvar::new(),
            avisar: Box::new(avisar),
        }));
        c.sumar_hilo(1);
        c
    }

    /// Suma los hilos que adelantan a las vecinas. Conviene llamarlo ya mostrada la primera foto.
    pub fn adelantar_vecinas(&self) {
        let nucleos = std::thread::available_parallelism().map_or(2, |n| n.get());
        for _ in 0..(nucleos / 2).clamp(1, 3) {
            self.sumar_hilo(usize::MAX);
        }
    }

    /// Reemplaza la lista de fotos deseadas y suelta la memoria de las que ya no hacen falta.
    pub fn pedir(&self, deseadas: Vec<PathBuf>, tamano: Tamano, fondo: [u8; 3]) {
        let mut e = self.0.estado();
        e.listas.retain(|p, _| deseadas.contains(p));
        e.deseadas = deseadas;
        e.destino = (tamano, fondo);
        drop(e);
        self.0.trabajo.notify_all();
    }

    /// La foto, si ya está. Tras cambiar el tamaño o el fondo puede ser la anterior.
    pub fn obtener(&self, ruta: &Path) -> Option<Resultado> {
        self.0.estado().listas.get(ruta).map(|l| l.1.clone())
    }

    fn sumar_hilo(&self, cuantas: usize) {
        let c = self.0.clone();
        std::thread::spawn(move || trabajar(&c, cuantas));
    }
}

impl Drop for Cargador {
    fn drop(&mut self) {
        self.0.estado().cerrar = true;
        self.0.trabajo.notify_all();
    }
}

fn trabajar(c: &Compartido, cuantas: usize) {
    let mut e = c.estado();
    loop {
        if e.cerrar {
            return;
        }
        let Some(ruta) = e.pendiente(cuantas) else {
            e = c.trabajo.wait(e).unwrap_or_else(|e| e.into_inner());
            continue;
        };
        e.en_curso.insert(ruta.clone());
        let destino = e.destino;
        // La que se está mirando usa toda la máquina; las vecinas se reparten lo que quede.
        let actual = e.deseadas.first() == Some(&ruta);
        let hilos = if actual { nucleos() } else { nucleos() / 4 };
        drop(e);
        let r = abrir(&ruta, destino.0, destino.1, hilos).map(Arc::new);
        e = c.estado();
        e.en_curso.remove(&ruta);
        // Pudo dejar de hacer falta mientras se decodificaba.
        if e.deseadas.contains(&ruta) {
            e.listas.insert(ruta, (destino, r));
            drop(e);
            (c.avisar)();
            e = c.estado();
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn carga_las_pedidas_suelta_las_demas_y_rehace_al_cambiar_de_tamano() {
        let dir = std::env::temp_dir().join(format!("zas-cargador-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rutas: Vec<PathBuf> = (0..5).map(|i| dir.join(format!("{i}.png"))).collect();
        for r in &rutas {
            image::RgbImage::new(64, 32).save(r).unwrap();
        }
        let (tx, rx) = mpsc::channel();
        let c = Cargador::nuevo(move || _ = tx.send(()));
        c.adelantar_vecinas();
        let esperar = |n: usize| {
            for _ in 0..n {
                rx.recv_timeout(Duration::from_secs(10)).expect("no llegó el aviso");
            }
        };
        let ancho = |r: &Path| c.obtener(r).map(|f| f.unwrap().mapa.ancho);

        c.pedir(rutas[..3].to_vec(), (32, 32), [0; 3]);
        esperar(3);
        assert!(rutas[..3].iter().all(|r| ancho(r) == Some(32)));
        assert_eq!(ancho(&rutas[3]), None);

        c.pedir(rutas[2..5].to_vec(), (32, 32), [0; 3]);
        esperar(2);
        assert_eq!(ancho(&rutas[0]), None);
        assert_eq!(ancho(&rutas[4]), Some(32));

        c.pedir(vec![rutas[4].clone()], (16, 16), [0; 3]);
        assert_eq!(ancho(&rutas[4]), Some(32), "sirve la anterior mientras llega la nueva");
        esperar(1);
        assert_eq!(ancho(&rutas[4]), Some(16));

        c.pedir(vec![rutas[4].clone()], (16, 16), [9; 3]);
        esperar(1); // otro fondo: se rehace

        c.pedir(vec![dir.join("falta.png")], (16, 16), [0; 3]);
        esperar(1);
        assert!(c.obtener(&dir.join("falta.png")).unwrap().is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
