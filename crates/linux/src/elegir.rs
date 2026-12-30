//! El diálogo para elegir una foto. Lo pone el escritorio, a través de su «portal»; Zas solo se lo
//! pide por D-Bus. Si no hay portal, sirven los programas de GNOME y de KDE que hacen lo mismo.

use crate::idioma::textos;
use crate::preferencias::de_hexa;
use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::net::{SocketAddr, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;
use zas_nucleo::EXTENSIONES;

#[derive(Debug, PartialEq)]
pub enum Eleccion {
    Foto(PathBuf),
    Ninguna,
    SinDialogo,
}

/// Espera a que la persona elija: hay que llamarla desde otro hilo. `ventana` es de quién depende,
/// y `carpeta`, dónde empezar.
pub fn elegir(ventana: &str, carpeta: Option<&Path>) -> Eleccion {
    if let Ok(uri) = por_portal(ventana, carpeta) {
        return uri.and_then(|u| de_uri(&u)).map_or(Eleccion::Ninguna, Eleccion::Foto);
    }
    por_programa(carpeta).unwrap_or(Eleccion::SinDialogo)
}

#[derive(Debug, PartialEq)]
pub enum DeColor {
    Elegido([u8; 3]),
    Ninguno,
    SinDialogo,
}

/// Para el fondo. También espera: desde otro hilo.
pub fn color(ventana: &str, actual: [u8; 3]) -> DeColor {
    let [r, g, b] = actual;
    let hexa = format!("#{r:02x}{g:02x}{b:02x}");
    let zenity = vec!["--color-selection".into(), format!("--color={hexa}").into()];
    let kdialog = vec!["--getcolor".into(), "--default".into(), hexa.into()];
    if let Some(salida) = preguntar(zenity, kdialog) {
        let texto = String::from_utf8_lossy(&salida.stdout);
        return leer_color(&texto).map_or(DeColor::Ninguno, DeColor::Elegido);
    }
    // El portal no tiene una paleta, pero deja tomar un color de la pantalla.
    let ficha = ficha();
    let mut e = Escrito::default();
    e.texto(ventana);
    e.lista(8, |e| {
        e.alinear(8);
        e.texto("handle_token");
        e.firma("s");
        e.texto(&ficha);
    });
    let pedido = ("org.freedesktop.portal.Screenshot", "PickColor", "sa{sv}");
    match al_portal(pedido, &ficha, &e.0).map(|m| m.color()) {
        Ok(Some(c)) => c.map_or(DeColor::Ninguno, DeColor::Elegido),
        _ => DeColor::SinDialogo,
    }
}

/// `#rrggbb`, `rgb(22,24,29)` o, en las versiones viejas, `#rrrrggggbbbb`.
fn leer_color(t: &str) -> Option<[u8; 3]> {
    let t = t.trim();
    if let Some(n) = t.strip_prefix("rgb") {
        let n = n.trim_start_matches('a').strip_prefix('(')?.strip_suffix(')')?;
        let n: Vec<u8> = n.split(',').take(3).filter_map(|n| n.trim().parse().ok()).collect();
        return n.try_into().ok();
    }
    let t = t.strip_prefix('#').filter(|t| t.is_ascii())?;
    if t.len() == 12 {
        return de_hexa(&[&t[..2], &t[4..6], &t[8..10]].concat());
    }
    de_hexa(t)
}

/// Abre una página en el navegador que haya. `false` si no se pudo.
pub fn navegar(pagina: &str) -> bool {
    let mut c = Command::new("xdg-open");
    c.arg(pagina).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c.status().is_ok_and(|s| s.success())
}

fn patrones() -> impl Iterator<Item = String> {
    EXTENSIONES.iter().flat_map(|e| [format!("*.{e}"), format!("*.{}", e.to_uppercase())])
}

/// Con el programa del escritorio que haya. Nada si no hay ninguno.
fn preguntar(zenity: Vec<OsString>, kdialog: Vec<OsString>) -> Option<Output> {
    let mut programas = [("zenity", zenity), ("kdialog", kdialog)];
    if std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE")) {
        programas.reverse();
    }
    let correr = |(programa, argumentos): (&str, Vec<OsString>)| {
        Command::new(programa).args(argumentos).stderr(Stdio::null()).output().ok()
    };
    programas.into_iter().find_map(correr)
}

