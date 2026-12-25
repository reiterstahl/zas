use crate::Mapa;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Mutex;

/// Pesos en coma fija; la suma de cada píxel de salida es exactamente `UNO`.
const UNO: u32 = 1 << 12;

/// Tramo de píxeles de origen que aporta a un píxel de salida.
struct Tramo {
    inicio: usize,
    pesos: Vec<u32>,
}

impl Tramo {
    fn fin(&self) -> usize {
        self.inicio + self.pesos.len()
    }
}

/// Reduce por promedio de área, repartiendo las filas entre los núcleos disponibles.
pub fn reducir(origen: &Mapa, ancho: usize, alto: usize) -> Mapa {
    if (ancho, alto) == (origen.ancho, origen.alto) {
        return Mapa { ancho, alto, bgrx: origen.bgrx.clone() };
    }
    let r = Reductor::nuevo((origen.ancho, origen.alto), (ancho, alto));
    let mut bgrx = vec![0u8; ancho * alto * 4];
    let hilos = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let por_hilo = alto.div_ceil(hilos);
    std::thread::scope(|s| {
        for (i, salida) in bgrx.chunks_mut(por_hilo * ancho * 4).enumerate() {
            let r = &r;
            s.spawn(move || r.reducir_filas(&origen.bgrx, 0, i * por_hilo, salida));
        }
    });
    Mapa { ancho, alto, bgrx }
}

/// Una fila ya angosta: cada canal con 4 bits extra de precisión (0..=4080).
type Fila = Vec<i16>;

/// Filas angostas que hacen falta en más de una franja, con su lugar en el origen.
#[derive(Default)]
pub struct Bordes(Mutex<HashMap<usize, Fila>>);

/// Reduce por promedio de área, de a partes: cada franja del origen por separado, en cualquier orden.
pub struct Reductor {
    ancho_origen: usize,
    ancho: usize,
    columnas: Columnas,
    filas: Vec<Tramo>,
    /// Cuántas filas de origen aportan, como mucho, a una de salida.
    max_filas: usize,
}

impl Reductor {
    pub fn nuevo(origen: (usize, usize), (ancho, alto): (usize, usize)) -> Self {
        assert!(ancho > 0 && alto > 0 && ancho <= origen.0 && alto <= origen.1);
        let filas = tramos(origen.1, alto);
        Self {
            ancho_origen: origen.0,
            ancho,
            columnas: Columnas::nuevas(origen.0, ancho),
            max_filas: filas.iter().map(|t| t.pesos.len()).max().unwrap_or(1),
            filas,
        }
    }

    /// Cuántas filas de salida empiezan antes de la fila `y` del origen.
    pub fn filas_antes_de(&self, y: usize) -> usize {
        self.filas.partition_point(|t| t.inicio < y)
    }

    /// Reduce las filas de origen que hay en `pixeles`, la primera de las cuales es `desde`. En
    /// `salida` van las que empiezan en esta franja; las que siguen en otra quedan para `cerrar`.
    /// Devuelve cuántas completó.
    pub fn franja(
        &self,
        pixeles: &[u8],
        desde: usize,
        salida: &mut [u8],
        bordes: &Bordes,
    ) -> usize {
        let hasta = desde + pixeles.len() / (self.ancho_origen * 4);
        let primera = self.filas_antes_de(desde);
        let ultima = self.filas_antes_de(hasta);
        let completas = self.filas.partition_point(|t| t.fin() <= hasta).max(primera);
        let (salida, _) = salida.split_at_mut((completas - primera) * self.ancho * 4);
        self.reducir_filas(pixeles, desde, primera, salida);

        // Lo que necesitan las filas de salida que empezaron antes o terminan después.
        let de_antes = self.filas[..primera].last().map_or(desde, |t| t.fin().clamp(desde, hasta));
        let de_despues = if completas < ultima { self.filas[completas].inicio } else { hasta };
        for y in (desde..de_antes).chain(de_despues.max(de_antes)..hasta) {
            let mut fila = vec![0; self.ancho * 4];
            self.columnas.aplicar(self.fila(pixeles, y - desde), &mut fila);
            bordes.0.lock().unwrap().insert(y, fila);
        }
        completas - primera
    }

