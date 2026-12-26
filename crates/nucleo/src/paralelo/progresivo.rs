//! JPEG progresivos: la foto viene en varias pasadas, cada una con más detalle que la anterior.
//!
//! Una pasada no se puede partir, porque sus códigos dependen de lo que dejaron las anteriores. Pero
//! para leer una fila solo hace falta que la pasada previa ya haya terminado esa misma fila: avanzan
//! todas juntas, cada una un poco detrás de la que necesita. Se tarda lo que tarda la más pesada.
//!
//! Con las filas completas se arma un JPEG común por franja, y sigue igual que con los demás. Los
//! coeficientes son los mismos, así que los píxeles también.

use super::{Cabecera, Escritor, Franja, Lugar, MAX_COMPONENTES, Tabla, leer_tablas};
use std::sync::{Mutex, RwLock};

/// En cuántos trozos se divide el alto. Con más, las pasadas se siguen más de cerca.
const TROZOS: usize = 64;

/// Coeficientes de un bloque, en el orden en que se guardan (zigzag). El 0 (DC) va aparte.
type Bloque = [i16; 64];

/// Las filas de un trozo, de un componente.
#[derive(Default)]
struct Detalle {
    bloques: Vec<Bloque>,
    /// Qué coeficientes de cada bloque no son cero: evita recorrerlos.
    marcas: Vec<u64>,
}

struct Componente {
    /// Bloques por MCU.
    h: usize,
    v: usize,
    /// Bloques que tiene de verdad; los que completan el último MCU no están en sus pasadas propias.
    ancho: usize,
    alto: usize,
    /// Bloques guardados por fila, con los de relleno.
    guardados: usize,
}

pub(super) struct Pasadas {
    componentes: Vec<Componente>,
    pasadas: Vec<Pasada>,
    /// Filas de MCU por trozo.
    por_trozo: usize,
    trozos: usize,
    dc: Vec<RwLock<[Vec<i16>; MAX_COMPONENTES]>>,
    ac: Vec<[RwLock<Detalle>; MAX_COMPONENTES]>,
    /// Bits y largo con los que se vuelve a escribir cada símbolo.
    codigos_dc: Vec<(u32, u32)>,
    codigos_ac: Vec<(u32, u32)>,
    nivel: Nivel,
}

struct Pasada {
    /// Los componentes que trae, cada uno con su tabla.
    de: Vec<(usize, Tabla)>,
    /// Primer y último coeficiente.
    desde: usize,
    hasta: usize,
    /// Si corrige lo que ya había en vez de empezar.
    corrige: bool,
    /// Bits que faltan todavía después de esta pasada.
    bajos: u32,
    /// Sin escapes, con ocho ceros al final.
    datos: Vec<u8>,
    /// La que tiene que ir adelante.
    previa: Option<usize>,
    estado: Mutex<Estado>,
}

#[derive(Default)]
struct Estado {
    lugar: Lectura,
    /// Bloques seguidos sin nada más.
    corrida: u32,
    dc: [i32; MAX_COMPONENTES],
}

/// Por dónde va una pasada.
#[derive(Clone, Copy, Default)]
pub(super) struct Avance {
    hechos: usize,
    ocupada: bool,
}

// --- Lectura -----------------------------------------------------------------------------------

