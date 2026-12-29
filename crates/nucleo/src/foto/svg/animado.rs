//! SVG animados: se calcula cuánto vale cada cosa en un instante, se lo escribe en el dibujo y se lo
//! dibuja como a cualquier otro. Los programas que traiga adentro nunca se corren.

use resvg::usvg::Tree;
use resvg::usvg::roxmltree::{Document, Node, NodeId};
use simplecss::{DeclarationTokenizer, StyleSheet};
use std::collections::HashMap;

mod css;
mod smil;
mod valores;

use valores::{Curva, Matriz, Medida, QUIETA, Valor, es_de_mover, escribir_matriz, matriz, por};

const MAX_TEXTO: usize = 4 << 20;
const MAX_PIEZAS: usize = 5000;
const MAX_PISTAS: usize = 20_000;
/// Entre todas las pistas.
const MAX_MOMENTOS: usize = 100_000;
/// Reglas por piezas: buscar a cuáles les toca cada una.
const MAX_COMPARACIONES: usize = 20_000_000;

/// Mirada rápida, para no leer dos veces los que están quietos.
pub(super) fn puede_moverse(texto: &str) -> bool {
    let hay = |que: &str| memchr::memmem::find(texto.as_bytes(), que.as_bytes()).is_some();
    texto.len() <= MAX_TEXTO && (hay("keyframes") || hay("<animate") || hay("<set"))
}

/// El dibujo, con los lugares donde va lo que cambia.
pub(super) struct Guion {
    /// Texto fijo; después de cada parte, salvo la última, va la pieza que le toca.
    fijo: Vec<String>,
    piezas: Vec<Pieza>,
    /// En segundos. Infinito si no termina nunca.
    pub fin: f64,
    /// Desde cuándo se repite lo que no termina, y cuánto dura cada vuelta.
    ciclo: (f64, f64),
}

#[derive(Default)]
struct Pieza {
    /// Los que ya tenía, listos para escribir. Solo los que se entienden: uno roto taparía a los demás.
    estilo: String,
    id: Option<String>,
    cambios: Vec<Cambio>,
    /// Sobre qué punto gira, y cuánto mide lo que se toma como 100 %. Solo para CSS.
    origen: (f64, f64),
    caja: (f64, f64),
}

struct Cambio {
    propiedad: String,
    /// Los atributos que no son de estilo se reemplazan: acá queda el original.
    atributo: Option<String>,
    base: Option<Valor>,
    pistas: Vec<Pista>,
}

struct Pista {
    momentos: Vec<(f64, Curva, Option<Valor>)>,
    suma: bool,
    tiempo: Tiempo,
}

enum Tiempo {
    Css(css::Uso),
    Smil(smil::Tiempo),
}

impl Tiempo {
    fn progreso(&self, t: f64) -> Option<f64> {
        let u = match self {
            Self::Smil(s) => return s.progreso(t),
            Self::Css(u) => u,
        };
        let va = if u.en_pausa { 0.0 } else { t } - u.espera;
        let total = if u.dura > 0.0 { u.dura * u.veces } else { 0.0 };
        let (vuelta, p) = if va < 0.0 {
            if !u.antes {
                return None;
            }
            (0.0, 0.0)
        } else if va >= total {
            if !u.despues {
                return None;
            }
            // Termina justo al final de una vuelta, o por la mitad.
            let veces = if u.veces.is_finite() { u.veces } else { 1.0 };
            match veces.fract() {
                0.0 if veces > 0.0 => (veces - 1.0, 1.0),
                p => (veces.floor(), p),
            }
        } else {
            ((va / u.dura).floor(), (va / u.dura).fract())
        };
        let volviendo = u.al_reves != (u.alterna && vuelta % 2.0 == 1.0);
        Some(if volviendo { 1.0 - p } else { p })
    }

    fn fin(&self) -> f64 {
        match self {
            Self::Smil(s) => s.fin(),
            Self::Css(u) if u.en_pausa => 0.0,
            Self::Css(u) if u.dura > 0.0 && u.veces > 0.0 => (u.espera + u.dura * u.veces).max(0.0),
            Self::Css(u) => u.espera.max(0.0),
        }
    }

