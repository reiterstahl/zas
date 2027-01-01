//! Usa Zas como una persona, con teclado y mouse, y comprueba en la pantalla lo que pasó.
//!
//! `probar-mac Zas.app carpeta-con-las-muestras salida`
//!
//! Con `ZAS_ARQ=x86_64` usa la parte para Mac con Intel.
//!
//! Las fotos de prueba tienen un bloque magenta del 40 % del ancho en el centro: cuánto ocupa en la
//! pantalla dice qué foto se ve y a qué tamaño.

#[cfg(target_os = "macos")]
#[path = "../pantalla.rs"]
mod pantalla;

#[cfg(target_os = "macos")]
#[path = "../origen.rs"]
mod origen;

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
    use crate::origen;
    use crate::pantalla::Pantalla;
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG};
    use objc2_core_foundation::*;
    use objc2_core_graphics::*;
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::{Duration, Instant};
    use zas_nucleo::Copia;

    const F: u16 = 3;
    const C: u16 = 8;
    const R: u16 = 15;
    const UNO: u16 = 18;
    const CERO: u16 = 29;
    const MAS: u16 = 24;
    const ESC: u16 = 53;
    const INICIO: u16 = 115;
    const FIN: u16 = 119;
    const IZQUIERDA: u16 = 123;
    const DERECHA: u16 = 124;
    const ABAJO: u16 = 125;
    const ARRIBA: u16 = 126;
    const RETORNO: u16 = 36;

    /// Con el bloque magenta de las fotos y un texto de cada familia.
    const DIBUJO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">
  <path fill="#fff" d="M0 0h400v300H0z"/>
  <path fill="#ff00fe" d="M120 90h160v120H120z"/>
  <g font-size="26" text-anchor="middle">
    <text x="200" y="38" font-family="Helvetica, sans-serif">Un texto: ñandú, 你好</text>
    <text x="200" y="74" font-family="serif" font-style="italic">otro en cursiva</text>
    <text x="200" y="250" font-family="monospace" fill="#ff4d2e">Zas 1234</text>
  </g>
