//! El logo de la bienvenida. Mismas piezas que `arte/zas-animado.svg`, y las mueve Zas.

use zas_nucleo::marca::{CHISPA, Pose, pose};
use zas_nucleo::{Dibujo, trazar};

/// El dibujo con su aire alrededor. Las letras ocupan 346 × 124.
const MARCO: (f64, f64) = (386.0, 164.0);

/// Tamaño del logo en una ventana de `ancho` píxeles, y a qué distancia de su centro va el texto.
pub fn medida(ancho: usize, densidad: f64) -> (usize, usize, f64) {
    let escala = (ancho as f64 * 0.6).min(380.0 * densidad) / MARCO.0;
    let lado = |x: f64| ((x * escala).round() as usize).max(1);
    (lado(MARCO.0), lado(MARCO.1), 62.0 * escala + 64.0 * densidad)
}

/// Cómo se ve un rato después de aparecer, y si todavía se mueve.
pub fn dibujar(segundos: f64, ancho: usize, alto: usize) -> (Option<Dibujo>, bool) {
    let p = pose(segundos);
    let [r, g, b] = CHISPA;
    let Pose { punto_x, punto_escala: (ex, ey), letra_x } = p.unwrap_or(Pose::QUIETA);
    // Las letras cuelgan de los mismos puntos que en Windows y en Mac.
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='-20 -20 {} {}'>\
         <path fill='#fff' d='M4 0H96V26L38 96H96V124H0V98L58 28H4Z'/>\
         <g fill='none' stroke='#fff' stroke-width='28'>\
         <path d='M346 14H294A24 24 0 0 0 294 62H318A24 24 0 0 1 318 110H262'/>\
         <g transform='translate({letra_x} 0)'><circle cx='176' cy='62' r='48'/><path d='M224 0V124'/></g></g>\
         <ellipse cx='{}' cy='62' rx='{}' ry='{}' fill='rgb({r},{g},{b})'/></svg>",
        MARCO.0,
        MARCO.1,
        176.0 + punto_x,
        17.0 * ex,
        17.0 * ey,
    );
    (trazar(&svg, ancho, alto), p.is_some())
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn se_mueve_y_se_queda_quieto() {
        let (a, sigue) = super::dibujar(0.0, 386, 164);
        let (b, termino) = super::dibujar(9.0, 386, 164);
        let (a, b) = (a.unwrap(), b.unwrap());
        assert!(sigue && !termino);
        // El punto, en el medio de la «a», recién está al final.
        let en = |d: &zas_nucleo::Dibujo| d.bgra[(82 * 386 + 196) * 4..][..4].to_vec();
        assert_eq!((en(&a), en(&b)), (vec![0; 4], vec![0x2e, 0x4f, 0xff, 255]));
    }
}