    /// Desde cuándo se repite, y cuánto dura cada vuelta. Si termina, no hay vueltas que contar.
    fn ciclo(&self) -> (f64, f64) {
        let fin = self.fin();
        match self {
            _ if fin.is_finite() => (fin, 0.0),
            // Recién vuelve a estar como al principio después de ir y volver.
            Self::Css(u) => (u.espera.max(0.0), u.dura * if u.alterna { 2.0 } else { 1.0 }),
            Self::Smil(s) => match s.comienzos[..] {
                [] => (0.0, 0.0),
                [a] => (a.max(0.0), s.dura),
                [a, b, ..] => (a.max(0.0), b - a),
            },
        }
    }
}

impl Pista {
    fn en(&self, t: f64, base: Option<&Valor>) -> Option<Valor> {
        let p = self.tiempo.progreso(t)?;
        let valor = |i: usize| self.momentos.get(i).and_then(|m| m.2.as_ref().or(base));
        let i = self.momentos.partition_point(|m| m.0 <= p).max(1) - 1;
        let (desde, curva, _) = self.momentos.get(i)?;
        let Some((hasta, ..)) = self.momentos.get(i + 1) else { return valor(i).cloned() };
        let q = curva.en(((p - desde) / (hasta - desde)).clamp(0.0, 1.0));
        match (valor(i), valor(i + 1)) {
            (Some(a), Some(b)) => Some(a.hacia(b, q)),
            (a, b) => if q < 0.5 { a } else { b }.cloned(),
        }
    }
}

impl Cambio {
    fn en(&self, t: f64) -> Option<Valor> {
        let mut esta = None;
        for p in &self.pistas {
            let Some(v) = p.en(t, self.base.as_ref()) else { continue };
            let antes = esta.as_ref().or(self.base.as_ref()).filter(|_| p.suma);
            esta = Some(antes.map_or(v.clone(), |a| a.mas(&v)));
        }
        esta
    }
}

/// Las que se pueden escribir en `style`.
fn es_de_estilo(propiedad: &str) -> bool {
    matches!(
        propiedad,
        "transform"
            | "opacity"
            | "fill"
            | "fill-opacity"
            | "stroke"
            | "stroke-opacity"
            | "stroke-width"
            | "stroke-dashoffset"
            | "stroke-dasharray"
            | "stroke-miterlimit"
            | "stop-color"
            | "stop-opacity"
            | "flood-color"
            | "flood-opacity"
            | "color"
            | "visibility"
            | "display"
            | "font-size"
            | "letter-spacing"
            | "word-spacing"
    )
}

/// Las que en CSS también son propiedades, pero en el dibujo van como atributos.
fn es_de_forma(propiedad: &str) -> bool {
    matches!(propiedad, "x" | "y" | "cx" | "cy" | "r" | "rx" | "ry" | "width" | "height")
}

fn de_fabrica(propiedad: &str) -> &'static str {
    match propiedad {
        "opacity" | "fill-opacity" | "stroke-opacity" | "stop-opacity" | "flood-opacity"
        | "stroke-width" => "1",
        "fill" | "stop-color" | "flood-color" | "color" => "black",
        "visibility" => "visible",
        "display" => "inline",
        "transform" | "gradientTransform" | "patternTransform" | "stroke" | "stroke-dasharray" => {
            "none"
        }
        _ => "0",
    }
}

impl Guion {
    /// El próximo final de una vuelta completa, para lo que no termina solo.
    pub fn corte(&self, t: f64) -> f64 {
        let (desde, dura) = self.ciclo;
        let vueltas = if dura > 0.0 { ((t - desde) / dura).floor().max(0.0) + 1.0 } else { 0.0 };
        let corte = desde + dura * vueltas;
        if corte.is_finite() { corte.max(t) } else { t }
    }

