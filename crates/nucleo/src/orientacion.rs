use crate::Mapa;
use std::sync::Mutex;

/// Valor EXIF de orientación, de 1 a 8. Indica cómo girar la imagen para verla derecha.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Orientacion(u8);

impl Orientacion {
    pub const NORMAL: Self = Self(1);

    pub fn nueva(exif: u32) -> Self {
        if (1..=8).contains(&exif) { Self(exif as u8) } else { Self::NORMAL }
    }

    /// Las orientaciones 5 a 8 intercambian ancho y alto.
    pub fn acostada(self) -> bool {
        self.0 >= 5
    }

    pub fn dimensiones(self, ancho: usize, alto: usize) -> (usize, usize) {
        if self.acostada() { (alto, ancho) } else { (ancho, alto) }
    }

    /// Suma `cuartos` de vuelta en el sentido de las agujas del reloj.
    pub fn girar(self, cuartos: u8) -> Self {
        (0..cuartos % 4).fold(self, |o, _| Self([6, 7, 8, 5, 2, 3, 4, 1][o.0 as usize - 1]))
    }

    /// Lee la orientación del bloque EXIF de un JPEG.
    pub fn de_jpeg(jpeg: &[u8]) -> Self {
        exif_de_jpeg(jpeg).and_then(orientacion_tiff).map_or(Self::NORMAL, Self::nueva)
    }

    pub fn aplicar(self, m: Mapa, hilos: usize) -> Mapa {
        if self == Self::NORMAL { m } else { self.copiar(&m, hilos) }
    }

    /// Como `aplicar`, sin gastar la original.
    pub fn copiar(self, m: &Mapa, hilos: usize) -> Mapa {
        /// Filas que gira cada hilo por vez, y lado de los bloques: recorrer columnas enteras
        /// desaprovecharía la caché del procesador.
        const TANDA: usize = 64;
        const B: usize = 32;
        /// Con menos píxeles que estos, despertar a otro hilo tarda más que girar.
        const POR_HILO: usize = 128 * 1024;

        let (w, h) = (m.ancho, m.alto);
        let (ancho, alto) = self.dimensiones(w, h);
        let origen = m.bgrx.as_chunks::<4>().0;
        // De qué píxel sale el primero, y cuánto hay que moverse para el de la derecha y el de abajo.
        let (w_, ultima) = (w as isize, (w * h - w) as isize);
        let (primero, derecha, abajo) = match self.0 {
            1 => (0, 1, w_),
            2 => (w_ - 1, -1, w_),
            3 => (ultima + w_ - 1, -1, -w_),
            4 => (ultima, 1, -w_),
            5 => (0, w_, 1),
            6 => (ultima, -w_, 1),
            7 => (ultima + w_ - 1, -w_, -1),
            _ => (w_ - 1, w_, -1),
        };
        let mut bgrx = vec![0u8; w * h * 4];
        let tandas = bgrx.as_chunks_mut::<4>().0.chunks_mut(ancho * TANDA).enumerate();
        let tandas = Mutex::new(tandas);
        let girar = || {
            loop {
                let Some((i, tanda)) = tandas.lock().unwrap().next() else { return };
                for (j, bloque) in tanda.chunks_mut(ancho * B).enumerate() {
                    let arriba = i * TANDA + j * B;
                    for x in (0..ancho).step_by(B) {
                        for (y, fila) in (arriba..).zip(bloque.chunks_exact_mut(ancho)) {
                            let mut o = primero + x as isize * derecha + y as isize * abajo;
                            for destino in &mut fila[x..(x + B).min(ancho)] {
                                *destino = origen[o as usize];
                                o += derecha;
                            }
                        }
                    }
                }
            }
        };
        std::thread::scope(|s| {
            for _ in 1..hilos.min(w * h / POR_HILO).min(alto.div_ceil(TANDA)) {
                s.spawn(girar);
            }
            girar();
        });
        Mapa { ancho, alto, bgrx }
    }
}

/// Recorre los segmentos del JPEG hasta el APP1 con EXIF. Devuelve el bloque TIFF.
fn exif_de_jpeg(jpeg: &[u8]) -> Option<&[u8]> {
    let mut resto = jpeg.strip_prefix(&[0xFF, 0xD8])?;
    loop {
        let [0xFF, tipo, a, b, ..] = *resto else { return None };
        // Con el inicio de los datos de imagen se acabaron los metadatos.
        if tipo == 0xDA || tipo == 0xD9 {
            return None;
        }
        let largo = u16::from_be_bytes([a, b]) as usize;
        let cuerpo = resto.get(4..2 + largo)?;
        if tipo == 0xE1
            && let Some(tiff) = cuerpo.strip_prefix(b"Exif\0\0")
        {
            return Some(tiff);
        }
        resto = &resto[2 + largo..];
    }
}

fn orientacion_tiff(tiff: &[u8]) -> Option<u32> {
    let grande = match tiff.get(..4)? {
        b"MM\0*" => true,
        b"II*\0" => false,
        _ => return None,
    };
    let u16_en = |p: usize| {
        let b: [u8; 2] = tiff.get(p..p.checked_add(2)?)?.try_into().ok()?;
        Some(if grande { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) })
    };
    let b: [u8; 4] = tiff.get(4..8)?.try_into().ok()?;
    let ifd = if grande { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) } as usize;
    (0..u16_en(ifd)? as usize)
        .map(|i| ifd + 2 + i * 12)
        .find(|&p| u16_en(p) == Some(0x0112))
        .and_then(|p| u16_en(p + 8))
        .map(u32::from)
}

