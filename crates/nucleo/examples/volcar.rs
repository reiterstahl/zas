//! Para comparar con otros programas: por cada foto de la entrada estándar, escribe en la salida una
//! línea con el tamaño y los píxeles BGRX. Con `0 0`, a escala real: `volcar ancho alto`.
use std::io::{BufRead, Write};
use zas_nucleo::*;

fn main() {
    let lado = |n| std::env::args().nth(n).and_then(|v| v.parse().ok()).expect("volcar ancho alto");
    let destino = match (lado(1), lado(2)) {
        (0, 0) => (100_000, 100_000),
        d => d,
    };
    let mut salida = std::io::stdout().lock();
    for ruta in std::io::stdin().lock().lines() {
        match abrir(ruta.unwrap().as_ref(), destino, marca::TINTA, nucleos()) {
            Ok(f) => {
                writeln!(salida, "{} {}", f.mapa.ancho, f.mapa.alto).unwrap();
                salida.write_all(&f.mapa.bgrx).unwrap();
            }
            Err(e) => writeln!(salida, "error {e:?}").unwrap(),
        }
        salida.flush().unwrap();
    }
}
