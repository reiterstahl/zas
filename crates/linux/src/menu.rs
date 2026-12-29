//! El menú del clic derecho, dibujado adentro de la ventana: igual en cualquier escritorio.

use crate::idioma::textos;
use crate::letras::Letras;
use crate::pintar::Area;
use crate::preferencias::{MODOS, al_abrir};
use zas_nucleo::marca::CHISPA;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Accion {
    Alternar,
    Abrir,
    Girar,
    Repetir,
    /// Cuál de los modos de abrir.
    Modo(usize),
    Cerrar,
    Version,
}

enum Renglon {
    Accion { texto: String, tecla: &'static str, accion: Accion, marcado: bool },
    Titulo(&'static str),
    Linea,
}

pub struct Menu {
    renglones: Vec<Renglon>,
    /// Dónde se hizo clic.
    punto: (f64, f64),
    elegido: Option<usize>,
    /// Dónde quedó, para saber sobre qué está el mouse.
    caja: (f64, f64, f64, f64),
    altos: Vec<f64>,
}

const LETRA: f64 = 14.0;
const ALTO: f64 = 30.0;
const ALTO_LINEA: f64 = 11.0;
const AIRE: f64 = 6.0;
const MARGEN: f64 = 14.0;
/// Entre un texto y su tecla.
const HUECO: f64 = 36.0;
const FONDO: [u8; 3] = [0x25, 0x28, 0x2f];
const GRIS: [u8; 3] = [0x9a, 0xa0, 0xaa];

impl Menu {
    /// `repite`: nada si la imagen no se mueve.
    pub fn nuevo(punto: (f64, f64), hay_foto: bool, repite: Option<bool>, completa: bool) -> Self {
        let t = textos();
        let accion = |texto: &str, tecla, accion| Renglon::Accion {
            texto: texto.into(),
            tecla,
            accion,
            marcado: false,
        };
        let modo = if completa { t.ver_en_ventana } else { t.ver_completa };
        let mut r = vec![
            accion(modo, "F", Accion::Alternar),
            accion(t.abrir_otra, "Ctrl+O", Accion::Abrir),
        ];
        if hay_foto {
            r.push(accion(t.girar, "R", Accion::Girar));
        }
        if let Some(marcado) = repite {
            r.push(Renglon::Accion {
                texto: t.repetir.into(),
                tecla: "",
                accion: Accion::Repetir,
                marcado,
            });
        }
        r.extend([Renglon::Linea, Renglon::Titulo(t.al_abrir)]);
        let actual = al_abrir();
        for (i, texto) in t.modos.into_iter().enumerate() {
            let marcado = MODOS[i].0 == actual;
            r.push(Renglon::Accion {
                texto: texto.into(),
                tecla: "",
                accion: Accion::Modo(i),
                marcado,
            });
        }
        let version = format!("Zas {} · {}", env!("CARGO_PKG_VERSION"), t.ver_si_hay_nueva);
        r.extend([
            Renglon::Linea,
            accion(t.cerrar, "Esc", Accion::Cerrar),
            Renglon::Linea,
            accion(&version, "", Accion::Version),
        ]);
        Self { renglones: r, punto, elegido: None, caja: (0.0, 0.0, 0.0, 0.0), altos: Vec::new() }
    }

    fn en(&self, (x, y): (f64, f64)) -> Option<usize> {
        let (cx, cy, w, h) = self.caja;
        if !(cx..cx + w).contains(&x) || !(cy..cy + h).contains(&y) {
            return None;
        }
        let mut abajo = cy + AIRE;
        self.altos.iter().position(|a| {
            abajo += a;
            y < abajo
        })
    }

    fn se_elige(&self, i: usize) -> bool {
        matches!(self.renglones[i], Renglon::Accion { .. })
    }

    /// `true` si cambió algo que haya que pintar.
    pub fn mouse(&mut self, punto: (f64, f64)) -> bool {
        let nuevo = self.en(punto).filter(|&i| self.se_elige(i));
        std::mem::replace(&mut self.elegido, nuevo) != nuevo
    }

    pub fn tecla(&mut self, abajo: bool) {
        let n = self.renglones.len();
        let desde = self.elegido.unwrap_or(if abajo { n - 1 } else { 0 });
        let paso = if abajo { 1 } else { n - 1 };
        self.elegido = (1..=n).map(|k| (desde + k * paso) % n).find(|&i| self.se_elige(i));
    }

    /// Lo que está señalado.
    pub fn accion(&self) -> Option<Accion> {
        match self.renglones[self.elegido?] {
            Renglon::Accion { accion, .. } => Some(accion),
            _ => None,
        }
    }

    pub fn pintar(&mut self, a: &mut Area, letras: &mut Letras, k: f64) {
        let letra = LETRA * k;
        // Primero las medidas: el ancho sale del texto más largo.
        let mut ancho = 0.0f64;
        for r in &self.renglones {
            let w = match r {
                Renglon::Accion { texto, tecla, .. } => {
                    let t = letras.ancho(texto, letra, [255; 3]) as f64;
                    let s = if tecla.is_empty() { 0 } else { letras.ancho(tecla, letra, GRIS) };
                    t + if s > 0 { s as f64 + HUECO * k } else { 0.0 }
                }
                Renglon::Titulo(t) => letras.ancho(t, letra * 0.88, GRIS) as f64,
                Renglon::Linea => 0.0,
            };
            ancho = ancho.max(w);
        }
        // A la izquierda queda lugar para la marca.
        let marca = 16.0 * k;
        let w = (ancho + marca + 2.0 * MARGEN * k).min(a.ancho as f64);
        self.altos = self
            .renglones
            .iter()
            .map(|r| (if matches!(r, Renglon::Linea) { ALTO_LINEA } else { ALTO } * k).round())
            .collect();
        let h = self.altos.iter().sum::<f64>() + 2.0 * AIRE;
        // Que entre entero, y si no, desde arriba.
        let x = self.punto.0.min(a.ancho as f64 - w).max(0.0).round();
        let y = self.punto.1.min(a.alto as f64 - h).max(0.0).round();
        self.caja = (x, y, w, h);
        let caja =
            |x: f64, y: f64, w: f64, h: f64| (x as isize, y as isize, w as usize, h as usize);
        a.caja(caja(x - k, y - k, w + 2.0 * k, h + 2.0 * k), 9.0 * k, [255; 3], 0.10);
        a.caja(caja(x, y, w, h), 8.0 * k, FONDO, 0.98);
        let mut arriba = y + AIRE;
        for (i, (r, &alto)) in self.renglones.iter().zip(&self.altos).enumerate() {
            if self.elegido == Some(i) {
                a.caja(caja(x + 5.0 * k, arriba, w - 10.0 * k, alto), 5.0 * k, [255; 3], 0.10);
            }
            let izquierda = x + MARGEN * k + marca;
            match r {
                Renglon::Accion { texto, tecla, marcado, .. } => {
                    let medio = arriba + alto / 2.0;
                    if *marcado {
                        let d = 7.0 * k;
                        let (px, py) = (x + MARGEN * k - 2.0 * k, medio - d / 2.0);
                        a.caja(caja(px.round(), py.round(), d, d), d / 2.0, CHISPA, 1.0);
                    }
                    letras.poner(a, texto, letra, [255; 3], (izquierda, medio), 0.0);
                    if !tecla.is_empty() {
                        letras.poner(a, tecla, letra, GRIS, (x + w - MARGEN * k, medio), 1.0);
                    }
                }
                Renglon::Titulo(t) => {
                    letras.poner(a, t, letra * 0.88, GRIS, (izquierda, arriba + alto / 2.0), 0.0);
                }
                Renglon::Linea => {
                    let grueso = k.round().max(1.0);
                    let medio = arriba + ((alto - grueso) / 2.0).floor();
                    a.caja(caja(x, medio, w, grueso), 0.0, [255; 3], 0.10);
                }
            }
            arriba += alto;
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_recorre_con_el_teclado_y_con_el_mouse() {
        let mut m = Menu::nuevo((790.0, 590.0), true, None, false);
        assert_eq!(m.accion(), None);
        m.tecla(true);
        assert_eq!(m.accion(), Some(Accion::Alternar));
        m.tecla(false);
        assert_eq!(m.accion(), Some(Accion::Version), "da la vuelta");
        let mut vistas = Vec::new();
        for _ in 0..8 {
            m.tecla(true);
            vistas.extend(m.accion());
        }
        assert_eq!(vistas.len(), 8, "nunca se para en un título ni en una línea");
        let mut pixeles = vec![0; 800 * 600 * 4];
        let mut a = Area { ancho: 800, alto: 600, pixeles: &mut pixeles };
        m.pintar(&mut a, &mut Letras::default(), 1.0);
        let (x, y, w, h) = m.caja;
        assert!(x >= 0.0 && y >= 0.0 && x + w <= 800.0 && y + h <= 600.0);
        m.mouse((x + 3.0, y + 10.0));
        assert_eq!(m.accion(), Some(Accion::Alternar));
        m.mouse((x + 3.0, y + AIRE + 3.0 * ALTO + 3.0));
        assert_eq!(m.accion(), None, "la línea no se elige");
        assert!(!m.mouse((x - 5.0, y)));
    }

    #[test]
    fn solo_se_ofrece_repetir_lo_que_se_mueve() {
        let marcas = |repite| -> Vec<bool> {
            let m = Menu::nuevo((0.0, 0.0), true, repite, false);
            let de = |r: &Renglon| match r {
                Renglon::Accion { accion: Accion::Repetir, marcado, .. } => Some(*marcado),
                _ => None,
            };
            m.renglones.iter().filter_map(de).collect()
        };
        assert_eq!(marcas(None), []);
        assert_eq!((marcas(Some(true)), marcas(Some(false))), (vec![true], vec![false]));
    }
}
