//! La lista de fuentes instaladas. Hay que abrir cada una para saber su nombre: con mil fuentes, de a
//! una y recién encendida la computadora, son segundos. Por eso se reparten entre varios hilos.

use resvg::usvg::fontdb::{Database, FaceInfo};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

const MAX_NIVELES: u8 = 8;

pub(super) fn del_sistema() -> Database {
    let mut rutas = Vec::new();
    for carpeta in carpetas() {
        buscar(&carpeta, 0, &mut rutas);
    }
    let mut todas = leer(&rutas);
    if !cfg!(any(windows, target_os = "macos")) {
        nombrar_genericas(&mut todas);
    }
    todas
}

/// «sans-serif» y las demás no son fuentes, sino un pedido. En Windows y en Mac, Arial y sus pares
/// siempre están; en Linux depende de la distribución.
fn nombrar_genericas(todas: &mut Database) {
    let familias: std::collections::HashSet<String> =
        todas.faces().flat_map(|c| c.families.iter().map(|f| f.0.clone())).collect();
    let primera = |de: &[&str]| de.iter().find(|f| familias.contains(**f)).map(|f| f.to_string());
    const SANS: [&str; 10] = [
        "Noto Sans",
        "Adwaita Sans",
        "Cantarell",
        "Ubuntu",
        "Ubuntu Sans",
        "Liberation Sans",
        "Arimo",
        "DejaVu Sans",
        "FreeSans",
        "Arial",
    ];
    const SERIF: [&str; 7] = [
        "Noto Serif",
        "Liberation Serif",
        "Tinos",
        "DejaVu Serif",
        "FreeSerif",
        "Times New Roman",
        "Noto Sans",
    ];
    const FIJA: [&str; 9] = [
        "Noto Sans Mono",
        "Adwaita Mono",
        "Ubuntu Mono",
        "Ubuntu Sans Mono",
        "Liberation Mono",
        "Cousine",
        "DejaVu Sans Mono",
        "FreeMono",
        "Courier New",
    ];
    // Con cualquier letra se entiende mejor que sin ninguna.
    let alguna = || todas.faces().next().and_then(|c| Some(c.families.first()?.0.clone()));
    let sans = primera(&SANS).or_else(alguna);
    let serif = primera(&SERIF).or_else(|| sans.clone());
    let fija = primera(&FIJA).or_else(|| sans.clone());
    if let Some(f) = sans {
        todas.set_cursive_family(f.clone());
        todas.set_fantasy_family(f.clone());
        todas.set_sans_serif_family(f);
    }
    if let Some(f) = serif {
        todas.set_serif_family(f);
    }
    if let Some(f) = fija {
        todas.set_monospace_family(f);
    }
}

fn carpetas() -> Vec<PathBuf> {
    let de =
        |variable: &str, resto: &str| Some(Path::new(&std::env::var_os(variable)?).join(resto));
    if cfg!(windows) {
        let sistema = de("SYSTEMROOT", "Fonts").unwrap_or_else(|| "C:\\Windows\\Fonts".into());
        let propias = [
            de("USERPROFILE", "AppData\\Local\\Microsoft\\Windows\\Fonts"),
            de("USERPROFILE", "AppData\\Roaming\\Microsoft\\Windows\\Fonts"),
        ];
        [sistema].into_iter().chain(propias.into_iter().flatten()).collect()
    } else if cfg!(target_os = "macos") {
        let mut todas = vec!["/Library/Fonts".into(), "/System/Library/Fonts".into()];
        // Las que macOS baja a pedido.
        for e in std::fs::read_dir("/System/Library/AssetsV2").into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with("com_apple_MobileAsset_Font") {
                todas.push(e.path());
            }
        }
        todas.push("/Network/Library/Fonts".into());
        todas.extend(de("HOME", "Library/Fonts"));
        todas
    } else {
        let mut todas = vec!["/usr/share/fonts".into(), "/usr/local/share/fonts".into()];
        todas.extend(de("HOME", ".fonts"));
        todas.extend(de("HOME", ".local/share/fonts"));
        todas
    }
}

fn buscar(carpeta: &Path, nivel: u8, rutas: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(carpeta).into_iter().flatten().flatten() {
        let (Ok(tipo), ruta) = (e.file_type(), e.path()) else { continue };
        if tipo.is_dir() {
            if nivel < MAX_NIVELES {
                buscar(&ruta, nivel + 1, rutas);
            }
        } else if ruta
            .extension()
            .is_some_and(|x| ["ttf", "ttc", "otf", "otc"].iter().any(|f| x.eq_ignore_ascii_case(f)))
            && (tipo.is_file() || ruta.is_file())
        {
            rutas.push(ruta);
        }
    }
}

/// En el mismo orden de `rutas`: de eso depende cuál se elige cuando hay dos parecidas.
fn leer(rutas: &[PathBuf]) -> Database {
    // Casi todo es esperar al disco: conviene más de un hilo aunque haya pocos núcleos.
    let hilos = crate::nucleos().clamp(4, 16).min(rutas.len());
    let turno = AtomicUsize::new(0);
    let mut caras: Vec<(usize, Vec<FaceInfo>)> = std::thread::scope(|s| {
        let tarea = || {
            let mut leidas = Vec::new();
            loop {
                let i = turno.fetch_add(1, Relaxed);
                let Some(ruta) = rutas.get(i) else { return leidas };
                let mut una = Database::new();
                if una.load_font_file(ruta).is_ok() {
                    leidas.push((i, una.faces().cloned().collect()));
                }
            }
        };
        let hilos: Vec<_> = (0..hilos).map(|_| s.spawn(tarea)).collect();
        hilos.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    caras.sort_unstable_by_key(|c| c.0);
    let mut todas = Database::new();
    for cara in caras.into_iter().flat_map(|c| c.1) {
        todas.push_face_info(cara);
    }
    todas
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Repartir la lectura no cambia qué fuentes hay, ni su orden.
    #[test]
    fn igual_que_de_a_una() {
        let mut rutas = Vec::new();
        carpetas().iter().for_each(|c| buscar(c, 0, &mut rutas));
        let mut de_a_una = Database::new();
        rutas.iter().for_each(|r| _ = de_a_una.load_font_file(r));
        let nombres = |d: &Database| -> Vec<_> {
            d.faces().map(|c| (c.post_script_name.clone(), c.index, c.weight, c.style)).collect()
        };
        assert_eq!(nombres(&leer(&rutas)), nombres(&de_a_una));
        println!("{} fuentes, {} caras", rutas.len(), de_a_una.len());
    }

    #[test]
    fn sin_fuentes_y_con_archivos_que_no_son() {
        assert!(leer(&[]).is_empty());
        assert!(leer(&["/no/existe.ttf".into(), "Cargo.toml".into()]).is_empty());
    }
}
