//! Las animaciones que se escriben como piezas del dibujo: `<animate>`, `<animateTransform>` y `<set>`.

use super::valores::{Curva, Valor, es_de_mover};
use resvg::usvg::roxmltree::{Document, Node};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

/// Hasta cuándo se siguen las que empiezan cuando termina otra, y cuántas veces.
const HASTA: f64 = 3600.0;
const MAX_COMIENZOS: usize = 20_000;

pub(super) struct Cambio<'a, 'i> {
    pub pieza: Node<'a, 'i>,
    pub propiedad: String,
    /// Cuándo (de 0 a 1), con qué ritmo sigue, y el valor. Sin valor, el que tiene la pieza.
    pub momentos: Vec<(f64, Curva, Option<Valor>)>,
    pub suma: bool,
    pub tiempo: Tiempo,
}

pub(super) struct Tiempo {
    pub comienzos: Vec<f64>,
    /// Una vuelta, y todas.
    pub dura: f64,
    pub total: f64,
    pub queda: bool,
    pub sin_fin: bool,
}

impl Tiempo {
    /// Por dónde va la vuelta, de 0 a 1.
    pub fn progreso(&self, t: f64) -> Option<f64> {
        let i = self.comienzos.partition_point(|c| *c <= t).checked_sub(1)?;
        let va = t - self.comienzos[i];
        if self.dura.is_infinite() {
            return (va < self.total || self.queda).then_some(0.0);
        }
        if va < self.total {
            return Some((va / self.dura).fract());
        }
        let vueltas = self.total / self.dura;
        let ultima = if vueltas.fract() == 0.0 { 1.0 } else { vueltas.fract() };
        self.queda.then_some(ultima)
    }

    pub fn fin(&self) -> f64 {
        match self.comienzos.last() {
            _ if self.sin_fin => f64::INFINITY,
            // Un valor fijo ya no cambia aunque dure para siempre.
            Some(c) if self.dura.is_infinite() && self.total.is_infinite() => *c,
            Some(c) => c + self.total,
            None => 0.0,
        }
    }
}

/// «1.5s», «300ms», «2min», «1h», «01:02.5» o «3».
fn reloj(t: &str) -> Option<f64> {
    let t = t.trim();
    let (signo, t) = match t.strip_prefix('-') {
        Some(t) => (-1.0, t.trim_start()),
        None => (1.0, t.strip_prefix('+').unwrap_or(t).trim_start()),
    };
    if t.contains(':') {
        return t.split(':').try_fold(0.0, |s, p| Some(s * 60.0 + positivo(p)?)).map(|s| s * signo);
    }
    let unidades = [("ms", 0.001), ("min", 60.0), ("s", 1.0), ("h", 3600.0)];
    let con = unidades.iter().find_map(|(u, k)| t.strip_suffix(u).map(|n| (n, *k)));
    let (n, k) = con.unwrap_or((t, 1.0));
    Some(positivo(n)? * k * signo)
}

fn positivo(t: &str) -> Option<f64> {
    t.trim().parse().ok().filter(|n: &f64| n.is_finite() && *n >= 0.0)
}

/// Cuándo empieza: en un momento, o según otra animación.
enum Comienzo<'a> {
    En(f64),
    Con { otra: &'a str, al_terminar: bool, espera: f64 },
}

fn comienzos<'a>(n: &Node<'a, '_>) -> Vec<Comienzo<'a>> {
    let Some(texto) = n.attribute("begin") else { return vec![Comienzo::En(0.0)] };
    let leer = |t: &'a str| {
        let t = t.trim();
        if let Some(s) = reloj(t) {
            return Some(Comienzo::En(s));
        }
        let (i, cual) = [".begin", ".end"].iter().find_map(|c| Some((t.rfind(c)?, *c)))?;
        let espera = t[i + cual.len()..].trim();
        let espera = if espera.is_empty() { 0.0 } else { reloj(espera)? };
        Some(Comienzo::Con { otra: &t[..i], al_terminar: cual == ".end", espera })
    };
    // Lo que espera un clic no empieza nunca.
    texto.split(';').filter_map(leer).collect()
}

struct Evento(f64, usize);

impl Ord for Evento {
    fn cmp(&self, otro: &Self) -> Ordering {
        otro.0.total_cmp(&self.0).then(otro.1.cmp(&self.1))
    }
}
impl PartialOrd for Evento {
    fn partial_cmp(&self, otro: &Self) -> Option<Ordering> {
        Some(self.cmp(otro))
    }
}
impl PartialEq for Evento {
    fn eq(&self, otro: &Self) -> bool {
        self.cmp(otro).is_eq()
    }
}
impl Eq for Evento {}

