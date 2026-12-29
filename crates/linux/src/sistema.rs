//! HEIC y AVIF, con la libheif del sistema: sus arreglos de seguridad llegan con las actualizaciones, y
//! los decodificadores los elige cada distribución. Se carga recién con la primera foto que la necesita.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use zas_nucleo::{
    DelSistema, Error, Formato, Mapa, Orientacion, Permiso, icc_de_heif, nucleos, reservar,
};

/// El nombre cambia si alguna vez deja de ser compatible.
const NOMBRE: &CStr = c"libheif.so.1";
const RGB: c_int = 1;
const RGBA_DE_8_BITS: c_int = 11;
const INTERCALADO: c_int = 10;

#[repr(C)]
struct Resultado {
    codigo: c_int,
    detalle: c_int,
    mensaje: *const c_char,
}

impl Resultado {
    fn revisar(self, formato: Formato, medidas: (usize, usize)) -> Result<(), Error> {
        const SIN_CODEC: c_int = 3000;
        const PASA_LOS_LIMITES: c_int = 1000;
        const SIN_MEMORIA: c_int = 6;
        match (self.codigo, self.detalle) {
            (0, _) => Ok(()),
            (_, SIN_CODEC) => Err(Error::FaltaCodec(formato)),
            (SIN_MEMORIA, _) | (_, PASA_LOS_LIMITES) if medidas != (0, 0) => {
                Err(Error::MuyGrande(medidas.0, medidas.1))
            }
            _ => Err(Error::Danada),
        }
    }
}

type Puntero = *mut c_void;

/// Arma la tabla de funciones, todas con las mismas firmas desde la libheif 1.0.
macro_rules! funciones {
    ($($campo:ident: $nombre:literal, fn($($t:ty),*) $(-> $r:ty)?;)*) => {
        struct Heif {
            $($campo: unsafe extern "C" fn($($t),*) $(-> $r)?,)*
        }

        impl Heif {
            fn cargar() -> Option<Self> {
                // SAFETY: las firmas son las de las cabeceras de libheif 1.12 a 1.23, y la biblioteca
                // no se suelta nunca.
                unsafe {
                    let b = libc::dlopen(NOMBRE.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
                    if b.is_null() {
                        return None;
                    }
                    let este = Self {
                        $($campo: {
                            let f = libc::dlsym(b, $nombre.as_ptr());
                            if f.is_null() {
                                return None;
                            }
                            std::mem::transmute::<Puntero, unsafe extern "C" fn($($t),*) $(-> $r)?>(f)
                        },)*
                    };
                    // Desde la 1.13 los decodificadores vienen aparte, y esto los busca. Si alguno no
                    // carga, los demás sirven igual.
                    let f = libc::dlsym(b, c"heif_init".as_ptr());
                    if !f.is_null() {
                        let iniciar: unsafe extern "C" fn(Puntero) -> Resultado = std::mem::transmute(f);
                        iniciar(null_mut());
                    }
                    Some(este)
                }
            }
        }
    };
}

funciones! {
    contexto: c"heif_context_alloc", fn() -> Puntero;
    soltar_contexto: c"heif_context_free", fn(Puntero);
    leer: c"heif_context_read_from_memory_without_copy",
        fn(Puntero, *const u8, usize, *const c_void) -> Resultado;
    principal: c"heif_context_get_primary_image_handle", fn(Puntero, *mut Puntero) -> Resultado;
    soltar_principal: c"heif_image_handle_release", fn(Puntero);
    ancho: c"heif_image_handle_get_width", fn(Puntero) -> c_int;
    alto: c"heif_image_handle_get_height", fn(Puntero) -> c_int;
    con_opacidad: c"heif_image_handle_has_alpha_channel", fn(Puntero) -> c_int;
    decodificar: c"heif_decode_image",
        fn(Puntero, *mut Puntero, c_int, c_int, *const c_void) -> Resultado;
    soltar_imagen: c"heif_image_release", fn(Puntero);
    ancho_real: c"heif_image_get_width", fn(Puntero, c_int) -> c_int;
    alto_real: c"heif_image_get_height", fn(Puntero, c_int) -> c_int;
    pixeles: c"heif_image_get_plane_readonly", fn(Puntero, c_int, *mut c_int) -> *const u8;
}

fn heif() -> Option<&'static Heif> {
    static CARGADA: OnceLock<Option<Heif>> = OnceLock::new();
    CARGADA.get_or_init(Heif::cargar).as_ref()
}

