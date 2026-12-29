//! Lo que se prueba con archivos al azar: ver `fuzz/`. Solo se compila para eso.

use crate::animacion::{cuadros, puede_moverse};
use crate::color::{Perfil, icc_de_heif, icc_de_jpeg};
use crate::foto::{Animado, interpretar};
use crate::paralelo::{self, Ajuste};
use crate::{Error, Mapa, Orientacion, Paso, reducir};
use std::sync::atomic::AtomicBool;
use turbojpeg::{Decompressor, Image, PixelFormat, ScalingFactor};

/// Más que esto solo hace lenta la búsqueda.
const MAX_BYTES: usize = 32 * 1024 * 1024;

fn permiso(p: Paso) -> bool {
    !matches!(p, Paso::Decodificar(n) if n > MAX_BYTES)
}

/// Repartido entre varios hilos tiene que dar lo mismo que de corrido, o abstenerse. `false`: ese
/// archivo no sirve para comparar.
pub fn jpeg(datos: &[u8]) -> bool {
    let mut d = Decompressor::new().unwrap();
    d.set_accept_warnings(true);
    let Ok(c) = d.read_header(datos) else { return false };
    if c.width * c.height * 4 > MAX_BYTES {
        return false;
    }
    let factor = ScalingFactor::new([8, 4, 2, 1, 3, 5, 6, 7][datos.len() % 8], 8);
    let hilos = 2 + datos.len() / 8 % 5;
    let Some(m) = paralelo::repartir(datos, factor, hilos, &Ajuste::default()) else { return true };
    // Achicada sobre la marcha tiene que dar lo mismo que después.
    let menor = ((m.ancho * 5 / 9).max(1), (m.alto * 4 / 7).max(1));
    let ajuste = Ajuste { destino: Some(menor), ..Default::default() };
    let achicada = paralelo::repartir(datos, factor, hilos, &ajuste).expect("antes se pudo");
    assert!(achicada.bgrx == reducir(&m, menor.0, menor.1).bgrx, "achicada no coincide");
    d.set_scaling_factor(factor).unwrap();
    let (w, h) = (factor.scale(c.width), factor.scale(c.height));
    assert_eq!((m.ancho, m.alto), (w, h));
    let mut v = vec![0u8; w * h * 4];
    let pixels = v.as_mut_slice();
    let i = Image { pixels, width: w, pitch: w * 4, height: h, format: PixelFormat::BGRX };
    // Con ciertos daños, libjpeg-turbo descarta una foto que se llegó a leer entera.
    assert!(d.decompress(datos, i).is_err() || m.bgrx == v, "no coincide con el de corrido");
    true
}

/// Cualquier archivo: se abre bien o da un error, reducido y a escala real.
pub fn abrir(datos: &[u8]) {
    let giro = datos.len() as u8 % 4;
    for (destino, a_pantalla) in [((97, 61), true), ((16384, 16384), false)] {
        let r = interpretar(datos, destino, [1, 2, 3], giro, a_pantalla, 3, &permiso);
        if let Ok(f) = r {
            entera(&f.mapa);
            assert!(f.mapa.ancho <= destino.0 && f.mapa.alto <= destino.1);
        } else {
            assert_ne!(r.err(), Some(Error::NoEsta));
        }
    }
}

fn entera(m: &Mapa) {
    assert!(m.ancho > 0 && m.alto > 0 && m.bgrx.len() == m.ancho * m.alto * 4);
}

/// Un SVG, o lo que va adentro de uno.
pub fn svg(datos: &[u8]) {
    let Ok(texto) = std::str::from_utf8(datos) else { return };
    let entero = if texto.starts_with("<svg") {
        texto.to_owned()
    } else {
        format!(
            "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' \
             viewBox='0 0 99 50'>{texto}</svg>"
        )
    };
    let r = interpretar(entero.as_bytes(), (300, 200), [1, 2, 3], 0, true, 3, &permiso);
    if let Ok(f) = r {
        entera(&f.mapa);
    }
    // Lo que se mueve, en unos cuantos momentos, el final incluido.
    let cancelar = AtomicBool::new(false);
    let Some(a) = Animado::leer(&entero, [1, 2, 3], &cancelar) else { return };
    let fin = a.fin();
    assert!(fin >= 0.0, "termina en {fin}");
    let (mut visto, mut previo) = (None, None);
    for t in [0.0, 0.31, 7.7] {
        let corte = a.corte(t);
        assert!(corte >= t && corte.is_finite(), "de {t} se corta en {corte}");
        for t in [t, corte, if fin.is_finite() { fin } else { 1e6 }] {
            if let Ok((m, _)) = a.pintar(t, (60, 40), 1, &cancelar) {
                entera(&m);
            }
            // Y como se ve en la pantalla: cada uno sobre el anterior, solo con lo que cambió.
            let texto = a.texto(t);
            let r = a.pintar_texto(&texto, previo.as_ref(), (60, 40), 1, &cancelar);
            if let Ok((cuadro, arbol)) = r {
                if let Some(c) = cuadro {
                    entera(&c.mapa);
                    assert!(c.sobre(&mut visto).is_some(), "una parte fuera de lugar");
                }
                previo = Some(arbol);
            }
        }
    }
}

/// Los primeros cuadros de un archivo animado.
pub fn animacion(datos: &[u8]) {
    if puede_moverse(datos)
        && let Ok((cuadros, _)) = cuadros(datos)
    {
        let mut bytes = 0;
        for c in cuadros.take(8).map_while(Result::ok) {
            let b = c.into_buffer();
            assert_eq!(b.as_raw().len(), b.width() as usize * b.height() as usize * 4);
            bytes += b.as_raw().len();
            if bytes > MAX_BYTES {
                break;
            }
        }
    }
}

/// Lo que lee Zas por su cuenta, sin una biblioteca.
pub fn metadatos(datos: &[u8]) {
    let heif = icc_de_heif(datos);
    _ = Orientacion::de_jpeg(datos);
    _ = puede_moverse(datos);
    for icc in [heif, icc_de_jpeg(datos), Some(datos.to_vec())].into_iter().flatten() {
        if let Some(p) = Perfil::leer(&icc) {
            let mut m = Mapa { ancho: 5, alto: 3, bgrx: (0..60).map(|i| i * 4).collect() };
            p.aplicar(&mut m);
        }
    }
}
