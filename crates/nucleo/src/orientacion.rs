use crate::Mapa;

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

    pub fn aplicar(self, m: Mapa) -> Mapa {
        if self == Self::NORMAL { m } else { self.copiar(&m) }
    }

    /// Como `aplicar`, sin gastar la original.
    pub fn copiar(self, m: &Mapa) -> Mapa {
        let (w, h) = (m.ancho, m.alto);
        let (ancho, alto) = self.dimensiones(w, h);
        let origen = m.bgrx.as_chunks::<4>().0;
        let mut bgrx = vec![0u8; w * h * 4];
        let destino = bgrx.as_chunks_mut::<4>().0;
        // Por bloques: recorrer columnas enteras desaprovecharía la caché del procesador.
        const B: usize = 32;
        for by in (0..alto).step_by(B) {
            for bx in (0..ancho).step_by(B) {
                for y in by..(by + B).min(alto) {
                    for x in bx..(bx + B).min(ancho) {
                        let (ox, oy) = match self.0 {
                            1 => (x, y),
                            2 => (w - 1 - x, y),
                            3 => (w - 1 - x, h - 1 - y),
                            4 => (x, h - 1 - y),
                            5 => (y, x),
                            6 => (y, h - 1 - x),
                            7 => (w - 1 - y, h - 1 - x),
                            _ => (w - 1 - y, x),
                        };
                        destino[y * ancho + x] = origen[oy * w + ox];
                    }
                }
            }
        }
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
            let mut a_mano = o.aplicar(m());
            for cuartos in 0..=4 {
                assert_eq!(
                    ver(o.girar(cuartos).aplicar(m())),
                    (a_mano.ancho, a_mano.alto, a_mano.bgrx.clone()),
                    "{o:?} y {cuartos}"
                );
                a_mano = Orientacion(6).aplicar(a_mano);
            }
        }
    }

    #[test]
    fn gira_como_indica_exif() {
        // Imagen de 3×2:  0 1 2
        //                 3 4 5
        let ver = |o| {
            let bgrx = (0..6u8).flat_map(|i| [i; 4]).collect();
            let r = Orientacion(o).aplicar(Mapa { ancho: 3, alto: 2, bgrx });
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
}