fn por_programa(carpeta: Option<&Path>) -> Option<Eleccion> {
    let t = textos();
    let todos = patrones().collect::<Vec<_>>().join(" ");
    let mut zenity: Vec<OsString> = vec![
        "--file-selection".into(),
        format!("--title={}", t.abrir_otra).into(),
        format!("--file-filter={} | {todos}", t.imagenes).into(),
    ];
    if let Some(c) = carpeta {
        // Con la barra al final se entiende que es una carpeta.
        let mut a = OsString::from("--filename=");
        a.push(c.join(""));
        zenity.push(a);
    }
    let kdialog = vec![
        "--getopenfilename".into(),
        carpeta.unwrap_or(Path::new(".")).into(),
        format!("{} ({todos})", t.imagenes).into(),
    ];
    let mut salida = preguntar(zenity, kdialog)?;
    if salida.stdout.last() == Some(&b'\n') {
        salida.stdout.pop();
    }
    Some(if salida.status.success() && !salida.stdout.is_empty() {
        Eleccion::Foto(OsString::from_vec(salida.stdout).into())
    } else {
        Eleccion::Ninguna
    })
}

/// El primero de los archivos que soltaron. La lista puede venir cortada.
pub fn de_lista(datos: &[u8]) -> Option<PathBuf> {
    String::from_utf8_lossy(datos).lines().find_map(de_uri)
}

/// `file:///carpeta/mi%20foto.jpg`, o con el nombre de esta computadora antes de la ruta.
pub fn de_uri(uri: &str) -> Option<PathBuf> {
    let resto = uri.trim().strip_prefix("file://")?.as_bytes();
    let resto = &resto[resto.iter().position(|&b| b == b'/')?..];
    let mut ruta = Vec::with_capacity(resto.len());
    let mut i = 0;
    while i < resto.len() {
        let hex = |b: Option<&u8>| (*b? as char).to_digit(16);
        if resto[i] == b'%'
            && let (Some(a), Some(b)) = (hex(resto.get(i + 1)), hex(resto.get(i + 2)))
        {
            ruta.push((a * 16 + b) as u8);
            i += 3;
        } else {
            ruta.push(resto[i]);
            i += 1;
        }
    }
    (!ruta.contains(&0)).then(|| OsString::from_vec(ruta).into())
}

// --- D-Bus -------------------------------------------------------------------------------------

