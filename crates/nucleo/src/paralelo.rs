//! Decodifica un JPEG con varios núcleos a la vez.
//!
//! Los datos de un JPEG son una tira de códigos Huffman sin marcas: para saber dónde empieza una
//! fila de bloques hay que haber leído todo lo anterior. Pero esos códigos se resincronizan solos.
//! Quien empieza a leer en cualquier lado se equivoca al principio y, a los pocos bytes, coincide
//! con el que viene leyendo desde el comienzo.
//!
//! 1. Cada hilo recorre un trozo sin decodificarlo: solo anota dónde empieza cada bloque.
//! 2. Se empalman los recorridos donde coinciden. Desde el primero, que arranca bien, la certeza
//!    se propaga a los demás: el resultado no es aproximado.
//! 3. Con eso se arma un JPEG independiente por franja, y libjpeg-turbo decodifica todos a la vez.
//!
//! Los pasos se solapan: apenas se sabe dónde empieza y termina una franja, el hilo que esté libre la
//! decodifica, aunque otros sigan recorriendo lo que falta.
//!
//! El valor base (DC) de cada bloque se guarda como diferencia con el anterior. Una franja del medio
//! necesita partir del valor acumulado, así que lleva adelante una fila postiza que suma justo eso y
//! después se descarta. Ante cualquier duda se devuelve `None` y se decodifica como siempre.

use crate::color::Perfil;
use crate::escalar::{Bordes, Reductor};
use crate::{Mapa, Parte};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock, mpsc};
use turbojpeg::{ScalingFactor, raw};

mod progresivo;
use progresivo::{Avance, Pasadas};

/// Con menos datos que esto, repartir cuesta más de lo que ahorra.
const MINIMO: usize = 200 * 1024;
const MAX_COMPONENTES: usize = 3;

/// Lo que se hace con cada franja apenas se decodifica. Da lo mismo que hacerlo después con la foto
/// entera, pero en menos tiempo.
#[derive(Clone, Copy, Default)]
pub struct Ajuste<'a> {
    /// Tamaño al que hay que reducirla.
    pub destino: Option<(usize, usize)>,
    pub perfil: Option<&'a Perfil>,
    /// Recibe lo que ya está terminado, en cualquier orden y en el hilo de quien llamó. Con `false`
    /// se abandona.
    pub avisar: Option<&'a dyn Fn(Parte) -> bool>,
}

pub fn decodificar(
    jpeg: &[u8],
    factor: ScalingFactor,
    hilos: usize,
    ajuste: &Ajuste,
) -> Option<Mapa> {
    if hilos < 2 || jpeg.len() < MINIMO {
        return None;
    }
    repartir(jpeg, factor, hilos, ajuste)
}

pub fn repartir(jpeg: &[u8], factor: ScalingFactor, hilos: usize, ajuste: &Ajuste) -> Option<Mapa> {
    let (c, cortes) = Cortes::buscar(jpeg, hilos)?;

    let octavos = factor.scale(8);
    let (ancho, alto) = (factor.scale(c.ancho), factor.scale(c.alto));
    let por_fila = c.mcu_alto * octavos / 8;
    // Al ampliar el color, el decodificador mira las filas vecinas. En 4:2:0, a la mitad o menos no
    // hace falta: el color ya viene al tamaño de la foto.
    let vecinas = usize::from(c.v_max > 1 && (octavos > 4 || !c.color_a_la_mitad));

    // Más franjas que hilos: los núcleos no son todos igual de rápidos.
    let franjas = (hilos * 3).min(c.filas / 2).max(1);
    let paso = cortes.paso(&c);
    let mut limites: Vec<usize> =
        (0..franjas).map(|i| i * c.filas / franjas / paso * paso).chain([c.filas]).collect();
    limites.dedup();
    if limites.len() < 3 {
        return None;
    }

    // Cada hilo achica lo suyo apenas lo decodifica: sigue en su caché y nunca hace falta memoria
    // para la foto entera.
    let final_ = ajuste.destino.unwrap_or((ancho, alto));
    let reductor = ajuste.destino.map(|d| Reductor::nuevo((ancho, alto), d));
    let bordes = Bordes::default();
    let pixel = |fila_de_bloques: usize| (fila_de_bloques * por_fila).min(alto);
    let mas_alta = limites.windows(2).map(|l| pixel(l[1]) - pixel(l[0])).max()?;

    let mut bgrx = vec![0u8; final_.0 * final_.1 * 4];
    let mut resto = bgrx.as_mut_slice();
    let mut franjas = Vec::new();
    for l in limites.windows(2) {
        let salen = |l| reductor.as_ref().map_or(pixel(l), |r| r.filas_antes_de(pixel(l)));
        let y = salen(l[0]);
        let (mia, demas) = resto.split_at_mut((salen(l[1]) - y) * final_.0 * 4);
        resto = demas;
        franjas.push((l[0], l[1], y, mia));
    }
    let pendiente = Mutex::new(Pendiente {
        trozo: 0,
        empalme: Empalme::nuevo(&c),
        avances: if let Cortes::Pasadas(p) = &cortes { p.avances() } else { Vec::new() },
        franjas: franjas.into_iter().peekable(),
    });
    let novedad = Condvar::new();
    let fallo = AtomicBool::new(false);
    // Con el candado tomado, para que nadie se quede esperando una novedad que ya pasó.
    let abandonar = || {
        let _p = pendiente.lock();
        fallo.store(true, Ordering::Relaxed);
        novedad.notify_all();
    };
    let (perfil, avisar) = (ajuste.perfil, ajuste.avisar);
    let avisar = |y, pixeles: &[u8]| {
        avisar.is_none_or(|a| a(Parte { ancho: final_.0, alto: final_.1, y, pixeles }))
    };
    std::thread::scope(|s| {
        let (terminadas, llegan) = mpsc::channel();
        for _ in 0..hilos {
            let terminadas = terminadas.clone();
            let (pendiente, novedad, abandonar) = (&pendiente, &novedad, &abandonar);
            let (fallo, reductor, bordes) = (&fallo, &reductor, &bordes);
            let (c, cortes) = (&c, &cortes);
            s.spawn(move || {
                // Si este hilo entrara en pánico, los que esperan no se enterarían.
                let _cuidado = AlEntrarEnPanico(abandonar);
                let d = Turbo::nuevo();
                let mut propia = Vec::new();
                loop {
                    let tarea = {
                        let mut p = pendiente.lock().unwrap();
                        loop {
                            if fallo.load(Ordering::Relaxed) {
                                return;
                            }
                            match p.siguiente(c, cortes, vecinas) {
                                Siguiente::Tarea(t) => break t,
                                Siguiente::Esperar => p = novedad.wait(p).unwrap(),
                                Siguiente::Nada => return,
                            }
                        }
                    };
                    let (lugar, (desde, hasta, y, salida)) = match tarea {
                        Tarea::Franja(lugar, f) => (lugar, f),
                        Tarea::Recorrer(r, i) => {
                            r.recorrer(c, i);
                            let bien = pendiente.lock().unwrap().empalme.avanzar(c, &r.trozos);
                            if bien.is_none() {
                                return abandonar();
                            }
                            novedad.notify_all();
                            continue;
                        }
                        Tarea::Pasada(p, i, trozo) => {
                            if p.avanzar(c, i, trozo).is_none() {
                                return abandonar();
                            }
                            p.terminado(&mut pendiente.lock().unwrap().avances, i);
                            novedad.notify_all();
                            continue;
                        }
                    };
                    let hecha = cortes.armar(c, &lugar).and_then(|f| {
                        let Some(r) = reductor else {
                            d.decodificar(&f, factor, por_fila, ancho, salida)?;
                            return Some(salida);
                        };
                        if propia.is_empty() {
                            propia = vec![0u8; mas_alta * ancho * 4];
                        }
                        let (desde, hasta) = (pixel(desde), pixel(hasta));
                        let entera = &mut propia[..(hasta - desde) * ancho * 4];
                        d.decodificar(&f, factor, por_fila, ancho, entera)?;
                        let completas = r.franja(entera, desde, salida, bordes);
                        Some(&mut salida[..completas * final_.0 * 4])
                    });
                    let Some(hecha) = hecha else { return abandonar() };
                    if let Some(p) = perfil {
                        p.aplicar_filas(hecha, final_.0 * 4);
                    }
                    _ = terminadas.send((y, &*hecha));
                }
            });
        }
        drop(terminadas);
        // Este hilo no tiene otra cosa que hacer: entrega lo que va saliendo.
        for (y, pixeles) in llegan {
            let sirve = !fallo.load(Ordering::Relaxed) && !pixeles.is_empty();
            if sirve && !avisar(y, pixeles) {
                abandonar();
            }
        }
    });
    if fallo.into_inner() {
        return None;
    }
    if let Some(r) = reductor {
        for y in r.cerrar(limites.iter().map(|&l| pixel(l)), &mut bgrx, bordes) {
            let fila = &mut bgrx[y * final_.0 * 4..][..final_.0 * 4];
            if let Some(p) = perfil {
                p.aplicar_filas(fila, final_.0 * 4);
            }
            if !avisar(y, fila) {
                return None;
            }
        }
    }
    Some(Mapa { ancho: final_.0, alto: final_.1, bgrx })
}