    /// Completa las filas de salida que quedaron repartidas entre franjas. `limites`: dónde empieza
    /// cada una, y al final el alto del origen. Devuelve cuáles eran.
    pub fn cerrar(
        &self,
        limites: impl Iterator<Item = usize>,
        salida: &mut [u8],
        bordes: Bordes,
    ) -> Vec<usize> {
        let bordes = bordes.0.into_inner().unwrap();
        let mut hechas = Vec::new();
        for l in limites {
            let cruzan = self.filas.partition_point(|t| t.fin() <= l)..self.filas_antes_de(l);
            let desde = hechas.last().map_or(0, |&i| i + 1);
            for i in cruzan.start.max(desde)..cruzan.end {
                let t = &self.filas[i];
                let filas: Vec<_> = (t.inicio..t.fin()).map(|y| &*bordes[&y]).collect();
                combinar(&filas, &t.pesos, &mut salida[self.bytes(i..i + 1)]);
                hechas.push(i);
            }
        }
        hechas
    }

    fn bytes(&self, filas: Range<usize>) -> Range<usize> {
        filas.start * self.ancho * 4..filas.end * self.ancho * 4
    }

    fn fila<'a>(&self, pixeles: &'a [u8], y: usize) -> &'a [u8] {
        &pixeles[y * self.ancho_origen * 4..][..self.ancho_origen * 4]
    }

    /// Llena `salida` desde la fila `primera`. `pixeles` empieza en la fila `desde` del origen.
    fn reducir_filas(&self, pixeles: &[u8], desde: usize, primera: usize, salida: &mut [u8]) {
        // Dos filas de salida vecinas comparten la fila de origen del borde: se guardan las últimas.
        let mut angostas = vec![(usize::MAX, vec![0i16; self.ancho * 4]); self.max_filas];
        let filas = self.filas[primera..].iter();
        for (destino, t) in salida.chunks_exact_mut(self.ancho * 4).zip(filas) {
            for y in t.inicio..t.fin() {
                let (cual, fila) = &mut angostas[y % self.max_filas];
                if *cual != y {
                    self.columnas.aplicar(self.fila(pixeles, y - desde), fila);
                    *cual = y;
                }
            }
            let mut usadas = [&[][..]; 8];
            if let Some(usadas) = usadas.get_mut(..t.pesos.len()) {
                for (u, y) in usadas.iter_mut().zip(t.inicio..) {
                    *u = &angostas[y % self.max_filas].1;
                }
                combinar(usadas, &t.pesos, destino);
            } else {
                let usadas: Vec<_> =
                    (t.inicio..t.fin()).map(|y| &*angostas[y % self.max_filas].1).collect();
                combinar(&usadas, &t.pesos, destino);
            }
        }
    }
}

/// Qué píxeles de una fila de origen aportan a cada uno de salida, y cuánto.
struct Columnas {
    tramos: Vec<Tramo>,
    /// Lo mismo, con igual cantidad de pares de píxeles para todos: es lo que pide SSE2. Vacío si el
    /// origen es demasiado angosto.
    #[cfg(target_arch = "x86_64")]
    pares: Vec<[i16; 2]>,
    #[cfg(target_arch = "x86_64")]
    inicios: Vec<usize>,
    #[cfg(target_arch = "x86_64")]
    por_columna: usize,
}

impl Columnas {
    #[cfg(not(target_arch = "x86_64"))]
    fn nuevas(origen: usize, ancho: usize) -> Self {
        Self { tramos: tramos(origen, ancho) }
    }

    #[cfg(not(target_arch = "x86_64"))]
    fn aplicar(&self, origen: &[u8], salida: &mut [i16]) {
        angostar(origen, &self.tramos, salida);
    }

    #[cfg(target_arch = "x86_64")]
    fn nuevas(origen: usize, ancho: usize) -> Self {
        let tramos = tramos(origen, ancho);
        let por_columna = tramos.iter().map(|t| t.pesos.len()).max().unwrap_or(1).div_ceil(2);
        let (mut pares, mut inicios) = (Vec::new(), Vec::new());
        if por_columna * 2 <= origen {
            for t in &tramos {
                // Contra el borde derecho, los pesos que sobran van adelante.
                let inicio = t.inicio.min(origen - por_columna * 2);
                let peso = |x: usize| {
                    x.checked_sub(t.inicio).and_then(|i| t.pesos.get(i)).map_or(0, |&p| p as i16)
                };
                inicios.push(inicio);
                pares.extend((0..por_columna).map(|k| {
                    let x = inicio + k * 2;
                    [peso(x), peso(x + 1)]
                }));
            }
        }
        Self { tramos, pares, inicios, por_columna }
    }