    /// `medir` lee un dibujo, para saber cuánto ocupa cada pieza. Nada si no hay qué mover, o si
    /// conviene dejarlo quieto.
    pub fn leer(
        texto: &str,
        xml: &Document,
        medir: impl FnOnce(&str) -> Option<Tree>,
    ) -> Option<Self> {
        // Con abreviaturas propias, los lugares no son los del texto.
        if texto.contains("<!ENTITY") {
            return None;
        }
        let hoja = css::Hoja::leer(xml);
        let reglas = StyleSheet::parse(&hoja.reglas);
        let mut piezas: HashMap<NodeId, Pieza> = HashMap::new();
        let (mut pistas, mut cuantos) = (0, 0);

        for c in smil::cambios(xml) {
            if matches!(c.propiedad.as_str(), "id" | "class" | "style" | "href") {
                continue;
            }
            let pista =
                Pista { momentos: c.momentos, suma: c.suma, tiempo: Tiempo::Smil(c.tiempo) };
            pistas += 1;
            sumar(piezas.entry(c.pieza.id()).or_default(), c.pieza, &reglas, &c.propiedad, pista);
        }

        // Para no buscar entre todas las piezas si ninguna regla anima nada.
        let anima = !hoja.animaciones.is_empty();
        let nodos = xml.descendants().filter(|n| n.is_element());
        if anima && nodos.clone().count().saturating_mul(reglas.rules.len()) > MAX_COMPARACIONES {
            return None;
        }
        let mut por_medir = false;
        for n in nodos.filter(|_| anima) {
            for uso in css::usos(n, &reglas) {
                let Some(momentos) = hoja.animaciones.get(&uso.nombre) else { continue };
                let mut propiedades: Vec<&str> =
                    momentos.iter().flat_map(|m| &m.valores).map(|v| v.0.as_str()).collect();
                propiedades.sort_unstable();
                propiedades.dedup();
                propiedades.retain(|p| es_de_estilo(p) || es_de_forma(p));
                cuantos += momentos.len() * propiedades.len();
                if cuantos > MAX_MOMENTOS {
                    return None;
                }
                for p in propiedades {
                    let Some(momentos) = momentos_de(p, momentos, uso.curva) else { continue };
                    let pista = Pista { momentos, suma: false, tiempo: Tiempo::Css(uso.clone()) };
                    pistas += 1;
                    let pieza = piezas.entry(n.id()).or_default();
                    sumar(pieza, n, &reglas, p, pista);
                    if p == "transform" && pieza.id.is_none() {
                        let id = n.attribute("id").map(String::from);
                        pieza.id = Some(id.unwrap_or(format!("zas-pieza-{}", n.id().get())));
                        por_medir = true;
                    }
                }
            }
            if piezas.len() > MAX_PIEZAS || pistas > MAX_PISTAS {
                return None;
            }
        }
        piezas.retain(|_, p| !p.cambios.is_empty());
        if piezas.is_empty() {
            return None;
        }

        // En el orden en que aparecen.
        let mut nodos: Vec<(Node, Pieza)> =
            piezas.into_iter().filter_map(|(id, p)| Some((xml.get_node(id)?, p))).collect();
        nodos.sort_by_key(|(n, _)| n.range().start);
        let (mut fijo, mut listas, mut va) = (Vec::new(), Vec::new(), 0);
        let nodos_y_lugares = nodos.iter().map(|(n, _)| n.id()).collect::<Vec<_>>();
        for (n, mut pieza) in nodos {
            let desde = n.range().start;
            let nombre =
                texto.get(desde..)?.find(|c: char| c.is_whitespace() || c == '/' || c == '>')?;
            fijo.push(texto.get(va..desde + nombre)?.to_string());
            va = desde + nombre;
            let mut cortes = Vec::new();
            for a in n.attributes().filter(|a| a.namespace().is_none()) {
                let suya = pieza
                    .cambios
                    .iter_mut()
                    .find(|c| c.atributo.is_some() && c.propiedad == a.name());
                let escrito = texto.get(a.range_value())?;
                if a.name() == "style" {
                    for d in DeclarationTokenizer::from(a.value()) {
                        let importa = if d.important { "!important" } else { "" };
                        pieza.estilo += &escapar(&format!("{}:{}{importa};", d.name, d.value));
                    }
                } else if let Some(c) = suya {
                    c.atributo = Some(escrito.into());
                } else if a.name() != "id" || pieza.id.is_none() {
                    continue;
                }
                cortes.push(a.range());
            }
            cortes.sort_by_key(|c| c.start);
            // Los atributos que quedan se copian después de lo que cambia.
            let mut resto = String::new();
            for c in cortes {
                resto += texto.get(va..c.start)?;
                va = c.end;
            }
            listas.push(pieza);
            fijo.push(resto);
            listas.push(Pieza::default());
        }
        fijo.push(texto.get(va..)?.to_string());

        let fin = listas.iter().flat_map(|p| &p.cambios).flat_map(|c| &c.pistas);
        let fin = fin.map(|p| p.tiempo.fin()).fold(0.0, f64::max);
        let ciclos = listas.iter().flat_map(|p| &p.cambios).flat_map(|c| &c.pistas);
        let ciclo = ciclos
            .map(|p| p.tiempo.ciclo())
            .fold((0.0, 0.0), |a: (f64, f64), b| (a.0.max(b.0), a.1.max(b.1)));
        let mut guion = Self { fijo, piezas: listas, fin, ciclo };
        if por_medir {
            guion.ubicar(xml, &reglas, &nodos_y_lugares, medir);
        }
        Some(guion)
    }

