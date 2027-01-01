//! El menú del clic derecho, dibujado adentro de la ventana: igual en cualquier escritorio.

use crate::evento::Tecla;
use crate::idioma::textos;
use crate::letras::Letras;
use crate::pintar::Area;
use crate::preferencias::{Aspecto, MODOS, al_abrir};
use zas_nucleo::marca::{CHISPA, TINTA};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Accion {
    Alternar,
    Abrir,
    Copiar,
    Girar,
    Repetir,
    Transparencia(u8),
    Color([u8; 3]),
    OtroColor,
    /// Cuál de los modos de abrir.
    Modo(usize),
    Efecto,
    Cerrar,
    Version,
}

/// Cómo está Zas al abrir el menú.
pub struct Estado {
    pub hay_foto: bool,
    /// Nada si la imagen no se mueve.
    pub repite: Option<bool>,
    pub completa: bool,
    pub aspecto: Aspecto,
    pub efecto: bool,
}

/// Qué pasa después de un clic o de una tecla.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sigue {
    Abierto,
    Cerrado,
    Hacer(Accion),
}

const TRANSPARENCIAS: [u8; 5] = [0, 20, 40, 60, 80];
const COLORES: [[u8; 3]; 4] = [TINTA, [0; 3], [0x80; 3], [0xff; 3]];

enum Renglon {
    Accion {
        texto: String,
        tecla: &'static str,
        accion: Accion,
        marcado: bool,
    },
    /// Abre otro panel al costado.
    Rama(&'static str, Panel),
    Linea,
}

impl Renglon {
    fn accion(texto: &str, tecla: &'static str, accion: Accion) -> Self {
        Self::Accion { texto: texto.into(), tecla, accion, marcado: false }
    }

    fn opcion(texto: &str, marcado: bool, accion: Accion) -> Self {
        Self::Accion { texto: texto.into(), tecla: "", accion, marcado }
    }
}

#[derive(Default)]
struct Panel {
    renglones: Vec<Renglon>,
    elegido: Option<usize>,
    /// Dónde quedó, para saber sobre qué está el mouse.
    caja: (f64, f64, f64, f64),
    altos: Vec<f64>,
    aire: f64,
}

pub struct Menu {
    raiz: Panel,
    /// Cuál de sus ramas está a la vista.
    abierta: Option<usize>,
    /// Dónde se hizo clic.
    punto: (f64, f64),
    mouse: (f64, f64),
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

impl Panel {
    fn nuevo(renglones: Vec<Renglon>) -> Self {
        Self { renglones, ..Default::default() }
    }

    fn contiene(&self, (x, y): (f64, f64)) -> bool {
        let (cx, cy, w, h) = self.caja;
        (cx..cx + w).contains(&x) && (cy..cy + h).contains(&y)
    }

    fn en(&self, punto: (f64, f64)) -> Option<usize> {
        if !self.contiene(punto) {
            return None;
        }
        let mut abajo = self.caja.1 + self.aire;
        let i = self.altos.iter().position(|a| {
            abajo += a;
            punto.1 < abajo
        });
        i.filter(|&i| self.se_elige(i))
    }

    fn se_elige(&self, i: usize) -> bool {
        !matches!(self.renglones[i], Renglon::Linea)
    }

    fn mover(&mut self, abajo: bool) {
        let n = self.renglones.len();
        let desde = self.elegido.unwrap_or(if abajo { n - 1 } else { 0 });
        let paso = if abajo { 1 } else { n - 1 };
        self.elegido = (1..=n).map(|k| (desde + k * paso) % n).find(|&i| self.se_elige(i));
    }

    fn medir(&mut self, letras: &mut Letras, k: f64) -> (f64, f64) {
        let letra = LETRA * k;
        // El ancho sale del texto más largo.
        let mut ancho = 0.0f64;
        for r in &self.renglones {
            let (texto, tecla) = match r {
                Renglon::Accion { texto, tecla, .. } => (&**texto, *tecla),
                Renglon::Rama(texto, _) => (*texto, "›"),
                Renglon::Linea => continue,
            };
            let t = letras.ancho(texto, letra, [255; 3]) as f64;
            let s = if tecla.is_empty() { 0 } else { letras.ancho(tecla, letra, GRIS) };
            ancho = ancho.max(t + if s > 0 { s as f64 + HUECO * k } else { 0.0 });
        }
        self.aire = (AIRE * k).round();
        let alto = |r: &Renglon| if matches!(r, Renglon::Linea) { ALTO_LINEA } else { ALTO };
        self.altos = self.renglones.iter().map(|r| (alto(r) * k).round()).collect();
        // A la izquierda queda lugar para la marca.
        let w = (ancho + marca(k) + 2.0 * MARGEN * k).round();
        (w, self.altos.iter().sum::<f64>() + 2.0 * self.aire)
    }