fn conectar() -> io::Result<UnixStream> {
    let propia = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
    let supuesta = std::env::var("XDG_RUNTIME_DIR").map(|c| format!("unix:path={c}/bus"));
    for lugar in propia.split(';').chain(supuesta.as_deref()) {
        let Some(datos) = lugar.strip_prefix("unix:") else { continue };
        for dato in datos.split(',') {
            let conexion = match dato.split_once('=') {
                Some(("path", ruta)) => UnixStream::connect(ruta),
                Some(("abstract", nombre)) => SocketAddr::from_abstract_name(nombre)
                    .and_then(|d| UnixStream::connect_addr(&d)),
                _ => continue,
            };
            if conexion.is_ok() {
                return conexion;
            }
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

/// Para reconocer la respuesta.
fn ficha() -> String {
    format!("zas{}", std::process::id())
}

/// La dirección de la foto elegida, o `None` si la persona no eligió ninguna.
fn por_portal(ventana: &str, carpeta: Option<&Path>) -> io::Result<Option<String>> {
    let ficha = ficha();
    let cuerpo = pedir_foto(ventana, &ficha, carpeta);
    let pedido = ("org.freedesktop.portal.FileChooser", "OpenFile", "ssa{sv}");
    al_portal(pedido, &ficha, &cuerpo)?.elegida().ok_or(io::ErrorKind::InvalidData.into())
}

/// Le pide algo al portal y espera lo que conteste la persona.
fn al_portal(
    (interfaz, miembro, firma): (&str, &str, &str),
    ficha: &str,
    cuerpo: &[u8],
) -> io::Result<Mensaje> {
    let mut bus = conectar()?;
    bus.set_read_timeout(Some(Duration::from_secs(20)))?;
    let usuario: String =
        unsafe { libc::getuid() }.to_string().bytes().map(|b| format!("{b:02x}")).collect();
    bus.write_all(format!("\0AUTH EXTERNAL {usuario}\r\n").as_bytes())?;
    let mut entrada = BufReader::new(bus.try_clone()?);
    let mut respuesta = String::new();
    entrada.by_ref().take(4096).read_line(&mut respuesta)?;
    if !respuesta.starts_with("OK") {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    bus.write_all(b"BEGIN\r\n")?;

    const BUS: [&str; 3] =
        ["org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus"];
    let portal = ["org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", interfaz];
    const AVISO: &str =
        "type='signal',interface='org.freedesktop.portal.Request',member='Response'";
    let mut regla = Escrito::default();
    regla.texto(AVISO);
    bus.write_all(&llamada(1, BUS, "Hello", "", &[]))?;
    bus.write_all(&llamada(2, BUS, "AddMatch", "s", &regla.0))?;
    bus.write_all(&llamada(3, portal, miembro, firma, cuerpo))?;

    loop {
        let m = Mensaje::leer(&mut entrada)?;
        match m.tipo {
            // El portal ya muestra el diálogo: la persona se puede tomar su tiempo.
            2 if m.responde == 3 => bus.set_read_timeout(None)?,
            3 if m.responde == 3 => return Err(io::ErrorKind::Unsupported.into()),
            4 if m.miembro == "Response" && m.ruta.ends_with(&format!("/{ficha}")) => {
                return Ok(m);
            }
            _ => {}
        }
    }
}

fn pedir_foto(ventana: &str, ficha: &str, carpeta: Option<&Path>) -> Vec<u8> {
    let t = textos();
    let mut e = Escrito::default();
    e.texto(ventana);
    e.texto(t.abrir_otra.trim_end_matches('…'));
    e.lista(8, |e| {
        e.alinear(8);
        e.texto("handle_token");
        e.firma("s");
        e.texto(ficha);
        if let Some(c) = carpeta {
            // Son bytes, terminados en cero. Un portal viejo no lo conoce, y lo pasa por alto.
            e.alinear(8);
            e.texto("current_folder");
            e.firma("ay");
            e.lista(1, |e| {
                e.0.extend(c.as_os_str().as_bytes());
                e.0.push(0);
            });
        }
        e.alinear(8);
        e.texto("filters");
        e.firma("a(sa(us))");
        e.lista(8, |e| {
            e.alinear(8);
            e.texto(t.imagenes);
            e.lista(8, |e| {
                for p in patrones() {
                    e.alinear(8);
                    e.numero(0); // es un patrón, no un tipo MIME
                    e.texto(&p);
                }
            });
        });
    });
    e.0
}

fn llamada(
    n: u32,
    [destino, ruta, interfaz]: [&str; 3],
    miembro: &str,
    firma: &str,
    cuerpo: &[u8],
) -> Vec<u8> {
    let mut e = Escrito(vec![b'l', 1, 0, 1]);
    e.numero(cuerpo.len() as u32);
    e.numero(n);
    e.lista(8, |e| {
        for (campo, tipo, valor) in
            [(1, "o", ruta), (2, "s", interfaz), (3, "s", miembro), (6, "s", destino)]
        {
            e.alinear(8);
            e.0.push(campo);
            e.firma(tipo);
            e.texto(valor);
        }
        if !firma.is_empty() {
            e.alinear(8);
            e.0.push(8);
            e.firma("g");
            e.firma(firma);
        }
    });
    e.alinear(8);
    e.0.extend(cuerpo);
    e.0
}

/// Cada dato empieza en un múltiplo de su tamaño.
#[derive(Default)]
struct Escrito(Vec<u8>);

impl Escrito {
    fn alinear(&mut self, a: usize) {
        self.0.resize(self.0.len().next_multiple_of(a), 0);
    }

    fn numero(&mut self, n: u32) {
        self.alinear(4);
        self.0.extend(n.to_le_bytes());
    }

    fn texto(&mut self, t: &str) {
        self.numero(t.len() as u32);
        self.0.extend(t.as_bytes());
        self.0.push(0);
    }

    fn firma(&mut self, t: &str) {
        self.0.push(t.len() as u8);
        self.0.extend(t.as_bytes());
        self.0.push(0);
    }

    /// El largo no cuenta el relleno que hay antes del primer elemento.
    fn lista(&mut self, a: usize, adentro: impl FnOnce(&mut Self)) {
        self.numero(0);
        let largo = self.0.len() - 4;
        self.alinear(a);
        let desde = self.0.len();
        adentro(self);
        let n = (self.0.len() - desde) as u32;
        self.0[largo..largo + 4].copy_from_slice(&n.to_le_bytes());
    }
}

struct Mensaje {
    tipo: u8,
    responde: u32,
    ruta: String,
    miembro: String,
    cuerpo: Vec<u8>,
}

impl Mensaje {
    const MAXIMO: usize = 1 << 20;

    fn leer(de: &mut impl Read) -> io::Result<Self> {
        let mal = || io::Error::from(io::ErrorKind::InvalidData);
        let mut datos = vec![0; 16];
        de.read_exact(&mut datos)?;
        if datos[0] != b'l' {
            return Err(mal());
        }
        let n = |i: usize| u32::from_le_bytes([datos[i], datos[i + 1], datos[i + 2], datos[i + 3]]);
        let (cuerpo, campos) = (n(4) as usize, n(12) as usize);
        if cuerpo > Self::MAXIMO || campos > Self::MAXIMO {
            return Err(mal());
        }
        let encabezado = (16 + campos).next_multiple_of(8);
        datos.resize(encabezado + cuerpo, 0);
        de.read_exact(&mut datos[16..])?;
        let cuerpo = datos.split_off(encabezado);
        let mut m = Self {
            tipo: datos[1],
            responde: 0,
            ruta: String::new(),
            miembro: String::new(),
            cuerpo,
        };
        let mut l = Leido { datos: &datos[..16 + campos], i: 16 };
        while l.i < l.datos.len() {
            l.alinear(8);
            let campo = l.byte().ok_or_else(mal)?;
            let firma = l.firma().ok_or_else(mal)?;
            match (campo, firma) {
                (1, "o") => m.ruta = l.texto().ok_or_else(mal)?.into(),
                (3, "s") => m.miembro = l.texto().ok_or_else(mal)?.into(),
                (5, "u") => m.responde = l.numero().ok_or_else(mal)?,
                _ => l.saltar(firma.as_bytes(), 0).map(|_| ()).ok_or_else(mal)?,
            }
        }
        Ok(m)
    }

    fn elegida(&self) -> Option<Option<String>> {
        let uri = self.resultado("uris", "as", |l| Some((l.numero()? > 0).then(|| l.texto())))?;
        match uri {
            Some(Some(uri)) => Some(Some(uri?.into())),
            _ => Some(None),
        }
    }

    /// Cada parte viene de 0 a 1.
    fn color(&self) -> Option<Option<[u8; 3]>> {
        self.resultado("color", "(ddd)", |l| {
            let mut parte = || Some((l.decimal()?.clamp(0.0, 1.0) * 255.0).round() as u8);
            Some([parte()?, parte()?, parte()?])
        })
    }

    /// Uno de los datos del aviso del portal: `ua{sv}`. Afuera, `None` si no se entiende.
    fn resultado<'a, T>(
        &'a self,
        cual: &str,
        tipo: &str,
        leer: impl FnOnce(&mut Leido<'a>) -> Option<T>,
    ) -> Option<Option<T>> {
        let mut l = Leido { datos: &self.cuerpo, i: 0 };
        if l.numero()? != 0 {
            return Some(None);
        }
        let largo = l.numero()? as usize;
        l.alinear(8);
        let hasta = l.i.checked_add(largo)?;
        while l.i < hasta {
            l.alinear(8);
            let nombre = l.texto()?;
            let firma = l.firma()?;
            if (nombre, firma) == (cual, tipo) {
                return leer(&mut l).map(Some);
            }
            l.saltar(firma.as_bytes(), 0)?;
        }
        Some(None)
    }
}

struct Leido<'a> {
    datos: &'a [u8],
    i: usize,
}

impl<'a> Leido<'a> {
    fn alinear(&mut self, a: usize) {
        self.i = self.i.next_multiple_of(a);
    }

    fn tomar(&mut self, n: usize) -> Option<&'a [u8]> {
        let t = self.datos.get(self.i..self.i.checked_add(n)?)?;
        self.i += n;
        Some(t)
    }

    fn byte(&mut self) -> Option<u8> {
        Some(self.tomar(1)?[0])
    }

    fn numero(&mut self) -> Option<u32> {
        self.alinear(4);
        Some(u32::from_le_bytes(self.tomar(4)?.try_into().ok()?))
    }

    fn decimal(&mut self) -> Option<f64> {
        self.alinear(8);
        Some(f64::from_le_bytes(self.tomar(8)?.try_into().ok()?))
    }

    fn texto(&mut self) -> Option<&'a str> {
        let n = self.numero()? as usize;
        let t = std::str::from_utf8(self.tomar(n)?).ok()?;
        self.tomar(1).map(|_| t)
    }

    fn firma(&mut self) -> Option<&'a str> {
        let n = self.byte()? as usize;
        let t = std::str::from_utf8(self.tomar(n)?).ok()?;
        self.tomar(1).map(|_| t)
    }

    /// Pasa de largo los valores que describe la firma.
    fn saltar(&mut self, mut firma: &[u8], nivel: u8) -> Option<()> {
        if nivel > 32 {
            return None;
        }
        while let Some(&t) = firma.first() {
            let largo = uno(firma)?;
            let este = &firma[..largo];
            match t {
                b'y' => _ = self.tomar(1)?,
                b'n' | b'q' => {
                    self.alinear(2);
                    self.tomar(2)?;
                }
                b'b' | b'i' | b'u' | b'h' => _ = self.numero()?,
                b'x' | b't' | b'd' => {
                    self.alinear(8);
                    self.tomar(8)?;
                }
                b's' | b'o' => _ = self.texto()?,
                b'g' => _ = self.firma()?,
                b'v' => {
                    let f = self.firma()?;
                    self.saltar(f.as_bytes(), nivel + 1)?;
                }
                b'a' => {
                    let n = self.numero()? as usize;
                    self.alinear(match este[1] {
                        b'y' | b'g' | b'v' => 1,
                        b'n' | b'q' => 2,
                        b'x' | b't' | b'd' | b'(' | b'{' => 8,
                        _ => 4,
                    });
                    self.tomar(n)?;
                }
                b'(' | b'{' => {
                    self.alinear(8);
                    self.saltar(&este[1..largo - 1], nivel + 1)?;
                }
                _ => return None,
            }
            firma = &firma[largo..];
        }
        Some(())
    }
}

