//! Las animaciones de una hoja de estilos: `@keyframes` y las propiedades `animation`.

use super::valores::{Curva, Medida};
use resvg::usvg::roxmltree::{Document, Node};
use simplecss::{AttributeOperator, DeclarationTokenizer, PseudoClass, StyleSheet};
use std::collections::HashMap;

/// Un momento de la animación: cuándo (de 0 a 1), con qué ritmo sigue y qué valores tiene.
pub(super) struct Momento {
    pub cuando: f64,
    pub curva: Option<Curva>,
    pub valores: Vec<(String, String)>,
}

#[derive(Default)]
pub(super) struct Hoja {
    /// Las reglas comunes, sin `@media` ni `@keyframes`.
    pub reglas: String,
    pub animaciones: HashMap<String, Vec<Momento>>,
}

impl Hoja {
    pub fn leer(xml: &Document) -> Self {
        let mut texto = String::new();
        for n in xml.descendants().filter(|n| n.tag_name().name() == "style") {
            texto.extend(n.children().filter(|t| t.is_text()).filter_map(|t| t.text()));
            texto.push('\n');
        }
        let mut hoja = Self::default();
        hoja.sumar(&sin_comentarios(&texto), 0);
        hoja
    }

    fn sumar(&mut self, texto: &str, nivel: u8) {
        for (antes, adentro) in bloques(texto) {
            let Some(arroba) = antes.strip_prefix('@') else {
                self.reglas.extend([antes, "{", adentro, "}\n"]);
                continue;
            };
            let (tipo, resto) =
                arroba.split_once(|c: char| c.is_whitespace() || c == '(').unwrap_or((arroba, ""));
            match tipo {
                "keyframes" | "-webkit-keyframes" => {
                    let nombre = resto.trim().trim_matches(['"', '\'']);
                    // La última gana, pero la que lleva prefijo solo si no hay otra.
                    if tipo == "keyframes" || !self.animaciones.contains_key(nombre) {
                        self.animaciones.insert(nombre.into(), momentos(adentro));
                    }
                }
                "media" if nivel < 8 && se_cumple(&arroba[5..]) => self.sumar(adentro, nivel + 1),
                _ => {}
            }
        }
    }
}

/// Zas se comporta como una pantalla cualquiera, a la que nadie le pidió nada en especial.
fn se_cumple(pregunta: &str) -> bool {
    pregunta.split(',').any(|p| {
        let p = p.trim().to_ascii_lowercase();
        matches!(p.as_str(), "all" | "screen" | "only screen")
            || (p.contains("prefers-reduced-motion") && p.contains("no-preference"))
    })
}

fn sin_comentarios(texto: &str) -> String {
    let mut limpio = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some((antes, r)) = resto.split_once("/*") {
        limpio += antes;
        limpio.push(' ');
        resto = r.split_once("*/").map_or("", |r| r.1);
    }
    limpio + resto
}

/// Lo que hay antes de cada `{`, y lo que hay hasta la `}` que le corresponde.
fn bloques(texto: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut resto = texto;
    std::iter::from_fn(move || {
        let abre = resto.find('{')?;
        // Un `@import` o un `@charset` termina en punto y coma.
        let antes = resto[..abre].rsplit(';').next().unwrap_or("").trim();
        let (mut nivel, mut comilla) = (1, None);
        let adentro = &resto[abre + 1..];
        let cierra = adentro.bytes().position(|c| {
            match (comilla, c) {
                (Some(q), c) => comilla = (c != q).then_some(q),
                (None, b'"' | b'\'') => comilla = Some(c),
                (None, b'{') => nivel += 1,
                (None, b'}') => nivel -= 1,
                _ => {}
            }
            nivel == 0
        });
        let cierra = cierra.unwrap_or(adentro.len());
        resto = adentro.get(cierra + 1..).unwrap_or("");
        Some((antes, &adentro[..cierra]))
    })
}

