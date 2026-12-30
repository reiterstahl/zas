//! Dibuja con el procesador, directo en la memoria que muestra la pantalla.

use std::sync::Arc;
use zas_nucleo::{Dibujo, Mapa, Rectangulo, nucleos};

/// Una zona donde pintar: filas contiguas de `ancho` píxeles BGRX.
pub struct Area<'a> {
    pub ancho: usize,
    pub alto: usize,
    /// Lo que va donde no hay foto.
    pub fondo: Fondo,
    pub pixeles: &'a mut [u8],
}

/// Un píxel del fondo, con el color ya multiplicado por su opacidad: así lo esperan los escritorios.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fondo(pub [u8; 4]);

impl Fondo {
    /// `opacidad` va de 0 a 1.
    pub fn nuevo(color: [u8; 3], opacidad: f64) -> Self {
        Self(bgrx(color).map(|c| (c as f64 * opacidad).round() as u8))
    }

    pub fn es_opaco(self) -> bool {
        self.0[3] == 255
    }
}

pub fn bgrx([r, g, b]: [u8; 3]) -> [u8; 4] {
    [b, g, r, 255]
}

/// Desde acá interesa ver los píxeles, y no que se confundan.
const DE_CERCA: f64 = 3.0;
/// Con menos píxeles que estos, otro hilo no ayuda: crearlo cuesta más.
const POR_HILO: usize = 1 << 18;

impl Area<'_> {
    pub fn vaciar(&mut self) {
        self.pixeles.as_chunks_mut::<4>().0.fill(self.fondo.0);
    }

    /// La foto en su lugar, que puede sobresalir, y el fondo alrededor.
    pub fn foto(&mut self, m: &Mapa, (x, y, w, h): Rectangulo) {
        let (ancho, alto) = (self.ancho, self.alto);
        let entre = |v: f64, tope: usize| v.round().clamp(0.0, tope as f64) as usize;
        let (izquierda, derecha) = (entre(x, ancho), entre(x + w, ancho));
        let (arriba, abajo) = (entre(y, alto), entre(y + h, alto));
        if izquierda >= derecha || arriba >= abajo {
            return self.vaciar();
        }
        let escala = w / m.ancho as f64;
        let igual = (escala - 1.0).abs() < 1e-6 && x.fract() == 0.0 && y.fract() == 0.0;
        let cerca = igual || escala >= DE_CERCA;
        // De qué par de píxeles sale cada uno y cuánto pesa el segundo, de 256.
        let puntos = |desde: usize, hasta: usize, inicio: f64, k: f64, tope: usize| {
            let punto = move |i: usize| {
                let p = (i as f64 + 0.5 - inicio) / k;
                if cerca {
                    let a = (p.max(0.0) as usize).min(tope - 1);
                    return (a, a, 0);
                }
                let p = ((p - 0.5) * 256.0).max(0.0) as usize;
                let a = (p >> 8).min(tope - 1);
                (a, (a + 1).min(tope - 1), (p & 255) as u32)
            };
            (desde..hasta).map(punto).collect::<Vec<_>>()
        };
        let columnas = puntos(izquierda, derecha, x, escala, m.ancho);
        let filas = puntos(arriba, abajo, y, h / m.alto as f64, m.alto);
        let (origen, tinta) = (m.bgrx.as_chunks::<4>().0, self.fondo.0);
        let tapar = !self.fondo.es_opaco();
        let pintar = |desde: usize, trozo: &mut [u8]| {
            for (i, fila) in trozo.chunks_exact_mut(ancho * 4).enumerate() {
                let fila = fila.as_chunks_mut::<4>().0;
                let Some(&(y0, y1, fy)) =
                    (desde + i).checked_sub(arriba).and_then(|i| filas.get(i))
                else {
                    fila.fill(tinta);
                    continue;
                };
                fila[..izquierda].fill(tinta);
                fila[derecha..].fill(tinta);
                let medio = &mut fila[izquierda..derecha];
                let (a, b) =
                    (&origen[y0 * m.ancho..][..m.ancho], &origen[y1 * m.ancho..][..m.ancho]);
                if igual {
                    medio.copy_from_slice(&a[columnas[0].0..][..medio.len()]);
                } else if cerca {
                    medio.iter_mut().zip(&columnas).for_each(|(p, c)| *p = a[c.0]);
                } else {
                    for (p, &(x0, x1, fx)) in medio.iter_mut().zip(&columnas) {
                        for c in 0..3 {
                            let v = (a[x0][c] as u32 * (256 - fx) + a[x1][c] as u32 * fx)
                                * (256 - fy)
                                + (b[x0][c] as u32 * (256 - fx) + b[x1][c] as u32 * fx) * fy;
                            p[c] = ((v + (1 << 15)) >> 16) as u8;
                        }
                        p[3] = 255;
                    }
                }
                if tapar {
                    medio.iter_mut().for_each(|p| p[3] = 255);
                }
            }
        };
        let hilos = (ancho * alto / POR_HILO).clamp(1, nucleos().clamp(1, 8));
        if hilos == 1 {
            return pintar(0, self.pixeles);
        }
        let por_hilo = alto.div_ceil(hilos);
        std::thread::scope(|s| {
            for (i, trozo) in self.pixeles.chunks_mut(por_hilo * ancho * 4).enumerate() {
                let pintar = &pintar;
                s.spawn(move || pintar(i * por_hilo, trozo));
            }
        });
    }

    /// Un dibujo con transparencia. Lo que quede afuera no se ve.
    pub fn apoyar(&mut self, d: &Dibujo, x: isize, y: isize) {
        for (i, de) in d.bgra.chunks_exact(d.ancho * 4).enumerate() {
            let Some(fy) =
                y.checked_add_unsigned(i).filter(|f| (0..self.alto as isize).contains(f))
            else {
                continue;
            };
            let fila = &mut self.pixeles[fy as usize * self.ancho * 4..][..self.ancho * 4];
            let (salta, desde) = (x.min(0).unsigned_abs(), x.max(0) as usize);
            let (de, fila) = (de.as_chunks::<4>().0, fila.as_chunks_mut::<4>().0);
            let (Some(de), Some(a)) = (de.get(salta..), fila.get_mut(desde..)) else {
                continue;
            };
            for (p, d) in a.iter_mut().zip(de) {
                let deja = 255 - d[3] as u32;
                for c in 0..4 {
                    p[c] = (d[c] as u32 + (p[c] as u32 * deja + 127) / 255).min(255) as u8;
                }
            }
        }
    }

    /// Un rectángulo de esquinas redondeadas. `opacidad` va de 0 a 1.
    pub fn caja(
        &mut self,
        (x, y, w, h): (isize, isize, usize, usize),
        radio: f64,
        color: [u8; 3],
        opacidad: f64,
    ) {
        let color = bgrx(color);
        for fy in y.max(0)..(y + h as isize).min(self.alto as isize) {
            let fila = &mut self.pixeles[fy as usize * self.ancho * 4..][..self.ancho * 4];
            for fx in x.max(0)..(x + w as isize).min(self.ancho as isize) {
                // Cuánto entra el píxel en la esquina que tenga cerca.
                let lejos = |p: isize, desde: isize, largo: usize| {
                    let p = (p - desde) as f64 + 0.5;
                    (radio - p).max(p - (largo as f64 - radio)).max(0.0)
                };
                let borde = lejos(fx, x, w).hypot(lejos(fy, y, h));
                // Sin esquinas redondeadas no hay nada que suavizar.
                let cubre = if radio > 0.0 { (radio - borde + 0.5).clamp(0.0, 1.0) } else { 1.0 };
                let cubre = (cubre * opacidad * 256.0) as u32;
                let p = &mut fila[fx as usize * 4..][..4];
                for (p, c) in p.iter_mut().zip(color) {
                    *p = ((*p as u32 * (256 - cubre) + c as u32 * cubre) >> 8) as u8;
                }
            }
        }
    }
}

