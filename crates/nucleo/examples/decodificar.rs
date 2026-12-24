//! Mide cada etapa de abrir una foto: `decodificar foto [ancho alto]`.
use zas_nucleo::*;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let lado = |i: usize, d| args.get(i).map_or(d, |v: &String| v.parse().expect("número"));
    let destino = (lado(1, 1920), lado(2, 1080));
    let ruta = std::path::Path::new(&args[0]);
    let mut t: Vec<[f64; 4]> = (0..15)
        .map(|_| {
            let e = abrir(ruta, destino, marca::TINTA).unwrap().etapas;
            let ms = [e.leer, e.decodificar, e.ajustar].map(|d| d.as_secs_f64() * 1e3);
            [ms.iter().sum(), ms[0], ms[1], ms[2]]
        })
        .collect();
    t.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let [total, leer, decodificar, ajustar] = t[7];
    println!(
        "{}: {total:.1} ms (leer {leer:.1}, decodificar {decodificar:.1}, ajustar {ajustar:.1})",
        ruta.display()
    );
}