    /// Averigua sobre qué punto gira cada pieza.
    fn ubicar(
        &mut self,
        xml: &Document,
        reglas: &StyleSheet,
        nodos: &[NodeId],
        medir: impl FnOnce(&str) -> Option<Tree>,
    ) {
        let lienzo = medida_del_dibujo(xml);
        let mut origenes = HashMap::new();
        for (i, id) in nodos.iter().enumerate() {
            let Some(n) = xml.get_node(*id) else { continue };
            let (mut sobre, mut origen) = (String::new(), n.attribute("transform-origin"));
            let (mut suelto, mut hay) = (String::new(), false);
            css::declaradas(n, reglas, |nombre, valor| {
                match nombre.strip_prefix("-webkit-").unwrap_or(nombre) {
                    "transform-box" => sobre = valor.into(),
                    "transform-origin" => (suelto, hay) = (valor.into(), true),
                    _ => {}
                }
            });
            if hay {
                origen = Some(&suelto);
            }
            let origen = origen.and_then(leer_origen).unwrap_or([(0.0, 0.0); 2]);
            let propia =
                matches!(sobre.as_str(), "fill-box" | "content-box" | "stroke-box" | "border-box");
            origenes.insert(i * 2, (origen, propia));
        }
        let arbol = origenes.values().any(|o| o.1).then(|| medir(&self.en(None))).flatten();
        for (i, ([x, y], propia)) in origenes {
            let p = &mut self.piezas[i];
            let mut caja = (0.0, 0.0, lienzo.0, lienzo.1);
            if propia {
                let id = p.id.as_deref().unwrap_or("");
                let nodo = arbol.as_ref().and_then(|a| a.node_by_id(id));
                if let Some(c) = nodo.and_then(|n| n.bounding_box()) {
                    caja = (c.x() as f64, c.y() as f64, c.width() as f64, c.height() as f64);
                }
            }
            p.caja = (caja.2, caja.3);
            p.origen = (caja.0 + x.0 + x.1 * caja.2, caja.1 + y.0 + y.1 * caja.3);
        }
    }

    /// El dibujo en el segundo `t`. Sin tiempo, quieto y sin ningún movimiento aplicado.
    pub fn en(&self, t: Option<f64>) -> String {
        let mut s = String::with_capacity(self.fijo.iter().map(String::len).sum::<usize>() + 256);
        for (i, f) in self.fijo.iter().enumerate() {
            s += f;
            if let Some(p) = self.piezas.get(i).filter(|p| !p.cambios.is_empty()) {
                p.escribir(t, &mut s);
            }
        }
        s
    }
}