fn momentos(texto: &str) -> Vec<Momento> {
    let mut todos = Vec::new();
    for (cuando, adentro) in bloques(texto) {
        let (mut curva, mut valores) = (None, Vec::new());
        for d in DeclarationTokenizer::from(adentro).filter(|d| !d.important) {
            if d.name == "animation-timing-function"
                || d.name == "-webkit-animation-timing-function"
            {
                curva = Curva::leer(d.value);
            } else {
                let nombre = d.name.strip_prefix("-webkit-").unwrap_or(d.name);
                valores.push((nombre.to_string(), d.value.to_string()));
            }
        }
        for c in cuando.split(',') {
            let cuando = match c.trim() {
                "from" => 0.0,
                "to" => 1.0,
                c => match c.strip_suffix('%').and_then(|n| n.trim().parse::<f64>().ok()) {
                    Some(n) if (0.0..=100.0).contains(&n) => n / 100.0,
                    _ => continue,
                },
            };
            todos.push(Momento { cuando, curva, valores: valores.clone() });
        }
    }
    todos.sort_by(|a, b| a.cuando.total_cmp(&b.cuando));
    todos
}

/// Cómo se reproduce una animación en una pieza.
#[derive(Clone, Debug)]
pub(super) struct Uso {
    pub nombre: String,
    pub dura: f64,
    pub espera: f64,
    pub curva: Curva,
    pub veces: f64,
    /// `reverse`, y `alternate`.
    pub al_reves: bool,
    pub alterna: bool,
    /// Se ve como el comienzo antes de empezar, y como el final después de terminar.
    pub antes: bool,
    pub despues: bool,
    pub en_pausa: bool,
}

impl Default for Uso {
    fn default() -> Self {
        Self {
            nombre: String::new(),
            dura: 0.0,
            espera: 0.0,
            curva: Curva::SUAVE,
            veces: 1.0,
            al_reves: false,
            alterna: false,
            antes: false,
            despues: false,
            en_pausa: false,
        }
    }
}