/// Primera fila de bloques, la siguiente a la última, primera fila de la salida y sus píxeles.
type Destino<'s> = (usize, usize, usize, &'s mut [u8]);

/// Lo que queda por hacer.
struct Pendiente<'s> {
    /// El próximo trozo que hay que recorrer.
    trozo: usize,
    empalme: Empalme,
    /// Por dónde va cada pasada de un progresivo.
    avances: Vec<Avance>,
    franjas: std::iter::Peekable<std::vec::IntoIter<Destino<'s>>>,
}

enum Tarea<'c, 's> {
    Recorrer(&'c Recorrido<'c>, usize),
    /// Una pasada de un progresivo, durante un trozo.
    Pasada(&'c Pasadas, usize, usize),
    Franja(Lugar, Destino<'s>),
}

enum Siguiente<'c, 's> {
    Tarea(Tarea<'c, 's>),
    /// Falta que otro hilo termine de recorrer.
    Esperar,
    Nada,
}

impl<'s> Pendiente<'s> {
    /// Primero se recorre: de eso dependen las franjas.
    fn siguiente<'c>(
        &mut self,
        c: &Cabecera,
        cortes: &'c Cortes<'c>,
        vecinas: usize,
    ) -> Siguiente<'c, 's> {
        if let Cortes::Recorrido(r) = cortes
            && self.empalme.fin.is_none()
            && self.trozo < r.trozos.len()
        {
            self.trozo += 1;
            return Siguiente::Tarea(Tarea::Recorrer(r, self.trozo - 1));
        }
        if let Cortes::Pasadas(p) = cortes
            && let Some((i, trozo)) = p.proxima(&mut self.avances)
        {
            return Siguiente::Tarea(Tarea::Pasada(p, i, trozo));
        }
        let Some(&(desde, hasta, ..)) = self.franjas.peek() else { return Siguiente::Nada };
        let lugar = match cortes {
            Cortes::Marcas(m) => Some(m.ubicar(c, desde, hasta, vecinas)),
            Cortes::Recorrido(_) => self.empalme.ubicar(c, desde, hasta, vecinas),
            Cortes::Pasadas(p) => {
                let l = Lugar::nuevo(c, desde, hasta, vecinas, 1);
                p.completas(&self.avances, l.hasta).then_some(l)
            }
        };
        match lugar {
            Some(l) => Siguiente::Tarea(Tarea::Franja(l, self.franjas.next().unwrap())),
            None => Siguiente::Esperar,
        }
    }
}

struct AlEntrarEnPanico<F: Fn()>(F);

impl<F: Fn()> Drop for AlEntrarEnPanico<F> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            (self.0)();
        }
    }
}

/// Un JPEG completo con una parte de las filas.
struct Franja {
    jpeg: Vec<u8>,
    alto: usize,
    /// Filas de bloques del principio que no son de esta franja.
    sobran: usize,
}

/// Un decodificador de libjpeg-turbo. La biblioteca de Rust no ofrece recortar, y sin eso habría que
/// decodificar aparte y copiar.
struct Turbo(raw::tjhandle);

impl Turbo {
    fn nuevo() -> Self {
        // SAFETY: no recibe punteros. Si devuelve nulo, las demás funciones responden con un error.
        Self(unsafe { raw::tj3Init(raw::TJINIT_TJINIT_DECOMPRESS as _) })
    }

    /// Escribe en `salida` solo las filas propias de la franja.
    fn decodificar(
        &self,
        f: &Franja,
        factor: ScalingFactor,
        por_fila: usize,
        ancho: usize,
        salida: &mut [u8],
    ) -> Option<()> {
        let bien = |r: i32| (r == 0).then_some(());
        let (jpeg, largo) = (f.jpeg.as_ptr(), f.jpeg.len() as _);
        let region = raw::tjregion {
            x: 0,
            y: (f.sobran * por_fila) as _,
            w: ancho as _,
            h: (salida.len() / (ancho * 4)) as _,
        };
        let escala = raw::tjscalingfactor { num: factor.num() as _, denom: factor.denom() as _ };
        // SAFETY: `jpeg` y `largo` describen un vector vivo. Con el tamaño de la cabecera ya
        // comprobado, se escriben `h` filas de `ancho` píxeles de 4 bytes: justo lo que mide
        // `salida`. Los datos dañados, incluso los avisos, vuelven como error.
        unsafe {
            bien(raw::tj3SetCroppingRegion(self.0, raw::tjregion { x: 0, y: 0, w: 0, h: 0 }))?;
            bien(raw::tj3DecompressHeader(self.0, jpeg, largo))?;
            let medida = |cual| raw::tj3Get(self.0, cual as _) as usize;
            let (w, h) =
                (medida(raw::TJPARAM_TJPARAM_JPEGWIDTH), medida(raw::TJPARAM_TJPARAM_JPEGHEIGHT));
            if factor.scale(w) != ancho || h != f.alto {
                return None;
            }
            bien(raw::tj3SetScalingFactor(self.0, escala))?;
            bien(raw::tj3SetCroppingRegion(self.0, region))?;
            let formato = raw::TJPF_TJPF_BGRX as _;
            let pixeles = salida.as_mut_ptr();
            bien(raw::tj3Decompress8(self.0, jpeg, largo, pixeles, (ancho * 4) as _, formato))
        }
    }
}

