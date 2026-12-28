//! Qué tecla es, por lo que tiene escrito y no por su lugar: vale en cualquier distribución.
//!
//! X11 da un número por símbolo. Wayland manda la distribución entera en el formato de texto de XKB.

use crate::evento::Tecla;
use std::collections::HashMap;

/// Nombre y número de cada símbolo que no es una letra.
const SIMBOLOS: [(&str, u32, Tecla); 21] = [
    ("Escape", 0xff1b, Tecla::Escape),
    ("Right", 0xff53, Tecla::Siguiente),
    ("Next", 0xff56, Tecla::Siguiente),
    ("space", 0x20, Tecla::Siguiente),
    ("KP_Right", 0xff98, Tecla::Siguiente),
    ("KP_Next", 0xff9b, Tecla::Siguiente),
    ("Left", 0xff51, Tecla::Anterior),
    ("Prior", 0xff55, Tecla::Anterior),
    ("BackSpace", 0xff08, Tecla::Anterior),
    ("KP_Left", 0xff96, Tecla::Anterior),
    ("KP_Prior", 0xff9a, Tecla::Anterior),
    ("Home", 0xff50, Tecla::Inicio),
    ("End", 0xff57, Tecla::Fin),
    ("Up", 0xff52, Tecla::Arriba),
    ("Down", 0xff54, Tecla::Abajo),
    ("Return", 0xff0d, Tecla::Entrar),
    ("KP_Enter", 0xff8d, Tecla::Entrar),
    ("F11", 0xffc8, Tecla::F11),
    ("plus", 0x2b, Tecla::Letra('+')),
    ("equal", 0x3d, Tecla::Letra('=')),
    ("minus", 0x2d, Tecla::Letra('-')),
];

pub fn por_numero(simbolo: u32) -> Option<Tecla> {
    if let Some(s) = SIMBOLOS.iter().find(|s| s.1 == simbolo) {
        return Some(s.2);
    }
    let c = char::from_u32(simbolo).filter(char::is_ascii_alphanumeric)?;
    Some(Tecla::Letra(c.to_ascii_lowercase()))
}

fn por_nombre(nombre: &str) -> Option<Tecla> {
    if let Some(s) = SIMBOLOS.iter().find(|s| s.0 == nombre) {
        return Some(s.2);
    }
    let mut letras = nombre.chars();
    let c = letras.next().filter(|c| c.is_ascii_alphanumeric())?;
    letras.next().is_none().then_some(Tecla::Letra(c.to_ascii_lowercase()))
}

/// El teclado numérico sirve con y sin BloqNum. Recibe el código del kernel.
pub fn numerico(codigo: u32) -> Option<Tecla> {
    Some(Tecla::Letra(match codigo {
        74 => '-',
        78 => '+',
        79 => '1',
        82 => '0',
        _ => return None,
    }))
}

/// Por cada tecla, sus idiomas; por cada idioma, qué da sola y qué da con mayúsculas.
#[derive(Default)]
pub struct Distribucion(HashMap<u32, Vec<Vec<Option<Tecla>>>>);

impl Distribucion {
    pub fn leer(texto: &str) -> Self {
        let (codigos, simbolos) = texto.split_once("xkb_symbols").unwrap_or((texto, ""));
        let codigos: HashMap<&str, u32> = codigos
            .split(';')
            .filter_map(|r| {
                let (nombre, numero) = r.rsplit_once('=')?;
                let nombre = &nombre[nombre.rfind('<')? + 1..nombre.rfind('>')?];
                Some((nombre, numero.trim().parse().ok()?))
            })
            .collect();
        let mut teclas = HashMap::new();
        for parte in simbolos.split("key <").skip(1) {
            let Some((nombre, resto)) = parte.split_once('>') else { continue };
            let (Some(&codigo), Some(cuerpo)) = (codigos.get(nombre), resto.split("};").next())
            else {
                continue;
            };
            teclas.insert(codigo, grupos(cuerpo));
        }
        Self(teclas)
    }