/// Lo que hay que devolverle a la biblioteca.
struct Suelta(Puntero, unsafe extern "C" fn(Puntero));

impl Drop for Suelta {
    fn drop(&mut self) {
        // SAFETY: cada uno se guarda junto con la función que lo suelta, y una sola vez.
        unsafe { (self.1)(self.0) }
    }
}

pub fn abrir(datos: &[u8], formato: Formato, permiso: Permiso) -> Result<DelSistema, Error> {
    let h = heif().ok_or(Error::FaltaCodec(formato))?;
    let medida = |x: c_int| usize::try_from(x).unwrap_or(0);
    // SAFETY: `datos` vive más que el contexto que los lee, y a la imagen se la mira con las medidas
    // que ella misma dice tener.
    unsafe {
        let c = Suelta((h.contexto)(), h.soltar_contexto);
        if c.0.is_null() {
            return Err(Error::Danada);
        }
        (h.leer)(c.0, datos.as_ptr(), datos.len(), null()).revisar(formato, (0, 0))?;
        let mut p = null_mut();
        (h.principal)(c.0, &mut p).revisar(formato, (0, 0))?;
        let p = Suelta(p, h.soltar_principal);
        // Todavía no la decodificó: es lo que dice el archivo.
        let (ancho, alto) = (medida((h.ancho)(p.0)), medida((h.alto)(p.0)));
        zas_nucleo::validar_dimensiones(ancho, alto)?;
        // La biblioteca tiene a la vez lo que decodificó y lo que convirtió, y Zas, su copia.
        reservar(permiso, ancho * alto * 10, (ancho, alto))?;
        let opaca = (h.con_opacidad)(p.0) == 0;
        let mut i = null_mut();
        (h.decodificar)(p.0, &mut i, RGB, RGBA_DE_8_BITS, null())
            .revisar(formato, (ancho, alto))?;
        let i = Suelta(i, h.soltar_imagen);
        // Puede no tener el tamaño que decía el archivo.
        let ancho = medida((h.ancho_real)(i.0, INTERCALADO));
        let alto = medida((h.alto_real)(i.0, INTERCALADO));
        zas_nucleo::validar_dimensiones(ancho, alto)?;
        let mut paso = 0;
        let origen = (h.pixeles)(i.0, INTERCALADO, &mut paso);
        let paso = medida(paso);
        if origen.is_null() || paso < ancho * 4 {
            return Err(Error::Danada);
        }
        let origen = std::slice::from_raw_parts(origen, paso * (alto - 1) + ancho * 4);
        let mapa = copiar(origen, paso, ancho, alto);
        Ok(DelSistema { mapa, orientacion: Orientacion::NORMAL, icc: icc_de_heif(datos), opaca })
    }
}

/// De RGBA a BGRA, con las filas juntas.
fn copiar(origen: &[u8], paso: usize, ancho: usize, alto: usize) -> Mapa {
    let mut bgrx = vec![0u8; ancho * alto * 4];
    let filas = alto.div_ceil(nucleos());
    std::thread::scope(|s| {
        for (franja, desde) in bgrx.chunks_mut(filas * ancho * 4).zip(origen.chunks(filas * paso)) {
            s.spawn(move || {
                for (a, de) in franja.chunks_mut(ancho * 4).zip(desde.chunks(paso)) {
                    for (a, de) in a.as_chunks_mut::<4>().0.iter_mut().zip(de.as_chunks::<4>().0) {
                        *a = [de[2], de[1], de[0], de[3]];
                    }
                }
            });
        }
    });
    Mapa { ancho, alto, bgrx }
}

/// El paquete que hay que instalar, con el nombre que tiene en esta distribución.
pub fn paquete(formato: Formato) -> &'static str {
    let datos = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    paquete_en(&datos, formato, heif().is_some())
}