impl Drop for Turbo {
    fn drop(&mut self) {
        // SAFETY: el manejador es propio y no se usa más; nulo está permitido.
        unsafe { raw::tj3Destroy(self.0) }
    }
}

// --- Cabecera ----------------------------------------------------------------------------------

struct Cabecera {
    ancho: usize,
    alto: usize,
    componentes: usize,
    v_max: usize,
    /// 4:2:0: el color tiene la mitad de ancho y de alto.
    color_a_la_mitad: bool,
    mcu_alto: usize,
    /// MCU: el grupo de bloques que se repite a lo largo de toda la foto.
    mcu_por_fila: usize,
    filas: usize,
    /// Componente de cada bloque del MCU, en orden.
    bloques: Vec<usize>,
    dc: [Tabla; MAX_COMPONENTES],
    ac: [Tabla; MAX_COMPONENTES],
    /// Cada cuántos MCU hay una marca de reinicio; 0 si no hay.
    reinicio: usize,
    /// Lo indispensable para decodificar, sin miniaturas ni perfiles.
    minima: Vec<u8>,
    /// Dónde va la altura dentro de `minima`.
    lugar_alto: usize,
    /// Comienzo de los datos en el archivo.
    datos: usize,
}

impl Cabecera {
    /// Solo JPEG comunes: secuenciales, de 8 bits, con todos los colores en una pasada.
    fn leer(jpeg: &[u8]) -> Option<Self> {
        if !jpeg.starts_with(&[0xFF, 0xD8]) {
            return None;
        }
        let mut minima = vec![0xFF, 0xD8];
        let mut crudas: [[Option<Tabla>; 4]; 2] = Default::default();
        let (mut marco, mut reinicio, mut lugar_alto) = (None, 0, 0);
        let mut p = 2;
        loop {
            if *jpeg.get(p)? != 0xFF {
                return None;
            }
            let tipo = *jpeg.get(p + 1)?;
            if tipo == 0xFF {
                p += 1; // relleno permitido entre segmentos
                continue;
            }
            let largo = u16::from_be_bytes([*jpeg.get(p + 2)?, *jpeg.get(p + 3)?]) as usize;
            let segmento = jpeg.get(p..p + 2 + largo)?;
            let cuerpo = segmento.get(4..)?;
            match tipo {
                0xC0 | 0xC1 => {
                    if marco.is_some() || *cuerpo.first()? != 8 {
                        return None;
                    }
                    lugar_alto = minima.len() + 5;
                    marco = Some(cuerpo);
                }
                0xC4 => leer_tablas(cuerpo, &mut crudas)?,
                0xDD => reinicio = u16::from_be_bytes([*cuerpo.first()?, *cuerpo.get(1)?]) as usize,
                // JFIF y Adobe dicen en qué espacio de color está la foto.
                0xDB | 0xE0 | 0xEE | 0xDA => {}
                0xE1..=0xEF | 0xFE => {
                    p += segmento.len();
                    continue;
                }
                // Progresivos (van aparte), aritméticos y otras rarezas.
                _ => return None,
            }
            minima.extend_from_slice(segmento);
            p += segmento.len();
            if tipo == 0xDA {
                return Self::completar(marco?, cuerpo, crudas, reinicio, minima, lugar_alto, p);
            }
        }
    }

    fn completar(
        marco: &[u8],
        pasada: &[u8],
        mut crudas: [[Option<Tabla>; 4]; 2],
        reinicio: usize,
        minima: Vec<u8>,
        lugar_alto: usize,
        datos: usize,
    ) -> Option<Self> {
        let par =
            |i: usize| Some(u16::from_be_bytes([*marco.get(i)?, *marco.get(i + 1)?]) as usize);
        let (alto, ancho, n) = (par(1)?, par(3)?, *marco.get(5)? as usize);
        if ancho == 0 || alto == 0 || !(n == 1 || n == 3) || *pasada.first()? as usize != n {
            return None;
        }
        if pasada.get(1 + 2 * n..4 + 2 * n)? != [0, 63, 0] {
            return None;
        }
        let mut c = Self {
            ancho,
            alto,
            componentes: n,
            v_max: 1,
            color_a_la_mitad: false,
            mcu_alto: 0,
            mcu_por_fila: 0,
            filas: 0,
            bloques: Vec::new(),
            dc: Default::default(),
            ac: Default::default(),
            reinicio,
            minima,
            lugar_alto,
            datos,
        };
        let mut h_max = 1;
        for i in 0..n {
            let (id, tablas) = (pasada[1 + 2 * i], pasada[2 + 2 * i]);
            let del_marco =
                marco.get(6..6 + 3 * n)?.as_chunks::<3>().0.iter().find(|m| m[0] == id)?;
            let (h, v) = ((del_marco[1] >> 4) as usize, (del_marco[1] & 15) as usize);
            if !(1..=4).contains(&h) || !(1..=4).contains(&v) || (n == 1 && (h, v) != (1, 1)) {
                return None;
            }
            (h_max, c.v_max) = (h_max.max(h), c.v_max.max(v));
            c.bloques.extend(std::iter::repeat_n(i, h * v));
            let [dc, ac] = &mut crudas;
            c.dc[i] = dc.get_mut(tablas as usize >> 4)?.clone()?;
            c.ac[i] = ac.get_mut(tablas as usize & 15)?.clone()?.con_saltos();
        }
        c.color_a_la_mitad = c.bloques == [0, 0, 0, 0, 1, 2] && (h_max, c.v_max) == (2, 2);
        c.mcu_alto = 8 * c.v_max;
        c.mcu_por_fila = ancho.div_ceil(8 * h_max);
        c.filas = alto.div_ceil(c.mcu_alto);
        Some(c)
    }

    fn mcu_totales(&self) -> usize {
        self.mcu_por_fila * self.filas
    }

    /// Cabecera para una parte de la foto con esta altura.
    fn con_alto(&self, alto: usize, capacidad: usize) -> Option<Vec<u8>> {
        let mut j = Vec::with_capacity(self.minima.len() + capacidad);
        j.extend_from_slice(&self.minima);
        j[self.lugar_alto..self.lugar_alto + 2]
            .copy_from_slice(&u16::try_from(alto).ok()?.to_be_bytes());
        Some(j)
    }
}