/// Cuánto ocupa en la firma el primer tipo completo.
fn uno(firma: &[u8]) -> Option<usize> {
    match firma.first()? {
        b'a' => Some(1 + uno(&firma[1..])?),
        b'(' | b'{' => {
            let mut abiertos = 0;
            firma
                .iter()
                .position(|c| {
                    abiertos +=
                        i32::from(matches!(c, b'(' | b'{')) - i32::from(matches!(c, b')' | b'}'));
                    abiertos == 0
                })
                .map(|i| i + 1)
        }
        _ => Some(1),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn aviso(codigo: u32, uris: &[&str]) -> Vec<u8> {
        let mut c = Escrito::default();
        c.numero(codigo);
        c.lista(8, |e| {
            e.alinear(8);
            e.texto("current_filter");
            e.firma("(sa(us))");
            e.alinear(8);
            e.texto("Imágenes");
            e.lista(8, |e| {
                e.alinear(8);
                e.numero(0);
                e.texto("*.jpg");
            });
            e.alinear(8);
            e.texto("writable");
            e.firma("b");
            e.numero(1);
            if !uris.is_empty() {
                e.alinear(8);
                e.texto("uris");
                e.firma("as");
                e.lista(4, |e| uris.iter().for_each(|u| e.texto(u)));
            }
        });
        llamada(7, ["a.b", "/org/request/1_2/zas9", "c.d"], "Response", "ua{sv}", &c.0)
    }

    #[test]
    fn entiende_la_respuesta_del_portal() {
        let leer = |d: &[u8]| Mensaje::leer(&mut &d[..]).unwrap();
        let m = leer(&aviso(0, &["file:///tmp/a%20b.jpg", "file:///otra"]));
        assert_eq!((&*m.miembro, &*m.ruta), ("Response", "/org/request/1_2/zas9"));
        assert_eq!(m.elegida(), Some(Some("file:///tmp/a%20b.jpg".into())));
        assert_eq!(leer(&aviso(1, &[])).elegida(), Some(None));
        assert_eq!(leer(&aviso(0, &[])).elegida(), Some(None));
    }

    #[test]
    fn entiende_un_color() {
        let casos = [
            ("#16181d\n", Some([0x16, 0x18, 0x1d])),
            ("rgb(22,24,29)\n", Some([22, 24, 29])),
            ("rgba(255, 0, 7, 0.5)", Some([255, 0, 7])),
            ("#ffff0000abab", Some([255, 0, 0xab])),
            ("rgb(300,0)", None),
            ("#ñandú", None),
            ("", None),
        ];
        for (texto, color) in casos {
            assert_eq!(leer_color(texto), color, "{texto}");
        }
        let mut c = Escrito::default();
        c.numero(0);
        c.lista(8, |e| {
            e.alinear(8);
            e.texto("color");
            e.firma("(ddd)");
            e.alinear(8);
            [1.0f64, 0.5, 0.0].iter().for_each(|n| e.0.extend(n.to_le_bytes()));
        });
        let datos = llamada(7, ["a.b", "/o", "c.d"], "Response", "ua{sv}", &c.0);
        let m = Mensaje::leer(&mut &datos[..]).unwrap();
        assert_eq!((m.color(), m.elegida()), (Some(Some([255, 128, 0])), Some(None)));
        assert_eq!(Mensaje::leer(&mut &aviso(1, &[])[..]).unwrap().color(), Some(None));
    }

    #[test]
    fn un_mensaje_roto_no_cierra_zas() {
        let bien = aviso(0, &["file:///tmp/a.jpg"]);
        for i in 0..bien.len() {
            _ = Mensaje::leer(&mut &bien[..i]);
            for valor in [0, 1, 0x7f, 0xff, b'a', b'(', b'v'] {
                let mut mal = bien.clone();
                mal[i] = valor;
                _ = Mensaje::leer(&mut &mal[..]).map(|m| m.elegida());
            }
        }
    }

    #[test]
    fn las_direcciones_se_vuelven_rutas() {
        let ruta = |u| de_uri(u).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(
            ruta("file:///fotos/a%C3%B1o%20nuevo%.jpg\r\n").unwrap(),
            "/fotos/año nuevo%.jpg"
        );
        assert_eq!(ruta("file://equipo/a.jpg").unwrap(), "/a.jpg");
        let lista =
            b"# comentario\r\nhttps://a.b/c.jpg\r\nfile:///a%20b.jpg\r\nfile:///c.jpg\r\nfil";
        assert_eq!(de_lista(lista).unwrap(), PathBuf::from("/a b.jpg"));
        assert_eq!(de_lista(b""), None);
        assert_eq!(
            (ruta("https://x/a.jpg"), ruta("file:///a%00b"), ruta("file://")),
            (None, None, None)
        );
    }
}
