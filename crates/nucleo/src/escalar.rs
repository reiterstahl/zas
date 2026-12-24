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
