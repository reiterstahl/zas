//! Lo que Zas recuerda entre una vez y otra, en `~/.config/zas/preferencias`: un renglón por cosa.

use std::path::PathBuf;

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
}
