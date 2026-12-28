//! Mide cuánto tarda cualquier visor de Linux en mostrar una foto, visto desde afuera.
//!
//! Lanza el visor con la foto y mira la pantalla de X11 hasta que aparece el bloque magenta de las
//! fotos de prueba. No le pregunta nada al visor.
//!
//! `medir-linux corridas salida "Nombre=comando con opciones"... foto.jpg...`

#[cfg(target_os = "linux")]
#[path = "../tiempos.rs"]
#[allow(dead_code)]
mod tiempos;

#[cfg(target_os = "linux")]
fn main() {
    if let Err(e) = linux::ejecutar() {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Este medidor es para Linux.");
}

#[cfg(target_os = "linux")]
mod linux {
    use crate::tiempos::reloj;
    use std::collections::BTreeMap;
    use std::error::Error;
    use std::os::unix::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::Duration;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, ImageFormat, Window};
    use x11rb::rust_connection::RustConnection;

    type R<T> = Result<T, Box<dyn Error>>;

    const LIMITE: f64 = 15_000.0;
    /// Parte del ancho que tiene que ser magenta para dar la foto por visible.
    const MINIMO: f64 = 0.05;
    const PAUSA: Duration = Duration::from_millis(250);

    struct Pantalla {
        con: RustConnection,
        raiz: Window,
        ancho: u16,
        alto: i16,
    }

    impl Pantalla {
        fn nueva() -> R<Self> {
            let (con, n) = x11rb::connect(None)?;
            let p = &con.setup().roots[n];
            let (raiz, ancho, alto) = (p.root, p.width_in_pixels, p.height_in_pixels as i16);
            Ok(Self { con, raiz, ancho, alto })
        }

        /// Qué parte del ancho es magenta. Mira varias filas, porque cada visor pone su ventana en
        /// otro lugar, y se queda con la mayor.
        fn parte(&self) -> R<f64> {
            const FILAS: i16 = 12;
            let pedidas: Result<Vec<_>, _> = (1..FILAS)
                .map(|i| {
                    let y = self.alto / FILAS * i;
                    self.con.get_image(ImageFormat::Z_PIXMAP, self.raiz, 0, y, self.ancho, 1, !0)
                })
                .collect();
            let mut mayor = 0;
            for p in pedidas? {
                let fila = p.reply()?.data;
                let puntos = fila.as_chunks::<4>().0;
                let magenta = puntos.iter().filter(|p| p[0] > 190 && p[1] < 90 && p[2] > 190);
                mayor = mayor.max(magenta.count());
            }
            Ok(mayor as f64 / self.ancho as f64)
        }
    }

    pub fn ejecutar() -> R<()> {
        let mut args = std::env::args().skip(1);
        let corridas: usize = args.next().ok_or("faltan las corridas")?.parse()?;
        let salida = PathBuf::from(args.next().ok_or("falta la carpeta de salida")?);
        std::fs::create_dir_all(&salida)?;
        let (mut visores, mut fotos) = (Vec::new(), Vec::new());
        for a in args {
            match a.split_once('=') {
                Some((nombre, orden)) => visores.push((nombre.to_string(), orden.to_string())),
                None => fotos.push(std::fs::canonicalize(&a)?),
            }
        }
        let pantalla = Pantalla::nueva()?;
        let desde = reloj();
        for _ in 0..50 {
            pantalla.parte()?;
        }
        println!("Mirar la pantalla tarda {:.2} ms.", (reloj() - desde) / 50.0);

        let mut medidas: BTreeMap<(usize, usize), Vec<f64>> = BTreeMap::new();
        let mut csv = String::from("foto;visor;corrida;ms\n");
        for (f, foto) in fotos.iter().enumerate() {
            std::fs::read(foto)?;
            // La primera apertura de cada visor no cuenta: carga el programa desde el disco.
            for corrida in 0..=corridas {
                for i in 0..visores.len() {
                    let v = (i + corrida) % visores.len();
                    let (nombre, orden) = &visores[v];
                    let Some(ms) = medir(&pantalla, nombre, orden, foto, corrida, &salida)? else {
                        println!("{} · {corrida} · {nombre}: no apareció", corto(foto));
                        continue;
                    };
                    csv += &format!("{};{nombre};{corrida};{ms:.2}\n", corto(foto));
                    if corrida > 0 {
                        medidas.entry((f, v)).or_default().push(ms);
                    }
                }
            }
        }
        let mut filas: Vec<_> = medidas.into_iter().collect();
        for (_, t) in &mut filas {
            t.sort_by(f64::total_cmp);
        }
        filas.sort_by(|((f, _), a), ((g, _), b)| {
            f.cmp(g).then(a[a.len() / 2].total_cmp(&b[b.len() / 2]))
        });
        let mut resumen = String::from("| Foto | Visor | Mediana | Mínimo | Máximo | Vistas |\n");
        resumen += "|---|---|---:|---:|---:|---:|\n";
        for ((f, v), t) in &filas {
            resumen += &format!(
                "| {} | {} | {:.1} | {:.1} | {:.1} | {}/{corridas} |\n",
                corto(&fotos[*f]),
                visores[*v].0,
                t[t.len() / 2],
                t[0],
                t[t.len() - 1],
                t.len()
            );
        }
        println!("\n{resumen}");
        std::fs::write(salida.join("medidas.csv"), csv)?;
        std::fs::write(salida.join("resumen.md"), resumen)?;
        Ok(())
    }

    fn corto(foto: &Path) -> String {
        foto.file_stem().unwrap_or_default().to_string_lossy().into_owned()
    }

    fn medir(
        pantalla: &Pantalla,
        nombre: &str,
        orden: &str,
        foto: &Path,
        corrida: usize,
        salida: &Path,
    ) -> R<Option<f64>> {
        let limpia = reloj();
        while pantalla.parte()? > 0.0 {
            if reloj() - limpia > 5_000.0 {
                return Err("la foto anterior sigue en pantalla".into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(PAUSA);
        let mut partes = orden.split_whitespace();
        let mut c = Command::new(partes.next().ok_or("falta el comando")?);
        c.args(partes);
        if nombre.starts_with("Zas") {
            c.arg("--tiempos").arg(salida.join(format!("{nombre}-{}-{corrida}.txt", corto(foto))));
        }
        // En su propio grupo, para cerrar también lo que lance.
        c.arg(foto).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        c.process_group(0);
        let inicio = reloj();
        let mut hijo = c.env("ZAS_LANZADO", inicio.to_string()).spawn()?;
        let mut visto = None;
        while visto.is_none() && reloj() - inicio < LIMITE {
            if pantalla.parte()? >= MINIMO {
                visto = Some(reloj() - inicio);
            }
        }
        if corrida == 0 {
            std::thread::sleep(Duration::from_millis(300));
            let captura = salida.join(format!("{nombre}-{}.png", corto(foto)));
            _ = Command::new("import").args(["-window", "root"]).arg(captura).status();
        }
        unsafe { libc::kill(-(hijo.id() as i32), libc::SIGKILL) };
        hijo.wait()?;
        Ok(visto)
    }
}
