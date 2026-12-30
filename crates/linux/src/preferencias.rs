//! Lo que Zas recuerda entre una vez y otra, en `~/.config/zas/preferencias`: un renglón por cosa.

use std::path::PathBuf;
use zas_nucleo::marca::TINTA;

/// Cómo aparece una foto nueva.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AlAbrir {
    Ultima,
    Completa,
    Ventana,
}

pub const MODOS: [(AlAbrir, &str); 3] =
    [(AlAbrir::Ultima, "ultima"), (AlAbrir::Completa, "completa"), (AlAbrir::Ventana, "ventana")];

fn archivo() -> Option<PathBuf> {
    let carpeta =
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|c| c.is_absolute());
    let carpeta =
        carpeta.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
    Some(carpeta.join("zas/preferencias"))
}

fn buscar<'a>(texto: &'a str, nombre: &str) -> Option<&'a str> {
    texto.lines().find_map(|r| r.split_once('=').filter(|r| r.0 == nombre).map(|r| r.1.trim()))
}

fn cambiar(texto: &str, nombre: &str, valor: &str) -> String {
    let otras = texto.lines().filter(|r| r.split_once('=').is_none_or(|r| r.0 != nombre));
    otras.chain([&*format!("{nombre}={valor}")]).map(|r| format!("{r}\n")).collect()
}

fn leer(nombre: &str) -> Option<String> {
    Some(buscar(&std::fs::read_to_string(archivo()?).ok()?, nombre)?.into())
}

/// Si no se puede guardar, la próxima vez empieza como siempre: no vale la pena molestar por eso.
fn guardar(nombre: &str, valor: &str) {
    let Some(a) = archivo() else { return };
    let antes = std::fs::read_to_string(&a).unwrap_or_default();
    if buscar(&antes, nombre) == Some(valor) {
        return;
    }
    if let Some(c) = a.parent() {
        _ = std::fs::create_dir_all(c);
    }
    // Se reemplaza de una vez: si algo falla en el medio, queda la anterior.
    let nueva = a.with_extension(format!("{}", std::process::id()));
    if std::fs::write(&nueva, cambiar(&antes, nombre, valor)).is_ok() {
        _ = std::fs::rename(&nueva, &a);
    }
}

pub fn al_abrir() -> AlAbrir {
    let v = leer("al-abrir");
    MODOS.iter().find(|m| Some(m.1) == v.as_deref()).map_or(AlAbrir::Ultima, |m| m.0)
}

pub fn guardar_al_abrir(modo: AlAbrir) {
    if let Some(m) = MODOS.iter().find(|m| m.0 == modo) {
        guardar("al-abrir", m.1);
    }
}

/// ¿Toca abrir la foto en una ventana y no a pantalla completa?
pub fn abrir_en_ventana() -> bool {
    match al_abrir() {
        AlAbrir::Ultima => leer("modo-ventana").as_deref() == Some("si"),
        AlAbrir::Completa => false,
        AlAbrir::Ventana => true,
    }
}

pub fn guardar_modo_ventana(si: bool) {
    guardar("modo-ventana", if si { "si" } else { "no" });
}

/// ¿Se repiten las animaciones? Nada si cada imagen hace lo suyo.
pub fn repetir() -> Option<bool> {
    match leer("repetir-animacion")?.as_str() {
        "si" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

pub fn guardar_repetir(si: Option<bool>) {
    guardar("repetir-animacion", si.map_or("segun-la-imagen", |s| if s { "si" } else { "no" }));
}

/// Lo que hay alrededor de la foto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aspecto {
    pub color: [u8; 3],
    /// De 0, opaco, a 90 por ciento.
    pub transparencia: u8,
}

impl Default for Aspecto {
    fn default() -> Self {
        Self { color: TINTA, transparencia: 0 }
    }
}

/// `16181d`, con o sin `#` adelante.
pub fn de_hexa(t: &str) -> Option<[u8; 3]> {
    let t = t.trim_start_matches('#');
    let sirve = t.len() == 6 && t.bytes().all(|b| b.is_ascii_hexdigit());
    let n = u32::from_str_radix(t, 16).ok().filter(|_| sirve)?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub fn aspecto() -> Aspecto {
    let fabrica = Aspecto::default();
    let transparencia = leer("transparencia").and_then(|t| t.parse().ok());
    Aspecto {
        color: leer("color-fondo").and_then(|t| de_hexa(&t)).unwrap_or(fabrica.color),
        transparencia: transparencia.unwrap_or(0).min(90),
    }
}

pub fn guardar_aspecto(a: Aspecto) {
    let [r, g, b] = a.color;
    guardar("color-fondo", &format!("{r:02x}{g:02x}{b:02x}"));
    guardar("transparencia", &a.transparencia.to_string());
}

/// Encendido solo si alguien lo pidió.
pub fn efecto() -> bool {
    leer("efecto-apertura").as_deref() == Some("si")
}

pub fn guardar_efecto(si: bool) {
    guardar("efecto-apertura", if si { "si" } else { "no" });
}

/// Izquierda, arriba, ancho y alto. X11 y Wayland usan medidas distintas, cada uno guarda la suya.
pub fn lugar(de: &str) -> Option<[i32; 4]> {
    let n: Vec<i32> = leer(de)?.split(' ').filter_map(|n| n.parse().ok()).collect();
    n.try_into().ok().filter(|[_, _, w, h]: &[i32; 4]| *w > 0 && *h > 0)
}

pub fn guardar_lugar(de: &str, [x, y, w, h]: [i32; 4]) {
    guardar(de, &format!("{x} {y} {w} {h}"));
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cambia_una_y_respeta_las_demas() {
        let t = cambiar("", "a", "1");
        let t = cambiar(&t, "ab", "2 3");
        let t = cambiar(&t, "a", "4");
        assert_eq!(
            (buscar(&t, "a"), buscar(&t, "ab"), buscar(&t, "b")),
            (Some("4"), Some("2 3"), None)
        );
        assert_eq!(t.lines().count(), 2);
        assert_eq!(cambiar("algo suelto", "a", "1"), "algo suelto\na=1\n");
    }

    #[test]
    fn lee_un_color() {
        assert_eq!((de_hexa("16181d"), de_hexa("#FFffFF")), (Some(TINTA), Some([255; 3])));
        assert_eq!((de_hexa("fff"), de_hexa("+1618d"), de_hexa("")), (None, None, None));
    }
}