#[cfg(test)]
pub mod pruebas {
    use super::*;

    /// Segmento APP1 con la orientación indicada, listo para insertar tras el inicio del JPEG.
    pub fn app1(orientacion: u8, grande: bool) -> Vec<u8> {
        let mut t: Vec<u8> = b"Exif\0\0".to_vec();
        if grande {
            t.extend(b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0");
            t.extend([orientacion, 0, 0]);
        } else {
            t.extend(b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0");
            t.extend([orientacion, 0, 0, 0]);
        }
        t.extend([0; 4]);
        let mut s = vec![0xFF, 0xE1];
        s.extend((t.len() as u16 + 2).to_be_bytes());
        s.extend(t);
        s
    }

    #[test]
    fn lee_la_orientacion_en_ambos_ordenes_de_bytes() {
        for grande in [true, false] {
            for o in 1..=8 {
                let mut j = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0];
                j.extend(app1(o, grande));
                assert_eq!(Orientacion::de_jpeg(&j), Orientacion(o));
                // Cortado en cualquier punto no debe fallar.
                for n in 0..j.len() {
                    Orientacion::de_jpeg(&j[..n]);
                }
            }
        }
        assert_eq!(Orientacion::de_jpeg(b"\xFF\xD8\xFF\xE1\0\0"), Orientacion::NORMAL);
        assert_eq!(Orientacion::nueva(77), Orientacion::NORMAL);
    }

    #[test]
    fn girar_equivale_a_dar_un_cuarto_de_vuelta_mas() {
        let m = || Mapa { ancho: 3, alto: 2, bgrx: (0..24).collect() };
        let ver = |m: Mapa| (m.ancho, m.alto, m.bgrx);
        for o in (1..=8).map(Orientacion) {
            let mut a_mano = o.aplicar(m(), 1);
            for cuartos in 0..=4 {
                assert_eq!(
                    ver(o.girar(cuartos).aplicar(m(), 1)),
                    (a_mano.ancho, a_mano.alto, a_mano.bgrx.clone()),
                    "{o:?} y {cuartos}"
                );
                a_mano = Orientacion(6).aplicar(a_mano, 1);
            }
        }
    }

    #[test]
    fn gira_como_indica_exif() {
        // Imagen de 3×2:  0 1 2
        //                 3 4 5
        let ver = |o| {
            let bgrx = (0..6u8).flat_map(|i| [i; 4]).collect();
            let r = Orientacion(o).aplicar(Mapa { ancho: 3, alto: 2, bgrx }, 1);
            (r.ancho, r.bgrx.iter().step_by(4).copied().collect::<Vec<_>>())
        };
        assert_eq!(ver(1), (3, vec![0, 1, 2, 3, 4, 5]));
        assert_eq!(ver(2), (3, vec![2, 1, 0, 5, 4, 3]));
        assert_eq!(ver(3), (3, vec![5, 4, 3, 2, 1, 0]));
        assert_eq!(ver(4), (3, vec![3, 4, 5, 0, 1, 2]));
        assert_eq!(ver(5), (2, vec![0, 3, 1, 4, 2, 5]));
        assert_eq!(ver(6), (2, vec![3, 0, 4, 1, 5, 2]));
        assert_eq!(ver(7), (2, vec![5, 2, 4, 1, 3, 0]));
        assert_eq!(ver(8), (2, vec![2, 5, 1, 4, 0, 3]));
    }

    #[test]
    fn repartir_el_giro_da_lo_mismo() {
        for (w, h) in [(1, 1), (33, 1), (1, 65), (64, 129), (1031, 777), (640, 1024)] {
            let m = Mapa {
                ancho: w,
                alto: h,
                bgrx: (0..w as u32 * h as u32).flat_map(u32::to_le_bytes).collect(),
            };
            for o in 1..=8 {
                let (ancho, alto) = Orientacion(o).dimensiones(w, h);
                let esperado: Vec<u8> = (0..alto)
                    .flat_map(|y| (0..ancho).map(move |x| (x, y)))
                    .flat_map(|(x, y)| {
                        let (ox, oy) = match o {
                            1 => (x, y),
                            2 => (w - 1 - x, y),
                            3 => (w - 1 - x, h - 1 - y),
                            4 => (x, h - 1 - y),
                            5 => (y, x),
                            6 => (y, h - 1 - x),
                            7 => (w - 1 - y, h - 1 - x),
                            _ => (w - 1 - y, x),
                        };
                        ((oy * w + ox) as u32).to_le_bytes()
                    })
                    .collect();
                for hilos in [0, 1, 2, 5, 16] {
                    let r = Orientacion(o).copiar(&m, hilos);
                    assert_eq!((r.ancho, r.alto), (ancho, alto));
                    assert!(r.bgrx == esperado, "{w}×{h}, {o}, {hilos} hilos");
                }
            }
        }
    }
}