    #[cfg(target_arch = "x86_64")]
    fn aplicar(&self, origen: &[u8], salida: &mut [i16]) {
        // El tamaño fijo deja que el compilador desarme el bucle de adentro.
        match self.por_columna {
            _ if self.pares.is_empty() => angostar(origen, &self.tramos, salida),
            1 => self.de_a_pares::<1>(origen, salida),
            2 => self.de_a_pares::<2>(origen, salida),
            3 => self.de_a_pares::<3>(origen, salida),
            _ => angostar(origen, &self.tramos, salida),
        }
    }

    #[cfg(target_arch = "x86_64")]
    fn de_a_pares<const N: usize>(&self, origen: &[u8], salida: &mut [i16]) {
        use std::arch::x86_64::*;
        let (pares, _) = self.pares.as_chunks::<N>();
        for ((px, &inicio), pares) in
            salida.as_chunks_mut::<4>().0.iter_mut().zip(&self.inicios).zip(pares)
        {
            let tramo = &origen[inicio * 4..][..N * 8];
            // SAFETY: SSE2 está en todo x86-64. Cada lectura es de 8 bytes de `tramo`, que mide
            // N × 8, y la escritura es de los 8 bytes de `px`.
            unsafe {
                let cero = _mm_setzero_si128();
                let mut suma = _mm_set1_epi32(1 << 7);
                for (k, &[a, b]) in pares.iter().enumerate() {
                    let dos = _mm_loadl_epi64(tramo.as_ptr().add(k * 8).cast());
                    // Cada canal del primer píxel al lado del mismo canal del segundo.
                    let juntos = _mm_unpacklo_epi8(dos, _mm_srli_si128::<4>(dos));
                    let pesos = _mm_set1_epi32(i32::from(b) << 16 | i32::from(a));
                    suma =
                        _mm_add_epi32(suma, _mm_madd_epi16(_mm_unpacklo_epi8(juntos, cero), pesos));
                }
                let suma = _mm_srli_epi32::<8>(suma);
                _mm_storel_epi64(px.as_mut_ptr().cast(), _mm_packs_epi32(suma, suma));
            }
        }
    }
}

fn angostar(origen: &[u8], columnas: &[Tramo], salida: &mut [i16]) {
    for (px, tramo) in salida.as_chunks_mut::<4>().0.iter_mut().zip(columnas) {
        let mut acc = [0u32; 4];
        let tramo_px = &origen[tramo.inicio * 4..tramo.fin() * 4];
        for (p, &peso) in tramo_px.as_chunks::<4>().0.iter().zip(&tramo.pesos) {
            for c in 0..4 {
                acc[c] += p[c] as u32 * peso;
            }
        }
        for c in 0..4 {
            px[c] = ((acc[c] + (1 << 7)) >> 8) as i16;
        }
    }
}

/// Suma varias filas angostas, cada una con su peso, y las deja en 8 bits.
fn combinar(filas: &[&[i16]], pesos: &[u32], salida: &mut [u8]) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        #[target_feature(enable = "avx2")]
        fn con_avx2(filas: &[&[i16]], pesos: &[u32], salida: &mut [u8]) {
            sumar(filas, pesos, salida);
        }
        // SAFETY: se acaba de comprobar que el procesador lo tiene.
        return unsafe { con_avx2(filas, pesos, salida) };
    }
    sumar(filas, pesos, salida);
}

#[inline(always)]
fn sumar(filas: &[&[i16]], pesos: &[u32], salida: &mut [u8]) {
    /// Entra en los registros, así la suma no pasa por la memoria.
    const JUNTOS: usize = 32;
    for (i, destino) in salida.chunks_mut(JUNTOS).enumerate() {
        let mut suma = [1i32 << 15; JUNTOS];
        for (fila, &peso) in filas.iter().zip(pesos) {
            let peso = peso as i16;
            let fila = &fila[i * JUNTOS..];
            if let Some(fila) = fila.first_chunk::<JUNTOS>() {
                for (s, &v) in suma.iter_mut().zip(fila) {
                    *s += i32::from(v) * i32::from(peso);
                }
            } else {
                for (s, &v) in suma.iter_mut().zip(fila) {
                    *s += i32::from(v) * i32::from(peso);
                }
            }
        }
        // 8 bits de imagen + 4 extra de precisión + 12 de peso.
        for (d, &s) in destino.iter_mut().zip(&suma) {
            *d = (s >> 16) as u8;
        }
    }
}