fn paquete_en(os_release: &str, formato: Formato, hay_biblioteca: bool) -> &'static str {
    let familia = |quien: &[&str]| {
        os_release
            .lines()
            .filter_map(|r| r.strip_prefix("ID=").or_else(|| r.strip_prefix("ID_LIKE=")))
            .flat_map(|v| v.trim_matches(['"', '\'']).split(' '))
            .any(|v| quien.contains(&v))
    };
    let debian = familia(&["debian", "ubuntu"]);
    match formato {
        _ if debian && !hay_biblioteca => "libheif1",
        Formato::Heic if debian => "libheif-plugin-libde265",
        Formato::Avif if debian => "libheif-plugin-aomdec",
        // El de siempre viene sin HEVC, por las patentes; este lo tiene RPM Fusion.
        Formato::Heic if familia(&["fedora", "rhel"]) => "libheif-freeworld",
        _ => "libheif",
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::path::Path;
    use zas_nucleo::{Foto, usar_sistema};

    const FONDO: [u8; 3] = [10, 20, 30];

    fn foto(nombre: &str, destino: (usize, usize)) -> Result<Foto, Error> {
        usar_sistema(abrir);
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        zas_nucleo::abrir(&raiz.join(nombre), destino, FONDO, 2)
    }

    /// El color a tantos décimos del ancho y del alto.
    fn color(f: &Foto, x: usize, y: usize) -> [u8; 3] {
        let m = &f.mapa;
        let [b, g, r, _] = m.bgrx.as_chunks::<4>().0[m.alto * y / 10 * m.ancho + m.ancho * x / 10];
        [r, g, b]
    }

    fn cerca(que: &str, a: [u8; 3], b: [u8; 3]) {
        assert!(a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 5), "{que}: {a:?}, y va {b:?}");
    }

    #[test]
    #[ignore = "necesita la libheif del sistema"]
    fn sale_derecha() {
        for nombre in ["tools/muestras/girada.heic", "tools/muestras/girada.avif"] {
            for (destino, tamano) in [((2000, 2000), (600, 900)), ((300, 300), (200, 300))] {
                let f = foto(nombre, destino).unwrap();
                assert_eq!((f.original, (f.mapa.ancho, f.mapa.alto)), ((600, 900), tamano));
                cerca(nombre, color(&f, 1, 1), [255, 0, 0]);
                cerca(nombre, color(&f, 9, 1), [0, 255, 0]);
                cerca(nombre, color(&f, 1, 9), [0, 0, 255]);
                cerca(nombre, color(&f, 9, 9), [255, 255, 255]);
            }
        }
    }

    #[test]
    #[ignore = "necesita la libheif del sistema"]
    fn aplica_el_perfil_de_color() {
        for nombre in ["tools/muestras/p3.heic", "tools/muestras/p3.avif"] {
            let f = foto(nombre, (2000, 2000)).unwrap();
            assert_eq!(f.original, (800, 600));
            cerca(nombre, color(&f, 5, 5), [209, 147, 91]);
        }
    }

    #[test]
    #[ignore = "necesita la libheif del sistema"]
    fn lo_transparente_deja_ver_el_fondo() {
        for nombre in ["crates/mac/muestras/velo.heic", "crates/mac/muestras/velo.avif"] {
            let f = foto(nombre, (2000, 2000)).unwrap();
            cerca(nombre, color(&f, 2, 5), [105, 60, 40]);
            cerca(nombre, color(&f, 8, 5), [200, 100, 50]);
        }
    }

    #[test]
    #[ignore = "necesita la libheif del sistema"]
    fn un_archivo_roto_no_rompe_nada() {
        let entera = include_bytes!("../../../tools/muestras/girada.heic");
        let abrir = |d: &[u8]| abrir(d, Formato::Heic, &|_| true);
        assert!(abrir(entera).is_ok());
        for i in (0..entera.len()).step_by(entera.len() / 60) {
            let mut rota = entera.to_vec();
            rota[i..].iter_mut().take(8).for_each(|b| *b ^= 0xa5);
            _ = abrir(&rota);
            _ = abrir(&entera[..i]);
        }
        assert_eq!(abrir(entera.get(..99).unwrap()).err(), Some(Error::Danada));
        let nunca = super::abrir(entera, Formato::Heic, &|_| false);
        assert_eq!(nunca.err(), Some(Error::Cancelada));
    }

    #[test]
    fn dice_que_paquete_falta() {
        let zorin = "NAME=\"Zorin OS\"\nID=zorin\nID_LIKE=\"ubuntu debian\"\n";
        assert_eq!(paquete_en(zorin, Formato::Heic, false), "libheif1");
        assert_eq!(paquete_en(zorin, Formato::Heic, true), "libheif-plugin-libde265");
        assert_eq!(paquete_en("ID=fedora\n", Formato::Heic, true), "libheif-freeworld");
        assert_eq!(paquete_en("ID=fedora\n", Formato::Avif, false), "libheif");
        assert_eq!(paquete_en("ID=arch\n", Formato::Heic, false), "libheif");
        assert_eq!(paquete_en("", Formato::Avif, true), "libheif");
    }
}