/// `None` si no es progresivo o tiene algo fuera de lo común.
pub(super) fn leer(jpeg: &[u8]) -> Option<(Cabecera, Pasadas)> {
    if !jpeg.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut minima = vec![0xFF, 0xD8];
    let mut tablas: [[Option<Tabla>; 4]; 2] = Default::default();
    let (mut marco, mut lugar_alto): (Option<&[u8]>, _) = (None, 0);
    let mut pasadas: Vec<Pasada> = Vec::new();
    // Bits que faltan de cada coeficiente; al principio, ninguno se vio.
    let mut faltan = [[None::<u8>; 64]; MAX_COMPONENTES];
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
        if tipo == 0xD9 {
            break;
        }
        let largo = u16::from_be_bytes([*jpeg.get(p + 2)?, *jpeg.get(p + 3)?]) as usize;
        let segmento = jpeg.get(p..p + 2 + largo)?;
        let cuerpo = segmento.get(4..)?;
        p += segmento.len();
        match tipo {
            0xC2 => {
                if marco.is_some() || *cuerpo.first()? != 8 {
                    return None;
                }
                marco = Some(cuerpo);
                lugar_alto = minima.len() + 5;
                minima.extend_from_slice(&[0xFF, 0xC0]);
                minima.extend_from_slice(&segmento[2..]);
            }
            0xC4 => leer_tablas(cuerpo, &mut tablas)?,
            // Con otras tablas a mitad de camino habría que saber cuál le toca a cada componente.
            0xDB if !pasadas.is_empty() => return None,
            0xDB => minima.extend_from_slice(segmento),
            // JFIF y Adobe dicen en qué espacio de color está la foto.
            0xE0 | 0xEE if pasadas.is_empty() => minima.extend_from_slice(segmento),
            0xE0..=0xEF | 0xFE => {}
            0xDA => {
                let (datos, fin) = limpiar(jpeg, p)?;
                pasadas.push(Pasada::leer(marco?, cuerpo, &tablas, datos, &mut faltan)?);
                p = fin;
            }
            // Marcas de reinicio, aritméticos y otras rarezas.
            _ => return None,
        }
    }

    let marco = marco?;
    let n = *marco.get(5)? as usize;
    // Si faltara algún detalle, libjpeg-turbo lo disimularía suavizando.
    if n > MAX_COMPONENTES || faltan[..n].iter().flatten().any(|&f| f != Some(0)) {
        return None;
    }
    for i in 0..pasadas.len() {
        pasadas[i].previa = (0..i).rev().find(|&j| {
            let (a, b) = (&pasadas[i], &pasadas[j]);
            (a.desde == 0) == (b.desde == 0) && (a.desde == 0 || a.de[0].0 == b.de[0].0)
        });
    }

    // Las franjas se escriben todas con las mismas tablas.
    let comunes = tablas_comunes();
    minima.extend_from_slice(&comunes);
    let mut nuevas: [[Option<Tabla>; 4]; 2] = Default::default();
    leer_tablas(&comunes[4..], &mut nuevas)?;
    let mut pasada = vec![n as u8];
    pasada.extend(marco.get(6..6 + 3 * n)?.as_chunks::<3>().0.iter().flat_map(|m| [m[0], 0]));
    pasada.extend_from_slice(&[0, 63, 0]);
    minima.extend_from_slice(&[0xFF, 0xDA, 0, pasada.len() as u8 + 2]);
    minima.extend_from_slice(&pasada);
    let c = Cabecera::completar(marco, &pasada, nuevas, 0, minima, lugar_alto, p)?;

    let muestreo: Vec<(usize, usize)> = marco[6..6 + 3 * n]
        .as_chunks::<3>()
        .0
        .iter()
        .map(|m| ((m[1] >> 4) as usize, (m[1] & 15) as usize))
        .collect();
    let h_max = muestreo.iter().map(|m| m.0).max()?;
    let componentes = muestreo
        .iter()
        .map(|&(h, v)| Componente {
            h,
            v,
            ancho: (c.ancho * h).div_ceil(8 * h_max),
            alto: (c.alto * v).div_ceil(8 * c.v_max),
            guardados: c.mcu_por_fila * h,
        })
        .collect();
    let por_trozo = c.filas.div_ceil(TROZOS);
    let trozos = c.filas.div_ceil(por_trozo);
    let codigos = |t: &Tabla| (0..=255).map(|s| t.escribir(s).unwrap_or_default()).collect();
    let pasadas = Pasadas {
        componentes,
        pasadas,
        por_trozo,
        trozos,
        dc: (0..trozos).map(|_| Default::default()).collect(),
        ac: (0..trozos).map(|_| Default::default()).collect(),
        codigos_dc: codigos(&c.dc[0]),
        codigos_ac: codigos(&c.ac[0]),
        nivel: Nivel::del_procesador(),
    };
    Some((c, pasadas))
}

