//! Lo que se prueba con archivos al azar: ver `fuzz/`. Solo se compila para eso.

use crate::animacion::{cuadros, puede_moverse};
use crate::color::{Perfil, icc_de_heif, icc_de_jpeg};
use crate::foto::interpretar;
use crate::paralelo::{self, Ajuste};
use crate::{Error, Mapa, Orientacion, Paso, reducir};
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

/// Los primeros cuadros de un archivo animado.
pub fn animacion(datos: &[u8]) {
    if puede_moverse(datos)
        && let Ok((cuadros, _)) = cuadros(datos)
    {
        for c in cuadros.take(8).map_while(Result::ok) {
            let b = c.into_buffer();
            assert_eq!(b.as_raw().len(), b.width() as usize * b.height() as usize * 4);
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