    fn pintar(&self, a: &mut Area, letras: &mut Letras, k: f64) {
        let ((x, y, w, h), letra) = (self.caja, LETRA * k);
        let caja =
            |x: f64, y: f64, w: f64, h: f64| (x as isize, y as isize, w as usize, h as usize);
        a.caja(caja(x - k, y - k, w + 2.0 * k, h + 2.0 * k), 9.0 * k, [255; 3], 0.10);
        a.caja(caja(x, y, w, h), 8.0 * k, FONDO, 0.98);
        let mut arriba = y + self.aire;
        for (i, (r, &alto)) in self.renglones.iter().zip(&self.altos).enumerate() {
            if self.elegido == Some(i) {
                a.caja(caja(x + 5.0 * k, arriba, w - 10.0 * k, alto), 5.0 * k, [255; 3], 0.10);
            }
            let (izquierda, medio) = (x + MARGEN * k + marca(k), arriba + alto / 2.0);
            let (texto, tecla, marcado) = match r {
                Renglon::Accion { texto, tecla, marcado, .. } => (&**texto, *tecla, *marcado),
                Renglon::Rama(texto, _) => (*texto, "›", false),
                Renglon::Linea => {
                    let grueso = k.round().max(1.0);
                    let medio = arriba + ((alto - grueso) / 2.0).floor();
                    a.caja(caja(x, medio, w, grueso), 0.0, [255; 3], 0.05);
                    arriba += alto;
                    continue;
                }
            };
            if marcado {
                let d = (7.0 * k).round();
                let (px, py) = (x + (MARGEN - 2.0) * k, medio - d / 2.0);
                a.caja(caja(px.round(), py.round(), d, d), d / 2.0, CHISPA, 1.0);
            }
            letras.poner(a, texto, letra, [255; 3], (izquierda, medio), 0.0);
            if !tecla.is_empty() {
                letras.poner(a, tecla, letra, GRIS, (x + w - MARGEN * k, medio), 1.0);
            }
            arriba += alto;
        }
    }
}

fn marca(k: f64) -> f64 {
    16.0 * k
}

impl Menu {
    pub fn nuevo(punto: (f64, f64), e: &Estado) -> Self {
        let t = textos();
        let modo = if e.completa { t.ver_en_ventana } else { t.ver_completa };
        let mut r = vec![
            Renglon::accion(modo, "F", Accion::Alternar),
            Renglon::accion(t.abrir_otra, "Ctrl+O", Accion::Abrir),
        ];
        if e.hay_foto {
            r.push(Renglon::accion(t.copiar, "Ctrl+C", Accion::Copiar));
            r.push(Renglon::accion(t.girar, "R", Accion::Girar));
        }
        if let Some(si) = e.repite {
            r.push(Renglon::opcion(t.repetir, si, Accion::Repetir));
        }
        let transparencias = t.transparencias.into_iter().zip(TRANSPARENCIAS);
        let transparencias = transparencias.map(|(texto, n)| {
            Renglon::opcion(texto, e.aspecto.transparencia == n, Accion::Transparencia(n))
        });
        let colores = t.colores.into_iter().zip(COLORES);
        let colores = colores
            .map(|(texto, c)| Renglon::opcion(texto, e.aspecto.color == c, Accion::Color(c)));
        let propio = !COLORES.contains(&e.aspecto.color);
        let otro = Renglon::opcion(t.otro_color, propio, Accion::OtroColor);
        let actual = al_abrir();
        let modos = t.modos.into_iter().enumerate();
        let modos =
            modos.map(|(i, texto)| Renglon::opcion(texto, MODOS[i].0 == actual, Accion::Modo(i)));
        let version = format!("Zas {} · {}", env!("CARGO_PKG_VERSION"), t.ver_si_hay_nueva);
        r.extend([
            Renglon::Linea,
            Renglon::Rama(t.transparencia, Panel::nuevo(transparencias.collect())),
            Renglon::Rama(t.color, Panel::nuevo(colores.chain([otro]).collect())),
            Renglon::Rama(t.al_abrir, Panel::nuevo(modos.collect())),
            Renglon::Accion {
                texto: t.efecto.into(),
                tecla: "E",
                accion: Accion::Efecto,
                marcado: e.efecto,
            },
            Renglon::Linea,
            Renglon::accion(t.cerrar, "Esc", Accion::Cerrar),
            Renglon::Linea,
            Renglon::accion(&version, "", Accion::Version),
        ]);
        Self { raiz: Panel::nuevo(r), abierta: None, punto, mouse: punto }
    }