// --- Códigos Huffman ---------------------------------------------------------------------------

const RAPIDOS: u32 = 10;

/// Un código ya interpretado. `largo` 0: no está en la tabla rápida, o no existe.
#[derive(Clone, Copy, Default)]
struct Codigo {
    /// Bits del código.
    largo: u8,
    /// Bits del código más los del valor que lo sigue.
    total: u8,
    /// El símbolo: en los DC, cuántos bits tiene el valor.
    simbolo: u8,
    /// Coeficientes que avanza un código AC; 0 si termina el bloque.
    avance: u8,
}

/// Varios códigos AC seguidos, resueltos de una vez.
#[derive(Clone, Copy, Default)]
struct Salto {
    /// Bits de todos, con sus valores. 0: hay que ir de a uno.
    bits: u8,
    /// Coeficientes que avanzan entre todos.
    avance: u8,
    /// Si el último termina el bloque.
    termina: bool,
}

const SALTOS: u32 = 12;

#[derive(Clone, Default)]
struct Tabla {
    rapida: Vec<Codigo>,
    saltos: Vec<Salto>,
    /// Por largo: primer código, cuántos hay y dónde empiezan en `simbolos`.
    tramos: [(u32, u32, usize); 17],
    simbolos: Vec<u8>,
}

fn leer_tablas(mut cuerpo: &[u8], tablas: &mut [[Option<Tabla>; 4]; 2]) -> Option<()> {
    while let Some(&cual) = cuerpo.first() {
        let cuentas = cuerpo.get(1..17)?;
        let n: usize = cuentas.iter().map(|&c| c as usize).sum();
        let t = Tabla::nueva(cuentas, cuerpo.get(17..17 + n)?)?;
        *tablas.get_mut(cual as usize >> 4)?.get_mut(cual as usize & 15)? = Some(t);
        cuerpo = &cuerpo[17 + n..];
    }
    Some(())
}

impl Tabla {
    fn nueva(cuentas: &[u8], simbolos: &[u8]) -> Option<Self> {
        let mut t = Self {
            rapida: vec![Codigo::default(); 1 << RAPIDOS],
            saltos: Vec::new(),
            tramos: [(0, 0, 0); 17],
            simbolos: simbolos.to_vec(),
        };
        let (mut codigo, mut i) = (0u32, 0);
        for largo in 1..=16u32 {
            let n = cuentas[largo as usize - 1] as u32;
            if codigo + n > 1 << largo {
                return None;
            }
            t.tramos[largo as usize] = (codigo, n, i);
            for _ in 0..n {
                if largo <= RAPIDOS {
                    let desde = (codigo << (RAPIDOS - largo)) as usize;
                    let c = Self::interpretar(largo, simbolos[i]);
                    t.rapida[desde..desde + (1 << (RAPIDOS - largo))].fill(c);
                }
                codigo += 1;
                i += 1;
            }
            codigo <<= 1;
        }
        Some(t)
    }

    /// Prepara los saltos. Solo sirve para los AC: en un DC importa el valor.
    fn con_saltos(mut self) -> Self {
        self.saltos = (0..1u64 << SALTOS)
            .map(|i| {
                let mut s = Salto::default();
                while let Some(c) = self.buscar(i << (64 - SALTOS) << s.bits)
                    && (s.bits + c.total) as u32 <= SALTOS
                {
                    s.bits += c.total;
                    s.avance += c.avance;
                    s.termina = c.avance == 0;
                    if s.termina {
                        break;
                    }
                }
                s
            })
            .collect();
        self
    }

    fn interpretar(largo: u32, simbolo: u8) -> Codigo {
        let (ceros, bits) = (simbolo >> 4, simbolo & 15);
        let avance = if bits > 0 || ceros == 15 { ceros + 1 } else { 0 };
        Codigo { largo: largo as u8, total: largo as u8 + bits, simbolo, avance }
    }

    /// El código con el que empieza `ventana`, alineada a la izquierda.
    #[inline(always)]
    fn buscar(&self, ventana: u64) -> Option<Codigo> {
        let c = self.rapida[(ventana >> (64 - RAPIDOS)) as usize];
        if c.largo != 0 { Some(c) } else { self.buscar_largo(ventana) }
    }

    #[cold]
    fn buscar_largo(&self, ventana: u64) -> Option<Codigo> {
        (RAPIDOS + 1..=16).find_map(|largo| {
            let (primero, n, i) = self.tramos[largo as usize];
            let k = ((ventana >> (64 - largo)) as u32).checked_sub(primero)?;
            (k < n).then(|| Self::interpretar(largo, self.simbolos[i + k as usize]))
        })
    }

    /// Bits y largo con los que se escribe un símbolo, si la tabla lo tiene.
    fn escribir(&self, simbolo: u8) -> Option<(u32, u32)> {
        (1..=16).find_map(|largo| {
            let (primero, n, i) = self.tramos[largo as usize];
            let k = self.simbolos[i..i + n as usize].iter().position(|&s| s == simbolo)?;
            Some((primero + k as u32, largo))
        })
    }
}

// --- Recorrido ---------------------------------------------------------------------------------

/// Comienzo de un MCU: su bit y los valores DC acumulados hasta ahí.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Punto {
    bit: u64,
    dc: [i32; MAX_COMPONENTES],
}

/// Lector sobre datos sin escapes, con ocho ceros de más al final.
struct Lector<'a> {
    c: &'a Cabecera,
    datos: &'a [u8],
    bits: u64,
}

