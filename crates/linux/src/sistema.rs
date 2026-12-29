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
const YCBCR: c_int = 0;
const INTERCALADO: c_int = 10;
const Y: c_int = 0;
const CB: c_int = 1;
const CR: c_int = 2;

#[repr(C)]
struct Resultado {
    codigo: c_int,
    detalle: c_int,
    mensaje: *const c_char,
}

impl Resultado {
    fn revisar(self, formato: Formato, medidas: (usize, usize)) -> Result<(), Error> {
        // El segundo es el de las versiones nuevas.
        const SIN_CODEC: [c_int; 2] = [3000, 6003];
        const PASA_LOS_LIMITES: c_int = 1000;
        const SIN_MEMORIA: c_int = 6;
        match (self.codigo, self.detalle) {
            (0, _) => Ok(()),
            (_, d) if SIN_CODEC.contains(&d) => Err(Error::FaltaCodec(formato)),
            (SIN_MEMORIA, _) | (_, PASA_LOS_LIMITES) if medidas != (0, 0) => {
                Err(Error::MuyGrande(medidas.0, medidas.1))
            }
            _ => Err(Error::Danada),
        }
    }
}

type Puntero = *mut c_void;

/// El principio de `heif_color_profile_nclx`, que no cambió nunca.
#[repr(C)]
struct Nclx {
    version: u8,
    primarios: c_int,
    curva: c_int,
    matriz: c_int,
    rango_completo: u8,
}