/// Los datos de una pasada sin escapes y con ocho ceros al final, y dónde está la marca que sigue.
fn limpiar(jpeg: &[u8], mut p: usize) -> Option<(Vec<u8>, usize)> {
    let mut v = Vec::new();
    loop {
        let i = p + memchr::memchr(0xFF, jpeg.get(p..)?)?;
        v.extend_from_slice(&jpeg[p..i]);
        if *jpeg.get(i + 1)? != 0 {
            v.extend_from_slice(&[0; 8]);
            return Some((v, i));
        }
        v.push(0xFF);
        p = i + 2;
    }
}

/// Las tablas de ejemplo de la norma, las de luminancia. Tienen todos los símbolos posibles.
fn tablas_comunes() -> Vec<u8> {
    const DC: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
    const AC: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125];
    const FRECUENTES: [u8; 37] = [
        0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61,
        0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52,
        0xD1, 0xF0, 0x24, 0x33, 0x62, 0x72, 0x82,
    ];
    let mut t = vec![0xFF, 0xC4, 0, 2 + 17 + 12 + 17 + 162, 0x00];
    t.extend(DC);
    t.extend(0..=11);
    t.push(0x10);
    t.extend(AC);
    t.extend(FRECUENTES);
    let todos = (0..16u8).flat_map(|ceros| (1..=10).map(move |bits| ceros << 4 | bits));
    t.extend(todos.filter(|s| !FRECUENTES.contains(s)));
    t
}

impl Pasada {
    fn leer(
        marco: &[u8],
        cuerpo: &[u8],
        tablas: &[[Option<Tabla>; 4]; 2],
        datos: Vec<u8>,
        faltan: &mut [[Option<u8>; 64]; MAX_COMPONENTES],
    ) -> Option<Self> {
        let n = *cuerpo.first()? as usize;
        let &[desde, hasta, precision] = cuerpo.get(1 + 2 * n..4 + 2 * n)? else { return None };
        let (desde, hasta) = (desde as usize, hasta as usize);
        let (antes, bajos) = (precision >> 4, precision & 15);
        let corrige = antes > 0;
        let de_a_uno = n == 1 && desde <= hasta && hasta < 64;
        if n == 0 || bajos > 13 || !(if desde == 0 { hasta == 0 } else { de_a_uno }) {
            return None;
        }
        if corrige && antes != bajos + 1 {
            return None;
        }
        let del_marco = marco.get(6..)?.as_chunks::<3>().0;
        let mut de = Vec::new();
        for par in cuerpo[1..1 + 2 * n].as_chunks::<2>().0 {
            let i = del_marco.iter().position(|m| m[0] == par[0])?;
            for f in faltan.get_mut(i)?.get_mut(desde..=hasta)? {
                if *f != corrige.then_some(antes) {
                    return None;
                }
                *f = Some(bajos);
            }
            let tabla = match (desde, corrige) {
                (0, true) => Tabla::default(), // un bit por bloque, sin códigos
                (0, false) => tablas[0].get(par[1] as usize >> 4)?.clone()?,
                _ => tablas[1].get(par[1] as usize & 15)?.clone()?,
            };
            de.push((i, tabla));
        }
        Some(Self {
            de,
            desde,
            hasta,
            corrige,
            bajos: bajos as u32,
            datos,
            previa: None,
            estado: Default::default(),
        })
    }
}

/// Por dónde va la lectura.
#[derive(Clone, Copy, Default)]
struct Lectura {
    i: usize,
    /// Los próximos bits, alineados a la izquierda.
    v: u64,
    n: u32,
}

/// Se arma al empezar cada trozo: como variable propia queda en registros.
struct Bits<'a> {
    datos: &'a [u8],
    l: Lectura,
}

