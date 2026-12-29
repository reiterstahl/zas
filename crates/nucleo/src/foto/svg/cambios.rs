//! Qué parte de un dibujo cambió desde el cuadro anterior, comparando sus piezas antes de pintarlas.
//!
//! Ante la duda, cambió: marcar de más solo cuesta tiempo, y marcar de menos dejaría restos.

use resvg::tiny_skia::Rect;
use resvg::usvg::{
    BaseGradient, ClipPath, Fill, Group, LinearGradient, Mask, Node, Paint, Path, RadialGradient,
    Stroke, Tree,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cambio {
    Nada,
    /// En las medidas del dibujo.
    Parte(Rect),
    Todo,
}

impl Cambio {
    pub fn entre(antes: &Tree, ahora: &Tree) -> Self {
        if antes.size() != ahora.size() {
            return Self::Todo;
        }
        let mut c = Self::Nada;
        c.grupos(antes.root(), ahora.root());
        c
    }

    fn sumar(&mut self, caja: Option<Rect>) {
        *self = match (*self, caja) {
            (Self::Todo, _) | (_, None) => Self::Todo,
            (Self::Nada, Some(r)) => Self::Parte(r),
            (Self::Parte(a), Some(b)) => Rect::from_ltrb(
                a.left().min(b.left()),
                a.top().min(b.top()),
                a.right().max(b.right()),
                a.bottom().max(b.bottom()),
            )
            .map_or(Self::Todo, Self::Parte),
        };
    }

    fn nodo(&mut self, n: &Node) {
        match n {
            Node::Path(p) if !p.is_visible() => {}
            Node::Path(p) => {
                // `abs_stroke_bounding_box` se queda corta: no amplía el ancho del trazo.
                let ts = p.abs_transform();
                self.sumar(p.bounding_box().and_then(|r| r.transform(ts)));
                if p.stroke().is_some() {
                    self.sumar(p.stroke_bounding_box().and_then(|r| r.transform(ts)));
                }
            }
            Node::Group(g) => self.grupo(g),
            Node::Text(t) => self.grupo(t.flattened()),
            Node::Image(_) => *self = Self::Todo,
        }
    }

    fn grupo(&mut self, g: &Group) {
        // Un filtro puede dibujar aunque el grupo esté vacío.
        if g.has_children() || !g.filters().is_empty() {
            let caja = g.layer_bounding_box().and_then(|r| r.transform(g.abs_transform()));
            self.sumar(caja.map(|r| r.to_rect()));
        }
    }

    fn grupos(&mut self, a: &Group, b: &Group) {
        let recortado = [a, b].iter().any(|g| g.clip_path().is_some() || g.mask().is_some());
        let igual = a.opacity() == b.opacity()
            && a.blend_mode() == b.blend_mode()
            && a.isolate() == b.isolate()
            && a.filters().is_empty()
            && b.filters().is_empty()
            && (!recortado || a.abs_transform() == b.abs_transform())
            && ambos(a.clip_path(), b.clip_path(), recortes)
            && ambos(a.mask(), b.mask(), mascaras);
        if igual {
            self.hijos(a.children(), b.children());
        } else {
            self.grupo(a);
            self.grupo(b);
        }
    }

    fn hijos(&mut self, mut a: &[Node], mut b: &[Node]) {
        if a.len() != b.len() {
            // Algo apareció o desapareció: lo que está antes y después sigue siendo lo mismo.
            while let ([x, resto_a @ ..], [y, resto_b @ ..]) = (a, b)
                && iguales(x, y)
            {
                (a, b) = (resto_a, resto_b);
            }
            while let ([resto_a @ .., x], [resto_b @ .., y]) = (a, b)
                && iguales(x, y)
            {
                (a, b) = (resto_a, resto_b);
            }
            a.iter().chain(b).for_each(|n| self.nodo(n));
            return;
        }
        for (x, y) in a.iter().zip(b) {
            if *self == Self::Todo {
                return;
            }
            self.nodos(x, y);
        }
    }

    fn nodos(&mut self, a: &Node, b: &Node) {
        match (a, b) {
            (Node::Group(a), Node::Group(b)) => self.grupos(a, b),
            (Node::Text(a), Node::Text(b)) => self.grupos(a.flattened(), b.flattened()),
            (Node::Path(a), Node::Path(b)) if caminos(a, b) => {}
            _ => {
                self.nodo(a);
                self.nodo(b);
            }
        }
    }
}

fn iguales(a: &Node, b: &Node) -> bool {
    let mut c = Cambio::Nada;
    // Lo invisible no suma nada, pero tampoco se ve.
    c.nodos(a, b);
    c == Cambio::Nada
}

fn ambos<T: ?Sized>(a: Option<&T>, b: Option<&T>, igual: impl Fn(&T, &T) -> bool) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => igual(a, b),
        (None, None) => true,
        _ => false,
    }
}