pub(super) fn cambios<'a, 'i>(xml: &'a Document<'i>) -> Vec<Cambio<'a, 'i>> {
    let mut por_id = HashMap::new();
    for n in xml.descendants() {
        if let Some(id) = n.attribute("id") {
            por_id.entry(id).or_insert(n);
        }
    }
    let mut todos = Vec::new();
    let mut nodos = Vec::new();
    for n in xml.descendants() {
        let tipo = n.tag_name().name();
        if matches!(tipo, "animate" | "animateTransform" | "animateColor" | "set")
            && let Some(c) = leer(n, &por_id)
        {
            todos.push(c);
            nodos.push(n);
        }
    }

    // Unas empiezan cuando terminan otras, a veces en ronda.
    let numero: HashMap<_, _> = nodos.iter().enumerate().map(|(i, n)| (n.id(), i)).collect();
    let mut siguen: Vec<Vec<(usize, bool, f64)>> = vec![Vec::new(); todos.len()];
    let mut pendientes = BinaryHeap::new();
    for (i, n) in nodos.iter().enumerate() {
        for c in comienzos(n) {
            match c {
                Comienzo::En(s) => pendientes.push(Evento(s, i)),
                Comienzo::Con { otra, al_terminar, espera } => {
                    if let Some(j) = por_id.get(otra).and_then(|o| numero.get(&o.id())) {
                        siguen[*j].push((i, al_terminar, espera));
                    }
                }
            }
        }
    }
    let mut cuantos = 0;
    while let Some(Evento(cuando, i)) = pendientes.pop() {
        let t: &mut Tiempo = &mut todos[i].tiempo;
        if t.comienzos.last().is_some_and(|c| cuando - c < 1e-6) {
            continue;
        }
        cuantos += 1;
        if cuando > HASTA || cuantos > MAX_COMIENZOS {
            t.sin_fin = true;
            break;
        }
        t.comienzos.push(cuando);
        for &(j, al_terminar, espera) in &siguen[i] {
            let a = cuando + espera + if al_terminar { t.total } else { 0.0 };
            // Hacia atrás no se puede: ya pasó.
            if a.is_finite() && a >= cuando {
                pendientes.push(Evento(a, j));
            }
        }
    }
    todos.retain(|c| !c.tiempo.comienzos.is_empty());
    todos
}

fn leer<'a, 'i>(n: Node<'a, 'i>, por_id: &HashMap<&str, Node<'a, 'i>>) -> Option<Cambio<'a, 'i>> {
    let href = n.attributes().find(|a| a.name() == "href");
    let pieza = match href {
        Some(a) => *por_id.get(a.value().trim().strip_prefix('#')?)?,
        None => n.parent_element()?,
    };
    let mueve = n.tag_name().name() == "animateTransform";
    let fijo = n.tag_name().name() == "set";
    let propiedad = match n.attribute("attributeName") {
        Some(p) => p.trim(),
        None if mueve => "transform",
        None => return None,
    };
    let letras = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
    if es_de_mover(propiedad) != mueve
        || !propiedad.starts_with(|c: char| c.is_ascii_alphabetic())
        || !propiedad.bytes().all(letras)
    {
        return None;
    }
    let tipo = n.attribute("type").unwrap_or("translate").trim();
    let valor = |t: &str| {
        if mueve {
            return Valor::leer(propiedad, &format!("{tipo}({})", t.trim()));
        }
        Valor::leer(propiedad, t)
    };

    let mut suma = n.attribute("additive") == Some("sum");
    let lista = |t: &'a str| {
        t.trim().trim_end_matches(';').split(';').map(|v| valor(v).map(Some)).collect::<Option<_>>()
    };
    let desde = n.attribute("from").map(valor);
    let valores: Vec<Option<Valor>> = if fijo {
        vec![Some(valor(n.attribute("to")?)?)]
    } else if let Some(v) = n.attribute("values") {
        lista(v)?
    } else if let Some(hasta) = n.attribute("to") {
        let desde = match desde {
            Some(d) => Some(d?),
            None => None,
        };
        vec![desde, Some(valor(hasta)?)]
    } else {
        let cuanto = valor(n.attribute("by")?)?;
        match desde {
            Some(d) => {
                let d = d?;
                let hasta = d.mas(&cuanto);
                vec![Some(d), Some(hasta)]
            }
            None => {
                suma = true;
                vec![Some(cuanto.nulo()?), Some(cuanto)]
            }
        }
    };

    let cuantos = valores.len();
    let modo = n.attribute("calcMode").unwrap_or("linear");
    let saltos = modo == "discrete" || fijo;
    let numeros = |t: &str| t.split(';').map(positivo).collect::<Option<Vec<f64>>>();
    let tiempos = n.attribute("keyTimes").and_then(|t| numeros(t.trim().trim_end_matches(';')));
    let tiempos = tiempos.filter(|t| t.len() == cuantos && t.is_sorted() && t[0] == 0.0);
    let curvas: Option<Vec<Curva>> = n
        .attribute("keySplines")
        .filter(|_| modo == "spline")
        .and_then(|t| t.trim().trim_end_matches(';').split(';').map(curva).collect());
    let momentos = valores.into_iter().enumerate().map(|(i, v)| {
        let parejo = i as f64 / if saltos { cuantos } else { (cuantos - 1).max(1) } as f64;
        let curva = match &curvas {
            _ if saltos => Curva::Escalones(1, false, true),
            Some(c) => c.get(i).copied().unwrap_or(Curva::Pareja),
            None => Curva::Pareja,
        };
        (tiempos.as_ref().map_or(parejo, |t| t[i]), curva, v)
    });

    let dura = n.attribute("dur").and_then(reloj).filter(|d| *d > 0.0).unwrap_or(f64::INFINITY);
    let sin_fin = |a: &str| n.attribute(a).map(str::trim) == Some("indefinite");
    let veces = n.attribute("repeatCount").and_then(positivo).filter(|v| *v > 0.0);
    let hasta = n.attribute("repeatDur").and_then(reloj).filter(|d| *d > 0.0);
    let total = match (veces, hasta) {
        _ if dura.is_infinite() => dura,
        (Some(v), Some(h)) => (dura * v).min(h),
        (Some(v), None) => dura * v,
        (None, Some(h)) => h,
        (None, None) if sin_fin("repeatCount") || sin_fin("repeatDur") => f64::INFINITY,
        (None, None) => dura,
    };
    Some(Cambio {
        pieza,
        propiedad: propiedad.into(),
        momentos: momentos.collect(),
        suma,
        tiempo: Tiempo {
            comienzos: Vec::new(),
            dura,
            total,
            queda: n.attribute("fill") == Some("freeze"),
            sin_fin: false,
        },
    })
}