impl Bits<'_> {
    /// Deja al menos 56 bits a mano, sin ningún salto. Pasado el final, siguen los ceros.
    #[inline(always)]
    fn cargar(&mut self) {
        let i = self.l.i.min(self.datos.len() - 8);
        // Los que no entran enteros se vuelven a leer después: son los mismos bits.
        self.l.v |= u64::from_be_bytes(self.datos[i..i + 8].try_into().unwrap()) >> self.l.n;
        self.l.i += ((63 - self.l.n) >> 3) as usize;
        self.l.n |= 56;
    }

    #[inline(always)]
    fn usar(&mut self, n: u32) {
        self.l.v <<= n;
        self.l.n -= n;
    }

    /// Hasta 31 bits, de los que ya están a mano.
    #[inline(always)]
    fn sacar(&mut self, n: u32) -> u32 {
        let x = (self.l.v >> 1 >> (63 - n)) as u32;
        self.usar(n);
        x
    }

    /// Hasta 63 bits, estén a mano o no.
    #[inline(always)]
    fn juntar(&mut self, mut n: u32) -> u64 {
        let mut altos = 0;
        if n > self.l.n {
            self.cargar();
            if n > 56 {
                n -= 24;
                altos = (self.sacar(24) as u64) << n;
                self.cargar();
            }
        }
        let x = self.l.v >> 1 >> (63 - n);
        self.usar(n);
        altos | x
    }

    /// Si se leyó justo todo, sin contar el relleno del último byte.
    fn justo(&self) -> bool {
        let quedan = (self.datos.len() - 8) as i64 * 8 - (self.l.i as i64 * 8 - self.l.n as i64);
        (0..8).contains(&quedan)
    }
}

/// Un valor de `bits` bits como lo guarda el formato: los que empiezan con 0 son negativos.
#[inline(always)]
fn con_signo(valor: u32, bits: u32) -> i32 {
    let v = valor as i32;
    if bits > 0 && v < 1 << (bits - 1) { v - (1 << bits) + 1 } else { v }
}

/// Con qué instrucciones se cuenta y se busca entre los bits. Cambia cuánto se tarda, no el resultado.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Nivel {
    Comun,
    #[cfg(target_arch = "x86_64")]
    Moderno,
    /// Moderno, y además `pdep` es de un solo paso.
    #[cfg(target_arch = "x86_64")]
    Directo,
}

impl Nivel {
    fn del_procesador() -> Self {
        #[cfg(target_arch = "x86_64")]
        {
            use std::arch::is_x86_feature_detected as tiene;
            if tiene!("bmi1") && tiene!("bmi2") && tiene!("lzcnt") && tiene!("popcnt") {
                return if pdep_es_rapida() { Self::Directo } else { Self::Moderno };
            }
        }
        Self::Comun
    }
}

/// Los AMD anteriores a Zen 3 tienen `pdep`, pero tarda cientos de ciclos.
#[cfg(target_arch = "x86_64")]
fn pdep_es_rapida() -> bool {
    use std::arch::x86_64::__cpuid;
    let familia = |x: u32| (x >> 8 & 15) + (x >> 20 & 255);
    match &__cpuid(0).ebx.to_le_bytes() {
        b"Genu" => true,
        b"Auth" => familia(__cpuid(1).eax) >= 0x19,
        _ => false,
    }
}

/// Saltea `n` bits prendidos: el más bajo del resultado es el que sigue, o es 0 si no hay. Con `DIRECTO` hace falta BMI2.
#[inline(always)]
fn siguiente_prendido<const DIRECTO: bool>(x: u64, n: u8) -> u64 {
    #[cfg(target_arch = "x86_64")]
    if DIRECTO {
        // SAFETY: solo se pide con `Nivel::Directo`, que ya comprobó que el procesador la tiene.
        return unsafe { std::arch::x86_64::_pdep_u64(1 << n, x) };
    }
    let menos_uno = |x: u64| x & x.wrapping_sub(1);
    // Casi siempre son pocos. Calcular todos y elegir evita un salto que el procesador no adivina.
    let (a, b) = (menos_uno(x), menos_uno(menos_uno(x)));
    let x = [x, a, b, menos_uno(b)][n as usize & 3];
    (0..n / 4).fold(x, |x, _| menos_uno(menos_uno(menos_uno(menos_uno(x)))))
}

