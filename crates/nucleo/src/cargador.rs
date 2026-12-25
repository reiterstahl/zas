//! Decodifica en segundo plano la foto actual y sus vecinas.

use crate::foto::{abrir_completa, abrir_con};
use crate::{Error, Foto, Parte, Paso, nucleos};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

pub type Resultado = Result<Arc<Foto>, Error>;
type Tamano = (usize, usize);
/// Lo que hay que rehacer si cambia.
#[derive(Clone, Copy, Default, PartialEq)]
struct Destino {
    tamano: Tamano,
    /// Sobre lo que se apoya lo transparente.
    fondo: [u8; 3],
    /// En cuartos de vuelta.
    giro: u8,
}

/// Lo que pueden ocupar entre todas las fotos que se están abriendo. Las vecinas esperan a que haya
/// lugar; la que se está mirando, nunca.
const PRESUPUESTO: usize = 512 * 1024 * 1024;

#[derive(Clone, Copy, Default)]
struct Reserva {
    bytes: usize,
    decodifica: bool,
}

#[derive(Default)]
struct Estado {
    /// Por orden de urgencia; la primera es la que se está mirando.
    deseadas: Vec<PathBuf>,
    /// El giro es solo de la que se está mirando.
    destino: Destino,
    en_curso: HashSet<PathBuf>,
    listas: HashMap<PathBuf, (Destino, Resultado)>,
    /// La memoria de cada foto que se está abriendo.
    reservas: HashMap<u64, Reserva>,
    ultima_reserva: u64,
    /// Cuál es el último pedido a escala real. Los anteriores ya no sirven.
    completa: u64,
    cerrar: bool,
}

impl Estado {
    fn destino(&self, ruta: &Path) -> Destino {
        let giro = if self.es_la_actual(ruta) { self.destino.giro } else { 0 };
        Destino { giro, ..self.destino }
    }

    fn es_la_actual(&self, ruta: &Path) -> bool {
        self.deseadas.first().is_some_and(|d| d == ruta)
    }

    fn pendiente(&self, cuantas: usize) -> Option<PathBuf> {
        self.deseadas
            .iter()
            .take(cuantas)
            .find(|p| {
                !self.en_curso.contains(*p)
                    && self.listas.get(*p).is_none_or(|l| l.0 != self.destino(p))
            })
            .cloned()
    }

    fn nueva_reserva(&mut self) -> u64 {
        self.ultima_reserva += 1;
        self.ultima_reserva
    }

    /// Una sola puede pasarse del presupuesto. Las que ya leyeron el archivo no frenan a la que va a
    /// decodificar: si no, se esperarían unas a otras.
    fn cabe(&self, id: u64, bytes: usize, decodifica: bool, presupuesto: usize) -> bool {
        let usado: usize = self.reservas.values().map(|r| r.bytes).sum();
        usado.saturating_add(bytes) <= presupuesto
            || !self.reservas.iter().any(|(otra, r)| *otra != id && (r.decodifica || !decodifica))
    }
}

struct Compartido {
    estado: Mutex<Estado>,
    trabajo: Condvar,
    avisar: Box<dyn Fn() + Send + Sync>,
    presupuesto: usize,
    /// Recibe las partes de la primera foto. Es de esa sola.
    adelanto: Mutex<Option<Adelanto>>,
}

type Adelanto = Box<dyn Fn(Parte) + Send>;

impl Compartido {
    fn estado(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Contesta si se puede dar el paso. Si no hay memoria, espera, salvo que sea urgente.
    fn permitir(
        &self,
        id: u64,
        paso: Paso,
        sirve: impl Fn(&Estado) -> bool,
        urgente: impl Fn(&Estado) -> bool,
    ) -> bool {
        let (bytes, decodifica) = match paso {
            Paso::Leer(n) => (n, false),
            Paso::Decodificar(n) => (n, true),
            Paso::Seguir | Paso::Parte(_) => (0, false),
        };
        let mut e = self.estado();
        loop {
            if e.cerrar || !sirve(&e) {
                return false;
            }
            if bytes == 0 {
                return true;
            }
            if urgente(&e) || e.cabe(id, bytes, decodifica, self.presupuesto) {
                let r = e.reservas.entry(id).or_default();
                r.bytes += bytes;
                r.decodifica |= decodifica;
                return true;
            }
            e = self.trabajo.wait(e).unwrap_or_else(|e| e.into_inner());
        }
    }
}

pub struct Cargador(Arc<Compartido>);

impl Cargador {
    /// `avisar` se llama desde otro hilo cada vez que hay una foto lista.
    ///
    /// Arranca con un único hilo, dedicado a la foto actual: las vecinas nunca la hacen esperar.
    pub fn nuevo(avisar: impl Fn() + Send + Sync + 'static) -> Self {
        Self::con_presupuesto(avisar, None, PRESUPUESTO)
    }