impl Lector<'_> {
    /// Al menos 57 bits válidos a partir de `bit`.
    #[inline(always)]
    fn ventana(&self, bit: u64) -> Option<u64> {
        let i = (bit >> 3) as usize;
        let b = self.datos.get(i..i + 8)?;
        Some(u64::from_be_bytes(b.try_into().unwrap()) << (bit & 7))
    }

    /// Avanza un MCU. `None` si aparece algo que no puede ser.
    #[inline(always)]
    fn avanzar(&self, p: &mut Punto) -> Option<()> {
        for &i in &self.c.bloques {
            let mut v = self.ventana(p.bit)?;
            let c = self.c.dc[i].buscar(v)?;
            // Hasta 16 de código y 15 de valor: entran en la ventana.
            let bits = c.simbolo as u32;
            if bits > 15 {
                return None;
            }
            if bits > 0 {
                let valor = (v << c.largo >> (64 - bits)) as i32;
                p.dc[i] += if valor < 1 << (bits - 1) { valor - (1 << bits) + 1 } else { valor };
            }
            let mut usados = c.largo as u32 + bits;
            v <<= usados;

            let ac = &self.c.ac[i];
            let mut k = 1u32;
            while k < 64 {
                if usados > 57 - 31 {
                    p.bit += usados as u64;
                    usados = 0;
                    v = self.ventana(p.bit)?;
                }
                let s = ac.saltos[(v >> (64 - SALTOS)) as usize];
                // Pasado el último coeficiente empieza otro bloque: cerca del final, de a uno.
                if s.bits > 0 && k + (s.avance as u32) < 64 {
                    v <<= s.bits;
                    usados += s.bits as u32;
                    if s.termina {
                        break;
                    }
                    k += s.avance as u32;
                    continue;
                }
                let c = ac.buscar(v)?;
                v <<= c.total;
                usados += c.total as u32;
                if c.avance == 0 {
                    break;
                }
                k += c.avance as u32;
            }
            p.bit += usados as u64;
            // El coeficiente 63 deja k en 64; más que eso son datos dañados o un arranque errado.
            if k > 64 {
                return None;
            }
        }
        (p.bit <= self.bits).then_some(())
    }

    /// Anota los MCU que empiezan en `desde..hasta`, y dónde sigue el siguiente.
    fn recorrer(&self, desde: u64, hasta: u64) -> (Vec<Punto>, Punto) {
        let mut puntos = Vec::with_capacity(self.c.mcu_totales().min(1 << 13));
        let mut p = Punto { bit: desde, ..Default::default() };
        while p.bit < hasta {
            let antes = p;
            puntos.push(antes);
            if self.avanzar(&mut p).is_none() {
                if self.bits - antes.bit < 8 {
                    puntos.pop(); // el relleno del último byte
                    return (puntos, antes);
                }
                // Arranque errado: nada de lo anterior sirve.
                puntos.clear();
                p = Punto { bit: p.bit.max(antes.bit) + 1, ..Default::default() };
            }
        }
        (puntos, p)
    }
}

/// Agrega los datos sin los escapes (`FF 00`). Se detiene en la primera marca, y en ese caso da `true`.
fn sin_escapes(datos: &[u8], v: &mut Vec<u8>) -> bool {
    let mut resto = datos;
    while let Some(i) = memchr::memchr(0xFF, resto) {
        v.extend_from_slice(&resto[..i]);
        if resto.get(i + 1) != Some(&0) {
            return true;
        }
        v.push(0xFF);
        resto = &resto[i + 2..];
    }
    v.extend_from_slice(resto);
    false
}

#[inline(always)]
fn tiene_ff(x: u64) -> bool {
    const UNOS: u64 = 0x0101_0101_0101_0101;
    let y = !x; // un FF pasa a ser un cero, y los ceros se encuentran así
    y.wrapping_sub(UNOS) & x & (UNOS << 7) != 0
}

// --- Cortes ------------------------------------------------------------------------------------

/// Dónde se puede cortar la foto.
enum Cortes<'a> {
    /// En cualquier fila, a medida que se la recorre.
    Recorrido(Recorrido<'a>),
    /// En las marcas de reinicio que coinciden con un comienzo de fila.
    Marcas(Marcas<'a>),
    /// En cualquier fila, cuando la completaron todas las pasadas de un progresivo.
    Pasadas(Pasadas),
}

/// Lo que ocupa una franja, con las filas vecinas que haga falta decodificar.
struct Lugar {
    /// Filas de bloques.
    desde: usize,
    hasta: usize,
    /// Cuántas del principio son vecinas.
    sobran: usize,
    inicio: Punto,
    fin: u64,
}

impl Lugar {
    fn nuevo(c: &Cabecera, desde: usize, hasta: usize, vecinas: usize, paso: usize) -> Self {
        let a = desde.saturating_sub(vecinas) / paso * paso;
        let b = (hasta + vecinas).next_multiple_of(paso).min(c.filas);
        Self { desde: a, hasta: b, sobran: desde - a, inicio: Punto::default(), fin: 0 }
    }

    /// Píxeles de alto.
    fn alto(&self, c: &Cabecera) -> usize {
        (self.hasta * c.mcu_alto).min(c.alto) - self.desde * c.mcu_alto
    }
}

impl<'a> Cortes<'a> {
    fn buscar(jpeg: &'a [u8], hilos: usize) -> Option<(Cabecera, Self)> {
        let Some(c) = Cabecera::leer(jpeg) else {
            let (c, p) = progresivo::leer(jpeg)?;
            return Some((c, Self::Pasadas(p)));
        };
        let crudos = &jpeg[c.datos..];
        let cortes = if c.reinicio > 0 {
            Self::Marcas(Marcas::buscar(&c, crudos)?)
        } else {
            Self::Recorrido(Recorrido::nuevo(crudos, hilos))
        };
        Some((c, cortes))
    }

    /// Filas de bloques entre un corte posible y el siguiente.
    fn paso(&self, c: &Cabecera) -> usize {
        match self {
            Self::Recorrido(_) | Self::Pasadas(_) => 1,
            Self::Marcas(m) => m.paso(c),
        }
    }

    fn armar(&self, c: &Cabecera, lugar: &Lugar) -> Option<Franja> {
        match self {
            Self::Recorrido(r) => r.armar(c, lugar),
            Self::Marcas(m) => m.armar(c, lugar),
            Self::Pasadas(p) => p.armar(c, lugar),
        }
    }
}

struct Marcas<'a> {
    datos: &'a [u8],
    intervalos: Vec<usize>,
    fin: usize,
    /// Cada cuántos intervalos vuelve a empezar una fila justa.
    cada: usize,
}

impl<'a> Marcas<'a> {
    fn buscar(c: &Cabecera, datos: &'a [u8]) -> Option<Self> {
        let cada =
            (1..=c.mcu_por_fila).find(|k| (k * c.reinicio).is_multiple_of(c.mcu_por_fila))?;
        let mut intervalos = vec![0];
        let mut i = 0;
        let fin = loop {
            i += memchr::memchr(0xFF, datos.get(i..)?)?;
            match *datos.get(i + 1)? {
                0 => i += 2,
                0xFF => i += 1,
                m @ 0xD0..=0xD7 => {
                    if m as usize - 0xD0 != (intervalos.len() - 1) % 8 {
                        return None; // falta alguna: el archivo está dañado
                    }
                    i += 2;
                    intervalos.push(i);
                }
                _ => break i,
            }
        };
        let completa = intervalos.len() == c.mcu_totales().div_ceil(c.reinicio);
        completa.then_some(Self { datos, intervalos, fin, cada })
    }

    fn paso(&self, c: &Cabecera) -> usize {
        self.cada * c.reinicio / c.mcu_por_fila
    }

    fn ubicar(&self, c: &Cabecera, desde: usize, hasta: usize, vecinas: usize) -> Lugar {
        Lugar::nuevo(c, desde, hasta, vecinas, self.paso(c))
    }

