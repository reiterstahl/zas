use std::cmp::Ordering;
use std::path::{Path, PathBuf};

pub const EXTENSIONES: [&str; 13] = [
    "jpg", "jpeg", "jpe", "jfif", "png", "webp", "gif", "bmp", "heic", "heif", "hif", "avif", "svg",
];

/// Las imágenes de una carpeta, en el orden en que las muestra el Explorador por nombre.
pub struct Galeria {
    rutas: Vec<PathBuf>,
    actual: usize,
}

impl Galeria {
    /// Solo la foto abierta, hasta que se termine de leer la carpeta.
    pub fn de_una(ruta: PathBuf) -> Self {
        Self { rutas: vec![ruta], actual: 0 }
    }

    /// Lee la carpeta de `ruta`. Si no se puede, queda la foto sola.
    pub fn de_carpeta(ruta: &Path) -> Self {
        let mut rutas: Vec<PathBuf> = ruta
            .parent()
            .and_then(|c| std::fs::read_dir(c).ok())
            .into_iter()
            .flatten()
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| es_imagen(p))
            .collect();
        // El archivo abierto entra siempre, aunque tenga una extensión rara.
        if !rutas.iter().any(|p| p == ruta) {
            rutas.push(ruta.to_path_buf());
        }
        rutas.sort_by_cached_key(|p| clave(p));
        let actual = rutas.iter().position(|p| p == ruta).unwrap_or(0);
        Self { rutas, actual }
    }

    pub fn actual(&self) -> &Path {
        &self.rutas[self.actual]
    }

    /// Posición para mostrar, desde 1, y total.
    pub fn posicion(&self) -> (usize, usize) {
        (self.actual + 1, self.rutas.len())
    }

    /// Avanza o retrocede dando la vuelta en los extremos. `false` si no hay a dónde ir.
    pub fn mover(&mut self, pasos: isize) -> bool {
        let nuevo = self.a_distancia(pasos);
        std::mem::replace(&mut self.actual, nuevo) != nuevo
    }

    pub fn ir_al_extremo(&mut self, final_: bool) -> bool {
        let nuevo = if final_ { self.rutas.len() - 1 } else { 0 };
        std::mem::replace(&mut self.actual, nuevo) != nuevo
    }

    /// La actual y sus vecinas, por orden de urgencia según hacia dónde se viene avanzando.
    pub fn cercanas(&self, hacia: isize) -> Vec<PathBuf> {
        let mut lista: Vec<PathBuf> = Vec::new();
        for pasos in [0, hacia, 2 * hacia, -hacia] {
            let p = &self.rutas[self.a_distancia(pasos)];
            if !lista.contains(p) {
                lista.push(p.clone());
            }
        }
        lista
    }

    fn a_distancia(&self, pasos: isize) -> usize {
        (self.actual as isize + pasos).rem_euclid(self.rutas.len() as isize) as usize
    }
}

fn es_imagen(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONES.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Trozo de un nombre: los números se comparan por valor, así foto2 va antes que foto10.
#[derive(PartialEq, Eq)]
enum Trozo {
    Numero(String),
    Texto(String),
}

impl Ord for Trozo {
    fn cmp(&self, otro: &Self) -> Ordering {
        match (self, otro) {
            // Sin ceros a la izquierda, más cifras es un número mayor.
            (Trozo::Numero(a), Trozo::Numero(b)) => a.len().cmp(&b.len()).then_with(|| a.cmp(b)),
            (Trozo::Texto(a), Trozo::Texto(b)) => a.cmp(b),
            (Trozo::Numero(_), Trozo::Texto(_)) => Ordering::Less,
            (Trozo::Texto(_), Trozo::Numero(_)) => Ordering::Greater,
        }
    }
}

impl PartialOrd for Trozo {
    fn partial_cmp(&self, otro: &Self) -> Option<Ordering> {
        Some(self.cmp(otro))
    }
}

/// El nombre completo al final desempata entre «foto1» y «foto01».
fn clave(ruta: &Path) -> (Vec<Trozo>, PathBuf) {
    let nombre = ruta.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let mut trozos: Vec<Trozo> = Vec::new();
    for c in nombre.chars() {
        match (trozos.last_mut(), c.is_ascii_digit()) {
            (Some(Trozo::Numero(n)), true) => {
                if n == "0" {
                    n.clear();
                }
                n.push(c);
            }
            (Some(Trozo::Texto(t)), false) => t.push(c),
            (_, true) => trozos.push(Trozo::Numero(c.into())),
            (_, false) => trozos.push(Trozo::Texto(c.into())),
        }
    }
    (trozos, ruta.to_path_buf())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn ordena_como_el_explorador_y_da_la_vuelta() {
        let dir = std::env::temp_dir().join(format!("zas-galeria-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["foto10.jpg", "Foto2.JPG", "foto1.png", "foto002.gif", "notas.txt", "b.webp"] {
            std::fs::write(dir.join(n), b"").unwrap();
        }
        let mut g = Galeria::de_carpeta(&dir.join("foto10.jpg"));
        let nombres: Vec<_> =
            g.rutas.iter().map(|p| p.file_name().unwrap().to_str().unwrap()).collect();
        assert_eq!(nombres, ["b.webp", "foto1.png", "foto002.gif", "Foto2.JPG", "foto10.jpg"]);
        assert_eq!(g.posicion(), (5, 5));
        assert!(g.mover(1));
        assert_eq!(g.actual(), dir.join("b.webp"));
        assert!(g.mover(-1));
        assert_eq!(g.posicion(), (5, 5));
        assert_eq!(g.cercanas(1).len(), 4);
        assert!(g.ir_al_extremo(false) && !g.ir_al_extremo(false));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn una_foto_sola_no_se_mueve_ni_se_repite() {
        let mut g = Galeria::de_carpeta(Path::new("/no/existe/rara.dat"));
        assert_eq!(g.posicion(), (1, 1));
        assert!(!g.mover(1));
        assert_eq!(g.cercanas(-1).len(), 1);
    }

    #[test]
    fn se_registran_las_mismas_extensiones() {
        let instalador = include_str!("../../../instalador/zas.nsi");
        let tienda = include_str!("../../../tienda/AppxManifest.xml");
        let mut leidas = EXTENSIONES.to_vec();
        leidas.sort();
        for (guion, antes, despues) in
            [(instalador, "!insertmacro ${ACCION} \"", '"'), (tienda, "<uap:FileType>.", '<')]
        {
            let mut registradas: Vec<&str> = guion
                .lines()
                .filter_map(|l| l.trim().strip_prefix(antes))
                .filter_map(|l| l.split(despues).next())
                .collect();
            registradas.sort();
            assert_eq!(registradas, leidas);
        }
    }
}
