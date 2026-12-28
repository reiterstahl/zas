//! Los textos ya dibujados, para no repetir el trabajo en cada cuadro.

use crate::pintar::Area;
use std::collections::HashMap;
use zas_nucleo::{Dibujo, escribir};

#[derive(Default)]
pub struct Letras {
    hechas: HashMap<(String, u32, [u8; 3], usize), Option<Dibujo>>,
    /// Leer las fuentes tarda: hasta que están, no se escribe nada.
    pub listas: bool,
}

impl Letras {
    fn hacer(&mut self, texto: &str, letra: f64, color: [u8; 3], maximo: usize) -> Option<&Dibujo> {
        if !self.listas || texto.is_empty() {
            return None;
        }
        if self.hechas.len() > 60 {
            self.hechas.clear();
        }
        self.hechas
            .entry((texto.into(), (letra * 16.0) as u32, color, maximo))
            .or_insert_with(|| escribir(texto, letra as f32, color, maximo))
            .as_ref()
    }

    pub fn ancho(&mut self, texto: &str, letra: f64, color: [u8; 3]) -> usize {
        self.hacer(texto, letra, color, usize::MAX).map_or(0, |d| d.ancho)
    }

    /// `medio` es la altura del centro. `parte` dice qué punto del texto va en `x`: 0 es el comienzo,
    /// 0,5 el medio y 1 el final.
    pub fn poner(
        &mut self,
        a: &mut Area,
        texto: &str,
        letra: f64,
        color: [u8; 3],
        (x, medio): (f64, f64),
        parte: f64,
    ) {
        if let Some(d) = self.hacer(texto, letra, color, usize::MAX) {
            let x = (x - d.ancho as f64 * parte).round();
            a.apoyar(d, x as isize, (medio - d.alto as f64 / 2.0).round() as isize);
        }
    }

    /// En el medio, a lo ancho. Si pasa de `maximo`, se lo acorta.
    pub fn acortado(
        &mut self,
        a: &mut Area,
        texto: &str,
        letra: f64,
        color: [u8; 3],
        medio: f64,
        maximo: usize,
    ) {
        if let Some(d) = self.hacer(texto, letra, color, maximo) {
            let x = (a.ancho as f64 - d.ancho as f64) / 2.0;
            a.apoyar(d, x.round() as isize, (medio - d.alto as f64 / 2.0).round() as isize);
        }
    }

    /// Un texto en el medio, a lo ancho, sobre un globo oscuro. Si no entra, se lo acorta.
    pub fn globo(&mut self, a: &mut Area, texto: &str, letra: f64, medio: f64) {
        let (mx, my) = (letra * 0.95, letra * 0.5);
        let maximo = (a.ancho as f64 - 4.0 * mx).max(letra) as usize;
        let Some(d) = self.hacer(texto, letra, [255; 3], maximo) else { return };
        let (w, h) = (d.ancho as f64 + 2.0 * mx, d.alto as f64 + 2.0 * my);
        let (x, y) = (((a.ancho as f64 - w) / 2.0).floor(), (medio - h / 2.0).round());
        let caja = (x as isize, y as isize, w as usize, h as usize);
        a.caja(caja, letra * 0.6, zas_nucleo::marca::TINTA, 0.82);
        a.apoyar(d, (x + mx).round() as isize, (y + my).round() as isize);
    }
}