fn contenidos(a: &Group, b: &Group) -> bool {
    let mut c = Cambio::Nada;
    c.grupos(a, b);
    c == Cambio::Nada
}

fn recortes(a: &ClipPath, b: &ClipPath) -> bool {
    a.transform() == b.transform()
        && contenidos(a.root(), b.root())
        && ambos(a.clip_path(), b.clip_path(), recortes)
}

fn mascaras(a: &Mask, b: &Mask) -> bool {
    a.rect() == b.rect()
        && a.kind() == b.kind()
        && a.color_interpolation() == b.color_interpolation()
        && contenidos(a.root(), b.root())
        && ambos(a.mask(), b.mask(), mascaras)
}

fn caminos(a: &Path, b: &Path) -> bool {
    a.is_visible() == b.is_visible()
        && a.abs_transform() == b.abs_transform()
        && a.rendering_mode() == b.rendering_mode()
        && a.paint_order() == b.paint_order()
        && ambos(a.fill(), b.fill(), rellenos)
        && ambos(a.stroke(), b.stroke(), trazos)
        && a.data() == b.data()
}

fn rellenos(a: &Fill, b: &Fill) -> bool {
    a.opacity() == b.opacity() && a.rule() == b.rule() && pinturas(a.paint(), b.paint())
}

fn trazos(a: &Stroke, b: &Stroke) -> bool {
    a.width() == b.width()
        && a.opacity() == b.opacity()
        && a.dasharray() == b.dasharray()
        && a.dashoffset() == b.dashoffset()
        && a.miterlimit() == b.miterlimit()
        && a.linecap() == b.linecap()
        && a.linejoin() == b.linejoin()
        && pinturas(a.paint(), b.paint())
}

fn pinturas(a: &Paint, b: &Paint) -> bool {
    match (a, b) {
        (Paint::Color(a), Paint::Color(b)) => a == b,
        (Paint::LinearGradient(a), Paint::LinearGradient(b)) => {
            let ejes = |g: &LinearGradient| [g.x1(), g.y1(), g.x2(), g.y2()];
            ejes(a) == ejes(b) && degradados(a, b)
        }
        (Paint::RadialGradient(a), Paint::RadialGradient(b)) => {
            let ejes =
                |g: &RadialGradient| [g.cx(), g.cy(), g.r().get(), g.fx(), g.fy(), g.fr().get()];
            ejes(a) == ejes(b) && degradados(a, b)
        }
        (Paint::Pattern(a), Paint::Pattern(b)) => {
            a.transform() == b.transform() && a.rect() == b.rect() && contenidos(a.root(), b.root())
        }
        _ => false,
    }
}

fn degradados(a: &BaseGradient, b: &BaseGradient) -> bool {
    a.transform() == b.transform()
        && a.spread_method() == b.spread_method()
        && a.color_interpolation() == b.color_interpolation()
        && a.stops().len() == b.stops().len()
        && a.stops().iter().zip(b.stops()).all(|(a, b)| {
            a.offset() == b.offset() && a.color() == b.color() && a.opacity() == b.opacity()
        })
}

