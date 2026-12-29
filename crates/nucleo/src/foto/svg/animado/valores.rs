//! Lo que puede cambiar en una animación, y cómo se pasa de un valor a otro.

use std::fmt::Write as _;
use std::str::FromStr;

/// a, b, c, d, e, f: como en `matrix()`.
pub(super) type Matriz = [f64; 6];
pub(super) const QUIETA: Matriz = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// Primero `b`, después `a`.
pub(super) fn por(a: Matriz, b: Matriz) -> Matriz {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tipo {
    /// x, y en unidades del dibujo y en partes de la pieza.
    Trasladar,
    Escalar,
    /// En grados.
    Girar,
    GirarX,
    GirarY,
    Inclinar,
    Matriz,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Funcion {
    tipo: Tipo,
    v: Matriz,
}

impl Funcion {
    fn neutra(tipo: Tipo) -> Self {
        let v = match tipo {
            Tipo::Matriz => QUIETA,
            Tipo::Escalar => [1.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            _ => [0.0; 6],
        };
        Self { tipo, v }
    }

    fn matriz(&self, (ancho, alto): (f64, f64)) -> Matriz {
        let v = self.v;
        match self.tipo {
            Tipo::Trasladar => [1.0, 0.0, 0.0, 1.0, v[0] + v[2] * ancho, v[1] + v[3] * alto],
            Tipo::Escalar => [v[0], 0.0, 0.0, v[1], 0.0, 0.0],
            Tipo::Girar => {
                let (s, c) = v[0].to_radians().sin_cos();
                [c, s, -s, c, 0.0, 0.0]
            }
            // Vistas de frente, sin perspectiva, solo se achatan.
            Tipo::GirarX => [1.0, 0.0, 0.0, v[0].to_radians().cos(), 0.0, 0.0],
            Tipo::GirarY => [v[0].to_radians().cos(), 0.0, 0.0, 1.0, 0.0, 0.0],
            Tipo::Inclinar => {
                [1.0, v[1].to_radians().tan(), v[0].to_radians().tan(), 1.0, 0.0, 0.0]
            }
            Tipo::Matriz => v,
        }
    }
}

pub(super) fn matriz(funciones: &[Funcion], caja: (f64, f64)) -> Matriz {
    funciones.iter().fold(QUIETA, |m, f| por(m, f.matriz(caja)))
}

/// Entiende lo que escribe CSS y también el atributo de SVG, que separa con espacios y sin unidades.
pub(super) fn transformar(texto: &str) -> Option<Vec<Funcion>> {
    let mut resto = texto.trim();
    let mut todas = Vec::new();
    if resto.eq_ignore_ascii_case("none") {
        return Some(todas);
    }
    while !resto.is_empty() {
        let (nombre, r) = resto.split_once('(')?;
        let (adentro, r) = r.split_once(')')?;
        resto = r.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        let v: Vec<Medida> = adentro
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|t| !t.is_empty())
            .map(Medida::leer)
            .collect::<Option<_>>()?;
        funcion(nombre.trim(), &v, &mut todas)?;
        if todas.len() > 64 {
            return None;
        }
    }
    Some(todas)
}

fn funcion(nombre: &str, v: &[Medida], a: &mut Vec<Funcion>) -> Option<()> {
    let n = |i: usize| v.get(i).map(|m| m.numero);
    let grados = |i: usize| v.get(i).and_then(Medida::grados);
    let mut poner = |tipo, v| a.push(Funcion { tipo, v });
    let mover = |x: Option<&Medida>, y: Option<&Medida>| {
        let de = |m: Option<&Medida>| m.map_or(Some((0.0, 0.0)), Medida::largo);
        let ((x, px), (y, py)) = (de(x)?, de(y)?);
        Some([x, y, px, py, 0.0, 0.0])
    };
    let dos = |x: f64, y: f64| [x, y, 0.0, 0.0, 0.0, 0.0];
    match nombre.to_ascii_lowercase().as_str() {
        "translate" | "translate3d" => poner(Tipo::Trasladar, mover(v.first(), v.get(1))?),
        "translatex" => poner(Tipo::Trasladar, mover(v.first(), None)?),
        "translatey" => poner(Tipo::Trasladar, mover(None, v.first())?),
        "translatez" | "perspective" => {}
        "scale" | "scale3d" => poner(Tipo::Escalar, dos(n(0)?, n(1).or(n(0))?)),
        "scalex" => poner(Tipo::Escalar, dos(n(0)?, 1.0)),
        "scaley" => poner(Tipo::Escalar, dos(1.0, n(0)?)),
        "scalez" => {}
        "rotate" if v.len() == 3 => {
            let (x, y) = (n(1)?, n(2)?);
            poner(Tipo::Trasladar, dos(x, y));
            poner(Tipo::Girar, dos(grados(0)?, 0.0));
            poner(Tipo::Trasladar, dos(-x, -y));
        }
        "rotate" | "rotatez" => poner(Tipo::Girar, dos(grados(0)?, 0.0)),
        "rotatex" => poner(Tipo::GirarX, dos(grados(0)?, 0.0)),
        "rotatey" => poner(Tipo::GirarY, dos(grados(0)?, 0.0)),
        "rotate3d" => match (n(0)? != 0.0, n(1)? != 0.0, n(2)? != 0.0) {
            (false, false, true) => poner(Tipo::Girar, dos(grados(3)? * n(2)?.signum(), 0.0)),
            (true, false, false) => poner(Tipo::GirarX, dos(grados(3)?, 0.0)),
            (false, true, false) => poner(Tipo::GirarY, dos(grados(3)?, 0.0)),
            _ => return None,
        },
        "skew" => poner(Tipo::Inclinar, dos(grados(0)?, grados(1).unwrap_or(0.0))),
        "skewx" => poner(Tipo::Inclinar, dos(grados(0)?, 0.0)),
        "skewy" => poner(Tipo::Inclinar, dos(0.0, grados(0)?)),
        "matrix" if v.len() == 6 => {
            poner(Tipo::Matriz, std::array::from_fn(|i| v[i].numero));
        }
        _ => return None,
    }
    Some(())
}

/// Un número con su unidad.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Medida {
    pub numero: f64,
    pub unidad: String,
}

impl Medida {
    pub fn leer(t: &str) -> Option<Self> {
        let hasta = largo_del_numero(t.as_bytes());
        let numero = t[..hasta].parse().ok().filter(|n: &f64| n.is_finite())?;
        Some(Self { numero, unidad: t[hasta..].trim().to_ascii_lowercase() })
    }

    pub fn grados(&self) -> Option<f64> {
        Some(match self.unidad.as_str() {
            "" | "deg" => self.numero,
            "rad" => self.numero.to_degrees(),
            "turn" => self.numero * 360.0,
            "grad" => self.numero * 0.9,
            _ => return None,
        })
    }

    /// En unidades del dibujo, y en partes de la pieza.
    pub fn largo(&self) -> Option<(f64, f64)> {
        let fijo = |k: f64| Some((self.numero * k, 0.0));
        match self.unidad.as_str() {
            "" | "px" => fijo(1.0),
            "em" | "rem" => fijo(16.0),
            "pt" => fijo(4.0 / 3.0),
            "cm" => fijo(96.0 / 2.54),
            "mm" => fijo(96.0 / 25.4),
            "in" => fijo(96.0),
            "%" => Some((0.0, self.numero / 100.0)),
            _ => None,
        }
    }

    pub fn segundos(&self) -> Option<f64> {
        match self.unidad.as_str() {
            "s" => Some(self.numero),
            "ms" => Some(self.numero / 1000.0),
            _ => None,
        }
    }
}

/// Cuántos bytes ocupa el número con el que empieza. Cero si no hay.
fn largo_del_numero(t: &[u8]) -> usize {
    let digitos = |mut i: usize| {
        while t.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let mut i = usize::from(matches!(t.first(), Some(b'+' | b'-')));
    let desde = i;
    i = digitos(i);
    let mut hay = i - desde;
    if t.get(i) == Some(&b'.') {
        let j = digitos(i + 1);
        hay += j - i - 1;
        if j > i + 1 {
            i = j;
        }
    }
    if hay == 0 {
        return 0;
    }
    if matches!(t.get(i), Some(b'e' | b'E')) {
        let signo = usize::from(matches!(t.get(i + 1), Some(b'+' | b'-')));
        let j = digitos(i + 1 + signo);
        if j > i + 1 + signo {
            i = j;
        }
    }
    i
}

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Valor {
    Mover(Vec<Funcion>),
    /// Rojo, verde y azul de 0 a 255; opacidad de 0 a 1.
    Color([f64; 4]),
    /// Un texto con números adentro: `entre` tiene siempre uno más que `numeros`.
    Numeros {
        entre: Vec<String>,
        numeros: Vec<f64>,
    },
}

pub(super) fn es_de_mover(propiedad: &str) -> bool {
    matches!(propiedad, "transform" | "gradientTransform" | "patternTransform")
}

fn es_color(propiedad: &str) -> bool {
    matches!(
        propiedad,
        "fill" | "stroke" | "stop-color" | "color" | "flood-color" | "lighting-color"
    )
}

impl Valor {
    pub fn leer(propiedad: &str, texto: &str) -> Option<Self> {
        let texto = texto.trim();
        if es_de_mover(propiedad) {
            return transformar(texto).map(Self::Mover);
        }
        if es_color(propiedad)
            && let Ok(c) = svgtypes::Color::from_str(texto)
        {
            let [r, g, b, a] = [c.red, c.green, c.blue, c.alpha].map(f64::from);
            return Some(Self::Color([r, g, b, a / 255.0]));
        }
        // Lo que se nombra (`url(#a1)`, `#abc`) no tiene números que mezclar.
        if texto.contains(['#', '"', '\'']) {
            return Some(Self::Numeros { entre: vec![texto.into()], numeros: Vec::new() });
        }
        let (mut entre, mut numeros) = (vec![String::new()], Vec::new());
        let mut i = 0;
        while i < texto.len() {
            let n = largo_del_numero(&texto.as_bytes()[i..]);
            if n > 0 {
                numeros.push(texto[i..i + n].parse().ok().filter(|n: &f64| n.is_finite())?);
                entre.push(String::new());
                i += n;
                continue;
            }
            let c = texto[i..].chars().next()?;
            i += c.len_utf8();
            let ultimo = entre.last_mut()?;
            match c {
                // «10,20», «10 20» y «10-20» son lo mismo.
                c if c.is_whitespace() || c == ',' => {}
                c => ultimo.push(c),
            }
        }
        Some(Self::Numeros { entre, numeros })
    }

    /// Entre este valor (0) y el otro (1). Una curva puede pasarse para los dos lados.
    pub fn hacia(&self, otro: &Self, p: f64) -> Self {
        let cerca = || if p < 0.5 { self.clone() } else { otro.clone() };
        let entre = |a: f64, b: f64| a + (b - a) * p;
        match (self, otro) {
            (Self::Mover(a), Self::Mover(b)) => Self::Mover(mezclar_funciones(a, b, p)),
            (Self::Color(a), Self::Color(b)) => {
                let opacidad = entre(a[3], b[3]).clamp(0.0, 1.0);
                let mut c = [0.0, 0.0, 0.0, opacidad];
                if opacidad > 0.0 {
                    for i in 0..3 {
                        c[i] = (entre(a[i] * a[3], b[i] * b[3]) / opacidad).clamp(0.0, 255.0);
                    }
                }
                Self::Color(c)
            }
            (Self::Numeros { entre: ea, numeros: a }, Self::Numeros { entre: eb, numeros: b }) => {
                if a.is_empty() && b.is_empty() {
                    // Mientras cambia, se ve.
                    let visible = |e: &[String]| e.first().is_some_and(|t| t == "visible");
                    return match (visible(ea), visible(eb)) {
                        (true, false) if p < 1.0 => self.clone(),
                        (false, true) if p > 0.0 => otro.clone(),
                        _ => cerca(),
                    };
                }
                let (sin_a, sin_b) = (sin_unidad(ea, a), sin_unidad(eb, b));
                let como = match a.len() == b.len() {
                    // El 0 no lleva unidad.
                    true if ea == eb || sin_b => ea,
                    true if sin_a => eb,
                    _ => return repetidos(ea, a, eb, b, p).unwrap_or_else(cerca),
                };
                let numeros = a.iter().zip(b).map(|(&a, &b)| entre(a, b)).collect();
                Self::Numeros { entre: como.clone(), numeros }
            }
            _ => cerca(),
        }
    }

    /// Suma lo que agrega una animación a lo que ya había.
    pub fn mas(&self, otro: &Self) -> Self {
        match (self, otro) {
            (Self::Mover(a), Self::Mover(b)) => Self::Mover([&a[..], b].concat()),
            (Self::Numeros { entre, numeros: a }, Self::Numeros { numeros: b, .. })
                if a.len() == b.len() =>
            {
                let numeros = a.iter().zip(b).map(|(a, b)| a + b).collect();
                Self::Numeros { entre: entre.clone(), numeros }
            }
            _ => otro.clone(),
        }
    }

    /// El que, sumado, no cambia nada.
    pub fn nulo(&self) -> Option<Self> {
        match self {
            Self::Mover(f) => {
                Some(Self::Mover(f.iter().map(|f| Funcion::neutra(f.tipo)).collect()))
            }
            Self::Color(_) => None,
            Self::Numeros { entre, numeros } => {
                Some(Self::Numeros { entre: entre.clone(), numeros: vec![0.0; numeros.len()] })
            }
        }
    }

    /// Como se escribe en el dibujo.
    pub fn escribir(&self, a: &mut String) {
        match self {
            Self::Mover(f) => escribir_matriz(matriz(f, (0.0, 0.0)), a),
            Self::Color([r, g, b, o]) => {
                _ = write!(a, "rgba({r:.0},{g:.0},{b:.0},{o:.4})");
            }
            Self::Numeros { entre, numeros } => {
                let mut numeros = numeros.iter();
                for t in entre {
                    for c in t.chars() {
                        match c {
                            '&' => a.push_str("&amp;"),
                            '<' => a.push_str("&lt;"),
                            '"' => a.push_str("&quot;"),
                            c => a.push(c),
                        }
                    }
                    if let Some(n) = numeros.next() {
                        if !t.is_empty() || !a.ends_with(' ') {
                            a.push(' ');
                        }
                        escribir_numero(*n, a);
                    }
                }
            }
        }
    }
}

pub(super) fn escribir_matriz(m: Matriz, a: &mut String) {
    a.push_str("matrix(");
    for n in m {
        escribir_numero(n, a);
        a.push(' ');
    }
    a.push(')');
}

/// Sin exponentes ni infinitos, que podrían leerse mal.
fn escribir_numero(n: f64, a: &mut String) {
    let n = if n.is_finite() { n.clamp(-1e9, 1e9) } else { 0.0 };
    _ = write!(a, "{n:.5}");
}

fn sin_unidad(entre: &[String], numeros: &[f64]) -> bool {
    entre.iter().all(String::is_empty) && numeros.iter().all(|&n| n == 0.0)
}

/// Dos listas de distinto largo, como los guiones de una línea: se repiten hasta coincidir.
fn repetidos(ea: &[String], a: &[f64], eb: &[String], b: &[f64], p: f64) -> Option<Valor> {
    let simple = |e: &[String]| e.iter().all(|t| t.is_empty() || t == "px");
    let largo = a.len() * b.len();
    if a.is_empty() || b.is_empty() || largo > 1024 || !simple(ea) || !simple(eb) {
        return None;
    }
    let numeros = (0..largo).map(|i| (a[i % a.len()], b[i % b.len()]));
    let numeros = numeros.map(|(a, b)| a + (b - a) * p).collect();
    Some(Valor::Numeros { entre: vec![String::new(); largo + 1], numeros })
}

fn mezclar_funciones(a: &[Funcion], b: &[Funcion], p: f64) -> Vec<Funcion> {
    let mut m = Vec::new();
    for i in 0..a.len().max(b.len()) {
        // A la lista más corta se le suman funciones que no hacen nada.
        let tipo = a.get(i).or(b.get(i)).map_or(Tipo::Matriz, |f| f.tipo);
        let x = a.get(i).copied().unwrap_or(Funcion::neutra(tipo));
        let y = b.get(i).copied().unwrap_or(Funcion::neutra(tipo));
        if x.tipo != y.tipo || tipo == Tipo::Matriz {
            // Los porcentajes no se pueden juntar en una matriz: son raros y acá quedan en cero.
            let resto = |f: &[Funcion]| matriz(f.get(i..).unwrap_or(&[]), (0.0, 0.0));
            let v = mezclar_matrices(resto(a), resto(b), p);
            m.push(Funcion { tipo: Tipo::Matriz, v });
            break;
        }
        let v = std::array::from_fn(|i| x.v[i] + (y.v[i] - x.v[i]) * p);
        m.push(Funcion { tipo, v });
    }
    m
}

/// Se separan en trasladar, girar, inclinar y escalar, y se mezcla cada cosa.
fn mezclar_matrices(a: Matriz, b: Matriz, p: f64) -> Matriz {
    let partes = |m: Matriz| {
        let ancho = m[0].hypot(m[1]);
        let det = m[0] * m[3] - m[1] * m[2];
        (ancho > 1e-9).then(|| {
            let inclinada = (m[0] * m[2] + m[1] * m[3]) / (ancho * ancho);
            (m[1].atan2(m[0]).to_degrees(), ancho, inclinada * ancho, det / ancho)
        })
    };
    let entre = |a: f64, b: f64| a + (b - a) * p;
    let (x, y) = (entre(a[4], b[4]), entre(a[5], b[5]));
    let (Some(u), Some(mut v)) = (partes(a), partes(b)) else {
        let m = if p < 0.5 { a } else { b };
        return [m[0], m[1], m[2], m[3], x, y];
    };
    // Por el camino corto.
    v.0 = u.0 + (v.0 - u.0 + 540.0).rem_euclid(360.0) - 180.0;
    let (s, c) = entre(u.0, v.0).to_radians().sin_cos();
    let resto = [entre(u.1, v.1), 0.0, entre(u.2, v.2), entre(u.3, v.3), 0.0, 0.0];
    por([c, s, -s, c, x, y], resto)
}

/// A qué ritmo se pasa de un valor al siguiente.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Curva {
    Pareja,
    Bezier(f64, f64, f64, f64),
    /// Cuántos escalones, y si hay uno al empezar y otro al terminar.
    Escalones(u32, bool, bool),
}

impl Curva {
    pub const SUAVE: Self = Self::Bezier(0.25, 0.1, 0.25, 1.0);

    pub fn leer(t: &str) -> Option<Self> {
        let t = t.trim().to_ascii_lowercase();
        Some(match t.as_str() {
            "linear" => Self::Pareja,
            "ease" => Self::SUAVE,
            "ease-in" => Self::Bezier(0.42, 0.0, 1.0, 1.0),
            "ease-out" => Self::Bezier(0.0, 0.0, 0.58, 1.0),
            "ease-in-out" => Self::Bezier(0.42, 0.0, 0.58, 1.0),
            "step-start" => Self::Escalones(1, true, false),
            "step-end" => Self::Escalones(1, false, true),
            _ => {
                let (nombre, adentro) = t.strip_suffix(')')?.split_once('(')?;
                let v: Vec<&str> = adentro.split(',').map(str::trim).collect();
                match nombre {
                    "cubic-bezier" => {
                        let n: Vec<f64> =
                            v.iter().map(|t| t.parse().ok()).collect::<Option<_>>()?;
                        let &[x1, y1, x2, y2] = &n[..] else { return None };
                        Self::bezier(x1, y1, x2, y2)?
                    }
                    "steps" => {
                        let n = v[0].parse().ok().filter(|n| (1..100_000).contains(n))?;
                        let (al_empezar, al_terminar) = match v.get(1).copied().unwrap_or("end") {
                            "end" | "jump-end" => (false, true),
                            "start" | "jump-start" => (true, false),
                            "jump-both" => (true, true),
                            "jump-none" if n > 1 => (false, false),
                            _ => return None,
                        };
                        Self::Escalones(n, al_empezar, al_terminar)
                    }
                    // Las curvas dibujadas con puntos se ven parejas.
                    "linear" => Self::Pareja,
                    _ => return None,
                }
            }
        })
    }

    pub fn bezier(x1: f64, y1: f64, x2: f64, y2: f64) -> Option<Self> {
        let bien = [x1, x2].iter().all(|x| (0.0..=1.0).contains(x))
            && [y1, y2].iter().all(|y| y.is_finite());
        bien.then_some(Self::Bezier(x1, y1, x2, y2))
    }

    pub fn en(&self, p: f64) -> f64 {
        match *self {
            Self::Pareja => p,
            Self::Escalones(n, al_empezar, al_terminar) => {
                let saltos = (n + al_empezar as u32 + al_terminar as u32 - 1).max(1);
                let dado = (p * n as f64).floor() + al_empezar as u32 as f64;
                (dado / saltos as f64).clamp(0.0, 1.0)
            }
            Self::Bezier(x1, y1, x2, y2) => {
                if p <= 0.0 || p >= 1.0 {
                    return p.clamp(0.0, 1.0);
                }
                let punto = |a: f64, b: f64, t: f64| {
                    let u = 1.0 - t;
                    3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
                };
                // `x` siempre crece: alcanza con ir partiendo por la mitad.
                let (mut desde, mut hasta) = (0.0, 1.0);
                for _ in 0..40 {
                    let medio = (desde + hasta) / 2.0;
                    if punto(x1, x2, medio) < p { desde = medio } else { hasta = medio }
                }
                punto(y1, y2, desde)
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn escrito(v: &Valor) -> String {
        let mut s = String::new();
        v.escribir(&mut s);
        s
    }

    fn medio(propiedad: &str, a: &str, b: &str) -> Valor {
        Valor::leer(propiedad, a).unwrap().hacia(&Valor::leer(propiedad, b).unwrap(), 0.5)
    }

    fn matriz_de(v: &Valor, caja: (f64, f64)) -> [i64; 6] {
        let Valor::Mover(f) = v else { panic!("{v:?}") };
        matriz(f, caja).map(|n| (n * 1000.0).round() as i64)
    }

    #[test]
    fn mezcla_los_movimientos_funcion_por_funcion() {
        let m = |a, b| matriz_de(&medio("transform", a, b), (200.0, 100.0));
        assert_eq!(m("none", "translate(10px, 4px)"), [1000, 0, 0, 1000, 5000, 2000]);
        assert_eq!(m("translateX(50%)", "translate(0,20%)"), [1000, 0, 0, 1000, 50000, 10000]);
        // Una vuelta entera, y no ninguna.
        assert_eq!(m("rotate(0)", "rotate(1turn)"), [-1000, 0, 0, -1000, 0, 0]);
        assert_eq!(m("translate(8px)", "translate(8px) scale(3)"), [2000, 0, 0, 2000, 8000, 0]);
        assert_eq!(m("rotate(0 5 5)", "rotate(360 5 5)"), [-1000, 0, 0, -1000, 10000, 10000]);
        // Listas distintas: por la matriz.
        assert_eq!(m("scale(3)", "translate(10px)"), [2000, 0, 0, 2000, 5000, 0]);
        assert_eq!(m("matrix(1 0 0 1 0 0)", "matrix(0 1 -1 0 0 0)"), [707, 707, -707, 707, 0, 0]);
        assert_eq!(m("rotateY(0)", "rotate3d(0,1,0,120deg)"), [500, 0, 0, 1000, 0, 0]);
        for malo in ["translate(", "nada(3)", "matrix3d(1,2)", "scale()", "rotate(3px)", "9"] {
            assert!(Valor::leer("transform", malo).is_none(), "{malo}");
        }
    }

    #[test]
    fn mezcla_colores_medidas_y_dibujos() {
        assert_eq!(escrito(&medio("fill", "#f00", "blue")), "rgba(128,0,128,1.0000)");
        // Lo transparente no aporta su color.
        assert_eq!(escrito(&medio("fill", "transparent", "#f00")), "rgba(255,0,0,0.5000)");
        assert_eq!(escrito(&medio("fill", "url(#a1)", "url(#a3)")), "url(#a3)");
        assert_eq!(escrito(&medio("r", "0", "10px")).trim(), "5.00000px");
        assert_eq!(
            escrito(&medio("d", "M0,0L10-20", "M10 0 L 20 20")).trim(),
            "M 5.00000 0.00000L 15.00000 0.00000"
        );
        assert_eq!(escrito(&medio("stroke-dasharray", "10", "20 30")).trim(), "15.00000 20.00000");
        assert_eq!(escrito(&medio("visibility", "hidden", "visible")), "visible");
        assert_eq!(escrito(&medio("width", "1e2", "3em")).trim(), "3.00000em");
        assert_eq!(escrito(&Valor::leer("filter", "a<\"&").unwrap()), "a&lt;&quot;&amp;");
    }

    #[test]
    fn las_curvas_dan_lo_mismo_que_un_navegador() {
        let en = |t: &str, p: f64| (Curva::leer(t).unwrap().en(p) * 1000.0).round();
        assert_eq!(
            (en("ease", 0.5), en("ease-in", 0.5), en("ease-out", 0.25)),
            (802.0, 315.0, 378.0)
        );
        assert_eq!((en("linear", 0.3), en("cubic-bezier(.5, 2, .5, -1)", 0.5)), (300.0, 500.0));
        let pasos = |t: &str| [0.0, 0.3, 0.6, 1.0].map(|p| en(t, p));
        assert_eq!(pasos("steps(2)"), [0.0, 0.0, 500.0, 1000.0]);
        assert_eq!(pasos("steps(2, start)"), [500.0, 500.0, 1000.0, 1000.0]);
        assert_eq!(pasos("steps(2, jump-none)"), [0.0, 0.0, 1000.0, 1000.0]);
        for malo in
            ["steps(0)", "cubic-bezier(2,0,0,0)", "cubic-bezier(1)", "x", "steps(1,jump-none)"]
        {
            assert!(Curva::leer(malo).is_none(), "{malo}");
        }
    }
}