impl Pieza {
    fn escribir(&self, t: Option<f64>, a: &mut String) {
        if let Some(id) = &self.id {
            a.push_str(" id=\"");
            a.push_str(&escapar(id));
            a.push('"');
        }
        a.push_str(" style=\"");
        a.push_str(&self.estilo);
        for c in self.cambios.iter().filter(|c| c.atributo.is_none()) {
            let valor = t.and_then(|t| c.en(t));
            let css = c.pistas.iter().any(|p| matches!(p.tiempo, Tiempo::Css(_)));
            match (valor, t) {
                (Some(Valor::Mover(f)), _) if css => {
                    let (x, y) = self.origen;
                    let mueve = |x, y| -> Matriz { [1.0, 0.0, 0.0, 1.0, x, y] };
                    let m = [mueve(x, y), matriz(&f, self.caja), mueve(-x, -y)];
                    a.push_str("transform-origin:0 0;transform:");
                    escribir_matriz(m.into_iter().fold(QUIETA, por), a);
                    a.push(';');
                }
                (Some(v), _) => {
                    a.push_str(&c.propiedad);
                    a.push(':');
                    v.escribir(a);
                    a.push(';');
                }
                (None, None) if es_de_mover(&c.propiedad) => a.push_str("transform:none;"),
                (None, _) => {}
            }
        }
        a.push('"');
        for c in &self.cambios {
            let Some(original) = &c.atributo else { continue };
            let valor = t.and_then(|t| c.en(t));
            if valor.is_none() && original.is_empty() {
                continue;
            }
            a.push(' ');
            a.push_str(&c.propiedad);
            a.push_str("=\"");
            match valor {
                Some(v) => v.escribir(a),
                // Pudo venir entre comillas simples.
                None => a.push_str(&original.replace('"', "&quot;")),
            }
            a.push('"');
        }
    }
}

fn escapar(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}

/// Agrega una pista a la pieza, junto a las que cambian lo mismo.
fn sumar(pieza: &mut Pieza, n: Node, reglas: &StyleSheet, propiedad: &str, pista: Pista) {
    if let Some(c) = pieza.cambios.iter_mut().find(|c| c.propiedad == propiedad) {
        return c.pistas.push(pista);
    }
    let base = css::de_base(n, reglas, propiedad);
    let base = Valor::leer(propiedad, base.as_deref().unwrap_or(de_fabrica(propiedad)));
    pieza.cambios.push(Cambio {
        propiedad: propiedad.into(),
        atributo: (!es_de_estilo(propiedad)).then(String::new),
        base,
        pistas: vec![pista],
    });
}

/// Los valores que toma una propiedad. Si falta el comienzo o el final, vale lo que tenía.
fn momentos_de(
    propiedad: &str,
    momentos: &[css::Momento],
    curva: Curva,
) -> Option<Vec<(f64, Curva, Option<Valor>)>> {
    let mut suyos: Vec<(f64, Curva, Option<Valor>)> = Vec::new();
    for m in momentos {
        let Some((_, texto)) = m.valores.iter().rev().find(|v| v.0 == propiedad) else { continue };
        // Lo que no se entiende es como si no estuviera, igual que en un navegador.
        let Some(v) = Valor::leer(propiedad, texto).filter(|_| !texto.contains("var(")) else {
            continue;
        };
        let nuevo = (m.cuando, m.curva.unwrap_or(curva), Some(v));
        match suyos.last_mut() {
            Some(u) if u.0 == m.cuando => *u = nuevo,
            _ => suyos.push(nuevo),
        }
    }
    let (primero, ultimo) = (suyos.first()?.0, suyos.last()?.0);
    if primero > 0.0 {
        suyos.insert(0, (0.0, curva, None));
    }
    if ultimo < 1.0 {
        suyos.push((1.0, curva, None));
    }
    Some(suyos)
}

/// Cada lado, en unidades del dibujo y en partes de la pieza.
fn leer_origen(texto: &str) -> Option<[(f64, f64); 2]> {
    let (mut x, mut y) = (None, None);
    for t in texto.split_whitespace().take(2) {
        match t {
            "left" => x = Some((0.0, 0.0)),
            "right" => x = Some((0.0, 1.0)),
            "top" => y = Some((0.0, 0.0)),
            "bottom" => y = Some((0.0, 1.0)),
            "center" => {}
            t => {
                let m = Medida::leer(t)?.largo()?;
                if x.is_none() && !texto.trim_start().starts_with("center ") {
                    x = Some(m);
                } else {
                    y = Some(m);
                }
            }
        }
    }
    Some([x, y].map(|v| v.unwrap_or((0.0, 0.5))))
}