/// Un bit de corrección para cada uno de los coeficientes marcados: lo aleja del cero. El primero
/// es el más alto de `correcciones`.
#[inline(always)]
fn corregir(b: &mut Bloque, mut cuales: u64, mut correcciones: u64, paso: i16) {
    while cuales != 0 {
        let x = &mut b[cuales.trailing_zeros() as usize & 63];
        cuales &= cuales - 1;
        let signo = *x >> 15;
        let suma = paso & (correcciones as i64 >> 63) as i16;
        correcciones <<= 1;
        *x += (suma ^ signo) - signo;
    }
}

impl Estado {
    #[inline(always)]
    fn primera(&mut self, p: &Pasada, bloques: &mut [Bloque], marcas: &mut [u64]) -> Option<()> {
        let t = &p.de[0].1;
        let (mut bits, mut corrida) = (Bits { datos: &p.datos, l: self.lugar }, self.corrida);
        for (b, m) in bloques.iter_mut().zip(marcas) {
            if corrida > 0 {
                corrida -= 1;
                continue;
            }
            let mut k = p.desde;
            while k <= p.hasta {
                bits.cargar();
                let c = t.buscar(bits.l.v)?;
                bits.usar(c.largo as u32);
                let (ceros, n) = (c.simbolo >> 4, c.simbolo as u32 & 15);
                if n > 0 {
                    k += ceros as usize;
                    let valor = con_signo(bits.sacar(n), n) << p.bajos;
                    if k > p.hasta || valor.abs() > 1023 {
                        return None;
                    }
                    b[k & 63] = valor as i16;
                    *m |= 1 << k;
                    k += 1;
                } else if ceros == 15 {
                    k += 16;
                } else {
                    corrida = (1 << ceros) - 1 + bits.sacar(ceros as u32);
                    break;
                }
            }
        }
        (self.lugar, self.corrida) = (bits.l, corrida);
        Some(())
    }

    #[inline(always)]
    fn correccion<const DIRECTO: bool>(
        &mut self,
        p: &Pasada,
        bloques: &mut [Bloque],
        marcas: &mut [u64],
    ) -> Option<()> {
        let (t, paso) = (&p.de[0].1, 1i16 << p.bajos);
        let banda = !0u64 << p.desde & !0u64 >> (63 - p.hasta);
        let (mut bits, mut corrida) = (Bits { datos: &p.datos, l: self.lugar }, self.corrida);
        for (b, m) in bloques.iter_mut().zip(marcas) {
            // Las correcciones vienen intercaladas con los códigos: se juntan y se aplican al final.
            let viejos = *m & banda;
            let mut correcciones = 0;
            let mut resta = banda;
            while corrida == 0 && resta != 0 {
                bits.cargar();
                let c = t.buscar(bits.l.v)?;
                bits.usar(c.largo as u32);
                let (ceros, n) = (c.simbolo >> 4, c.simbolo & 15);
                if n > 1 {
                    return None;
                }
                if n == 0 && ceros < 15 {
                    corrida = (1 << ceros) + bits.sacar(ceros as u32);
                    break;
                }
                // Un bit da el signo: 1 es positivo. Con cuentas y no con un `if`, que fallaría la mitad.
                let signo = ((bits.l.v >> 63) as i16).wrapping_sub(1);
                bits.usar(n as u32);
                let nuevo = (paso ^ signo) - signo;
                // Los ceros que se saltean son los que siguen en cero; los demás llevan corrección.
                let libre = siguiente_prendido::<DIRECTO>(resta & !viejos, ceros);
                if libre == 0 {
                    return None;
                }
                let k = libre.trailing_zeros();
                let pasados = !0u64 << k << 1;
                let cuantos = (resta & viejos & !pasados).count_ones();
                correcciones = correcciones << cuantos | bits.juntar(cuantos);
                if n > 0 {
                    b[k as usize & 63] = nuevo;
                    *m |= 1 << k;
                }
                resta &= pasados;
            }
            if corrida > 0 {
                let cuantos = (resta & viejos).count_ones();
                correcciones = correcciones << cuantos | bits.juntar(cuantos);
                corrida -= 1;
            }
            if viejos != 0 {
                corregir(b, viejos, correcciones << (64 - viejos.count_ones()), paso);
            }
        }
        (self.lugar, self.corrida) = (bits.l, corrida);
        Some(())
    }