/// Arma la tabla de funciones, todas con las mismas firmas desde la libheif 1.0.
macro_rules! funciones {
    ($($campo:ident: $nombre:literal, fn($($t:ty),*) $(-> $r:ty)?;)*) => {
        struct Heif {
            $($campo: unsafe extern "C" fn($($t),*) $(-> $r)?,)*
            version: Option<unsafe extern "C" fn() -> u32>,
            /// Cómo conviene pedir la foto para que no la convierta. Está desde la 1.16.
            preferido: Option<unsafe extern "C" fn(Puntero, *mut c_int, *mut c_int) -> Resultado>,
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
                        version: std::mem::transmute::<Puntero, Option<_>>(libc::dlsym(
                            b,
                            c"heif_get_version_number".as_ptr(),
                        )),
                        preferido: std::mem::transmute::<Puntero, Option<_>>(libc::dlsym(
                            b,
                            c"heif_image_handle_get_preferred_decoding_colorspace".as_ptr(),
                        )),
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
    bits_del_archivo: c"heif_image_handle_get_luma_bits_per_pixel", fn(Puntero) -> c_int;
    bits: c"heif_image_get_bits_per_pixel_range", fn(Puntero, c_int) -> c_int;
    espacio: c"heif_image_get_colorspace", fn(Puntero) -> c_int;
    submuestreo: c"heif_image_get_chroma_format", fn(Puntero) -> c_int;
    nclx: c"heif_image_get_nclx_color_profile", fn(Puntero, *mut *mut Nclx) -> Resultado;
    soltar_nclx: c"heif_nclx_color_profile_free", fn(*mut Nclx);
}

impl Heif {
    /// El submuestreo con que está guardada una foto que Zas puede convertir por su cuenta.
    unsafe fn para_convertir(&self, p: &Suelta) -> Option<c_int> {
        // Las de antes la convierten igual, y pedirla así no ahorra nada.
        const DESDE: u32 = (1 << 24) | (21 << 16);
        let (mut espacio, mut forma) = (0, 0);
        // SAFETY: `p` es la foto principal de un contexto abierto.
        unsafe {
            if self.version?() < DESDE {
                return None;
            }
            let r = self.preferido?(p.0, &mut espacio, &mut forma);
            let sirve = r.codigo == 0 && espacio == YCBCR && matches!(forma, 1..=3);
            (sirve && (self.con_opacidad)(p.0) == 0 && (self.bits_del_archivo)(p.0) == 8)
                .then_some(forma)
        }
    }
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
        let decodificar = |espacio, forma| {
            let mut i = null_mut();
            (h.decodificar)(p.0, &mut i, espacio, forma, null()).revisar(formato, (ancho, alto))?;
            Ok(Suelta(i, h.soltar_imagen))
        };
        let lista = |mapa| DelSistema {
            mapa,
            orientacion: Orientacion::NORMAL,
            icc: icc_de_heif(datos),
            opaca,
        };
        // La biblioteca pasa los colores a RGB con un solo hilo: en lo más común, lo hace Zas.
        if let Some(forma) = h.para_convertir(&p) {
            let i = decodificar(YCBCR, forma)?;
            if let Some(planos) = Planos::de(h, &i) {
                zas_nucleo::validar_dimensiones(planos.ancho, planos.alto)?;
                return Ok(lista(planos.convertir()));
            }
        }
        let i = decodificar(RGB, RGBA_DE_8_BITS)?;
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
        Ok(lista(copiar(origen, paso, ancho, alto)))
    }
}

/// Una foto opaca de 8 bits, con la luz y los dos colores cada uno por su lado.
struct Planos<'a> {
    ancho: usize,
    alto: usize,
    /// Cada plano y cuánto hay de una fila a la siguiente.
    planos: [(&'a [u8], usize); 3],
    /// Cuántas veces hay que dividir por dos para dar con el color de un punto.
    mitades: (u32, u32),
}

impl<'a> Planos<'a> {
    /// `None`: es de otra clase, y la convierte la biblioteca.
    fn de(h: &Heif, i: &'a Suelta) -> Option<Self> {
        // SAFETY: la imagen vive tanto como `Planos`, y a cada plano se lo mira con sus medidas.
        unsafe {
            if (h.espacio)(i.0) != YCBCR {
                return None;
            }
            let mitades = match (h.submuestreo)(i.0) {
                1 => (1, 1),
                2 => (1, 0),
                3 => (0, 0),
                _ => return None,
            };
            let mut n = null_mut();
            // Zas convierte lo de siempre, BT.601 con rango completo, que es también lo que se supone si
            // no dice nada. La biblioteca suele entregar así también las demás.
            if (h.nclx)(i.0, &mut n).codigo == 0 && !n.is_null() {
                let comun = matches!((*n).matriz, 2 | 5 | 6) && (*n).rango_completo != 0;
                (h.soltar_nclx)(n);
                if !comun {
                    return None;
                }
            }
            let plano = |canal, ancho: usize, alto: usize| {
                let mut paso = 0;
                let p = (h.pixeles)(i.0, canal, &mut paso);
                let paso = usize::try_from(paso).ok()?;
                let de_ancho = usize::try_from((h.ancho_real)(i.0, canal)).ok()?;
                let de_alto = usize::try_from((h.alto_real)(i.0, canal)).ok()?;
                let sirve = !p.is_null()
                    && (h.bits)(i.0, canal) == 8
                    && (ancho, alto) == (de_ancho, de_alto)
                    && paso >= ancho;
                sirve.then(|| (std::slice::from_raw_parts(p, paso * (alto - 1) + ancho), paso))
            };
            let ancho = usize::try_from((h.ancho_real)(i.0, Y)).ok().filter(|v| *v > 0)?;
            let alto = usize::try_from((h.alto_real)(i.0, Y)).ok().filter(|v| *v > 0)?;
            let (a, b) = (ancho.div_ceil(1 << mitades.0), alto.div_ceil(1 << mitades.1));
            let planos = [plano(Y, ancho, alto)?, plano(CB, a, b)?, plano(CR, a, b)?];
            Some(Self { ancho, alto, planos, mitades })
        }
    }

    fn convertir(&self) -> Mapa {
        let mut bgrx = vec![0u8; self.ancho * self.alto * 4];
        let filas = self.alto.div_ceil(nucleos());
        std::thread::scope(|s| {
            for (n, franja) in bgrx.chunks_mut(filas * self.ancho * 4).enumerate() {
                s.spawn(move || {
                    let mut colores = [vec![0u8; self.ancho + 1], vec![0u8; self.ancho + 1]];
                    for (y, a) in franja.chunks_mut(self.ancho * 4).enumerate() {
                        self.fila(n * filas + y, &mut colores, a);
                    }
                });
            }
        });
        Mapa { ancho: self.ancho, alto: self.alto, bgrx }
    }

    fn fila(&self, y: usize, colores: &mut [Vec<u8>; 2], a: &mut [u8]) {
        let [luz, cb, cr] = self.planos;
        let desde = |(p, paso): (&'a [u8], usize), y: usize, ancho: usize| &p[y * paso..][..ancho];
        for (ancha, plano) in colores.iter_mut().zip([cb, cr]) {
            let fila = desde(plano, y >> self.mitades.1, self.ancho.div_ceil(1 << self.mitades.0));
            if self.mitades.0 == 0 {
                ancha[..self.ancho].copy_from_slice(fila);
            } else {
                for (dos, v) in ancha.as_chunks_mut::<2>().0.iter_mut().zip(fila) {
                    *dos = [*v; 2];
                }
            }
        }
        let luz = desde(luz, y, self.ancho);
        let puntos = a.as_chunks_mut::<4>().0.iter_mut().zip(luz);
        for ((a, l), (u, v)) in puntos.zip(colores[0].iter().zip(&colores[1])) {
            let l = i32::from(*l) * 256 + 128;
            let (u, v) = (i32::from(*u) - 128, i32::from(*v) - 128);
            let c = |x: i32| (x >> 8).clamp(0, 255) as u8;
            *a = [c(l + 454 * u), c(l - 88 * u - 183 * v), c(l + 359 * v), 255];
        }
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

    /// Lo que convierte Zas contra lo que convierte la biblioteca. `ZAS_FOTOS` suma otras.
    #[test]
    #[ignore = "necesita la libheif del sistema"]
    fn los_colores_son_los_de_la_biblioteca() {
        let h = heif().unwrap();
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/muestras");
        let mut rutas: Vec<_> =
            ["girada.heic", "girada.avif", "p3.heic", "p3.avif"].map(|n| raiz.join(n)).into();
        let otras = std::env::var("ZAS_FOTOS").unwrap_or_default();
        rutas.extend(otras.split(':').filter(|r| !r.is_empty()).map(Into::into));
        for ruta in rutas {
            let datos = std::fs::read(&ruta).unwrap();
            // SAFETY: igual que en `abrir`.
            unsafe {
                let c = Suelta((h.contexto)(), h.soltar_contexto);
                (h.leer)(c.0, datos.as_ptr(), datos.len(), null());
                let mut p = null_mut();
                (h.principal)(c.0, &mut p);
                let p = Suelta(p, h.soltar_principal);
                let imagen = |espacio, forma| {
                    let mut i = null_mut();
                    assert_eq!((h.decodificar)(p.0, &mut i, espacio, forma, null()).codigo, 0);
                    Suelta(i, h.soltar_imagen)
                };
                let Some(forma) = h.para_convertir(&p) else {
                    println!("{}: la convierte la biblioteca", ruta.display());
                    continue;
                };
                let nuestra = imagen(YCBCR, forma);
                let planos = Planos::de(h, &nuestra).unwrap();
                let m = planos.convertir();
                let suya = imagen(RGB, RGBA_DE_8_BITS);
                let mut paso = 0;
                let o = (h.pixeles)(suya.0, INTERCALADO, &mut paso);
                let paso = paso as usize;
                let o = std::slice::from_raw_parts(o, paso * (m.alto - 1) + m.ancho * 4);
                let suya = copiar(o, paso, m.ancho, m.alto);
                let distancia = |(a, b): (&u8, &u8)| u64::from(a.abs_diff(*b));
                let pares = || m.bgrx.iter().zip(&suya.bgrx).map(distancia);
                let media = pares().sum::<u64>() as f64 / m.bgrx.len() as f64;
                println!(
                    "{}: mitades {:?}, hasta {}, media {media:.3}",
                    ruta.display(),
                    planos.mitades,
                    pares().max().unwrap()
                );
                assert!(media < 1.0);
            }
        }
    }

    /// Qué parte tarda. `ZAS_FOTOS`: archivos, separados por `:`.
    #[test]
    #[ignore = "mide, no comprueba"]
    fn tiempos() {
        let Ok(fotos) = std::env::var("ZAS_FOTOS") else { return };
        use std::time::Instant;
        let t = Instant::now();
        assert!(heif().is_some());
        println!("cargar la biblioteca: {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
        usar_sistema(abrir);
        for ruta in fotos.split(':') {
            let datos = std::fs::read(ruta).unwrap();
            let formato = if ruta.ends_with("avif") { Formato::Avif } else { Formato::Heic };
            let medir = |f: &dyn Fn()| {
                let mut ms: Vec<f64> = (0..5)
                    .map(|_| {
                        let t = Instant::now();
                        f();
                        t.elapsed().as_secs_f64() * 1000.0
                    })
                    .collect();
                ms.sort_by(f64::total_cmp);
                ms[2]
            };
            let suya = || {
                let h = heif().unwrap();
                // SAFETY: igual que en `abrir`.
                unsafe {
                    let c = Suelta((h.contexto)(), h.soltar_contexto);
                    (h.leer)(c.0, datos.as_ptr(), datos.len(), null());
                    let mut p = null_mut();
                    (h.principal)(c.0, &mut p);
                    let p = Suelta(p, h.soltar_principal);
                    let mut i = null_mut();
                    (h.decodificar)(p.0, &mut i, RGB, RGBA_DE_8_BITS, null());
                    Suelta(i, h.soltar_imagen);
                }
            };
            let convertida = medir(&suya);
            let biblioteca = medir(&|| _ = abrir(&datos, formato, &|_| true).unwrap());
            print!("biblioteca {convertida:.0} + copia, otra vez {:.0}; ", medir(&suya));
            let m = abrir(&datos, formato, &|_| true).unwrap().mapa;
            let copia = medir(&|| _ = copiar(&m.bgrx, m.ancho * 4, m.ancho, m.alto));
            let entera =
                medir(&|| _ = zas_nucleo::abrir(Path::new(ruta), (1920, 1080), FONDO, 8).unwrap());
            println!(
                "{ruta}: decodificar {biblioteca:.0} ms ({copia:.0} de copia), lista {entera:.0}"
            );
        }
    }

    #[test]
    fn sin_decodificador_no_dice_que_esta_danada() {
        let error = |codigo, detalle| {
            Resultado { codigo, detalle, mensaje: null() }.revisar(Formato::Heic, (0, 0)).err()
        };
        assert_eq!(error(0, 0), None);
        assert_eq!(error(4, 3000), Some(Error::FaltaCodec(Formato::Heic)));
        assert_eq!(error(11, 6003), Some(Error::FaltaCodec(Formato::Heic)));
        assert_eq!(error(2, 100), Some(Error::Danada));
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