/// La foto en varios tamaños, cada uno la mitad del anterior: achicada mucho de una vez se ve dentada.
pub struct Niveles(Vec<Arc<Mapa>>);

impl Niveles {
    pub fn nuevos(m: impl Into<Arc<Mapa>>) -> Self {
        let mut todos = vec![m.into()];
        while let Some(u) = todos.last().filter(|u| u.ancho.min(u.alto) > 1024) {
            let mitad = zas_nucleo::reducir(u, u.ancho.div_ceil(2), u.alto.div_ceil(2));
            todos.push(mitad.into());
        }
        Self(todos)
    }

    pub fn uno(m: impl Into<Arc<Mapa>>) -> Self {
        Self(vec![m.into()])
    }

    /// El más chico que alcanza para verse con ese ancho.
    pub fn para(&self, ancho: f64) -> &Mapa {
        self.0.iter().rev().find(|m| m.ancho as f64 >= ancho).unwrap_or(&self.0[0])
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use zas_nucleo::marca::TINTA;

    fn numerada(ancho: usize, alto: usize) -> Mapa {
        let bgrx = (0..ancho * alto).flat_map(|i| [i as u8, (i >> 8) as u8, 7, 255]).collect();
        Mapa { ancho, alto, bgrx }
    }

    fn con(ancho: usize, alto: usize, hacer: impl FnOnce(&mut Area)) -> Vec<[u8; 4]> {
        let mut pixeles = vec![9; ancho * alto * 4];
        let fondo = Fondo::nuevo(TINTA, 1.0);
        hacer(&mut Area { ancho, alto, fondo, pixeles: &mut pixeles });
        pixeles.as_chunks::<4>().0.to_vec()
    }

    #[test]
    fn a_escala_real_copia_y_rodea() {
        let m = numerada(6, 4);
        let p = con(10, 200, |a| a.foto(&m, (2.0, 100.0, 6.0, 4.0)));
        assert!(p.iter().all(|p| p[3] == 255));
        assert_eq!(p.iter().filter(|p| **p != bgrx(TINTA)).count(), 24);
        assert_eq!((p[100 * 10 + 2][0], p[103 * 10 + 7][0]), (0, 23));
        // Corrida hacia afuera por los cuatro lados.
        let p = con(3, 2, |a| a.foto(&m, (-2.0, -1.0, 6.0, 4.0)));
        assert_eq!(p.iter().map(|p| p[0]).collect::<Vec<_>>(), [8, 9, 10, 14, 15, 16]);
    }

    #[test]
    fn el_fondo_traslucido_no_toca_la_foto() {
        // Hay decodificadores que no llenan el cuarto byte.
        let m = Mapa { ancho: 2, alto: 2, bgrx: [200, 100, 50, 0].repeat(4) };
        let fondo = Fondo::nuevo([255, 0, 100], 0.4);
        assert_eq!((fondo.0, fondo.es_opaco()), ([40, 0, 102, 102], false));
        for lado in [2.0, 3.0, 8.0] {
            let mut pixeles = vec![9; 10 * 10 * 4];
            let mut a = Area { ancho: 10, alto: 10, fondo, pixeles: &mut pixeles };
            a.foto(&m, (1.0, 1.0, lado, lado));
            a.caja((9, 9, 1, 1), 0.0, [255; 3], 1.0);
            let p = pixeles.as_chunks::<4>().0;
            assert_eq!((p[0], p[11], p[99]), (fondo.0, [200, 100, 50, 255], [255; 4]));
        }
    }

    #[test]
    fn de_cerca_se_ven_los_pixeles_y_de_lejos_se_mezclan() {
        let m = Mapa { ancho: 2, alto: 1, bgrx: vec![0, 0, 0, 255, 200, 200, 200, 255] };
        let p = con(8, 4, |a| a.foto(&m, (0.0, 0.0, 8.0, 4.0)));
        assert_eq!(
            p[..8].iter().map(|p| p[0]).collect::<Vec<_>>(),
            [0, 0, 0, 0, 200, 200, 200, 200]
        );
        let p = con(4, 2, |a| a.foto(&m, (0.0, 0.0, 4.0, 2.0)));
        assert_eq!(p[..4].iter().map(|p| p[0]).collect::<Vec<_>>(), [0, 50, 150, 200]);
    }

    #[test]
    fn nunca_se_sale_de_la_foto_ni_de_la_ventana() {
        let m = numerada(37, 23);
        let mut azar = 5u32;
        let mut al_azar = |n: f64| {
            azar = azar.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (azar >> 16) as f64 / 65536.0 * n
        };
        for _ in 0..400 {
            let w = 0.2 + al_azar(300.0);
            let r = (al_azar(300.0) - 150.0, al_azar(300.0) - 150.0, w, w * 23.0 / 37.0);
            con(61, 47, |a| a.foto(&m, r));
        }
    }

    #[test]
    fn los_dibujos_y_las_cajas_se_recortan() {
        let d = Dibujo { ancho: 3, alto: 3, bgra: [100, 0, 0, 128].repeat(9) };
        for (x, y) in [(-9, 0), (-2, -2), (3, 3), (50, 50), (isize::MIN, 0), (0, isize::MAX)] {
            let toca = con(4, 4, |a| a.apoyar(&d, x, y)).iter().filter(|p| p[0] != 9).count();
            assert_eq!(toca, usize::from((x, y) == (-2, -2) || (x, y) == (3, 3)), "{x} {y}");
        }
        let p = con(20, 20, |a| a.caja((-5, 5, 20, 10), 4.0, [255; 3], 1.0));
        assert_eq!((p[10 * 20][0], p[4 * 20][0], p[5 * 20 + 14][0]), (255, 9, p[14 * 20 + 14][0]));
        assert!(p[5 * 20 + 14][0] < 60, "la esquina está redondeada");
    }

    #[test]
    fn elige_el_nivel_justo() {
        let n = Niveles::nuevos(Mapa { ancho: 5000, alto: 3000, bgrx: vec![1; 60_000_000] });
        assert_eq!(n.0.iter().map(|m| m.ancho).collect::<Vec<_>>(), [5000, 2500, 1250]);
        assert_eq!(
            [9000.0, 2501.0, 2500.0, 10.0].map(|a| n.para(a).ancho),
            [5000, 5000, 2500, 1250]
        );
    }
}