    fn armar(&self, c: &Cabecera, l: &Lugar) -> Option<Franja> {
        let Self { datos, intervalos, fin, cada } = self;
        let paso = self.paso(c);
        let hasta_el_final = l.hasta == c.filas;
        let (ia, ib) = (l.desde / paso * cada, l.hasta / paso * cada);
        let hasta = if hasta_el_final { *fin } else { intervalos[ib] - 2 };
        let alto = l.alto(c);
        let mut j = c.con_alto(alto, hasta - intervalos[ia] + 2)?;
        let base = j.len();
        j.extend_from_slice(&datos[intervalos[ia]..hasta]);
        // Las marcas van numeradas de 0 a 7 en ronda, desde el principio de cada archivo.
        let ultimo = if hasta_el_final { intervalos.len() } else { ib };
        for k in ia + 1..ultimo {
            j[base + intervalos[k] - intervalos[ia] - 1] = 0xD0 + ((k - ia - 1) % 8) as u8;
        }
        j.extend_from_slice(&[0xFF, 0xD9]);
        Some(Franja { jpeg: j, alto, sobran: l.sobran })
    }
}

/// Bytes de más que lleva cada trozo, para poder terminar el MCU que empieza al final.
const MARGEN: usize = 8 * 1024;
const TROZO_MINIMO: usize = 16 * 1024;

/// Los datos, en trozos que se limpian y se recorren por separado.
struct Recorrido<'a> {
    crudos: &'a [u8],
    limites: Vec<usize>,
    trozos: Vec<OnceLock<Trozo>>,
}

struct Trozo {
    /// Sin escapes, con el margen y ocho ceros.
    datos: Vec<u8>,
    /// Los que son suyos, sin el margen.
    bits: u64,
    /// Acá terminan los datos de la foto.
    ultimo: bool,
    /// Contados desde su comienzo.
    puntos: Vec<Punto>,
    fin: Punto,
    /// Bits de todos los anteriores. Se sabe al empalmarlo.
    antes: OnceLock<u64>,
}

impl<'a> Recorrido<'a> {
    fn nuevo(crudos: &'a [u8], hilos: usize) -> Self {
        // Más trozos que hilos: así las primeras franjas se conocen antes.
        let n = (hilos * 3).min(crudos.len() / TROZO_MINIMO).max(1);
        let mut limites: Vec<usize> = (0..=n).map(|i| crudos.len() * i / n).collect();
        for l in &mut limites[1..n] {
            // Un escape no se puede partir al medio.
            while *l < crudos.len() && crudos[*l - 1] == 0xFF {
                *l += 1;
            }
        }
        Self { crudos, limites, trozos: (0..n).map(|_| OnceLock::new()).collect() }
    }

    fn recorrer(&self, c: &Cabecera, i: usize) {
        // Tras una tira larga de FF, un límite puede quedar pasado del siguiente.
        let (desde, hasta) = (self.limites[i], self.limites[i + 1].max(self.limites[i]));
        let mut datos = Vec::with_capacity(hasta - desde + MARGEN + 8);
        let ultimo =
            sin_escapes(&self.crudos[desde..hasta], &mut datos) || i + 1 == self.trozos.len();
        let bits = datos.len() as u64 * 8;
        if !ultimo {
            sin_escapes(&self.crudos[hasta..(hasta + MARGEN).min(self.crudos.len())], &mut datos);
        }
        let con_margen = datos.len() as u64 * 8;
        datos.extend_from_slice(&[0; 8]);
        let (puntos, fin) = Lector { c, datos: &datos, bits: con_margen }.recorrer(0, bits);
        _ = self.trozos[i].set(Trozo { datos, bits, ultimo, puntos, fin, antes: OnceLock::new() });
    }

    fn armar(&self, c: &Cabecera, l: &Lugar) -> Option<Franja> {
        let postiza = usize::from(l.desde > 0);
        let alto = l.alto(c) + postiza * c.mcu_alto;
        let largo = ((l.fin - l.inicio.bit) / 8) as usize * 65 / 64 + 4096;
        let mut e = Escritor::sobre(c.con_alto(alto, largo)?);
        if postiza > 0 {
            e.fila_postiza(c, l.inicio.dc)?;
        }
        for t in self.trozos.iter().map_while(OnceLock::get) {
            let Some(&antes) = t.antes.get() else { break };
            let (desde, hasta) = (l.inicio.bit.max(antes), l.fin.min(antes + t.bits));
            if desde < hasta {
                e.copiar(&t.datos, desde - antes, hasta - antes);
            }
        }
        Some(Franja { jpeg: e.terminar(), alto, sobran: l.sobran + postiza })
    }
}

/// Une los trozos en orden, a medida que se terminan de recorrer.
struct Empalme {
    /// El próximo trozo, y los bits que hay antes.
    trozo: usize,
    antes: u64,
    /// Hasta dónde se sabe con certeza, y cuántos MCU van.
    p: Punto,
    vistos: usize,
    /// El comienzo de cada fila de bloques.
    inicios: Vec<Punto>,
    /// Si un trozo no se sincroniza, hay que releerlo. Un poco está bien; mucho, no conviene.
    paciencia: usize,
    /// Dónde terminan los datos, cuando ya se vio todo.
    fin: Option<u64>,
}

impl Empalme {
    fn nuevo(c: &Cabecera) -> Self {
        Self {
            trozo: 0,
            antes: 0,
            p: Punto::default(),
            vistos: 0,
            inicios: Vec::with_capacity(c.filas),
            paciencia: c.mcu_totales() / 20 + 64,
            fin: None,
        }
    }

    /// Suma los trozos que ya estén. `None` si la foto no se puede repartir.
    fn avanzar(&mut self, c: &Cabecera, trozos: &[OnceLock<Trozo>]) -> Option<()> {
        while self.fin.is_none()
            && let Some(t) = trozos.get(self.trozo).and_then(OnceLock::get)
        {
            self.unir(c, t)?;
            self.trozo += 1;
            self.antes += t.bits;
            if t.ultimo {
                self.inicios.truncate(c.filas);
                if self.vistos < c.mcu_totales() || self.inicios.len() < c.filas {
                    return None;
                }
                self.fin = Some(self.antes);
            }
        }
        Some(())
    }

    fn unir(&mut self, c: &Cabecera, t: &Trozo) -> Option<()> {
        let (total, ancho, antes) = (c.mcu_totales(), c.mcu_por_fila, self.antes);
        _ = t.antes.set(antes);
        if self.vistos >= total {
            return Some(()); // sobran datos después de la foto
        }
        let l = Lector { c, datos: &t.datos, bits: t.datos.len() as u64 * 8 - 64 };
        // Dentro del trozo se cuenta desde su comienzo.
        let mut p = Punto { bit: self.p.bit.checked_sub(antes)?, dc: self.p.dc };
        let global = |p: Punto| Punto { bit: p.bit + antes, dc: p.dc };
        let mut j = 0;
        while self.vistos < total && p.bit < t.fin.bit {
            j += t.puntos[j..].partition_point(|q| q.bit < p.bit);
            if let Some(q) = t.puntos.get(j)
                && q.bit == p.bit
            {
                // De acá en adelante, el trozo vale: solo hay que sumarle lo acumulado.
                let sumar = |q: &Punto| Punto {
                    bit: q.bit,
                    dc: std::array::from_fn(|k| {
                        q.dc[k].wrapping_add(p.dc[k]).wrapping_sub(t.puntos[j].dc[k])
                    }),
                };
                let primera = self.vistos.next_multiple_of(ancho) - self.vistos;
                let filas = t.puntos[j..].iter().skip(primera).step_by(ancho);
                self.inicios.extend(filas.map(|q| global(sumar(q))));
                self.vistos += t.puntos.len() - j;
                p = sumar(&t.fin);
                break;
            }
            if self.vistos.is_multiple_of(ancho) {
                self.inicios.push(global(p));
            }
            l.avanzar(&mut p)?;
            self.vistos += 1;
            self.paciencia = self.paciencia.checked_sub(1)?;
        }
        self.p = global(p);
        Some(())
    }