#[cfg(test)]
mod pruebas {
    use super::super::{Papel, arbol, pintar, pintar_zona};
    use super::*;
    use crate::{Cambio as Puesto, Mapa};
    use std::sync::atomic::AtomicBool;

    /// Quitar una pieza invisible puede correr una capa, y el suavizado se redondea distinto.
    const REDONDEO: u8 = 16;
    const DEFS: &str = "<defs><linearGradient id='l'><stop stop-color='red'/>\
        <stop offset='1' stop-color='blue'/></linearGradient>\
        <radialGradient id='r'><stop stop-color='#ff0'/><stop offset='1' stop-color='#0a0'/></radialGradient>\
        <pattern id='p' width='6' height='6' patternUnits='userSpaceOnUse'><circle r='3' fill='#c0c'/></pattern>\
        <clipPath id='c'><circle cx='45' cy='30' r='25'/></clipPath>\
        <mask id='m'><rect width='70' height='40' fill='#fff' opacity='.7'/></mask>\
        <filter id='f'><feGaussianBlur stdDeviation='2'/></filter></defs>";

    fn dibujo(adentro: &str) -> Tree {
        arbol(&format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='-3 -7 100 60'>{DEFS}{adentro}</svg>"
        ))
        .unwrap()
    }

    fn entero(t: &Tree) -> Mapa {
        let papel = Papel::Dado([40, 50, 60]);
        pintar(t, (320, 320), 1, &AtomicBool::new(false), papel).unwrap().0
    }

    /// Pinta `ahora` sobre `antes` con lo que diga la comparación, y lo revisa contra el entero.
    /// Devuelve qué porción de la imagen hubo que pintar.
    fn revisar(antes: &Tree, ahora: &Tree, que: &str) -> f64 {
        let (viejo, bien) = (entero(antes), entero(ahora));
        let zona = match Cambio::entre(antes, ahora) {
            Cambio::Todo => return 1.0,
            Cambio::Nada => {
                let dif = viejo.bgrx.iter().zip(&bien.bgrx).map(|(a, b)| a.abs_diff(*b)).max();
                assert!(dif <= Some(REDONDEO), "dice que no cambió, y difiere {dif:?}: {que}");
                return 0.0;
            }
            Cambio::Parte(r) => r,
        };
        let (no, papel) = (AtomicBool::new(false), Papel::Dado([40, 50, 60]));
        let (ancho, alto) = (viejo.ancho, viejo.alto);
        let c = pintar_zona(ahora, Some(zona), (320, 320), 1, &no, papel).unwrap().0;
        let mut m = Some(viejo);
        let puesto = c.and_then(|c| c.sobre(&mut m));
        let (x, y, w, h) = match puesto {
            Some(Puesto::Parte { x, y, ancho, alto }) => (x, y, ancho, alto),
            Some(Puesto::Todo) => return 1.0,
            None => (0, 0, 0, 0),
        };
        let m = m.unwrap();
        let mut bordes = 0;
        for (i, (a, b)) in m.bgrx.chunks(4).zip(bien.bgrx.chunks(4)).enumerate() {
            let (px, py) = (i % ancho, i / ancho);
            let adentro = (x..x + w).contains(&px) && (y..y + h).contains(&py);
            let dif = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            // Afuera no puede quedar ni un resto. Adentro, algún borde se suaviza distinto.
            let tope = if adentro { 160 } else { REDONDEO };
            assert!(dif <= tope, "({px}, {py}) difiere {dif}, zona {x},{y} {w}×{h}: {que}");
            bordes += (dif > 48) as usize;
        }
        assert!(bordes <= 5 + w * h / 1000, "{bordes} píxeles distintos en {w}×{h}: {que}");
        (w * h) as f64 / (ancho * alto) as f64
    }

    #[test]
    fn marca_solo_lo_que_cambio() {
        let fijo = "<circle cx='50' cy='20' r='25' fill='url(#l)' stroke='url(#r)' stroke-width='3'/>\
            <text x='5' y='50' font-size='9'>Zas</text>";
        let con = |x: u8, extra: &str| {
            dibujo(&format!(
                "<g clip-path='url(#c)' mask='url(#m)' opacity='.9'>{fijo}\
                 <rect x='{x}' y='20' width='6' height='6' fill='red' stroke='#000'/></g>{extra}"
            ))
        };
        let porcion = revisar(&con(40, ""), &con(43, ""), "se corre un cuadrado");
        assert!(porcion > 0.0 && porcion < 0.05, "{porcion}");
        assert_eq!(Cambio::entre(&con(40, ""), &con(40, "")), Cambio::Nada);
        let nueva = "<path d='M80 5h9v9z' fill='url(#p)'/>";
        for (a, b) in [("", nueva), (nueva, "")] {
            let porcion = revisar(&con(40, a), &con(40, b), "aparece y desaparece");
            assert!(porcion > 0.0 && porcion < 0.05, "{porcion}");
        }
    }

    #[test]
    fn nunca_deja_restos() {
        // Dibujos al azar, siempre los mismos, y a cada uno se le cambian algunas piezas.
        let mut semilla = 0x9E37_79B9_7F4A_7C15_u64;
        let mut azar = move |n: u64| {
            semilla ^= semilla << 13;
            semilla ^= semilla >> 7;
            semilla ^= semilla << 17;
            semilla % n
        };
        let pinturas = ["red", "#08f", "url(#l)", "url(#r)", "url(#p)", "none", "#fff"];
        let grupos = [
            "",
            "",
            "",
            "opacity='.5'",
            "clip-path='url(#c)'",
            "mask='url(#m)'",
            "style='mix-blend-mode:difference'",
            "style='isolation:isolate'",
            "filter='url(#f)'",
        ];
        let mut pieza = |hondo: bool| {
            let (x, y) = (azar(100), azar(60));
            let (w, h) = (azar(25) + 1, azar(20) + 1);
            let (f, s) = (pinturas[azar(7) as usize], pinturas[azar(7) as usize]);
            let estilo = format!(
                "fill='{f}' stroke='{s}' stroke-width='{}' transform='rotate({} {x} {y}) scale(1.{})' {}",
                azar(5),
                azar(90),
                azar(4),
                ["", "stroke-dasharray='3 2'", "opacity='.4'", "visibility='hidden'"]
                    [azar(4) as usize],
            );
            let forma = match azar(4) {
                0 => format!("<rect x='{x}' y='{y}' width='{w}' height='{h}' {estilo}/>"),
                1 => format!("<path d='M{x} {y}q{w} {h} -9 14L{h} {w}' {estilo}/>"),
                2 => format!("<text x='{x}' y='{y}' font-size='{h}' {estilo}>Fiu</text>"),
                _ => format!("<path d='M{x} {y}L{w} {h}' stroke-linecap='square' {estilo}/>"),
            };
            if hondo && azar(3) == 0 {
                format!("<g {}>{forma}</g>", grupos[azar(9) as usize])
            } else {
                forma
            }
        };
        let (mut partes, mut suma) = (0, 0.0);
        for n in 0..150 {
            let mut piezas: Vec<_> = (0..6).map(|_| pieza(true)).collect();
            let envolver = |p: &[String]| match n % 4 {
                0 => format!("<g clip-path='url(#c)'>{}</g>", p.concat()),
                1 => format!("<g opacity='.8'>{}</g>{}", p[..3].concat(), p[3..].concat()),
                _ => p.concat(),
            };
            let antes = envolver(&piezas);
            match n % 3 {
                0 => piezas[n % 6] = pieza(true),
                1 => piezas[n % 6].clear(),
                _ => piezas[n % 6] += &pieza(false),
            }
            let ahora = envolver(&piezas);
            let porcion = revisar(&dibujo(&antes), &dibujo(&ahora), &format!("{antes}\n→ {ahora}"));
            if porcion < 1.0 {
                (partes, suma) = (partes + 1, suma + porcion);
            }
        }
        println!("{partes} de 150 por partes, {:.0} % en promedio", 100.0 * suma / partes as f64);
        assert!(partes > 75);
    }
}
