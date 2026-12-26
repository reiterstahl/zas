//! Mide cuánto tarda cualquier visor de macOS en mostrar una foto, visto desde afuera.
//!
//! Le pide a macOS que abra la foto, igual que el Finder, y mira la pantalla hasta que aparece el
//! bloque magenta de las fotos de prueba.
//!
//! `medir-mac corridas salida Nombre=/ruta/Visor.app... foto.jpg...`

#[cfg(target_os = "macos")]
fn main() {
    if let Err(e) = mac::ejecutar() {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Este medidor es para macOS.");
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2_app_kit::*;
    use objc2_core_foundation::*;
    use objc2_core_graphics::*;
    use objc2_foundation::*;
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, Instant};

    const LIMITE: Duration = Duration::from_secs(20);
    const PAUSA: Duration = Duration::from_millis(600);
    const COLUMNAS: usize = 96;
    /// Columnas magenta que hacen falta para dar la foto por visible.
    const MINIMO: usize = 5;

    pub fn ejecutar() -> Result<(), String> {
        let mut args = std::env::args().skip(1);
        let corridas: usize =
            args.next().and_then(|n| n.parse().ok()).ok_or("faltan las corridas")?;
        let salida = PathBuf::from(args.next().ok_or("falta la carpeta de salida")?);
        std::fs::create_dir_all(&salida).map_err(|e| e.to_string())?;
        // Los visores arrancan en otra carpeta: la ruta de las etapas tiene que ir completa.
        let salida = std::fs::canonicalize(salida).map_err(|e| e.to_string())?;
        let (mut visores, mut fotos) = (Vec::new(), Vec::new());
        for a in args {
            match a.split_once('=') {
                Some((nombre, app)) => visores.push((nombre.to_string(), app.to_string())),
                None => fotos.push(std::fs::canonicalize(&a).map_err(|e| format!("{a}: {e}"))?),
            }
        }

        let pantalla = Pantalla::nueva();
        let costo = pantalla.costo()?;
        println!("Mirar la pantalla tarda {costo:.1} ms.");
        let mut medidas: BTreeMap<(usize, usize), Vec<f64>> = BTreeMap::new();
        let mut csv = String::from("foto;visor;corrida;ms\n");
        for (f, foto) in fotos.iter().enumerate() {
            std::fs::read(foto).map_err(|e| e.to_string())?;
            // La primera apertura de cada visor no cuenta: carga el programa desde el disco.
            for corrida in 0..=corridas {
                for i in 0..visores.len() {
                    let v = (i + corrida) % visores.len();
                    let (nombre, app) = &visores[v];
                    let ms = medir(&pantalla, nombre, app, foto, corrida, &salida)?;
                    let visto = ms.map_or("no apareció".into(), |t| format!("{t:.1} ms"));
                    println!("{} · {corrida} · {nombre}: {visto}", corto(foto));
                    if let Some(ms) = ms {
                        csv += &format!("{};{nombre};{corrida};{ms:.2}\n", corto(foto));
                        if corrida > 0 {
                            medidas.entry((f, v)).or_default().push(ms);
                        }
                    }
                }
            }
        }

        let mut resumen = String::from("| Foto | Visor | Mediana | Mínimo | Máximo | Vistas |\n");
        resumen += "|---|---|---:|---:|---:|---:|\n";
        for ((f, v), t) in &mut medidas {
            t.sort_by(f64::total_cmp);
            resumen += &format!(
                "| {} | {} | {:.0} ms | {:.0} | {:.0} | {}/{corridas} |\n",
                corto(&fotos[*f]),
                visores[*v].0,
                t[t.len() / 2],
                t[0],
                t[t.len() - 1],
                t.len()
            );
        }
        println!("\n{resumen}");
        std::fs::write(salida.join("medidas.csv"), csv).map_err(|e| e.to_string())?;
        std::fs::write(salida.join("resumen.md"), resumen).map_err(|e| e.to_string())
    }

    fn corto(foto: &Path) -> String {
        foto.file_stem().unwrap_or_default().to_string_lossy().into_owned()
    }

    fn medir(
        pantalla: &Pantalla,
        nombre: &str,
        app: &str,
        foto: &Path,
        corrida: usize,
        salida: &Path,
    ) -> Result<Option<f64>, String> {
        let limpia = Instant::now();
        while pantalla.magenta()? {
            if limpia.elapsed() > Duration::from_secs(5) {
                return Err("la foto anterior sigue en pantalla".into());
            }
        }
        std::thread::sleep(PAUSA);

        let etapas = salida.join(format!("etapas-{nombre}-{}-{corrida}.txt", corto(foto)));
        let abrir = NSWorkspaceOpenConfiguration::configuration();
        if nombre.starts_with("Zas") {
            abrir.setArguments(&NSArray::from_retained_slice(&[
                NSString::from_str("-ZasTiempos"),
                NSString::from_str(&etapas.to_string_lossy()),
            ]));
        }
        let url = |p: &str| NSURL::fileURLWithPath(&NSString::from_str(p));
        let fotos = NSArray::from_retained_slice(&[url(&foto.to_string_lossy())]);
        let app_url = url(app);

        let inicio = Instant::now();
        NSWorkspace::sharedWorkspace()
            .openURLs_withApplicationAtURL_configuration_completionHandler(
                &fotos, &app_url, &abrir, None,
            );
        let mut visto = None;
        while visto.is_none() && inicio.elapsed() < LIMITE {
            if pantalla.magenta()? {
                visto = Some(inicio.elapsed().as_secs_f64() * 1e3);
            }
        }
        if corrida == 0 || visto.is_none() {
            std::thread::sleep(Duration::from_millis(700));
            let captura = salida.join(format!("{nombre}-{}-{corrida}.png", corto(foto)));
            _ = Command::new("screencapture").arg("-x").arg(captura).status();
        }
        _ = Command::new("pkill").arg("-f").arg(format!("{app}/Contents/MacOS/")).status();
        Ok(visto)
    }

    /// Una franja fina a mitad de altura, de lado a lado.
    struct Pantalla {
        id: CGDirectDisplayID,
        franja: CGRect,
    }

    impl Pantalla {
        fn nueva() -> Self {
            let id = CGMainDisplayID();
            let todo = CGDisplayBounds(id);
            let franja = CGRect {
                origin: CGPoint { x: 0.0, y: (todo.size.height / 2.0).floor() },
                size: CGSize { width: todo.size.width, height: 2.0 },
            };
            Self { id, franja }
        }

        fn costo(&self) -> Result<f64, String> {
            let inicio = Instant::now();
            for _ in 0..20 {
                self.magenta()?;
            }
            Ok(inicio.elapsed().as_secs_f64() * 1e3 / 20.0)
        }

        #[allow(deprecated)] // ScreenCaptureKit avisa por cuadros; para medir alcanza con mirar.
        fn magenta(&self) -> Result<bool, String> {
            let imagen = CGDisplayCreateImageForRect(self.id, self.franja)
                .ok_or("macOS no deja mirar la pantalla")?;
            let ancho = CGImage::width(Some(&imagen));
            let datos = CGDataProvider::data(CGImage::data_provider(Some(&imagen)).as_deref())
                .ok_or("la captura vino vacía")?;
            let bytes = unsafe { datos.as_bytes_unchecked() };
            let puntos = (0..COLUMNAS)
                .filter_map(|c| bytes.get((c * ancho / COLUMNAS) * 4..)?.first_chunk::<4>())
                .filter(|p| p[0] > 190 && p[1] < 90 && p[2] > 190)
                .count();
            Ok(puntos >= MINIMO)
        }
    }
}
