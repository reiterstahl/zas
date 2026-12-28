//! Dibujos y textos de Zas, para los sistemas donde no hay quien los dibuje por él.
//!
//! No sirve para un SVG ajeno: no controla cuánto trabajo pide.

use super::FUENTES;
use resvg::tiny_skia::{PixmapMut, Transform};
use resvg::usvg::{ImageHrefResolver, Node, Options, Resolvers, Tree};
use std::sync::LazyLock;

/// BGRA, con el color ya multiplicado por la opacidad.
#[derive(Clone)]
pub struct Dibujo {
    pub ancho: usize,
    pub alto: usize,
    pub bgra: Vec<u8>,
}

/// Lee las fuentes instaladas. La primera vez puede tardar: conviene hacerlo aparte.
pub fn preparar_letras() {
    LazyLock::force(&FUENTES);
}

fn leer(svg: &str) -> Option<Tree> {
    let fuera = Resolvers { image_href: ImageHrefResolver::default(), font: &*FUENTES };
    Tree::from_str(svg, &Options::default(), &fuera).ok()
}

fn dibujar(arbol: &Tree, (ancho, alto): (usize, usize), ts: Transform) -> Option<Dibujo> {
    let mut bgra = vec![0; ancho * alto * 4];
    resvg::render(arbol, ts, &mut PixmapMut::from_bytes(&mut bgra, ancho as u32, alto as u32)?);
    for p in bgra.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    Some(Dibujo { ancho, alto, bgra })
}

/// Dibuja un SVG a ese tamaño. Sus textos necesitan las fuentes.
pub fn trazar(svg: &str, ancho: usize, alto: usize) -> Option<Dibujo> {
    let arbol = leer(svg)?;
    let t = arbol.size();
    let ts = Transform::from_scale(ancho as f32 / t.width(), alto as f32 / t.height());
    dibujar(&arbol, (ancho, alto), ts)
}

/// Un renglón de texto, con las medidas en píxeles. Si pasa de `maximo`, se le saca del medio.
pub fn escribir(texto: &str, letra: f32, color: [u8; 3], maximo: usize) -> Option<Dibujo> {
    let mut letras: Vec<char> = texto
        .chars()
        .filter(|c| !c.is_control() && !('\u{fffe}'..='\u{ffff}').contains(c))
        .collect();
    // Nadie lee un nombre más largo, y así un renglón siempre cuesta poco.
    recortar(&mut letras, 400);
    for _ in 0..6 {
        let (arbol, izquierda, ancho) = componer(&letras, letra, color)?;
        if ancho <= maximo || letras.len() < 4 {
            let alto = (letra * 1.5).ceil() as usize;
            let ts = Transform::from_translate(-izquierda, 0.0);
            return dibujar(&arbol, (ancho.clamp(1, maximo.max(1)), alto), ts);
        }
        let entran = letras.len() * maximo / ancho;
        let quedan = entran.min(letras.len() - 1).max(3);
        recortar(&mut letras, quedan);
    }
    None
}

fn recortar(letras: &mut Vec<char>, cuantas: usize) {
    if letras.len() > cuantas {
        let (antes, despues) = (cuantas / 2, cuantas - cuantas / 2 - 1);
        letras.splice(antes..letras.len() - despues, ['…']);
    }
}

/// El dibujo, dónde empieza y cuánto ocupa a lo ancho.
fn componer(letras: &[char], letra: f32, [r, g, b]: [u8; 3]) -> Option<(Tree, f32, usize)> {
    let mut texto = String::new();
    for c in letras {
        match c {
            '&' => texto += "&amp;",
            '<' => texto += "&lt;",
            c => texto.push(*c),
        }
    }
    let arbol = leer(&format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'><text x='0' y='{}' \
         font-size='{letra}' font-family='sans-serif' fill='rgb({r},{g},{b})' \
         xml:space='preserve'>{texto}</text></svg>",
        letra * 1.12
    ))?;
    let Node::Text(t) = arbol.root().children().first()? else { return None };
    let caja = t.bounding_box();
    let (izquierda, ancho) = (caja.left(), caja.width().ceil() as usize);
    Some((arbol, izquierda, ancho))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn dibuja_con_transparencia_y_al_tamano_pedido() {
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='2' height='1'>\
                   <path fill='#ff4f2e' d='M0 0h1v1h-1z'/></svg>";
        let d = trazar(svg, 20, 10).unwrap();
        assert_eq!((d.ancho, d.alto, d.bgra.len()), (20, 10, 800));
        assert_eq!((&d.bgra[..4], &d.bgra[76..80]), (&[0x2e, 0x4f, 0xff, 255][..], &[0; 4][..]));
    }

    #[test]
    fn el_texto_entra_en_lo_pedido_y_no_se_confunde_con_el_dibujo() {
        let Some(corto) = escribir("Hola", 15.0, [255; 3], 500) else {
            return println!("no hay fuentes instaladas");
        };
        assert!(corto.ancho > 10 && corto.ancho < 100 && corto.alto == 23);
        assert!(corto.bgra.contains(&255));
        let raro = escribir("a & b <text> \u{1b}\u{0}ñ.jpg", 15.0, [255; 3], 500).unwrap();
        assert!(raro.ancho > corto.ancho);
        let largo = escribir(&"nombre larguísimo ".repeat(900), 15.0, [255; 3], 300).unwrap();
        assert!(largo.ancho <= 300 && largo.ancho > 150, "{}", largo.ancho);
    }

    #[test]
    fn recorta_del_medio() {
        let mut l: Vec<char> = "vacaciones-2026.jpg".chars().collect();
        recortar(&mut l, 9);
        assert_eq!(l.iter().collect::<String>(), "vaca….jpg");
        recortar(&mut l, 20);
        assert_eq!(l.len(), 9);
    }
}
