//! Núcleo de Zas: todo lo que no depende del sistema operativo.

mod animacion;
mod cargador;
mod color;
mod copia;
mod escalar;
mod foto;
#[cfg(fuzzing)]
pub mod fuzz;
mod galeria;
mod jpeg;
pub mod marca;
mod orientacion;
mod paralelo;
mod permiso;
#[cfg(all(windows, target_env = "gnu"))]
mod pila;
mod vista;

pub use animacion::{Animacion, Cambio, Cuadro};
pub use cargador::{Cargador, Resultado};
pub use color::icc_de_heif;
pub use copia::Copia;
pub use escalar::{estirar, reducir};
pub use foto::{DelSistema, Error, Etapas, Formato, Foto, abrir, nucleos, usar_sistema};
pub use foto::{Dibujo, escribir, preparar_letras, trazar};
pub use galeria::{EXTENSIONES, Galeria};
pub use jpeg::Factores;
pub use orientacion::Orientacion;
pub use permiso::{Parte, Paso, Permiso, reservar, validar_dimensiones};
#[cfg(all(windows, target_env = "gnu"))]
pub use pila::proteger_la_pila;
pub use vista::{Rectangulo, Vista};

/// Imagen en memoria, 4 bytes por píxel (BGRX), filas contiguas de arriba hacia abajo.
#[derive(Clone)]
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
        (max_ancho.max(1), (alto * max_ancho / ancho).max(1))
    } else {
        ((ancho * max_alto / alto).max(1), max_alto.max(1))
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
        assert_eq!(encajar(10, 10, 0, 0), (1, 1));
    }
}