    #[inline(always)]
    fn base(&mut self, p: &Pasada, cual: usize, valor: &mut i16) -> Option<()> {
        let mut bits = Bits { datos: &p.datos, l: self.lugar };
        bits.cargar();
        if p.corrige {
            *valor |= (bits.sacar(1) as i16) << p.bajos;
            self.lugar = bits.l;
            return Some(());
        }
        let c = p.de[cual].1.buscar(bits.l.v)?;
        bits.usar(c.largo as u32);
        let n = c.simbolo as u32;
        if n > 11 {
            return None;
        }
        let i = p.de[cual].0;
        self.dc[i] = self.dc[i].wrapping_add(con_signo(bits.sacar(n), n));
        self.lugar = bits.l;
        *valor = i16::try_from(self.dc[i].checked_mul(1 << p.bajos)?).ok()?;
        Some(())
    }
}

// --- Reparto -----------------------------------------------------------------------------------

impl Pasadas {
    pub(super) fn avances(&self) -> Vec<Avance> {
        vec![Avance::default(); self.pasadas.len()]
    }

    /// Qué pasada conviene seguir, y con qué trozo.
    pub(super) fn proxima(&self, avances: &mut [Avance]) -> Option<(usize, usize)> {
        let mut mejor = None;
        // Tanto como lo que falta de la más larga que depende de ella.
        let mut apuro = [0; MAX_COMPONENTES + 1];
        for (i, p) in self.pasadas.iter().enumerate().rev() {
            let a = avances[i];
            let carril = if p.desde == 0 { MAX_COMPONENTES } else { p.de[0].0 };
            apuro[carril] =
                apuro[carril].max(p.datos.len() * (self.trozos - a.hechos) / self.trozos);
            let puede = !a.ocupada
                && a.hechos < self.trozos
                && p.previa.is_none_or(|j| avances[j].hechos > a.hechos);
            if puede && mejor.is_none_or(|(b, _)| apuro[carril] >= b) {
                mejor = Some((apuro[carril], i));
            }
        }
        let i = mejor?.1;
        avances[i].ocupada = true;
        Some((i, avances[i].hechos))
    }

    pub(super) fn terminado(&self, avances: &mut [Avance], i: usize) {
        avances[i].hechos += 1;
        avances[i].ocupada = false;
    }

    /// Si ya pasaron todas por las filas de MCU hasta esta, sin contarla.
    pub(super) fn completas(&self, avances: &[Avance], hasta: usize) -> bool {
        avances.iter().all(|a| a.hechos * self.por_trozo >= hasta || a.hechos == self.trozos)
    }

    /// Sigue una pasada durante un trozo.
    pub(super) fn avanzar(&self, c: &Cabecera, i: usize, trozo: usize) -> Option<()> {
        #[cfg(target_arch = "x86_64")]
        {
            #[target_feature(enable = "bmi1,bmi2,lzcnt,popcnt")]
            fn moderno(p: &Pasadas, c: &Cabecera, i: usize, trozo: usize) -> Option<()> {
                p.seguir::<false>(c, i, trozo)
            }
            #[target_feature(enable = "bmi1,bmi2,lzcnt,popcnt")]
            fn directo(p: &Pasadas, c: &Cabecera, i: usize, trozo: usize) -> Option<()> {
                p.seguir::<true>(c, i, trozo)
            }
            // SAFETY: esos niveles se eligen después de comprobar que el procesador lo tiene.
            match self.nivel {
                Nivel::Moderno => return unsafe { moderno(self, c, i, trozo) },
                Nivel::Directo => return unsafe { directo(self, c, i, trozo) },
                Nivel::Comun => {}
            }
        }
        self.seguir::<false>(c, i, trozo)
    }