    fn hijo(&self) -> Option<&Panel> {
        match &self.raiz.renglones[self.abierta?] {
            Renglon::Rama(_, p) => Some(p),
            _ => None,
        }
    }

    fn hijo_mut(&mut self) -> Option<&mut Panel> {
        match &mut self.raiz.renglones[self.abierta?] {
            Renglon::Rama(_, p) => Some(p),
            _ => None,
        }
    }

    /// Abre la rama señalada, si lo es, y cierra la que hubiera.
    fn ramificar(&mut self) {
        self.abierta =
            self.raiz.elegido.filter(|&i| matches!(self.raiz.renglones[i], Renglon::Rama(..)));
        if let Some(h) = self.hijo_mut() {
            (h.elegido, h.caja) = (None, Default::default());
        }
    }

    /// Yendo en diagonal hacia el panel abierto se pasa por encima de otros renglones.
    fn va_hacia_el_hijo(&self, antes: (f64, f64), p: (f64, f64)) -> bool {
        let Some((x, y, w, h)) = self.hijo().map(|h| h.caja).filter(|c| c.2 > 0.0) else {
            return false;
        };
        let borde = if x > self.raiz.caja.0 { x } else { x + w };
        let avance = (p.0 - antes.0) / (borde - antes.0);
        if !(avance > 0.0 && avance <= 1.0) {
            return false;
        }
        // A dónde llegaría si siguiera derecho.
        let llega = antes.1 + (p.1 - antes.1) / avance;
        (y..y + h).contains(&llega)
    }

    /// `true` si cambió algo que haya que pintar.
    pub fn mouse(&mut self, punto: (f64, f64)) -> bool {
        let antes = std::mem::replace(&mut self.mouse, punto);
        if antes == punto {
            return false; // al soltar el botón también avisan, pero no se movió
        }
        let estaba = (self.abierta, self.raiz.elegido, self.hijo().and_then(|h| h.elegido));
        let sobre_hijo = self.hijo().is_some_and(|h| h.contiene(punto));
        if sobre_hijo {
            let elegido = self.hijo().and_then(|h| h.en(punto));
            self.raiz.elegido = self.abierta;
            if let Some(h) = self.hijo_mut() {
                h.elegido = elegido;
            }
        } else if !self.va_hacia_el_hijo(antes, punto) {
            let nuevo = self.raiz.en(punto);
            if let Some(h) = self.hijo_mut() {
                h.elegido = None;
            }
            // Afuera del menú, la rama abierta se queda.
            self.raiz.elegido = nuevo.or(self.abierta.filter(|_| !self.raiz.contiene(punto)));
            if self.raiz.elegido != self.abierta {
                self.ramificar();
            }
        }
        estaba != (self.abierta, self.raiz.elegido, self.hijo().and_then(|h| h.elegido))
    }

    /// Con el botón apretado, donde esté el mouse.
    pub fn clic(&mut self) -> Sigue {
        if let Some(h) = self.hijo()
            && h.contiene(self.mouse)
        {
            return h.accion().map_or(Sigue::Abierto, Sigue::Hacer);
        }
        if !self.raiz.contiene(self.mouse) {
            return Sigue::Cerrado;
        }
        if self.raiz.elegido.is_some() && self.raiz.elegido == self.abierta {
            return Sigue::Abierto;
        }
        self.raiz.accion().map_or(Sigue::Cerrado, Sigue::Hacer)
    }