fn tramos(origen: usize, destino: usize) -> Vec<Tramo> {
    let razon = origen as f64 / destino as f64;
    (0..destino)
        .map(|i| {
            let (a, b) = (i as f64 * razon, ((i + 1) as f64 * razon).min(origen as f64));
            let inicio = a as usize;
            let fin = (b.ceil() as usize).clamp(inicio + 1, origen);
            let mut pesos: Vec<u32> = (inicio..fin)
                .map(|p| {
                    let cubierto = (b.min((p + 1) as f64) - a.max(p as f64)).max(0.0);
                    (cubierto / razon * UNO as f64).round() as u32
                })
                .collect();
            // El redondeo no debe aclarar ni oscurecer: la diferencia va al peso mayor.
            let total: u32 = pesos.iter().sum();
            let mayor = pesos.iter_mut().max().unwrap();
            *mayor = *mayor + UNO - total;
            Tramo { inicio, pesos }
        })
        .collect()
}

/// Escala a cualquier tamaño por interpolación bilineal: rápida, pensada para cuadros de animación.
///
/// `destino` tiene filas de `paso` píxeles, de las que se usan `ancho`.
pub fn estirar(origen: &Mapa, destino: &mut [u8], paso: usize, (ancho, alto): (usize, usize)) {
    assert!(ancho > 0 && ancho <= paso && destino.len() >= paso * alto * 4);
    // El último cuadro del efecto de apertura ya está al tamaño de la foto.
    if (ancho, alto) == (origen.ancho, origen.alto) {
        for (fila, fuente) in
            destino.chunks_exact_mut(paso * 4).zip(origen.bgrx.chunks_exact(ancho * 4)).take(alto)
        {
            fila[..ancho * 4].copy_from_slice(fuente);
        }
        return;
    }
    // Posición en el origen en coma fija de 8 bits, alineando los centros de los píxeles.
    let puntos = |desde: usize, hasta: usize| -> Vec<(usize, usize, u32)> {
        (0..hasta)
            .map(|i| {
                let p = ((2 * i + 1) * desde * 128 / hasta).saturating_sub(128);
                let a = (p >> 8).min(desde - 1);
                (a, (a + 1).min(desde - 1), (p & 255) as u32)
            })
            .collect()
    };
    let (columnas, filas) = (puntos(origen.ancho, ancho), puntos(origen.alto, alto));
    let (pixeles, _) = origen.bgrx.as_chunks::<4>();
    let hilos = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let por_hilo = alto.div_ceil(hilos).max(1);
    std::thread::scope(|s| {
        let trozos = destino[..paso * alto * 4].chunks_mut(por_hilo * paso * 4);
        for (trozo, filas) in trozos.zip(filas.chunks(por_hilo)) {
            let columnas = &columnas;
            s.spawn(move || {
                for (fila, &(y0, y1, fy)) in trozo.chunks_exact_mut(paso * 4).zip(filas) {
                    let arriba = &pixeles[y0 * origen.ancho..][..origen.ancho];
                    let abajo = &pixeles[y1 * origen.ancho..][..origen.ancho];
                    for (px, &(x0, x1, fx)) in fila.as_chunks_mut::<4>().0.iter_mut().zip(columnas)
                    {
                        for c in 0..4 {
                            let mezcla =
                                |f: &[[u8; 4]]| f[x0][c] as u32 * (256 - fx) + f[x1][c] as u32 * fx;
                            let v = mezcla(arriba) * (256 - fy) + mezcla(abajo) * fy;
                            px[c] = ((v + (1 << 15)) >> 16) as u8;
                        }
                    }
                }
            });
        }
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn liso(ancho: usize, alto: usize, color: [u8; 4]) -> Mapa {
        Mapa { ancho, alto, bgrx: color.repeat(ancho * alto) }
    }

    #[test]
    fn un_color_liso_no_cambia() {
        for (w, h) in [(1, 1), (7, 5), (99, 66), (100, 67), (101, 67)] {
            let r = reducir(&liso(101, 67, [255, 0, 128, 255]), w, h);
            assert_eq!(r.bgrx.len(), w * h * 4);
            assert!(r.bgrx.chunks_exact(4).all(|p| p == [255, 0, 128, 255]), "{w}×{h}");
        }
    }

    #[test]
    fn a_la_mitad_promedia_bloques_de_2x2() {
        let mut m = liso(4, 2, [0; 4]);
        m.bgrx[0] = 200; // un píxel de cuatro en el primer bloque
        let r = reducir(&m, 2, 1);
        assert_eq!((r.bgrx[0], r.bgrx[4]), (50, 0));
    }

    fn ruido(ancho: usize, alto: usize) -> Mapa {
        let mut azar = 7u32;
        let bgrx = (0..ancho * alto * 4).map(|_| {
            azar = azar.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (azar >> 16) as u8
        });
        Mapa { ancho, alto, bgrx: bgrx.collect() }
    }

    /// La cuenta tal como se define, sin ningún atajo.
    fn de_a_uno(o: &Mapa, ancho: usize, alto: usize) -> Vec<u8> {
        let (columnas, filas) = (tramos(o.ancho, ancho), tramos(o.alto, alto));
        let mut v = Vec::new();
        for f in &filas {
            for c in &columnas {
                for canal in 0..4 {
                    let fila = |y: usize| {
                        let p = |x: usize| o.bgrx[(y * o.ancho + x) * 4 + canal] as u32;
                        let s: u32 = c.pesos.iter().zip(c.inicio..).map(|(w, x)| w * p(x)).sum();
                        (s + 128) >> 8
                    };
                    let s: u32 = f.pesos.iter().zip(f.inicio..).map(|(w, y)| w * fila(y)).sum();
                    v.push(((s + (1 << 15)) >> 16) as u8);
                }
            }
        }
        v
    }

    #[test]
    fn los_atajos_y_las_franjas_dan_exactamente_lo_mismo() {
        for (o, d) in [
            ((211, 157), (113, 84)),
            ((211, 157), (210, 156)),
            ((160, 90), (80, 45)),
            ((97, 61), (33, 20)),
            ((300, 200), (41, 13)),
            ((301, 64), (9, 2)),
            ((3, 200), (1, 70)),
            ((2, 9), (1, 1)),
            ((64, 3), (31, 2)),
        ] {
            let m = ruido(o.0, o.1);
            let bien = de_a_uno(&m, d.0, d.1);
            assert!(reducir(&m, d.0, d.1).bgrx == bien, "{o:?} a {d:?}");

            for alto_franja in [1, 2, 7, 16, 50, 500] {
                let r = Reductor::nuevo(o, d);
                let limites = (0..o.1).step_by(alto_franja).chain([o.1]).collect::<Vec<_>>();
                let mut salida = vec![0u8; bien.len()];
                let bordes = Bordes::default();
                // Al revés, porque no se sabe cuál termina primero.
                for l in limites.windows(2).rev() {
                    let mia = r.bytes(r.filas_antes_de(l[0])..r.filas_antes_de(l[1]));
                    let pixeles = &m.bgrx[l[0] * o.0 * 4..l[1] * o.0 * 4];
                    r.franja(pixeles, l[0], &mut salida[mia], &bordes);
                }
                r.cerrar(limites.iter().copied(), &mut salida, bordes);
                assert!(salida == bien, "{o:?} a {d:?} de a {alto_franja}");
            }
        }
    }

    #[test]
    fn copiar_a_igual_tamano_respeta_el_paso_y_el_alto() {
        let m = Mapa { ancho: 3, alto: 2, bgrx: (0..24).collect() };
        let mut destino = [255; 60];
        estirar(&m, &mut destino, 5, (3, 2));
        assert_eq!(&destino[..12], &m.bgrx[..12]);
        assert_eq!(&destino[12..20], &[255; 8]);
        assert_eq!(&destino[20..32], &m.bgrx[12..]);
        assert_eq!(&destino[32..], &[255; 28]);
    }

    #[test]
    fn estirar_conserva_los_lisos_y_copia_a_igual_tamano() {
        let mut destino = vec![9u8; 20 * 7 * 4];
        estirar(&liso(50, 30, [1, 2, 3, 255]), &mut destino, 20, (13, 7));
        for fila in destino.chunks_exact(80) {
            assert!(fila[..52].as_chunks::<4>().0.iter().all(|p| *p == [1, 2, 3, 255]));
            assert!(fila[52..].iter().all(|&b| b == 9), "no toca lo que sobra de la fila");
        }
        let m = Mapa { ancho: 5, alto: 3, bgrx: (0..60).collect() };
        let mut igual = vec![0u8; 60];
        estirar(&m, &mut igual, 5, (5, 3));
        assert_eq!(igual, m.bgrx);
        estirar(&liso(1, 1, [7; 4]), &mut destino, 20, (20, 7));
        assert!(destino.iter().all(|&b| b == 7));
    }

    #[test]
    fn los_pesos_siempre_suman_uno() {
        for (o, d) in [(6000, 1620), (3000, 1620), (1621, 1620), (9, 9), (8192, 1)] {
            assert!(
                tramos(o, d)
                    .iter()
                    .all(|t| t.pesos.iter().sum::<u32>() == UNO && t.inicio + t.pesos.len() <= o)
            );
        }
    }
}