impl Uso {
    /// `false` si no se entiende.
    fn poner(&mut self, propiedad: &str, v: &str) -> bool {
        let segundos = || Medida::leer(v).and_then(|m| m.segundos());
        match propiedad {
            "name" => self.nombre = v.trim_matches(['"', '\'']).into(),
            "duration" => match segundos().filter(|s| *s >= 0.0) {
                Some(s) => self.dura = s,
                None => return false,
            },
            "delay" => match segundos() {
                Some(s) => self.espera = s,
                None => return false,
            },
            "timing-function" => match Curva::leer(v) {
                Some(c) => self.curva = c,
                None => return false,
            },
            "iteration-count" => match v {
                "infinite" => self.veces = f64::INFINITY,
                v => match v.parse::<f64>().ok().filter(|n| *n >= 0.0) {
                    Some(n) => self.veces = n,
                    None => return false,
                },
            },
            "direction" => {
                (self.al_reves, self.alterna) = match v {
                    "normal" => (false, false),
                    "reverse" => (true, false),
                    "alternate" => (false, true),
                    "alternate-reverse" => (true, true),
                    _ => return false,
                }
            }
            "fill-mode" => {
                (self.antes, self.despues) = match v {
                    "none" => (false, false),
                    "forwards" => (false, true),
                    "backwards" => (true, false),
                    "both" => (true, true),
                    _ => return false,
                }
            }
            "play-state" => match v {
                "running" => self.en_pausa = false,
                "paused" => self.en_pausa = true,
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    /// `animation: vuelo 1s .1s ease both`, en cualquier orden.
    fn abreviado(texto: &str) -> Self {
        let mut uso = Self::default();
        let mut puestas: Vec<&str> = Vec::new();
        for t in separar(texto, char::is_whitespace) {
            let cual = [
                "duration",
                "delay",
                "timing-function",
                "iteration-count",
                "direction",
                "fill-mode",
                "play-state",
                "name",
            ]
            .into_iter()
            .find(|p| !puestas.contains(p) && (*p == "name" || uso.poner(p, t)));
            if let Some(p) = cual {
                if p == "name" && t != "none" {
                    uso.nombre = t.trim_matches(['"', '\'']).into();
                }
                puestas.push(p);
            }
        }
        uso
    }
}

/// Parte un texto, sin contar lo que está entre paréntesis.
fn separar(texto: &str, es: impl Fn(char) -> bool) -> Vec<&str> {
    let (mut partes, mut nivel, mut desde) = (Vec::new(), 0, 0);
    for (i, c) in texto.char_indices() {
        match c {
            '(' => nivel += 1,
            ')' => nivel -= 1,
            c if nivel == 0 && es(c) => {
                partes.push(&texto[desde..i]);
                desde = i + c.len_utf8();
            }
            _ => {}
        }
    }
    partes.push(&texto[desde..]);
    partes.into_iter().map(str::trim).filter(|t| !t.is_empty()).collect()
}

/// Las animaciones de una pieza, en orden. Nada si alguna depende de algo que no se entiende.
pub(super) fn usos(n: Node, reglas: &StyleSheet) -> Vec<Uso> {
    let mut usos: Vec<Uso> = Vec::new();
    // Las que se escriben por separado pueden venir antes que el nombre.
    let mut sueltas: Vec<(String, String)> = Vec::new();
    declaradas(n, reglas, |nombre, valor| {
        let nombre = nombre.strip_prefix("-webkit-").unwrap_or(nombre);
        if nombre == "animation" {
            usos = separar(valor, |c| c == ',').into_iter().map(Uso::abreviado).collect();
            sueltas.clear();
        } else if let Some(p) = nombre.strip_prefix("animation-") {
            sueltas.push((p.into(), valor.into()));
        }
    });
    for (p, valor) in &sueltas {
        if p == "name" {
            let nombres = separar(valor, |c| c == ',');
            usos.resize_with(nombres.len(), Uso::default);
        }
    }
    for (p, valor) in &sueltas {
        let valores = separar(valor, |c| c == ',');
        for (i, u) in usos.iter_mut().enumerate() {
            if !valores.is_empty() {
                u.poner(p, valores[i % valores.len()]);
            }
        }
    }
    usos.retain(|u| !u.nombre.is_empty() && u.nombre != "none");
    usos
}

/// Todo lo que dicen los estilos sobre una pieza, de lo que menos pesa a lo que más.
pub(super) fn declaradas(n: Node, reglas: &StyleSheet, mut ver: impl FnMut(&str, &str)) {
    for importantes in [false, true] {
        let reglas = reglas.rules.iter().filter(|r| r.selector.matches(&Pieza(n)));
        for d in reglas.flat_map(|r| &r.declarations).filter(|d| d.important == importantes) {
            ver(d.name, d.value);
        }
        let estilo = n.attribute("style").unwrap_or("");
        for d in DeclarationTokenizer::from(estilo).filter(|d| d.important == importantes) {
            ver(d.name, d.value);
        }
    }
}

/// El valor que tiene una pieza cuando no se mueve, heredado si corresponde.
pub(super) fn de_base(n: Node, reglas: &StyleSheet, propiedad: &str) -> Option<String> {
    let hereda = !matches!(
        propiedad,
        "transform" | "opacity" | "stop-color" | "stop-opacity" | "display" | "clip-path" | "mask"
    );
    let mut esta = Some(n);
    while let Some(n) = esta {
        let mut valor = n.attribute(propiedad).map(String::from);
        declaradas(n, reglas, |nombre, v| {
            if nombre == propiedad {
                valor = Some(v.into());
            }
        });
        if valor.as_deref().is_some_and(|v| v != "inherit") {
            return valor;
        }
        esta = n.parent_element().filter(|_| hereda || valor.is_some());
    }
    None
}

struct Pieza<'a, 'i>(Node<'a, 'i>);

impl simplecss::Element for Pieza<'_, '_> {
    fn parent_element(&self) -> Option<Self> {
        self.0.parent_element().map(Self)
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        self.0.prev_sibling_element().map(Self)
    }

    fn has_local_name(&self, nombre: &str) -> bool {
        self.0.tag_name().name() == nombre
    }

    fn attribute_matches(&self, nombre: &str, como: AttributeOperator) -> bool {
        self.0.attribute(nombre).is_some_and(|v| como.matches(v))
    }

    fn pseudo_class_matches(&self, clase: PseudoClass) -> bool {
        clase == PseudoClass::FirstChild && self.prev_sibling_element().is_none()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn separa_reglas_y_animaciones() {
        let xml = "<svg><style>/* a{} */ @charset 'x'; .a{fill:red} @media print{.b{fill:blue}}\
            @media (prefers-reduced-motion: reduce){.a{animation:none}}\
            @media (prefers-reduced-motion: no-preference){.c{x:1}}\
            @-webkit-keyframes v{to{opacity:.5}} @keyframes 'v'{ from , 50% {opacity:0;\
            animation-timing-function:steps(3,end)} 100%{opacity:1;transform:none} 140%{x:2} }\
            @keyframes sin_cerrar { 0% {opacity:0</style></svg>";
        let h = Hoja::leer(&Document::parse(xml).unwrap());
        assert_eq!(h.reglas, ".a{fill:red}\n.c{x:1}\n");
        let v = &h.animaciones["v"];
        assert_eq!(v.iter().map(|m| m.cuando).collect::<Vec<_>>(), [0.0, 0.5, 1.0]);
        assert_eq!(v[1].curva, Some(Curva::Escalones(3, false, true)));
        assert_eq!(v[2].valores[1], ("transform".into(), "none".into()));
        assert_eq!(h.animaciones["sin_cerrar"].len(), 1);
    }

    #[test]
    fn entiende_la_forma_corta_y_la_larga() {
        let xml = "<svg><style>.a{animation:vuelo 1.05s .08s both cubic-bezier(.1,.2,.3,1), \
            giro 2000ms infinite alternate-reverse linear} #b{animation-delay:1s,-2s}\
            .c{animation-duration:3s;animation-name:x,y,z;animation-iteration-count:2,infinite}\
            .d{animation:x 1s!important} .d{animation:none}</style>\
            <g id='b' class='a'/><g class='c' style='animation-play-state:paused'/><g class='d'/>\
            <g class='a' style='animation:none'/></svg>";
        let doc = Document::parse(xml).unwrap();
        let h = Hoja::leer(&doc);
        let reglas = StyleSheet::parse(&h.reglas);
        let u: Vec<_> =
            doc.descendants().filter(|n| n.has_tag_name("g")).map(|n| usos(n, &reglas)).collect();
        let (a, b) = (&u[0][0], &u[0][1]);
        assert_eq!((a.nombre.as_str(), a.dura, a.espera, a.veces), ("vuelo", 1.05, 1.0, 1.0));
        assert!(a.antes && a.despues && a.curva == Curva::Bezier(0.1, 0.2, 0.3, 1.0));
        assert_eq!(
            (b.nombre.as_str(), b.dura, b.espera, b.curva),
            ("giro", 2.0, -2.0, Curva::Pareja)
        );
        assert!(b.veces.is_infinite() && b.al_reves && b.alterna && !b.antes);
        let c: Vec<_> = u[1].iter().map(|u| (u.dura, u.veces, u.en_pausa)).collect();
        assert_eq!(c, [(3.0, 2.0, true), (3.0, f64::INFINITY, true), (3.0, 2.0, true)]);
        assert_eq!((u[2].len(), u[3].len()), (1, 0));
    }
}
