use crate::Mapa;

/// Pesos en coma fija; la suma de cada píxel de salida es exactamente `UNO`.
const UNO: u32 = 1 << 12;

/// Tramo de píxeles de origen que aporta a un píxel de salida.
struct Tramo {
    inicio: usize,
    pesos: Vec<u32>,
}

/// Reduce por promedio de área, repartiendo las filas entre los núcleos disponibles.
pub fn reducir(origen: &Mapa, ancho: usize, alto: usize) -> Mapa {
    assert!(ancho > 0 && alto > 0 && ancho <= origen.ancho && alto <= origen.alto);
    if (ancho, alto) == (origen.ancho, origen.alto) {
        return Mapa { ancho, alto, bgrx: origen.bgrx.clone() };
    }
    let columnas = tramos(origen.ancho, ancho);
    let filas = tramos(origen.alto, alto);
    let mut bgrx = vec![0u8; ancho * alto * 4];

    let hilos = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let por_hilo = alto.div_ceil(hilos);
    std::thread::scope(|s| {
        for (i, salida) in bgrx.chunks_mut(por_hilo * ancho * 4).enumerate() {
            let (columnas, filas) = (&columnas, &filas[i * por_hilo..]);
            s.spawn(move || reducir_filas(origen, columnas, filas, salida, ancho));
        }
    });
    Mapa { ancho, alto, bgrx }
}

fn reducir_filas(
    origen: &Mapa,
    columnas: &[Tramo],
    filas: &[Tramo],
    salida: &mut [u8],
    ancho: usize,
) {
    let paso = origen.ancho * 4;
    let mut suma = vec![0u32; ancho * 4];
    let mut fila = vec![0u32; ancho * 4];
    let mut fila_lista = usize::MAX;

    for (destino, tramo) in salida.chunks_exact_mut(ancho * 4).zip(filas) {
        suma.fill(0);
        for (k, &peso) in tramo.pesos.iter().enumerate() {
            let y = tramo.inicio + k;
            // Dos filas de salida vecinas comparten la fila de origen del borde.
            if y != fila_lista {
                reducir_fila(&origen.bgrx[y * paso..(y + 1) * paso], columnas, &mut fila);
                fila_lista = y;
            }
            for (s, &v) in suma.iter_mut().zip(&fila) {
                *s += v * peso;
            }
        }
        for (d, &s) in destino.iter_mut().zip(&suma) {
            // 8 bits de imagen + 4 extra de precisión + 12 de peso.
            *d = ((s + (1 << 15)) >> 16) as u8;
        }
    }
}

/// Deja cada canal con 4 bits extra de precisión (0..=4080).
fn reducir_fila(origen: &[u8], columnas: &[Tramo], salida: &mut [u32]) {
    for (px, tramo) in salida.as_chunks_mut::<4>().0.iter_mut().zip(columnas) {
        let mut acc = [0u32; 4];
        let desde = tramo.inicio * 4;
        let tramo_px = &origen[desde..desde + tramo.pesos.len() * 4];
        for (p, &peso) in tramo_px.as_chunks::<4>().0.iter().zip(&tramo.pesos) {
            for c in 0..4 {
                acc[c] += p[c] as u32 * peso;
            }
        }
        for c in 0..4 {
            px[c] = (acc[c] + (1 << 7)) >> 8;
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
