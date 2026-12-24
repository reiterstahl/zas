//! Colores y animación del logo, calcados de `arte/zas-animado.svg`.

/// Tinta de la marca y fondo del visor (RGB).
pub const TINTA: [u8; 3] = [0x16, 0x18, 0x1D];
/// Naranja del punto.
pub const CHISPA: [u8; 3] = [0xFF, 0x4F, 0x2E];

/// Espera antes de arrancar y duración, en segundos.
const ESPERA: f64 = 0.35;
const DURACION: f64 = 0.68;

/// Posición de las piezas en un instante, en unidades del dibujo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub punto_x: f64,
    pub punto_escala: (f64, f64),
    pub letra_x: f64,
}

impl Pose {
    pub const QUIETA: Self = Self { punto_x: 0.0, punto_escala: (1.0, 1.0), letra_x: 0.0 };
}

type Curva = (f64, f64, f64, f64);
const LINEAL: Curva = (0.0, 0.0, 1.0, 1.0);
const SUAVE: Curva = (0.42, 0.0, 0.58, 1.0);
const FRENADA: Curva = (0.0, 0.0, 0.58, 1.0);

/// `None` cuando la animación ya terminó.
pub fn pose(segundos: f64) -> Option<Pose> {
    let t = (segundos - ESPERA).max(0.0) / DURACION;
    if t >= 1.0 {
        return None;
    }
    let vuelo = [
        (0.0, -250.0, (0.45, 0.05, 0.85, 0.7)),
        (0.42, 14.0, FRENADA),
        (0.6, -8.0, SUAVE),
        (0.79, 3.0, SUAVE),
        (1.0, 0.0, LINEAL),
    ];
    let estira_x = [
        (0.0, 1.6, LINEAL),
        (0.34, 2.7, LINEAL),
        (0.42, 0.68, FRENADA),
        (0.6, 1.12, SUAVE),
        (0.79, 0.97, SUAVE),
        (1.0, 1.0, LINEAL),
    ];
    let estira_y = [
        (0.0, 0.8, LINEAL),
        (0.34, 0.6, LINEAL),
        (0.42, 1.24, FRENADA),
        (0.6, 0.93, SUAVE),
        (0.79, 1.02, SUAVE),
        (1.0, 1.0, LINEAL),
    ];
    let golpe = [
        (0.0, 0.0, LINEAL),
        (0.4, 0.0, FRENADA),
        (0.5, 6.0, SUAVE),
        (0.74, -2.0, SUAVE),
        (1.0, 0.0, LINEAL),
    ];
    Some(Pose {
        punto_x: en(&vuelo, t),
        punto_escala: (en(&estira_x, t), en(&estira_y, t)),
        letra_x: en(&golpe, t),
    })
}

/// Valor en `t` entre cuadros clave; cada uno trae la curva hasta el siguiente.
fn en(cuadros: &[(f64, f64, Curva)], t: f64) -> f64 {
    let i = cuadros.iter().rposition(|c| c.0 <= t).unwrap_or(0).min(cuadros.len() - 2);
    let (a, b) = (cuadros[i], cuadros[i + 1]);
    a.1 + (b.1 - a.1) * bezier(a.2, (t - a.0) / (b.0 - a.0))
}

/// `cubic-bezier` de CSS: busca el parámetro que da `x` y devuelve su `y`.
fn bezier((x1, y1, x2, y2): Curva, x: f64) -> f64 {
    let punto = |a: f64, b: f64, s: f64| {
        3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3)
    };
    let (mut min, mut max) = (0.0, 1.0);
    for _ in 0..30 {
        let s = (min + max) / 2.0;
        if punto(x1, x2, s) < x { min = s } else { max = s }
    }
    punto(y1, y2, (min + max) / 2.0)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_punto_entra_desde_fuera_y_termina_en_su_lugar() {
        assert!((pose(0.0).unwrap().punto_x + 250.0).abs() < 0.01);
        let choque = pose(ESPERA + DURACION * 0.42).unwrap();
        assert!((choque.punto_x - 14.0).abs() < 0.01);
        let fin = pose(ESPERA + DURACION * 0.99999).unwrap();
        assert!(fin.punto_x.abs() < 0.01 && fin.letra_x.abs() < 0.01);
        assert_eq!(pose(ESPERA + DURACION), None);
    }

    #[test]
    fn las_curvas_coinciden_con_las_de_css() {
        assert!((bezier(LINEAL, 0.3) - 0.3).abs() < 1e-6);
        assert!((bezier(SUAVE, 0.5) - 0.5).abs() < 1e-6);
        assert!(bezier(FRENADA, 0.5) > 0.6);
    }
}
