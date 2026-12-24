//! Núcleo de Zas: todo lo que no depende del sistema operativo.

mod escalar;
mod jpeg;

pub use escalar::reducir;
pub use jpeg::{Factores, decodificar_para, dimensiones};

/// Imagen en memoria, 4 bytes por píxel (BGRX), filas contiguas de arriba hacia abajo.
pub struct Mapa {
    pub ancho: usize,
    pub alto: usize,
    pub bgrx: Vec<u8>,
}

/// Tamaño con el que una imagen entra completa en la pantalla, sin ampliarla nunca.
pub fn encajar(ancho: usize, alto: usize, max_ancho: usize, max_alto: usize) -> (usize, usize) {
    if ancho <= max_ancho && alto <= max_alto {
        return (ancho, alto);
    }
    // Se compara con productos para no arrastrar errores de coma flotante.
    if ancho * max_alto >= alto * max_ancho {
        (max_ancho, (alto * max_ancho / ancho).max(1))
    } else {
        ((ancho * max_alto / alto).max(1), max_alto)
    }
}

#[cfg(test)]
mod pruebas {
    use super::encajar;

    #[test]
    fn encaja_sin_ampliar_ni_deformar() {
        assert_eq!(encajar(6000, 4000, 1920, 1080), (1620, 1080));
        assert_eq!(encajar(4000, 6000, 1920, 1080), (720, 1080));
        assert_eq!(encajar(640, 480, 1920, 1080), (640, 480));
        assert_eq!(encajar(60000, 2, 1920, 1080), (1920, 1));
    }
}