    #[inline(always)]
    fn seguir<const DIRECTO: bool>(&self, c: &Cabecera, i: usize, trozo: usize) -> Option<()> {
        let p = &self.pasadas[i];
        let mut e = p.estado.lock().ok()?;
        let filas = (c.filas - trozo * self.por_trozo).min(self.por_trozo);
        let de_uno =
            |comp: &Componente| (comp.alto - trozo * self.por_trozo * comp.v).min(filas * comp.v);
        if p.desde > 0 {
            let cual = p.de[0].0;
            let comp = &self.componentes[cual];
            let mut d = self.ac[trozo][cual].write().ok()?;
            let Detalle { bloques, marcas } = &mut *d;
            if bloques.is_empty() {
                *bloques = vec![[0; 64]; filas * comp.v * comp.guardados];
                *marcas = vec![0; bloques.len()];
            }
            let por_fila = bloques.chunks_exact_mut(comp.guardados);
            for (b, m) in por_fila.zip(marcas.chunks_exact_mut(comp.guardados)).take(de_uno(comp)) {
                let (b, m) = (&mut b[..comp.ancho], &mut m[..comp.ancho]);
                if p.corrige { e.correccion::<DIRECTO>(p, b, m)? } else { e.primera(p, b, m)? }
            }
        } else {
            let mut d = self.dc[trozo].write().ok()?;
            for &(k, _) in &p.de {
                let comp = &self.componentes[k];
                d[k].resize(filas * comp.v * comp.guardados, 0);
            }
            if let &[(k, _)] = &p.de[..] {
                let comp = &self.componentes[k];
                for fila in d[k].chunks_exact_mut(comp.guardados).take(de_uno(comp)) {
                    for valor in &mut fila[..comp.ancho] {
                        e.base(p, 0, valor)?;
                    }
                }
            } else {
                for (fila, m) in (0..filas).flat_map(|f| (0..c.mcu_por_fila).map(move |m| (f, m))) {
                    for (cual, &(k, _)) in p.de.iter().enumerate() {
                        let comp = &self.componentes[k];
                        for y in 0..comp.v {
                            let desde = (fila * comp.v + y) * comp.guardados + m * comp.h;
                            for valor in &mut d[k][desde..desde + comp.h] {
                                e.base(p, cual, valor)?;
                            }
                        }
                    }
                }
            }
        }
        let bien = trozo + 1 < self.trozos
            || (Bits { datos: &p.datos, l: e.lugar }.justo() && e.corrida == 0);
        bien.then_some(())
    }

    /// La franja como un JPEG común.
    pub(super) fn armar(&self, c: &Cabecera, l: &Lugar) -> Option<Franja> {
        #[cfg(target_arch = "x86_64")]
        if self.nivel != Nivel::Comun {
            #[target_feature(enable = "bmi1,bmi2,lzcnt,popcnt")]
            fn moderno(p: &Pasadas, c: &Cabecera, l: &Lugar) -> Option<Franja> {
                p.escribir(c, l)
            }
            // SAFETY: igual que en `avanzar`.
            return unsafe { moderno(self, c, l) };
        }
        self.escribir(c, l)
    }

    #[inline(always)]
    fn escribir(&self, c: &Cabecera, l: &Lugar) -> Option<Franja> {
        let alto = l.alto(c);
        let filas = l.hasta - l.desde;
        let peso: usize = self.pasadas.iter().map(|p| p.datos.len()).sum();
        let mut e = Escritor::sobre(c.con_alto(alto, peso * filas / c.filas * 5 / 4 + 4096)?);
        let mut antes = [0i32; MAX_COMPONENTES];
        for t in l.desde / self.por_trozo..l.hasta.div_ceil(self.por_trozo) {
            let primera = t * self.por_trozo;
            let dc = self.dc[t].read().ok()?;
            let ac: Vec<_> = self.ac[t].iter().map(|d| d.read()).collect::<Result<_, _>>().ok()?;
            for fila in l.desde.max(primera)..l.hasta.min(primera + self.por_trozo) {
                for m in 0..c.mcu_por_fila {
                    for (k, comp) in self.componentes.iter().enumerate() {
                        for y in 0..comp.v {
                            let desde =
                                ((fila - primera) * comp.v + y) * comp.guardados + m * comp.h;
                            for i in desde..desde + comp.h {
                                let valor = dc[k][i] as i32;
                                self.escribir_dc(&mut e, valor - antes[k])?;
                                antes[k] = valor;
                                self.escribir_ac(&mut e, &ac[k].bloques[i], ac[k].marcas[i]);
                            }
                        }
                    }
                }
            }
        }
        Some(Franja { jpeg: e.terminar(), alto, sobran: l.sobran })
    }