    /// Dónde está una franja, si ya se sabe.
    fn ubicar(&self, c: &Cabecera, desde: usize, hasta: usize, vecinas: usize) -> Option<Lugar> {
        let l = Lugar::nuevo(c, desde, hasta, vecinas, 1);
        let fin = if l.hasta == c.filas { self.fin? } else { self.inicios.get(l.hasta)?.bit };
        Some(Lugar { inicio: self.inicios[l.desde], fin, ..l })
    }
}

/// Escribe bits con los escapes que pide el formato.
struct Escritor {
    salida: Vec<u8>,
    bits: u64,
    n: u32,
}

impl Escritor {
    fn sobre(salida: Vec<u8>) -> Self {
        Self { salida, bits: 0, n: 0 }
    }

    /// Hasta 32 bits por vez.
    #[inline(always)]
    fn poner(&mut self, valor: u32, n: u32) {
        self.bits = self.bits << n | valor as u64;
        self.n += n;
        if self.n >= 32 {
            self.n -= 32;
            let b = ((self.bits >> self.n) as u32).to_be_bytes();
            if b.contains(&0xFF) {
                b.into_iter().for_each(|b| self.byte(b));
            } else {
                self.salida.extend_from_slice(&b);
            }
        }
    }

    fn byte(&mut self, b: u8) {
        self.salida.push(b);
        if b == 0xFF {
            self.salida.push(0);
        }
    }

    /// Copia un tramo de bits de datos sin escapes, que terminan en ocho ceros de más.
    fn copiar(&mut self, datos: &[u8], mut desde: u64, hasta: u64) {
        let leer = |bit: u64| {
            let i = (bit >> 3) as usize;
            u64::from_be_bytes(datos[i..i + 8].try_into().unwrap()) << (bit & 7)
        };
        // Hasta quedar en un byte justo.
        let n = (hasta - desde).min((8 - self.n % 8) as u64 % 8) as u32;
        if n > 0 {
            self.poner((leer(desde) >> (64 - n)) as u32, n);
            desde += n as u64;
        }
        if self.n.is_multiple_of(8) {
            self.vaciar();
            // De a siete bytes: es lo que siempre trae completo una lectura corrida.
            while hasta - desde >= 56 {
                let v = leer(desde);
                let b = v.to_be_bytes();
                if tiene_ff(v & !0xFF) && b[..7].contains(&0xFF) {
                    b[..7].iter().for_each(|&b| self.byte(b));
                } else {
                    self.salida.extend_from_slice(&b);
                    self.salida.pop();
                }
                desde += 56;
            }
        }
        while desde < hasta {
            let n = (hasta - desde).min(32) as u32;
            self.poner((leer(desde) >> (64 - n)) as u32, n);
            desde += n as u64;
        }
    }

    /// Pasa a la salida los bytes enteros que haya pendientes.
    fn vaciar(&mut self) {
        while self.n >= 8 {
            self.n -= 8;
            self.byte((self.bits >> self.n) as u8);
        }
    }

    /// Una fila de bloques lisos que deja los DC acumulados en estos valores.
    fn fila_postiza(&mut self, c: &Cabecera, mut faltan: [i32; MAX_COMPONENTES]) -> Option<()> {
        let mut dc = Vec::new();
        let mut fin_de_bloque = Vec::new();
        for i in 0..c.componentes {
            // Un archivo optimizado trae solo los códigos que usa: hay que arreglarse con esos.
            dc.push((0..=11u8).map(|s| c.dc[i].escribir(s)).collect::<Vec<_>>());
            fin_de_bloque.push(c.ac[i].escribir(0)?);
        }
        for _ in 0..c.mcu_por_fila {
            for &i in &c.bloques {
                let cuanto = faltan[i].unsigned_abs();
                let s = (1..=11).rev().find(|&s| dc[i][s].is_some() && 1 << (s - 1) <= cuanto);
                let s = s.unwrap_or(0);
                let (codigo, largo) = dc[i][s]?;
                self.poner(codigo, largo);
                if s > 0 {
                    let maximo = (1i32 << s) - 1;
                    let d = faltan[i].clamp(-maximo, maximo);
                    faltan[i] -= d;
                    self.poner(if d < 0 { d + maximo } else { d } as u32, s as u32);
                }
                self.poner(fin_de_bloque[i].0, fin_de_bloque[i].1);
            }
        }
        (faltan == [0; MAX_COMPONENTES]).then_some(())
    }