    pub fn tecla(&mut self, tecla: Tecla) -> Sigue {
        let en_hijo = self.hijo().is_some_and(|h| h.elegido.is_some());
        match tecla {
            Tecla::Arriba | Tecla::Abajo => {
                let abajo = tecla == Tecla::Abajo;
                match self.hijo_mut() {
                    Some(h) if en_hijo => h.mover(abajo),
                    _ => {
                        self.raiz.mover(abajo);
                        self.abierta = None;
                    }
                }
            }
            Tecla::Entrar if en_hijo => {
                return self.hijo().and_then(Panel::accion).map_or(Sigue::Abierto, Sigue::Hacer);
            }
            Tecla::Entrar | Tecla::Siguiente if !en_hijo => {
                self.ramificar();
                match self.hijo_mut() {
                    Some(h) => h.mover(true),
                    None if tecla == Tecla::Entrar => {
                        return self.raiz.accion().map_or(Sigue::Cerrado, Sigue::Hacer);
                    }
                    None => {}
                }
            }
            Tecla::Anterior => self.abierta = None,
            Tecla::Siguiente => {}
            _ => return Sigue::Cerrado,
        }
        Sigue::Abierto
    }

    pub fn pintar(&mut self, a: &mut Area, letras: &mut Letras, k: f64) {
        let (ancho, alto) = (a.ancho as f64, a.alto as f64);
        // Que entre entero, y si no, desde arriba.
        let entra = |desde: f64, largo: f64, hay: f64| desde.min(hay - largo).max(0.0).round();
        let (w, h) = self.raiz.medir(letras, k);
        let w = w.min(ancho);
        let (x, y) = (entra(self.punto.0, w, ancho), entra(self.punto.1, h, alto));
        self.raiz.caja = (x, y, w, h);
        self.raiz.pintar(a, letras, k);
        let Some(i) = self.abierta else { return };
        let fila = y + self.raiz.altos[..i].iter().sum::<f64>();
        if let Some(p) = self.hijo_mut() {
            let (hw, hh) = p.medir(letras, k);
            let encima = (4.0 * k).round();
            // Al costado, y del otro lado si no hay lugar.
            let derecha = x + w - encima;
            let hx = if derecha + hw <= ancho { derecha } else { x - hw + encima };
            p.caja = (entra(hx, hw, ancho), entra(fila, hh, alto), hw.min(ancho), hh);
            p.pintar(a, letras, k);
        }
    }
}

impl Panel {
    /// Lo que está señalado.
    fn accion(&self) -> Option<Accion> {
        match self.renglones[self.elegido?] {
            Renglon::Accion { accion, .. } => Some(accion),
            _ => None,
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::pintar::Fondo;

    fn menu(punto: (f64, f64), repite: Option<bool>) -> Menu {
        let aspecto = Aspecto { color: [1, 2, 3], transparencia: 40 };
        Menu::nuevo(
            punto,
            &Estado { hay_foto: true, repite, completa: false, aspecto, efecto: false },
        )
    }

    fn pintar(m: &mut Menu) {
        let mut pixeles = vec![0; 800 * 600 * 4];
        let fondo = Fondo::nuevo(TINTA, 1.0);
        let mut a = Area { ancho: 800, alto: 600, fondo, pixeles: &mut pixeles };
        m.pintar(&mut a, &mut Letras::default(), 1.0);
    }

    /// El medio de un renglón, a la derecha.
    fn en(p: &Panel, i: usize) -> (f64, f64) {
        let (x, y, w, _) = p.caja;
        (x + w / 2.0, y + p.aire + p.altos[..i].iter().sum::<f64>() + p.altos[i] / 2.0)
    }

    fn rama(m: &Menu, texto: &str) -> usize {
        let es = |r: &Renglon| matches!(r, Renglon::Rama(t, _) if *t == texto);
        m.raiz.renglones.iter().position(es).unwrap()
    }

    #[test]
    fn se_recorre_con_el_teclado() {
        let mut m = menu((0.0, 0.0), None);
        assert_eq!(m.tecla(Tecla::Entrar), Sigue::Cerrado);
        let mut m = menu((0.0, 0.0), None);
        m.tecla(Tecla::Arriba);
        // Con cero elegido, hacia arriba da la vuelta y va al último.
        assert_eq!(m.tecla(Tecla::Entrar), Sigue::Hacer(Accion::Version));
        for _ in 0..5 {
            assert_eq!(m.tecla(Tecla::Abajo), Sigue::Abierto);
        }
        assert_eq!(m.raiz.elegido, Some(rama(&m, textos().transparencia)), "saltea la línea");
        assert_eq!(m.tecla(Tecla::Entrar), Sigue::Abierto);
        m.tecla(Tecla::Abajo);
        assert_eq!(m.tecla(Tecla::Entrar), Sigue::Hacer(Accion::Transparencia(20)));
        m.tecla(Tecla::Anterior);
        assert_eq!(m.abierta, None);
        m.tecla(Tecla::Siguiente);
        assert_eq!(m.tecla(Tecla::Entrar), Sigue::Hacer(Accion::Transparencia(0)));
        assert_eq!(m.tecla(Tecla::Escape), Sigue::Cerrado);
    }

    #[test]
    fn se_recorre_con_el_mouse() {
        // En la esquina: el menú y su rama tienen que entrar igual.
        for punto in [(790.0, 590.0), (100.0, 100.0)] {
            let mut m = menu(punto, None);
            pintar(&mut m);
            assert!(!m.mouse(punto), "sin moverse no señala nada");
            assert_eq!(m.raiz.elegido, None);
            let (x, y, w, h) = m.raiz.caja;
            assert!(x >= 0.0 && y >= 0.0 && x + w <= 800.0 && y + h <= 600.0);
            m.mouse(en(&m.raiz, 0));
            assert_eq!(m.clic(), Sigue::Hacer(Accion::Alternar));
            m.mouse(en(&m.raiz, 4));
            assert_eq!(m.raiz.elegido, None, "la línea no se elige");
            let i = rama(&m, textos().color);
            m.mouse(en(&m.raiz, i));
            assert_eq!(m.clic(), Sigue::Abierto);
            pintar(&mut m);
            let hijo = m.hijo().unwrap();
            assert_eq!(hijo.caja.0 > x, punto.0 < 400.0, "se abre para donde hay lugar");
            assert!(hijo.caja.0 >= 0.0 && hijo.caja.0 + hijo.caja.2 <= 800.0);
            // En diagonal hacia la última, por encima del renglón de abajo.
            let (a, b) = (en(&m.raiz, i), en(hijo, 4));
            assert!(!m.mouse((a.0 + (b.0 - a.0) * 0.3, a.1 + (b.1 - a.1) * 0.3)));
            m.mouse(b);
            assert_eq!(m.clic(), Sigue::Hacer(Accion::OtroColor));
            assert_eq!(m.raiz.elegido, Some(i));
            // Afuera, la rama se queda, pero un clic cierra todo.
            m.mouse((400.0, 5.0));
            assert_eq!((m.abierta, m.clic()), (Some(i), Sigue::Cerrado));
            m.mouse(en(&m.raiz, 1));
            assert_eq!((m.abierta, m.clic()), (None, Sigue::Hacer(Accion::Abrir)));
        }
    }

    #[test]
    fn se_ve_lo_que_esta_elegido() {
        let marcadas = |p: &Panel| -> Vec<Accion> {
            let de = |r: &Renglon| match r {
                Renglon::Accion { accion, marcado: true, .. } => Some(*accion),
                _ => None,
            };
            p.renglones.iter().filter_map(de).collect()
        };
        let mut m = menu((0.0, 0.0), Some(true));
        assert_eq!(marcadas(&m.raiz), [Accion::Repetir]);
        assert_eq!(marcadas(&menu((0.0, 0.0), Some(false)).raiz), []);
        let es = [
            (textos().transparencia, Accion::Transparencia(40)),
            (textos().color, Accion::OtroColor),
        ];
        for (texto, accion) in es {
            m.abierta = Some(rama(&m, texto));
            assert_eq!(marcadas(m.hijo().unwrap()), [accion]);
        }
    }

    #[test]
    fn solo_se_ofrece_repetir_lo_que_se_mueve() {
        let ofrece = |repite| {
            let es = |r: &Renglon| matches!(r, Renglon::Accion { accion: Accion::Repetir, .. });
            menu((0.0, 0.0), repite).raiz.renglones.iter().any(es)
        };
        assert!(!ofrece(None) && ofrece(Some(true)) && ofrece(Some(false)));
    }
}
