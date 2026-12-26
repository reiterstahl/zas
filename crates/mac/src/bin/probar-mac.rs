//! Usa Zas como una persona, con teclado y mouse, y comprueba en la pantalla lo que pasó.
//!
//! `probar-mac Zas.app carpeta-con-las-muestras salida`
//!
//! Las fotos de prueba tienen un bloque magenta del 40 % del ancho en el centro: cuánto ocupa en la
//! pantalla dice qué foto se ve y a qué tamaño.

#[cfg(target_os = "macos")]
#[path = "../pantalla.rs"]
mod pantalla;

#[cfg(target_os = "macos")]
fn main() {
    match mac::ejecutar() {
        Ok(0) => {}
        Ok(fallas) => {
            eprintln!("{fallas} fallas");
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Esta prueba es para macOS.");
}

#[cfg(target_os = "macos")]
mod mac {
    use crate::pantalla::Pantalla;
    use objc2_core_foundation::*;
    use objc2_core_graphics::*;
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::{Duration, Instant};

    const F: u16 = 3;
    const R: u16 = 15;
    const UNO: u16 = 18;
    const CERO: u16 = 29;
    const MAS: u16 = 24;
    const ESC: u16 = 53;
    const INICIO: u16 = 115;
    const FIN: u16 = 119;
    const IZQUIERDA: u16 = 123;
    const DERECHA: u16 = 124;

    struct Prueba {
        app: String,
        fotos: PathBuf,
        salida: PathBuf,
        pantalla: Pantalla,
        /// Tamaño de la pantalla, en puntos.
        tamano: CGSize,
        pasos: usize,
        fallas: usize,
    }

    pub fn ejecutar() -> Result<usize, String> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let [app, fotos, salida] = &args[..] else {
            return Err("uso: probar-mac Zas.app carpeta salida".into());
        };
        let entera = |p: &str| std::fs::canonicalize(p).map_err(|e| format!("{p}: {e}"));
        std::fs::create_dir_all(salida).map_err(|e| e.to_string())?;
        let mut p = Prueba {
            app: entera(app)?.to_string_lossy().into_owned(),
            fotos: entera(fotos)?,
            salida: entera(salida)?,
            pantalla: Pantalla::nueva(),
            tamano: CGDisplayBounds(CGMainDisplayID()).size,
            pasos: 0,
            fallas: 0,
        };
        _ = Command::new("defaults").args(["delete", "com.centeran.zas"]).status();
        p.recorrer()?;
        Ok(p.fallas)
    }

    impl Prueba {
        fn recorrer(&mut self) -> Result<(), String> {
            let CGSize { width: ancho, height: alto } = self.tamano;
            // Cuánto ocupa el magenta de una foto ajustada a la pantalla.
            let ajustada = |w: f64, h: f64| 0.4 * w * (ancho / w).min(alto / h) / ancho;
            let (de_3_2, de_4_3, vertical) =
                (ajustada(6000.0, 4000.0), ajustada(4000.0, 3000.0), ajustada(3000.0, 4000.0));
            let centro = (ancho / 2.0, alto / 2.0);
            if std::env::var_os("SOLO_BIENVENIDA").is_some() {
                for vez in 1..=2 {
                    self.lanzar(None)?;
                    std::thread::sleep(Duration::from_millis(2500));
                    self.capturar("bienvenida");
                    for (que, accion) in [("clic", 0), ("otro clic", 0), ("Enter", 1), ("cmd O", 2)]
                    {
                        let antes = self.pantalla.fila()?;
                        match accion {
                            0 => self.clic(centro),
                            1 => self.tecla(36),
                            _ => {
                                for abajo in [true, false] {
                                    let e = CGEvent::new_keyboard_event(None, 31, abajo);
                                    CGEvent::set_flags(e.as_deref(), CGEventFlags::MaskCommand);
                                    mandar(e);
                                }
                            }
                        }
                        std::thread::sleep(Duration::from_secs(5));
                        let cambio = self.pantalla.fila()? != antes;
                        self.anotar(&format!("vuelta {vez}, {que}"), cambio, "");
                        if cambio {
                            break;
                        }
                    }
                    self.investigar();
                    _ = Command::new("pkill").args(["-x", "Zas"]).status();
                    std::thread::sleep(Duration::from_secs(1));
                }
                return Ok(());
            }

            self.abrir("zas-12mp.jpg")?;
            self.ver("abre a pantalla completa", de_4_3)?;
            self.tecla(DERECHA);
            self.ver("derecha: la de 24 MP", de_3_2)?;
            self.tecla(IZQUIERDA);
            self.ver("izquierda: vuelve a la de 12", de_4_3)?;
            self.tecla(IZQUIERDA);
            self.ver("izquierda: la vertical", vertical)?;
            self.tecla(R);
            self.ver("R: la vertical queda acostada", de_4_3)?;
            self.tecla(FIN);
            self.ver("Fin: la última", de_3_2)?;
            self.tecla(INICIO);
            self.ver("Inicio: la primera, otra vez derecha", vertical)?;
            self.tecla(DERECHA);
            self.ver("derecha: la de 12", de_4_3)?;

            self.tecla(UNO);
            self.ver("1: a escala real, todo magenta", 1.0)?;
            self.tecla(CERO);
            self.ver("0: ajustada", de_4_3)?;
            self.tecla(MAS);
            self.ver("+: un paso más cerca", de_4_3 * 1.25)?;
            self.tecla(CERO);
            self.ver("0: ajustada de nuevo", de_4_3)?;
            self.rueda(centro, 1);
            self.ver("rueda: un paso más cerca", de_4_3 * 1.25)?;
            self.rueda(centro, -1);
            self.ver("rueda: un paso más lejos", de_4_3)?;
            self.doble_clic(centro);
            self.ver("doble clic: a escala real", 1.0)?;
            // A escala real el magenta mide 1600 píxeles: se corre hasta que asoma su borde.
            let densidad = self.densidad();
            let sobra = (1600.0 / densidad - ancho) / 2.0;
            self.arrastrar((ancho * 0.1, centro.1), (ancho * 0.9, centro.1));
            self.ver("arrastrar: la foto se corre", 1.0 - (ancho * 0.8 - sobra) / ancho)?;
            self.doble_clic(centro);
            self.ver("doble clic: ajustada", de_4_3)?;

            self.tecla(F);
            let en_ventana = self.ver_menos("F: en ventana", de_4_3 * 0.8)?;
            self.arrastrar(centro, (centro.0 + 60.0, centro.1 + 20.0));
            self.ver("arrastrar: la ventana se mueve entera", en_ventana)?;
            self.tecla(DERECHA);
            self.ver_menos("derecha: también en ventana", de_3_2 * 0.8)?;
            self.tecla(F);
            self.ver("F: a pantalla completa", de_3_2)?;
            self.tecla(INICIO);
            self.ver("Inicio: la vertical", vertical)?;
            self.clic((ancho * 0.04, centro.1));
            let vertical_en_ventana =
                self.ver_menos("clic fuera de la foto: en ventana", vertical * 0.9)?;
            self.tecla(ESC);
            self.cerrada("Esc: se cierra")?;

            self.abrir("zas-24mp.jpg")?;
            self.ver_menos("la próxima abre en ventana", de_3_2 * 0.8)?;
            self.abrir("zas-12mp.jpg")?;
            self.ver_menos("otra foto con Zas ya abierto", de_4_3 * 0.8)?;
            self.abrir("heic/zas-12mp-vertical.heic")?;
            self.ver("HEIC: la vertical, derecha", vertical_en_ventana)?;
            self.tecla(ESC);
            self.cerrada("Esc: se cierra")?;

            self.lanzar(None)?;
            std::thread::sleep(Duration::from_millis(1500));
            self.capturar("sin foto: la bienvenida");
            let antes = self.pantalla.fila()?;
            self.clic(centro);
            // La primera vez, macOS puede tardar varios segundos en traer el diálogo.
            let inicio = Instant::now();
            while self.pantalla.fila()? == antes && inicio.elapsed() < Duration::from_secs(12) {
                std::thread::sleep(Duration::from_millis(100));
            }
            let tardo = inicio.elapsed();
            std::thread::sleep(Duration::from_millis(700));
            let aparecio = tardo < Duration::from_secs(12);
            self.anotar(
                "clic: elegir una imagen",
                aparecio,
                &format!("a los {} ms", tardo.as_millis()),
            );
            if !aparecio {
                self.investigar();
            }
            _ = Command::new("pkill")
                .arg("-f")
                .arg(format!("{}/Contents/MacOS/", self.app))
                .status();
            Ok(())
        }

        /// Qué estaba haciendo Zas y qué anotó macOS sobre él.
        fn investigar(&self) {
            let en = |nombre: &str| self.salida.join(nombre);
            _ = Command::new("sample")
                .args(["Zas", "1", "-file"])
                .arg(en("en-que-anda.txt"))
                .status();
            let filtro = "process == \"Zas\" OR process CONTAINS \"openAndSavePanel\"";
            let r = Command::new("log")
                .args(["show", "--last", "1m", "--style", "compact", "--predicate", filtro])
                .output();
            if let Ok(o) = r {
                _ = std::fs::write(en("registro.txt"), o.stdout);
            }
        }

        fn abrir(&self, foto: &str) -> Result<(), String> {
            self.lanzar(Some(self.fotos.join(foto)))
        }

        fn lanzar(&self, foto: Option<PathBuf>) -> Result<(), String> {
            let r = Command::new("open").arg("-a").arg(&self.app).args(foto).status();
            r.map_err(|e| e.to_string())?.success().then_some(()).ok_or("open falló".into())
        }

        /// Espera a que el magenta ocupe `parte` del ancho, con un 3 % de tolerancia.
        fn ver(&mut self, que: &str, parte: f64) -> Result<(), String> {
            let visto = self.esperar(|p| (p - parte).abs() < 0.03)?;
            self.anotar(
                que,
                visto.is_ok(),
                &format!("{:.3}, se esperaba {parte:.3}", valor(visto)),
            );
            Ok(())
        }

        fn ver_menos(&mut self, que: &str, tope: f64) -> Result<f64, String> {
            let visto = self.esperar(|p| p > 0.05 && p < tope)?;
            self.anotar(que, visto.is_ok(), &format!("{:.3}, tope {tope:.3}", valor(visto)));
            Ok(valor(visto))
        }

        fn cerrada(&mut self, que: &str) -> Result<(), String> {
            let visto = self.esperar(|p| p == 0.0)?;
            std::thread::sleep(Duration::from_millis(400));
            let proceso = format!("{}/Contents/MacOS/", self.app);
            let sigue = Command::new("pgrep").arg("-f").arg(proceso).output();
            let sigue = sigue.is_ok_and(|o| o.status.success());
            self.anotar(que, visto.is_ok() && !sigue, if sigue { "el proceso sigue" } else { "" });
            Ok(())
        }

        /// Dos miradas seguidas que cumplan: una sola puede ser de paso. `Err` con lo último visto.
        fn esperar(&self, sirve: impl Fn(f64) -> bool) -> Result<Result<f64, f64>, String> {
            let inicio = Instant::now();
            let mut anterior = false;
            loop {
                let parte = self.pantalla.parte()?;
                if anterior && sirve(parte) {
                    return Ok(Ok(parte));
                }
                anterior = sirve(parte);
                if inicio.elapsed() > Duration::from_secs(6) {
                    return Ok(Err(parte));
                }
                std::thread::sleep(Duration::from_millis(80));
            }
        }

        fn anotar(&mut self, que: &str, bien: bool, detalle: &str) {
            println!("{} {que} ({detalle})", if bien { "✔" } else { "✘" });
            self.fallas += !bien as usize;
            self.capturar(que);
        }

        fn capturar(&mut self, que: &str) {
            self.pasos += 1;
            let nombre = format!("{:02} {}.png", self.pasos, que.replace(['/', ':'], ","));
            _ = Command::new("screencapture").arg("-x").arg(self.salida.join(nombre)).status();
        }

        fn densidad(&self) -> f64 {
            let modo = CGDisplayCopyDisplayMode(CGMainDisplayID());
            CGDisplayMode::pixel_width(modo.as_deref()) as f64 / self.tamano.width
        }

        fn tecla(&self, codigo: u16) {
            for abajo in [true, false] {
                mandar(CGEvent::new_keyboard_event(None, codigo, abajo));
            }
        }

        fn mouse(&self, tipo: CGEventType, p: (f64, f64), clics: i64) {
            if tipo != CGEventType::MouseMoved {
                let ahora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                println!("  {:.3} mando {tipo:?} en {p:?}", ahora.unwrap().as_secs_f64());
            }
            let punto = CGPoint { x: p.0, y: p.1 };
            let e = CGEvent::new_mouse_event(None, tipo, punto, CGMouseButton::Left);
            CGEvent::set_integer_value_field(
                e.as_deref(),
                CGEventField::MouseEventClickState,
                clics,
            );
            mandar(e);
        }

        fn clic(&self, p: (f64, f64)) {
            self.mouse(CGEventType::MouseMoved, p, 0);
            self.mouse(CGEventType::LeftMouseDown, p, 1);
            self.mouse(CGEventType::LeftMouseUp, p, 1);
        }

        fn doble_clic(&self, p: (f64, f64)) {
            self.clic(p);
            self.mouse(CGEventType::LeftMouseDown, p, 2);
            self.mouse(CGEventType::LeftMouseUp, p, 2);
        }

        fn arrastrar(&self, desde: (f64, f64), hasta: (f64, f64)) {
            const PARTES: usize = 12;
            self.mouse(CGEventType::MouseMoved, desde, 0);
            self.mouse(CGEventType::LeftMouseDown, desde, 1);
            for i in 1..=PARTES {
                let k = i as f64 / PARTES as f64;
                let p = (desde.0 + (hasta.0 - desde.0) * k, desde.1 + (hasta.1 - desde.1) * k);
                self.mouse(CGEventType::LeftMouseDragged, p, 1);
            }
            self.mouse(CGEventType::LeftMouseUp, hasta, 1);
        }

        fn rueda(&self, p: (f64, f64), pasos: i32) {
            self.mouse(CGEventType::MouseMoved, p, 0);
            mandar(CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Line, 1, pasos, 0, 0));
        }
    }

    fn valor(r: Result<f64, f64>) -> f64 {
        r.unwrap_or_else(|v| v)
    }

    fn mandar(e: Option<CFRetained<CGEvent>>) {
        CGEvent::post(CGEventTapLocation::HIDEventTap, e.as_deref());
        std::thread::sleep(Duration::from_millis(25));
    }
}