    fn terminar(mut self) -> Vec<u8> {
        let relleno = (8 - self.n % 8) % 8;
        self.bits = self.bits << relleno | ((1 << relleno) - 1);
        self.n += relleno;
        self.vaciar();
        self.salida.extend_from_slice(&[0xFF, 0xD9]);
        self.salida
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::reducir;
    use turbojpeg::{Decompressor, Image, PixelFormat};

    /// Mezcla de zonas lisas, degradados y ruido, para que haya bloques de todo tipo.
    fn imagen(ancho: usize, alto: usize) -> Vec<u8> {
        let mut azar = 12345u32;
        let mut v = Vec::with_capacity(ancho * alto * 3);
        for y in 0..alto {
            for x in 0..ancho {
                azar = azar.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let ruido = if (x / 40 + y / 56) % 3 == 0 { (azar >> 16) as u8 & 127 } else { 0 };
                let base = if y % 200 < 60 { 255 } else { (x * 255 / ancho) as u8 / 2 };
                v.extend([base ^ ruido, (y * 255 / alto) as u8 / 2 + ruido / 2, base / 3 + ruido]);
            }
        }
        v
    }

    fn comprimir(
        (ancho, alto): (usize, usize),
        submuestreo: raw::TJSAMP,
        calidad: i32,
        ajustes: &[(raw::TJPARAM, i32)],
    ) -> Vec<u8> {
        let rgb = imagen(ancho, alto);
        unsafe {
            let h = raw::tj3Init(raw::TJINIT_TJINIT_COMPRESS as i32);
            raw::tj3Set(h, raw::TJPARAM_TJPARAM_SUBSAMP as i32, submuestreo as i32);
            raw::tj3Set(h, raw::TJPARAM_TJPARAM_QUALITY as i32, calidad);
            for &(cual, valor) in ajustes {
                assert_eq!(raw::tj3Set(h, cual as i32, valor), 0);
            }
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            let formato = raw::TJPF_TJPF_RGB;
            let r = raw::tj3Compress8(
                h,
                rgb.as_ptr(),
                ancho as i32,
                0,
                alto as i32,
                formato as i32,
                &mut p,
                &mut n,
            );
            assert_eq!(r, 0);
            let v = std::slice::from_raw_parts(p, n as usize).to_vec();
            raw::tj3Free(p.cast());
            raw::tj3Destroy(h);
            v
        }
    }

    fn de_corrido(jpeg: &[u8], factor: ScalingFactor) -> Option<Vec<u8>> {
        let mut d = Decompressor::new().unwrap();
        d.set_accept_warnings(true);
        let c = d.read_header(jpeg).ok()?;
        d.set_scaling_factor(factor).unwrap();
        let (w, h) = (factor.scale(c.width), factor.scale(c.height));
        let mut v = vec![0u8; w * h * 4];
        let pixels = v.as_mut_slice();
        let i = Image { pixels, width: w, pitch: w * 4, height: h, format: PixelFormat::BGRX };
        d.decompress(jpeg, i).ok()?;
        Some(v)
    }

    const SUBMUESTREOS: [raw::TJSAMP; 5] = [
        raw::TJSAMP_TJSAMP_444,
        raw::TJSAMP_TJSAMP_422,
        raw::TJSAMP_TJSAMP_420,
        raw::TJSAMP_TJSAMP_440,
        raw::TJSAMP_TJSAMP_GRAY,
    ];

    #[test]
    fn da_exactamente_lo_mismo_que_de_corrido() {
        let optimizar = (raw::TJPARAM_TJPARAM_OPTIMIZE, 1);
        let progresivo = (raw::TJPARAM_TJPARAM_PROGRESSIVE, 1);
        for s in SUBMUESTREOS {
            for (tamano, calidad, ajustes) in [
                ((1203, 901), 90, &[][..]),
                ((1200, 896), 60, &[optimizar][..]),
                ((777, 1301), 98, &[optimizar][..]),
                ((1203, 901), 90, &[progresivo][..]),
                ((777, 1301), 98, &[progresivo][..]),
            ] {
                let j = comprimir(tamano, s, calidad, ajustes);
                for n in 1..=8 {
                    let f = ScalingFactor::new(n, 8);
                    let m = repartir(&j, f, 6, &Ajuste::default());
                    let m = m.unwrap_or_else(|| panic!("no repartió {tamano:?} {s} {n}/8"));
                    assert!(Some(&m.bgrx) == de_corrido(&j, f).as_ref(), "{tamano:?} {s} {n}/8");
                    for d in [(m.ancho * 5 / 9, m.alto * 5 / 9), (m.ancho - 1, m.alto - 1), (9, 7)]
                    {
                        let achicada =
                            repartir(&j, f, 6, &Ajuste { destino: Some(d), ..Default::default() })
                                .unwrap();
                        assert_eq!((achicada.ancho, achicada.alto), d);
                        let bien = achicada.bgrx == reducir(&m, d.0, d.1).bgrx;
                        assert!(bien, "{tamano:?} {s} {n}/8 a {d:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn aprovecha_las_marcas_de_reinicio() {
        for s in SUBMUESTREOS {
            for marcas in [
                (raw::TJPARAM_TJPARAM_RESTARTROWS, 1),
                (raw::TJPARAM_TJPARAM_RESTARTROWS, 3),
                (raw::TJPARAM_TJPARAM_RESTARTBLOCKS, 10),
            ] {
                let j = comprimir((1280, 1001), s, 85, &[marcas]);
                for n in [2, 4, 7, 8] {
                    let f = ScalingFactor::new(n, 8);
                    let m = repartir(&j, f, 5, &Ajuste::default())
                        .unwrap_or_else(|| panic!("{s} {marcas:?} {n}/8"));
                    assert!(Some(m.bgrx) == de_corrido(&j, f), "{s} {marcas:?} {n}/8");
                }
            }
        }
    }

    #[test]
    fn con_archivos_danados_coincide_o_se_abstiene() {
        let mut azar = 99u32;
        let mut siguiente = |n: usize| {
            azar = azar.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (azar >> 8) as usize % n
        };
        let marcas = (raw::TJPARAM_TJPARAM_RESTARTROWS, 1);
        let mut repartidos = 0;
        let progresivo = (raw::TJPARAM_TJPARAM_PROGRESSIVE, 1);
        for ajustes in [&[][..], &[marcas][..], &[progresivo][..]] {
            let bueno = comprimir((640, 480), raw::TJSAMP_TJSAMP_420, 80, ajustes);
            for i in 0..400 {
                let mut j = bueno.clone();
                if i % 4 == 0 {
                    j.truncate(siguiente(j.len()));
                } else {
                    for _ in 0..1 + i % 3 {
                        let p = siguiente(j.len());
                        j[p] ^= 1 << siguiente(8);
                    }
                }
                let f = ScalingFactor::new(if i % 2 == 0 { 8 } else { 4 }, 8);
                if let Some(m) = repartir(&j, f, 4, &Ajuste::default()) {
                    repartidos += 1;
                    assert!(Some(m.bgrx) == de_corrido(&j, f), "caso {i}");
                }
            }
        }
        assert!(repartidos > 0);
    }

    #[test]
    fn un_progresivo_incompleto_no_se_reparte() {
        let progresivo = (raw::TJPARAM_TJPARAM_PROGRESSIVE, 1);
        let j = comprimir((900, 700), raw::TJSAMP_TJSAMP_420, 85, &[progresivo]);
        assert!(repartir(&j, ScalingFactor::ONE, 4, &Ajuste::default()).is_some());
        let ultima = j.windows(2).rposition(|m| m == [0xFF, 0xDA]).unwrap();
        // Sin la última pasada, sigue siendo un archivo válido.
        let corto = [&j[..ultima], &[0xFF, 0xD9]].concat();
        assert!(de_corrido(&corto, ScalingFactor::ONE).is_some());
        assert!(repartir(&corto, ScalingFactor::ONE, 4, &Ajuste::default()).is_none());
        assert!(repartir(&j[..j.len() - 2], ScalingFactor::ONE, 4, &Ajuste::default()).is_none());
    }

    #[test]
    fn encuentra_los_ff() {
        assert!(!tiene_ff(0) && !tiene_ff(0xFEFE_FEFE_0100_807F));
        assert!((0..8).all(
            |i| tiene_ff(0xFF << (8 * i)) && tiene_ff(0x7F01_FEFE_0080_FE00 | 0xFF << (8 * i))
        ));
    }
}
