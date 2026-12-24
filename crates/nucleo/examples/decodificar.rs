//! Mide decodificación y reducción por separado: `decodificar foto.jpg [ancho alto]`.
use std::time::Instant;
use zas_nucleo::*;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let jpeg = std::fs::read(&args[0]).expect("no se pudo leer el archivo");
    let lado = |i: usize, d| args.get(i).map_or(d, |v: &String| v.parse().expect("número"));
    let (w, h) = (lado(1, 1920), lado(2, 1080));
    let (ow, oh) = dimensiones(&jpeg).unwrap();
    println!("{ow}×{oh}, {:.1} MB, pantalla {w}×{h}", jpeg.len() as f64 / 1e6);
    for f in [Factores::Ninguno, Factores::Potencias, Factores::Octavos] {
        let mut t: Vec<(f64, f64)> = Vec::new();
        let mut tam = (0, 0);
        for _ in 0..15 {
            let a = Instant::now();
            let m = decodificar_para(&jpeg, w, h, f).unwrap();
            let b = Instant::now();
            let (fw, fh) = encajar(ow, oh, w, h);
            std::hint::black_box(reducir(&m, fw, fh));
            t.push(((b - a).as_secs_f64() * 1e3, b.elapsed().as_secs_f64() * 1e3));
            tam = (m.ancho, m.alto);
        }
        t.sort_by(|a, b| a.0.total_cmp(&b.0));
        let d = t[7].0;
        t.sort_by(|a, b| a.1.total_cmp(&b.1));
        println!(
            "{:<10} a {:>4}×{:<4}  decodificar {d:6.1} ms  reducir {:5.1} ms",
            format!("{f:?}"),
            tam.0,
            tam.1,
            t[7].1
        );
    }
}