    /// `codigo` es el de XKB: ocho más que el del kernel.
    pub fn tecla(&self, codigo: u32, grupo: u32, mayusculas: bool) -> Option<Tecla> {
        if let Some(t) = numerico(codigo.checked_sub(8)?) {
            return Some(t);
        }
        let grupos = self.0.get(&codigo).filter(|g| !g.is_empty())?;
        // Una distribución sin letras latinas, como la rusa, suele venir con otra que sí las tiene.
        let elegido = &grupos[grupo as usize % grupos.len()];
        let en = |g: &Vec<Option<Tecla>>| {
            let nivel = usize::from(mayusculas && g.len() > 1);
            g.get(nivel).copied().flatten().or(g.first().copied().flatten())
        };
        en(elegido).or_else(|| grupos.iter().find_map(en))
    }
}

/// `[ f, F ]`, o `symbols[Group1]= [ f, F ]`, o varios. Lo que sea `actions[…]= […]` no interesa.
fn grupos(cuerpo: &str) -> Vec<Vec<Option<Tecla>>> {
    let (mut grupos, mut interesa, mut resto) = (Vec::new(), true, cuerpo);
    while let Some(abre) = resto.find('[') {
        let antes = resto[..abre].trim_end();
        let Some(largo) = resto[abre..].find(']') else { break };
        let adentro = &resto[abre + 1..abre + largo];
        let sigue = &resto[abre + largo + 1..];
        if sigue.trim_start().starts_with('=') {
            interesa = antes.ends_with("symbols");
        } else {
            if interesa {
                grupos.push(adentro.split(',').map(|s| por_nombre(s.trim())).collect());
            }
            interesa = true;
        }
        resto = sigue;
    }
    grupos
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const MAPA: &str = r#"xkb_keymap {
xkb_keycodes "(unnamed)" {
	minimum = 8;
	<ESC>                = 9;
	<AE01>               = 10;
	<AC04>               = 41;
	<AD04>               = 27;
	<KPAD>               = 86;
	<FK11>               = 95;
	indicator 1 = "Caps Lock";
	alias <ALGR>         = <RALT>;
};
xkb_types "(unnamed)" { type "ONE_LEVEL" { modifiers= none; map[none]= 1; }; };
xkb_symbols "(unnamed)" {
	name[Group1]="French";
	key <ESC>                {	[          Escape ] };
	key <AE01>               {	[       ampersand,               1 ] };
	key <AC04>               {
		type= "ALPHABETIC",
		symbols[Group1]= [               f,               F ],
		symbols[Group2]= [     Cyrillic_a,      Cyrillic_A ]
	};
	key <AD04>               {	[      Cyrillic_ka ], [ r, R ] };
	key <FK11>               {
		type= "CTRL+ALT",
		symbols[Group1]= [ F11, F11 ],
		actions[Group1]= [ NoAction(), SwitchScreen(screen=11,!same) ]
	};
	modifier_map Shift { <LFSH> };
};
};"#;

    #[test]
    fn lee_la_distribucion_que_manda_wayland() {
        let d = Distribucion::leer(MAPA);
        let l = |c| Some(Tecla::Letra(c));
        assert_eq!(d.tecla(9, 0, false), Some(Tecla::Escape));
        assert_eq!((d.tecla(10, 0, true), d.tecla(10, 0, false)), (l('1'), None));
        assert_eq!((d.tecla(41, 0, false), d.tecla(41, 0, true)), (l('f'), l('f')));
        assert_eq!(d.tecla(41, 1, false), l('f'), "en otro idioma vale la letra latina");
        assert_eq!(d.tecla(27, 0, false), l('r'));
        assert_eq!(d.tecla(95, 0, false), Some(Tecla::F11));
        assert_eq!(d.tecla(86, 0, false), l('+'));
        assert_eq!(d.tecla(200, 0, false), None);
        assert_eq!(d.tecla(3, 0, false), None);
    }

    #[test]
    fn no_se_rompe_con_cualquier_cosa() {
        for i in (0..MAPA.len()).step_by(7).filter(|i| MAPA.is_char_boundary(*i)) {
            _ = Distribucion::leer(&MAPA[..i]).tecla(41, 7, true);
            _ = Distribucion::leer(&MAPA[i..]).tecla(41, 7, true);
        }
        _ = Distribucion::leer("> = 5; xkb_symbols key <A> { [[]]]= [ }; key <");
    }

    #[test]
    fn los_numeros_de_x11() {
        assert_eq!(por_numero(0x46), Some(Tecla::Letra('f')));
        assert_eq!(por_numero(0xff53), Some(Tecla::Siguiente));
        assert_eq!(por_numero(0xffe1), None);
    }
}