fn curva(t: &str) -> Option<Curva> {
    let n: Vec<f64> = t
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .map(|t| t.parse().ok())
        .collect::<Option<_>>()?;
    let &[x1, y1, x2, y2] = &n[..] else { return None };
    Curva::bezier(x1, y1, x2, y2)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_los_relojes() {
        let casos =
            [("1.5s", 1.5), ("300ms", 0.3), ("2min", 120.0), ("01:02.5", 62.5), ("-3", -3.0)];
        for (t, s) in casos {
            assert_eq!(reloj(t), Some(s), "{t}");
        }
        assert!(reloj("indefinite").is_none() && reloj("a.end").is_none() && reloj("").is_none());
    }

    #[test]
    fn una_empieza_cuando_termina_otra() {
        let xml = "<svg><circle r='1'><animate id='a' attributeName='r' begin='0;b.end+.5s' dur='1s' to='5'/>\
            <animate id='b' attributeName='cx' begin='a.end' dur='.5s' values='0;9' fill='freeze'/>\
            <animate attributeName='cy' begin='click' dur='1s' to='5'/>\
            <set attributeName='fill' to='red' begin='a.begin+1s'/></circle></svg>";
        let doc = Document::parse(xml).unwrap();
        let c = cambios(&doc);
        assert_eq!(c.len(), 3);
        assert_eq!(c[0].tiempo.comienzos[..3], [0.0, 2.0, 4.0]);
        assert_eq!(c[1].tiempo.comienzos[..2], [1.0, 3.0]);
        let (a, b) = (&c[0].tiempo, &c[1].tiempo);
        assert_eq!((a.progreso(2.25), a.progreso(1.2)), (Some(0.25), None));
        assert_eq!((b.progreso(0.5), b.progreso(1.75)), (None, Some(1.0)));
        assert!(c.iter().any(|c| c.tiempo.fin().is_infinite()));
    }

    #[test]
    fn una_ronda_sin_tiempo_no_se_cuelga() {
        let xml = "<svg><g><animate id='a' attributeName='x' begin='0;b.begin' dur='1s' to='1'/>\
            <animate id='b' attributeName='x' begin='a.begin' dur='1s' to='1'/>\
            <animate id='c' attributeName='x' begin='0;c.begin+1ms' dur='1s' to='1'/></g></svg>";
        let doc = Document::parse(xml).unwrap();
        let c = cambios(&doc);
        assert_eq!(c.len(), 3);
        assert!(c.iter().map(|c| c.tiempo.comienzos.len()).sum::<usize>() <= MAX_COMIENZOS);
    }
}