    /// `adelanto` recibe las filas de la primera foto a medida que están, antes del aviso de que
    /// terminó. Puede que solo algunas, o ninguna, y en cualquier orden.
    pub fn con_adelanto(
        avisar: impl Fn() + Send + Sync + 'static,
        adelanto: impl Fn(Parte) + Send + 'static,
    ) -> Self {
        Self::con_presupuesto(avisar, Some(Box::new(adelanto)), PRESUPUESTO)
    }

    fn con_presupuesto(
        avisar: impl Fn() + Send + Sync + 'static,
        adelanto: Option<Adelanto>,
        presupuesto: usize,
    ) -> Self {
        let c = Self(Arc::new(Compartido {
            estado: Mutex::default(),
            trabajo: Condvar::new(),
            avisar: Box::new(avisar),
            presupuesto,
            adelanto: Mutex::new(adelanto),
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
    /// `giro`: cuartos de vuelta para la primera.
    pub fn pedir(&self, deseadas: Vec<PathBuf>, tamano: Tamano, fondo: [u8; 3], giro: u8) {
        let mut e = self.0.estado();
        e.listas.retain(|p, _| deseadas.contains(p));
        e.deseadas = deseadas;
        e.destino = Destino { tamano, fondo, giro };
        drop(e);
        self.0.trabajo.notify_all();
    }

    /// La foto, si ya está y con el giro pedido. Tras cambiar el tamaño o el fondo puede ser la anterior.
    pub fn obtener(&self, ruta: &Path) -> Option<Resultado> {
        let e = self.0.estado();
        let giro = e.destino(ruta).giro;
        e.listas.get(ruta).filter(|l| l.0.giro == giro).map(|l| l.1.clone())
    }

    /// Abre a escala real la foto que se está mirando, con el fondo y el giro del último `pedir`.
    /// Si antes de terminar cambia algo de eso o se vuelve a llamar, entrega `Error::Cancelada`.
    pub fn completa(
        &self,
        ruta: PathBuf,
        max_lado: usize,
        entregar: impl FnOnce(Result<Foto, Error>) + Send + 'static,
    ) {
        let c = self.0.clone();
        let mut e = c.estado();
        e.completa += 1;
        let (turno, d, id) = (e.completa, e.destino, e.nueva_reserva());
        drop(e);
        std::thread::spawn(move || {
            let sirve = |e: &Estado| {
                e.completa == turno
                    && (e.destino.fondo, e.destino.giro) == (d.fondo, d.giro)
                    && e.es_la_actual(&ruta)
            };
            let permiso = |paso: Paso| c.permitir(id, paso, sirve, |_| true);
            let mut r = abrir_completa(&ruta, max_lado, d.fondo, d.giro, &permiso);
            if !permiso(Paso::Seguir) {
                r = Err(Error::Cancelada);
            }
            c.estado().reservas.remove(&id);
            c.trabajo.notify_all();
            entregar(r);
        });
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
        let destino = e.destino(&ruta);
        let id = e.nueva_reserva();
        // La que se está mirando usa toda la máquina; las vecinas se reparten lo que quede.
        let actual = e.es_la_actual(&ruta);
        let hilos = if actual { nucleos() } else { nucleos() / 4 };
        drop(e);
        let sirve =
            |e: &Estado| e.deseadas.contains(&ruta) && e.destino(&ruta).giro == destino.giro;
        // Una vecina puede pasar a ser la que se mira mientras espera.
        let urgente = |e: &Estado| e.es_la_actual(&ruta);
        let adelanto = c.adelanto.lock().unwrap_or_else(|e| e.into_inner()).take();
        let permiso = |paso: Paso| {
            if let (Paso::Parte(p), Some(adelantar)) = (paso, &adelanto) {
                adelantar(p);
            }
            c.permitir(id, paso, sirve, urgente)
        };
        let r = abrir_con(&ruta, destino.tamano, destino.fondo, destino.giro, hilos, &permiso)
            .map(Arc::new);
        e = c.estado();
        e.en_curso.remove(&ruta);
        e.reservas.remove(&id);
        c.trabajo.notify_all();
        // Pudo dejar de hacer falta mientras se decodificaba.
        if e.deseadas.contains(&ruta) && !matches!(r, Err(Error::Cancelada)) {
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

        c.pedir(rutas[..3].to_vec(), (32, 32), [0; 3], 0);
        esperar(3);
        assert!(rutas[..3].iter().all(|r| ancho(r) == Some(32)));
        assert_eq!(ancho(&rutas[3]), None);

        c.pedir(rutas[2..5].to_vec(), (32, 32), [0; 3], 0);
        esperar(2);
        assert_eq!(ancho(&rutas[0]), None);
        assert_eq!(ancho(&rutas[4]), Some(32));

        c.pedir(vec![rutas[4].clone()], (16, 16), [0; 3], 0);
        assert_eq!(ancho(&rutas[4]), Some(32), "sirve la anterior mientras llega la nueva");
        esperar(1);
        assert_eq!(ancho(&rutas[4]), Some(16));

        c.pedir(vec![rutas[4].clone()], (16, 16), [9; 3], 0);
        esperar(1); // otro fondo: se rehace

        c.pedir(vec![dir.join("falta.png")], (16, 16), [0; 3], 0);
        esperar(1);
        assert!(c.obtener(&dir.join("falta.png")).unwrap().is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn solo_gira_la_que_se_esta_mirando() {
        let (dir, rutas) = carpeta("giro", 2, 8);
        for r in &rutas {
            image::RgbImage::new(64, 32).save(r).unwrap();
        }
        let (tx, rx) = mpsc::channel();
        let c = Cargador::nuevo(move || _ = tx.send(()));
        c.adelantar_vecinas();
        let hasta = |ruta: &PathBuf, medida| {
            let ver = || c.obtener(ruta).map(|f| f.unwrap()).map(|f| (f.mapa.ancho, f.mapa.alto));
            while ver() != Some(medida) {
                rx.recv_timeout(Duration::from_secs(10)).expect("no llegó");
            }
        };
        let (a, b) = (rutas[0].clone(), rutas[1].clone());
        let pedir = |primera: &PathBuf, otra: &PathBuf, giro| {
            c.pedir(vec![primera.clone(), otra.clone()], (32, 32), [0; 3], giro)
        };
        pedir(&a, &b, 0);
        hasta(&a, (32, 16));
        hasta(&b, (32, 16));
        pedir(&a, &b, 1);
        // La que no está girada ya no sirve, ni siquiera mientras tanto.
        assert!(c.obtener(&a).is_none_or(|f| f.unwrap().mapa.ancho == 16));
        hasta(&a, (16, 32));
        hasta(&b, (32, 16));
        let (tx, completa) = mpsc::channel();
        c.completa(a.clone(), 16384, move |r| _ = tx.send(r.map(|f| (f.mapa.ancho, f.mapa.alto))));
        assert_eq!(completa.recv_timeout(Duration::from_secs(10)).unwrap(), Ok((32, 64)));
        // Al pasar a la otra, esta vuelve a su lugar.
        pedir(&b, &a, 0);
        hasta(&b, (32, 16));
        hasta(&a, (32, 16));
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn carpeta(nombre: &str, cuantas: usize, lado: u32) -> (PathBuf, Vec<PathBuf>) {
        let dir = std::env::temp_dir().join(format!("zas-{nombre}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rutas: Vec<PathBuf> = (0..cuantas).map(|i| dir.join(format!("{i}.png"))).collect();
        for r in &rutas {
            image::RgbImage::new(lado, lado).save(r).unwrap();
        }
        (dir, rutas)
    }

    #[test]
    fn las_vecinas_esperan_memoria_y_la_actual_no() {
        let c = Cargador::con_presupuesto(|| (), None, 100);
        let (a, b) = (PathBuf::from("a"), PathBuf::from("b"));
        c.0.estado().deseadas = vec![a.clone(), b.clone()];
        let pedir = |id, paso, ruta: &PathBuf| {
            let (c, ruta) = (c.0.clone(), ruta.clone());
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let sirve = |e: &Estado| e.deseadas.contains(&ruta);
                let urgente = |e: &Estado| e.deseadas.first() == Some(&ruta);
                tx.send(c.permitir(id, paso, sirve, urgente))
            });
            rx
        };
        let (pronto, un_rato) = (Duration::from_secs(10), Duration::from_millis(100));

        // Entra aunque se pase del presupuesto, porque no hay otra.
        assert_eq!(pedir(1, Paso::Decodificar(300), &b).recv_timeout(pronto), Ok(true));
        // La que se mira pasa igual; otra vecina espera.
        assert_eq!(pedir(2, Paso::Decodificar(300), &a).recv_timeout(pronto), Ok(true));
        let espera = pedir(3, Paso::Leer(1), &b);
        assert!(espera.recv_timeout(un_rato).is_err());
        c.0.estado().reservas.clear();
        c.0.trabajo.notify_all();
        assert_eq!(espera.recv_timeout(pronto), Ok(true));

        // Dos que ya leyeron no se traban entre sí.
        c.0.estado().reservas.clear();
        assert_eq!(pedir(4, Paso::Leer(60), &b).recv_timeout(pronto), Ok(true));
        assert_eq!(pedir(5, Paso::Leer(30), &b).recv_timeout(pronto), Ok(true));
        assert_eq!(pedir(4, Paso::Decodificar(200), &b).recv_timeout(pronto), Ok(true));
        // La que espera sigue si pasa a ser la que se mira, y se va si deja de hacer falta.
        let espera = pedir(5, Paso::Decodificar(200), &b);
        assert!(espera.recv_timeout(un_rato).is_err());
        c.pedir(vec![b.clone()], (9, 9), [0; 3], 0);
        assert_eq!(espera.recv_timeout(pronto), Ok(true));
        c.0.estado().deseadas = vec![b.clone(), a.clone()];
        let espera = pedir(6, Paso::Leer(1), &a);
        assert!(espera.recv_timeout(un_rato).is_err());
        c.pedir(vec![b], (9, 9), [0; 3], 0);
        assert_eq!(espera.recv_timeout(pronto), Ok(false));
    }

    #[test]
    fn con_poca_memoria_se_cargan_todas_igual() {
        let (dir, rutas) = carpeta("poca", 4, 300);
        let (tx, rx) = mpsc::channel();
        let c = Cargador::con_presupuesto(move || _ = tx.send(()), None, 1);
        c.adelantar_vecinas();
        for vuelta in 0..20 {
            c.pedir(rutas.clone(), (32 + vuelta, 32 + vuelta), [0; 3], 0);
            for _ in 0..4 {
                rx.recv_timeout(Duration::from_secs(10)).expect("se trabó");
            }
        }
        let e = c.0.estado();
        assert!(e.reservas.is_empty() && e.en_curso.is_empty());
        drop(e);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn la_escala_real_se_cancela_si_cambia_lo_que_se_mira() {
        let (dir, rutas) = carpeta("completa", 2, 3000);
        let c = Cargador::nuevo(|| ());
        let completa = |ruta: &PathBuf| {
            let (tx, rx) = mpsc::channel();
            c.completa(ruta.clone(), 16384, move |r| _ = tx.send(r.map(|f| f.mapa.ancho)));
            move || rx.recv_timeout(Duration::from_secs(20)).unwrap()
        };
        let mirar = |ruta: &PathBuf, fondo| c.pedir(vec![ruta.clone()], (16, 16), [fondo; 3], 0);

        mirar(&rutas[0], 0);
        assert_eq!(completa(&rutas[0])(), Ok(3000));
        assert_eq!(completa(&rutas[1])(), Err(Error::Cancelada), "no es la que se mira");
        let vieja = completa(&rutas[0]);
        mirar(&rutas[0], 9);
        assert_eq!(vieja(), Err(Error::Cancelada), "tenía otro fondo");
        let vieja = completa(&rutas[0]);
        let nueva = completa(&rutas[0]);
        assert_eq!((vieja(), nueva()), (Err(Error::Cancelada), Ok(3000)));
        let vieja = completa(&rutas[0]);
        mirar(&rutas[1], 9);
        assert_eq!(vieja(), Err(Error::Cancelada), "se pasó a otra foto");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
