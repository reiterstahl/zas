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
//! El valor base (DC) de cada bloque se guarda como diferencia con el anterior. Una franja del medio
//! necesita partir del valor acumulado, así que lleva adelante una fila postiza que suma justo eso y
//! después se descarta. Ante cualquier duda se devuelve `None` y se decodifica como siempre.

use crate::color::Perfil;
use crate::escalar::{Bordes, Reductor};
use crate::{Mapa, Parte};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, mpsc};
use turbojpeg::{ScalingFactor, raw};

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
    let c = Cabecera::leer(jpeg)?;
    let cortes = if c.reinicio > 0 {
        Cortes::por_marcas(&c, &jpeg[c.datos..])?
    } else {
        Cortes::por_recorrido(&c, &jpeg[c.datos..], hilos)?
    };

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
    let mut trabajos = Vec::new();
    for l in limites.windows(2) {
        let salen = |l| reductor.as_ref().map_or(pixel(l), |r| r.filas_antes_de(pixel(l)));
        let y = salen(l[0]);
        let (mia, demas) = resto.split_at_mut((salen(l[1]) - y) * final_.0 * 4);
        resto = demas;
        trabajos.push((l[0], l[1], y, mia));
    }
    let cola = Mutex::new(trabajos.into_iter());
    let fallo = AtomicBool::new(false);
    let (perfil, avisar) = (ajuste.perfil, ajuste.avisar);
    let avisar = |y, pixeles: &[u8]| {
        avisar.is_none_or(|a| a(Parte { ancho: final_.0, alto: final_.1, y, pixeles }))
    };
    std::thread::scope(|s| {
        let (terminadas, llegan) = mpsc::channel();
        for _ in 0..hilos.min(limites.len() - 1) {
            let terminadas = terminadas.clone();
            let (cola, fallo, reductor, bordes) = (&cola, &fallo, &reductor, &bordes);
            let (c, cortes) = (&c, &cortes);
            s.spawn(move || {
                let d = Turbo::nuevo();
                let mut propia = Vec::new();
                while !fallo.load(Ordering::Relaxed) {
                    let Some((desde, hasta, y, salida)) = cola.lock().unwrap().next() else {
                        return;
                    };
                    let hecha = cortes.armar(c, desde, hasta, vecinas).and_then(|f| {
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
                    let Some(hecha) = hecha else {
                        return fallo.store(true, Ordering::Relaxed);
                    };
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
                fallo.store(true, Ordering::Relaxed);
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
                // Progresivos, aritméticos y otras rarezas.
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

/// Lector sobre los datos sin escapes, con ocho ceros de más al final.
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
        let mut puntos = Vec::with_capacity(self.c.mcu_totales().min(1 << 16));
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

/// Saca los escapes (`FF 00`) hasta la primera marca y agrega ocho ceros.
fn sin_escapes(datos: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(datos.len() + 8);
    let mut resto = datos;
    while let Some(i) = memchr::memchr(0xFF, resto) {
        v.extend_from_slice(&resto[..i]);
        if resto.get(i + 1) != Some(&0) {
            resto = &[];
            break;
        }
        v.push(0xFF);
        resto = &resto[i + 2..];
    }
    v.extend_from_slice(resto);
    v.extend_from_slice(&[0; 8]);
    v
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
    /// En cualquier fila: se sabe el estado al comienzo de cada una.
    Filas { datos: Vec<u8>, inicios: Vec<Punto> },
    /// En las marcas de reinicio que coinciden con un comienzo de fila.
    Marcas { datos: &'a [u8], intervalos: Vec<usize>, fin: usize, cada: usize },
}

impl<'a> Cortes<'a> {
    fn por_recorrido(c: &Cabecera, crudos: &[u8], hilos: usize) -> Option<Self> {
        let datos = sin_escapes(crudos);
        let l = Lector { c, datos: &datos, bits: (datos.len() as u64 - 8) * 8 };
        let n = hilos as u64;
        let borde = |i: u64| l.bits / 8 * i / n * 8;
        let trozos: Vec<(Vec<Punto>, Punto)> = std::thread::scope(|s| {
            let l = &l;
            let hilos: Vec<_> = (0..n)
                .map(|i| {
                    let (desde, hasta) = (borde(i), if i + 1 == n { l.bits } else { borde(i + 1) });
                    s.spawn(move || l.recorrer(desde, hasta))
                })
                .collect();
            hilos.into_iter().map(|h| h.join().unwrap()).collect()
        });

        let (total, ancho) = (c.mcu_totales(), c.mcu_por_fila);
        let mut inicios = Vec::with_capacity(c.filas);
        let mut p = Punto::default();
        let mut vistos = 0;
        // Si un trozo no se sincroniza, hay que releerlo acá. Un poco está bien; mucho, no conviene.
        let mut paciencia = total / 20 + 64;
        for (puntos, fin) in &trozos {
            let mut j = 0;
            while vistos < total && p.bit < fin.bit {
                j += puntos[j..].partition_point(|q| q.bit < p.bit);
                if let Some(q) = puntos.get(j)
                    && q.bit == p.bit
                {
                    // De acá en adelante, el trozo vale: solo hay que sumarle lo acumulado.
                    let sumar = |q: &Punto| Punto {
                        bit: q.bit,
                        dc: std::array::from_fn(|k| {
                            q.dc[k].wrapping_add(p.dc[k]).wrapping_sub(puntos[j].dc[k])
                        }),
                    };
                    let primera = vistos.next_multiple_of(ancho) - vistos;
                    inicios.extend(puntos[j..].iter().skip(primera).step_by(ancho).map(sumar));
                    vistos += puntos.len() - j;
                    p = sumar(fin);
                    break;
                }
                if vistos % ancho == 0 {
                    inicios.push(p);
                }
                l.avanzar(&mut p)?;
                vistos += 1;
                paciencia = paciencia.checked_sub(1)?;
            }
        }
        inicios.truncate(c.filas);
        (vistos >= total && inicios.len() == c.filas).then_some(Self::Filas { datos, inicios })
    }

    fn por_marcas(c: &Cabecera, datos: &'a [u8]) -> Option<Self> {
        // Cada cuántos intervalos vuelve a empezar una fila justa.
        let cada =
            (1..=c.mcu_por_fila).find(|k| (k * c.reinicio).is_multiple_of(c.mcu_por_fila))?;
        let mut intervalos = vec![0];
        let mut i = 0;
        let fin = loop {
            i += datos.get(i..)?.iter().position(|&b| b == 0xFF)?;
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
        (intervalos.len() == c.mcu_totales().div_ceil(c.reinicio)).then_some(Self::Marcas {
            datos,
            intervalos,
            fin,
            cada,
        })
    }

    /// Filas de bloques entre un corte posible y el siguiente.
    fn paso(&self, c: &Cabecera) -> usize {
        match self {
            Self::Filas { .. } => 1,
            Self::Marcas { cada, .. } => cada * c.reinicio / c.mcu_por_fila,
        }
    }

    /// El JPEG con las filas `desde..hasta`, más las vecinas que hagan falta.
    fn armar(&self, c: &Cabecera, desde: usize, hasta: usize, vecinas: usize) -> Option<Franja> {
        let paso = self.paso(c);
        let a = desde.saturating_sub(vecinas) / paso * paso;
        let b = (hasta + vecinas).next_multiple_of(paso).min(c.filas);
        let hasta_el_final = b == c.filas;
        let propio = if hasta_el_final { c.alto - a * c.mcu_alto } else { (b - a) * c.mcu_alto };
        match self {
            Self::Filas { datos, inicios } => {
                let fin =
                    if hasta_el_final { (datos.len() as u64 - 8) * 8 } else { inicios[b].bit };
                let postiza = usize::from(a > 0);
                let alto = propio + postiza * c.mcu_alto;
                let mut e = Escritor::sobre(
                    c.con_alto(alto, ((fin - inicios[a].bit) / 8) as usize * 65 / 64 + 4096)?,
                );
                if a > 0 {
                    e.fila_postiza(c, inicios[a].dc)?;
                }
                e.copiar(datos, inicios[a].bit, fin);
                Some(Franja { jpeg: e.terminar(), alto, sobran: desde - a + postiza })
            }
            Self::Marcas { datos, intervalos, fin, cada } => {
                let (ia, ib) = (a / paso * cada, b / paso * cada);
                let hasta = if hasta_el_final { *fin } else { intervalos[ib] - 2 };
                let mut j = c.con_alto(propio, hasta - intervalos[ia] + 2)?;
                let base = j.len();
                j.extend_from_slice(&datos[intervalos[ia]..hasta]);
                // Las marcas van numeradas de 0 a 7 en ronda, desde el principio de cada archivo.
                let ultimo = if hasta_el_final { intervalos.len() } else { ib };
                for k in ia + 1..ultimo {
                    j[base + intervalos[k] - intervalos[ia] - 1] = 0xD0 + ((k - ia - 1) % 8) as u8;
                }
                j.extend_from_slice(&[0xFF, 0xD9]);
                Some(Franja { jpeg: j, alto: propio, sobran: desde - a })
            }
        }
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
        for s in SUBMUESTREOS {
            for (tamano, calidad, ajustes) in [
                ((1203, 901), 90, &[][..]),
                ((1200, 896), 60, &[optimizar][..]),
                ((777, 1301), 98, &[optimizar][..]),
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
        for ajustes in [&[][..], &[marcas][..]] {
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
    fn no_intenta_con_los_progresivos() {
        let progresivo = (raw::TJPARAM_TJPARAM_PROGRESSIVE, 1);
        let j = comprimir((900, 700), raw::TJSAMP_TJSAMP_420, 85, &[progresivo]);
        assert!(repartir(&j, ScalingFactor::ONE, 4, &Ajuste::default()).is_none());
    }

    #[test]
    fn encuentra_los_ff() {
        assert!(!tiene_ff(0) && !tiene_ff(0xFEFE_FEFE_0100_807F));
        assert!((0..8).all(
            |i| tiene_ff(0xFF << (8 * i)) && tiene_ff(0x7F01_FEFE_0080_FE00 | 0xFF << (8 * i))
        ));
    }
}