    #[inline(always)]
    fn escribir_dc(&self, e: &mut Escritor, d: i32) -> Option<()> {
        let n = 32 - d.unsigned_abs().leading_zeros();
        if n > 11 {
            return None;
        }
        let (codigo, largo) = self.codigos_dc[n as usize];
        e.poner(codigo << n | sin_signo(d, n), largo + n);
        Some(())
    }

    /// Los valores entran en diez bits: se comprobó al leerlos, y corregirlos no los pasa de ahí.
    #[inline(always)]
    fn escribir_ac(&self, e: &mut Escritor, b: &Bloque, mut marcas: u64) {
        let mut previo = 0;
        while marcas != 0 {
            let k = marcas.trailing_zeros();
            marcas &= marcas - 1;
            let mut ceros = k - previo - 1;
            previo = k;
            while ceros > 15 {
                let (codigo, largo) = self.codigos_ac[0xF0];
                e.poner(codigo, largo);
                ceros -= 16;
            }
            let x = b[k as usize & 63] as i32;
            let n = 32 - x.unsigned_abs().leading_zeros();
            let (codigo, largo) = self.codigos_ac[(ceros << 4 | n) as usize & 255];
            e.poner(codigo << n | sin_signo(x, n), largo + n);
        }
        if previo < 63 {
            let (codigo, largo) = self.codigos_ac[0];
            e.poner(codigo, largo);
        }
    }
}

/// Lo contrario de `con_signo`.
#[inline(always)]
fn sin_signo(x: i32, n: u32) -> u32 {
    (x + (x >> 31)) as u32 & ((1 << n) - 1)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn todas_las_versiones_leen_lo_mismo() {
        let jpeg = include_bytes!("../../../../fuzz/semillas/jpeg/progresivo.jpg");
        let leer_con = |nivel| {
            let (c, mut p) = leer(jpeg).unwrap();
            p.nivel = nivel;
            for i in 0..p.pasadas.len() {
                (0..p.trozos).for_each(|t| p.avanzar(&c, i, t).unwrap());
            }
            let l = Lugar::nuevo(&c, 0, c.filas, 0, 1);
            p.armar(&c, &l).unwrap().jpeg
        };
        let mut niveles = vec![Nivel::Comun, Nivel::del_procesador()];
        #[cfg(target_arch = "x86_64")]
        if niveles[1] == Nivel::Directo {
            niveles.push(Nivel::Moderno);
        }
        let salidas: Vec<_> = niveles.into_iter().map(leer_con).collect();
        assert!(salidas[0].len() > 1000 && salidas.iter().all(|s| *s == salidas[0]));
    }

    #[test]
    fn encuentra_el_siguiente_prendido() {
        let x = 0b1011_0110_1111_0001_0011u64 << 40 | 0b1001;
        let prendidos: Vec<u32> = (0..64).filter(|i| x >> i & 1 == 1).collect();
        for n in 0..16u8 {
            let esperado = prendidos.get(n as usize).map_or(0, |i| 1 << i);
            let hallado = siguiente_prendido::<false>(x, n);
            assert_eq!(hallado & hallado.wrapping_neg(), esperado, "{n}");
            #[cfg(target_arch = "x86_64")]
            if Nivel::del_procesador() == Nivel::Directo {
                assert_eq!(siguiente_prendido::<true>(x, n), esperado, "{n}");
            }
        }
    }
}