fn medida_del_dibujo(xml: &Document) -> (f64, f64) {
    let raiz = xml.root_element();
    let vista: Vec<f64> = raiz
        .attribute("viewBox")
        .unwrap_or("")
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter_map(|n| n.parse().ok())
        .collect();
    if let [_, _, w, h] = vista[..] {
        return (w, h);
    }
    let lado = |a| raiz.attribute(a).and_then(Medida::leer).and_then(|m| Some(m.largo()?.0));
    (lado("width").unwrap_or(0.0), lado("height").unwrap_or(0.0))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn guion(svg: &str) -> Option<Guion> {
        let xml = Document::parse(svg).unwrap();
        let medir = |t: &str| Tree::from_str(t, &Default::default(), &Default::default()).ok();
        Guion::leer(svg, &xml, medir)
    }

    fn con(estilo: &str, adentro: &str) -> String {
        format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 50'>\
             <style>{estilo}</style>{adentro}</svg>"
        )
    }

    /// Lo que se escribe en la primera pieza que se mueve.
    fn pieza(g: &Guion, t: f64) -> String {
        let mut s = String::new();
        g.piezas[0].escribir(Some(t), &mut s);
        s
    }

    #[test]
    fn escribe_los_valores_en_su_lugar_y_deja_lo_demas() {
        let svg = con(
            "@keyframes a{to{opacity:0}} .a{animation:a 2s linear}",
            "<g  class='a' style='fill:red' id='x'><path d='M0 0'/></g><path class='b'/>",
        );
        let g = guion(&svg).unwrap();
        assert_eq!(g.fin, 2.0);
        let s = g.en(Some(1.0));
        assert!(s.contains("<g style=\"fill:red;opacity: 0.50000;\"  class='a'  id='x'><path d='M0 0'/></g><path class='b'/>"), "{s}");
        // Al terminar vuelve a ser como era.
        assert!(g.en(Some(2.0)).contains("<g style=\"fill:red;\""));
        assert!(Document::parse(&s).is_ok());
    }

    #[test]
    fn respeta_vueltas_direccion_y_pausas() {
        let ver = |uso: &str, t: f64| {
            let svg = con(
                &format!(
                    "@keyframes a{{from{{opacity:0}}to{{opacity:1}}}} .a{{animation:a 1s linear {uso}}}"
                ),
                "<g class='a'/>",
            );
            let s = pieza(&guion(&svg).unwrap(), t);
            let n = s
                .split_once("opacity: ")
                .map(|(_, n)| n.trim_end_matches([';', '"']).parse::<f64>().unwrap());
            n.map(|n| (n * 100.0).round() as i32)
        };
        assert_eq!([ver("", 0.3), ver("", 1.0), ver("both", 5.0)], [Some(30), None, Some(100)]);
        assert_eq!([ver("1s", 0.5), ver("1s backwards", 0.5)], [None, Some(0)]);
        assert_eq!([ver("infinite", 7.25), ver("reverse", 0.25)], [Some(25), Some(75)]);
        assert_eq!(
            [ver("infinite alternate", 1.25), ver("2.5 forwards", 9.0)],
            [Some(75), Some(50)]
        );
        assert_eq!([ver("-.4s paused", 9.0), ver("2 alternate both", 9.0)], [Some(40), Some(0)]);
    }

    #[test]
    fn gira_sobre_el_punto_que_corresponde() {
        let ver = |origen: &str| {
            let svg = con(
                &format!(
                    "@keyframes a{{to{{transform:rotate(180deg)}}}} rect{{animation:a 1s linear both;{origen}}}"
                ),
                "<rect x='10' y='20' width='20' height='10'/>",
            );
            let s = pieza(&guion(&svg).unwrap(), 1.0);
            let (_, m) = s.split_once("matrix(").unwrap();
            let n: Vec<f64> = m.split_whitespace().take(6).map(|n| n.parse().unwrap()).collect();
            (n[4].round(), n[5].round())
        };
        assert_eq!(ver(""), (0.0, 0.0));
        assert_eq!(ver("transform-origin:7px 9px"), (14.0, 18.0));
        assert_eq!(ver("transform-origin:center"), (100.0, 50.0));
        assert_eq!(ver("transform-origin:50% 50%;transform-box:fill-box"), (40.0, 50.0));
        assert_eq!(ver("transform-origin:bottom right;transform-box:fill-box"), (60.0, 60.0));
    }

    #[test]
    fn mueve_tambien_lo_que_no_es_css() {
        let svg = con(
            "",
            "<circle r='4' cx=\"9\"><animate attributeName='r' values='4;8;4' dur='2s' \
             repeatCount='indefinite'/><animateTransform attributeName='transform' type='rotate' \
             from='0 5 5' to='360 5 5' dur='4s' additive='sum'/></circle>",
        );
        let g = guion(&svg).unwrap();
        assert!(g.fin.is_infinite());
        let s = pieza(&g, 0.5);
        assert!(s.contains(" r=\" 6.00000\"") && s.contains("transform:matrix(0.70711"), "{s}");
        let s = g.en(Some(0.5));
        assert!(!s.contains("r='4'") && s.contains("cx=\"9\""), "{s}");
        assert!(Document::parse(&s).is_ok());
    }

    #[test]
    fn los_quietos_no_se_tocan() {
        for svg in [
            con("@keyframes a{to{opacity:0}}", "<g class='a'/>"),
            con(".a{animation:nada 1s}", "<g class='a'/>"),
            con("@keyframes a{to{filter:none}} g{animation:a 1s}", "<g/>"),
            con("@keyframes a{to{opacity:0}} g:hover{animation:a 1s}", "<g/>"),
            con("@keyframes a{to{opacity:0}} g{animation:none}", "<g/>"),
            con("", "<g><animate attributeName='x' begin='click' dur='1s' to='3'/></g>"),
        ] {
            assert!(guion(&svg).is_none(), "{svg}");
        }
    }

    #[test]
    fn no_se_rompe_con_cualquier_cosa() {
        let mut azar = 7u32;
        let mut al_azar = |n: usize| {
            azar = azar.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (azar >> 16) as usize % n
        };
        let bien = con(
            "@keyframes a{0%{transform:translate(1px,2%) rotate(3deg);opacity:0}50%{fill:red}\
             to{transform:none;stroke-dasharray:1 2 3}} .a{animation:a 1s 2s infinite alternate}",
            "<g class='a' style='x:1'/><circle r='1'><animate attributeName='r' values='1;2;3' \
             keyTimes='0;.5;1' calcMode='spline' keySplines='.1 .2 .3 .4;0 0 1 1' dur='1s'/></circle>",
        );
        let trozos = [
            "é", "'", "}", "{", ";", "1e999", "-", "(", ")", "%", "infinite", "0", ".", "/*", "a",
            " ",
        ];
        let mut leidos = 0;
        for _ in 0..4000 {
            let mut s = bien.clone();
            for _ in 0..1 + al_azar(4) {
                let mut i = al_azar(s.len());
                while !s.is_char_boundary(i) {
                    i -= 1;
                }
                let mut j = (i + al_azar(6)).min(s.len());
                while !s.is_char_boundary(j) {
                    j += 1;
                }
                s.replace_range(i..j, trozos[al_azar(trozos.len())]);
            }
            let Ok(xml) = Document::parse(&s) else { continue };
            if let Some(g) = Guion::leer(&s, &xml, |_| None) {
                for t in [0.0, 0.4, 2.7, g.fin.min(1e6)] {
                    let d = g.en(Some(t));
                    assert!(Document::parse(&d).is_ok(), "{s}\n{d}");
                }
                leidos += 1;
            }
        }
        assert!(leidos > 500, "{leidos}");
    }
}