</svg>"##;

    /// Dos segundos en blanco, y al final aparece el bloque magenta.
    const SE_MUEVE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">
  <style>@keyframes m { 0% { fill: #fff } } #b { animation: m 2s step-end forwards }</style>
  <path fill="#fff" d="M0 0h400v300H0z"/>
  <path id="b" fill="#ff00fe" d="M120 90h160v120H120z"/>
</svg>"##;

    struct Prueba {
        app: String,
        /// Lo que se le agrega a `open` para elegir el procesador.
        arq: Vec<String>,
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
        if let [que, foto] = &args[..]
            && que == "origen"
        {
            origen::mostrar(foto);
            return Ok(0);
        }
        let [app, fotos, salida] = &args[..] else {
            return Err("uso: probar-mac Zas.app carpeta salida".into());
        };
        let entera = |p: &str| std::fs::canonicalize(p).map_err(|e| format!("{p}: {e}"));
        std::fs::create_dir_all(salida).map_err(|e| e.to_string())?;
        let arq = std::env::var("ZAS_ARQ").map(|a| vec!["--arch".into(), a]).unwrap_or_default();
        let mut p = Prueba {
            arq,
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

            self.abrir("zas-12mp.jpg")?;
            self.ver("abre a pantalla completa", de_4_3)?;
            if !self.arq.is_empty() {
                self.traducida();
            }
            self.tecla(DERECHA);
            self.ver("derecha: la de 24 MP", de_3_2)?;
            std::thread::sleep(Duration::from_millis(1500));
            let nitida = self.pantalla.fila()?;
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

            self.copiar("la foto entera, con ⌘C", "zas-12mp.jpg", 0, |p| p.con_comando(C));
            self.tecla(UNO);
            self.ver("1: a escala real, todo magenta", 1.0)?;
            self.copiar("ampliada, desde el menú", "zas-12mp.jpg", 0, |p| {
                p.menu(centro);
                for _ in 0..3 {
                    p.tecla(ABAJO);
                    std::thread::sleep(Duration::from_millis(100));
                }
                p.capturar("menú: copiar la imagen");
                p.tecla(RETORNO);
            });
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
            self.igual("F: con todo el detalle", &nitida)?;
            self.tecla(INICIO);
            self.ver("Inicio: la vertical", vertical)?;
            self.clic((ancho * 0.04, centro.1));
            let vertical_en_ventana =
                self.ver_menos("clic fuera de la foto: en ventana", vertical * 0.9)?;
            self.tecla(R);
            self.ver_menos("R: acostada, en ventana", de_4_3 * 0.8)?;
            self.copiar("girada, y se cierra enseguida", "zas-12mp-vertical.jpg", 1, |p| {
                p.con_comando(C);
                p.tecla(ESC);
            });
            self.cerrada("Esc: se cierra")?;
            self.copiar("se puede pegar con Zas cerrado", "", 1, |_| {});

            self.abrir("zas-24mp.jpg")?;
            let apaisada = self.ver_menos("la próxima abre en ventana", de_3_2 * 0.8)?;
            self.abrir("zas-12mp.jpg")?;
            let en_4_3 = self.ver_menos("otra foto con Zas ya abierto", de_4_3 * 0.8)?;
            self.abrir("heic/zas-12mp-vertical.heic")?;
            self.ver("HEIC: la vertical, derecha", vertical_en_ventana)?;
            // Los textos se miran en la captura: qué fuentes hay depende de cada Mac.
            let dibujo = self.salida.join("dibujo.svg");
            std::fs::write(&dibujo, DIBUJO).map_err(|e| e.to_string())?;
            self.lanzar(Some(dibujo), None)?;
            self.ver("SVG con textos", en_4_3)?;
            self.repetir(centro, en_4_3)?;
            // Otra foto con el mismo nombre, sin cerrar Zas.
            let cambia = self.salida.join("cambia.jpg");
            for (foto, que) in [("zas-24mp.jpg", "antes"), ("zas-12mp-vertical.jpg", "después")] {
                std::fs::copy(self.fotos.join(foto), &cambia).map_err(|e| e.to_string())?;
                self.lanzar(Some(cambia.clone()), None)?;
                let parte = if que == "antes" { apaisada } else { vertical_en_ventana };
                self.ver(&format!("el archivo cambió: {que}"), parte)?;
            }
            _ = std::fs::remove_file(cambia);
            self.tecla(ESC);
            self.cerrada("Esc: se cierra")?;

            // Varias veces: que la ventana reciba el clic depende de en qué orden arranca macOS.
            for vez in 1..=4 {
                self.bienvenida(centro, vez)?;
            }
            self.soltar(centro, de_4_3 * 0.8, de_3_2 * 0.8)?;
            self.version(centro)
        }

        /// Copia haciendo `como`, y mira que en el portapapeles quede la foto, píxel por píxel. Sin foto,
        /// que siga lo de antes y que otros programas lo puedan leer.
        fn copiar(&mut self, que: &str, foto: &str, giro: u8, como: impl FnOnce(&mut Self)) {
            let p = NSPasteboard::generalPasteboard();
            if foto.is_empty() {
                let o = Command::new("osascript").args(["-e", "clipboard info"]).output();
                let hay = o.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
                let hay = hay.unwrap_or_default();
                let sirve = hay.contains("PNGf") && hay.contains("TIFF");
                return self.anotar(&format!("copiar: {que}"), sirve, &hay);
            }
            p.clearContents();
            let inicio = Instant::now();
            como(self);
            let png = loop {
                let png = p.dataForType(unsafe { NSPasteboardTypePNG }).map(|d| d.to_vec());
                if png.is_some() || inicio.elapsed() > Duration::from_secs(8) {
                    break png.unwrap_or_default();
                }
                std::thread::sleep(Duration::from_millis(20));
            };
            let tardo = inicio.elapsed().as_millis();
            let debe = Copia::del_archivo(&self.fotos.join(foto), giro).ok().and_then(|c| c.png());
            let igual = Some(&png) == debe.as_ref();
            self.anotar(
                &format!("copiar: {que}"),
                igual,
                &format!("{} bytes a los {tardo} ms", png.len()),
            );
        }

        fn bienvenida(&mut self, centro: (f64, f64), vez: u32) -> Result<(), String> {
            self.abrir_sin_foto()?;
            self.capturar(&format!("sin foto {vez}: la bienvenida"));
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
                &format!("clic {vez}: elegir una imagen"),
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
            std::thread::sleep(Duration::from_millis(700));
            Ok(())
        }

        /// Suelta una foto sobre la bienvenida y otra sobre la foto que quedó.
        fn soltar(&mut self, centro: (f64, f64), una: f64, otra: f64) -> Result<(), String> {
            self.abrir_sin_foto()?;
            for (foto, que, tope) in [
                ("zas-12mp.jpg", "soltar una foto en la bienvenida", una),
                ("zas-24mp.jpg", "soltar otra encima", otra),
            ] {
                let este = std::env::current_exe().map_err(|e| e.to_string())?;
                let mut origen = Command::new(este)
                    .arg("origen")
                    .arg(self.fotos.join(foto))
                    .spawn()
                    .map_err(|e| e.to_string())?;
                std::thread::sleep(Duration::from_millis(1200));
                let medio = origen::LADO / 2.0;
                self.arrastrar((origen::LUGAR.0 + medio, origen::LUGAR.1 + medio), centro);
                self.ver_menos(que, tope)?;
                _ = origen.kill();
                _ = origen.wait();
            }
            Ok(())
        }

        /// Un SVG que termina se ve una vez, y desde el menú se puede repetir.
        fn repetir(&mut self, centro: (f64, f64), parte: f64) -> Result<(), String> {
            let ruta = self.salida.join("se-mueve.svg");
            std::fs::write(&ruta, SE_MUEVE).map_err(|e| e.to_string())?;
            self.lanzar(Some(ruta), None)?;
            self.ver("SVG animado: llega al final", parte)?;
            std::thread::sleep(Duration::from_millis(2500));
            self.ver("SVG animado: se queda en el final", parte)?;
            for (que, sigue) in [("se repite", true), ("deja de repetirse", false)] {
                self.menu(centro);
                self.capturar(&format!("menú de una animación: {que}"));
                for _ in 0..5 {
                    self.tecla(ABAJO);
                    std::thread::sleep(Duration::from_millis(100));
                }
                self.tecla(RETORNO);
                if sigue {
                    self.ver("repetir: vuelve a empezar", 0.0)?;
                    self.ver("repetir: llega al final", parte)?;
                    self.ver("repetir: empieza otra vez", 0.0)?;
                }
                self.ver(&format!("repetir: {que}, hasta el final"), parte)?;
            }
            std::thread::sleep(Duration::from_millis(2500));
            self.ver("sin repetir: se queda en el final", parte)
        }

        fn menu(&self, p: (f64, f64)) {
            let punto = CGPoint { x: p.0, y: p.1 };
            for tipo in [CGEventType::RightMouseDown, CGEventType::RightMouseUp] {
                mandar(CGEvent::new_mouse_event(None, tipo, punto, CGMouseButton::Right));
            }
            std::thread::sleep(Duration::from_millis(700));
        }

        /// El último renglón del menú abre la página de la versión en el navegador.
        fn version(&mut self, p: (f64, f64)) -> Result<(), String> {
            let navegando = || {
                Command::new("pgrep")
                    .arg("-x")
                    .arg("Safari")
                    .output()
                    .is_ok_and(|o| o.status.success())
            };
            let ya_estaba = navegando();
            self.menu(p);
            self.capturar("menú del clic derecho");
            self.tecla(ARRIBA);
            std::thread::sleep(Duration::from_millis(200));
            self.capturar("menú, último renglón");
            self.tecla(RETORNO);
            let inicio = Instant::now();
            while !navegando() && inicio.elapsed() < Duration::from_secs(12) {
                std::thread::sleep(Duration::from_millis(200));
            }
            let detalle = if ya_estaba { "ya estaba abierto: no prueba nada" } else { "" };
            let abrio = navegando();
            std::thread::sleep(Duration::from_secs(5));
            self.anotar("versión: abre el navegador", abrio, detalle);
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
            self.lanzar(Some(self.fotos.join(foto)), None)
        }

        fn lanzar(
            &self,
            foto: Option<PathBuf>,
            tiempos: Option<&std::path::Path>,
        ) -> Result<(), String> {
            let mut orden = Command::new("open");
            orden.args(&self.arq).arg("-a").arg(&self.app).args(foto);
            if let Some(ruta) = tiempos {
                orden.args(["--args", "-ZasTiempos"]).arg(ruta);
            }
            let r = orden.status();
            r.map_err(|e| e.to_string())?.success().then_some(()).ok_or("open falló".into())
        }

        /// En el primer arranque con Rosetta, open puede volver varios segundos antes de la ventana.
        fn abrir_sin_foto(&self) -> Result<(), String> {
            let marca = self.salida.join("bienvenida.txt");
            if let Err(e) = std::fs::remove_file(&marca)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                return Err(e.to_string());
            }
            self.lanzar(None, Some(&marca))?;
            let inicio = Instant::now();
            while !std::fs::read_to_string(&marca)
                .is_ok_and(|s| s.lines().any(|l| l.starts_with("entregada ")))
            {
                if inicio.elapsed() >= Duration::from_secs(12) {
                    self.investigar();
                    return Err("Zas no entregó la bienvenida".into());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            // Dejar que termine la animación antes de comparar la pantalla.
            std::thread::sleep(Duration::from_millis(1500));
            Ok(())
        }

        /// Que esté corriendo la parte para Intel, y no la de Apple Silicon.
        fn traducida(&mut self) {
            const TRADUCIDO: u32 = 0x20000; // P_TRANSLATED, de sys/proc.h
            let ps = Command::new("ps").args(["-axo", "flags=,comm="]).output();
            let ps = ps.map(|s| String::from_utf8_lossy(&s.stdout).into_owned());
            let programa = format!("{}/Contents/MacOS/Zas", self.app);
            let linea = ps.unwrap_or_default();
            let linea = linea.lines().find(|l| l.ends_with(&programa)).unwrap_or("no está");
            let flags = linea.split_whitespace().next().unwrap_or_default();
            let si = u32::from_str_radix(flags, 16).is_ok_and(|f| f & TRADUCIDO != 0);
            self.anotar("corre la parte para Intel", si, linea.trim());
        }

        /// Espera a que la franja del medio sea la misma que `antes`, píxel por píxel.
        fn igual(&mut self, que: &str, antes: &[u8]) -> Result<(), String> {
            let inicio = Instant::now();
            loop {
                let ahora = self.pantalla.fila()?;
                let suma: u64 = ahora.iter().zip(antes).map(|(a, b)| a.abs_diff(*b) as u64).sum();
                let media = suma as f64 / antes.len() as f64;
                let bien = ahora.len() == antes.len() && media < 0.5;
                if bien || inicio.elapsed() > Duration::from_secs(8) {
                    self.anotar(que, bien, &format!("diferencia media {media:.2} de 255"));
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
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

        fn con_comando(&self, codigo: u16) {
            const COMANDO: u16 = 55;
            for (cual, abajo) in
                [(COMANDO, true), (codigo, true), (codigo, false), (COMANDO, false)]
            {
                let e = CGEvent::new_keyboard_event(None, cual, abajo);
                // Al soltar ⌘ hay que decir que ya no está: si no, macOS la sigue dando por apretada, y con ⌘
                // las flechas saltan de a una sección en los menús.
                let con = if cual == COMANDO && !abajo {
                    CGEventFlags::empty()
                } else {
                    CGEventFlags::MaskCommand
                };
                CGEvent::set_flags(e.as_deref(), con);
                mandar(e);
            }
        }

        fn mouse(&self, tipo: CGEventType, p: (f64, f64), clics: i64) {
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
            // macOS necesita un momento para saber sobre qué ventana quedó.
            std::thread::sleep(Duration::from_millis(250));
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
