//! Lo que Zas recuerda entre una vez y otra, en `HKCU\Software\Zas`.

use crate::dinamico::funcion;
use crate::idioma::Idioma;
use std::ffi::c_void;
use windows::Win32::Foundation::RECT;
use windows::core::{PCWSTR, s, w};
use zas_nucleo::marca::TINTA;

const CLAVE: PCWSTR = w!("Software\\Zas");
const EFECTO: PCWSTR = w!("EfectoApertura");
const PREPARAR: PCWSTR = w!("PrepararPrimera");
const MODO: PCWSTR = w!("ModoVentana");
const AL_ABRIR: PCWSTR = w!("AlAbrir");
const REPETIR: PCWSTR = w!("RepetirAnimacion");
const IDIOMA: PCWSTR = w!("Idioma");
const COLOR: PCWSTR = w!("ColorFondo");
const TRANSPARENCIA: PCWSTR = w!("Transparencia");
const PRESENTADO: PCWSTR = w!("Presentado");
const LUGAR: PCWSTR = w!("Ventana");
const HKCU: isize = 0x8000_0001_u32 as i32 as isize;
const REG_BINARY: u32 = 3;
const REG_DWORD: u32 = 4;

/// Fondo del visor. El de fábrica es opaco porque es lo más rápido: no espera a la GPU.
#[derive(Clone, Copy, PartialEq)]
pub struct Aspecto {
    pub color: [u8; 3],
    /// De 0, opaco, a 90 por ciento.
    pub transparencia: u8,
}

impl Default for Aspecto {
    fn default() -> Self {
        Self { color: TINTA, transparencia: 0 }
    }
}

/// Cómo aparece una foto nueva.
#[derive(Clone, Copy, PartialEq)]
pub enum AlAbrir {
    Ultima,
    Completa,
    Ventana,
}

/// Dónde quedó la ventana la última vez.
#[derive(Clone, Copy)]
pub struct Lugar {
    /// Bordes incluidos y sin maximizar, en coordenadas de pantalla.
    pub marco: RECT,
    pub maximizada: bool,
    /// Lugar para la foto. Permite pedirla a la medida justa antes de crear la ventana.
    pub interior: (usize, usize),
}

/// Encendido solo si alguien lo pidió.
pub fn efecto() -> bool {
    leer::<u32>(EFECTO) == Some(1)
}

pub fn guardar_efecto(si: bool) -> bool {
    guardar(EFECTO, REG_DWORD, &(si as u32))
}

/// ¿Está puesta la tarea que prepara la primera foto?
pub fn preparar() -> bool {
    leer::<u32>(PREPARAR) == Some(1)
}

pub fn guardar_preparar(si: bool) -> bool {
    guardar(PREPARAR, REG_DWORD, &(si as u32))
}

pub fn aspecto() -> Aspecto {
    let de_fabrica = Aspecto::default();
    Aspecto {
        color: leer::<u32>(COLOR).map_or(de_fabrica.color, |c| {
            let [_, r, g, b] = c.to_be_bytes();
            [r, g, b]
        }),
        transparencia: leer::<u32>(TRANSPARENCIA).unwrap_or(0).min(90) as u8,
    }
}

pub fn guardar_aspecto(a: &Aspecto) -> bool {
    let [r, g, b] = a.color;
    guardar(COLOR, REG_DWORD, &u32::from_be_bytes([0, r, g, b]))
        && guardar(TRANSPARENCIA, REG_DWORD, &(a.transparencia as u32))
}

pub fn al_abrir() -> AlAbrir {
    match leer::<u32>(AL_ABRIR) {
        Some(1) => AlAbrir::Completa,
        Some(2) => AlAbrir::Ventana,
        _ => AlAbrir::Ultima,
    }
}

pub fn guardar_al_abrir(m: AlAbrir) -> bool {
    guardar(AL_ABRIR, REG_DWORD, &(m as u32))
}

/// ¿Se repiten las animaciones? Nada si cada imagen hace lo suyo.
pub fn repetir() -> Option<bool> {
    leer::<u32>(REPETIR).filter(|n| *n < 2).map(|n| n == 1)
}

pub fn guardar_repetir(si: Option<bool>) -> bool {
    guardar(REPETIR, REG_DWORD, &si.map_or(2u32, |s| s as u32))
}

pub fn idioma() -> Idioma {
    match leer::<u32>(IDIOMA) {
        Some(1) => Idioma::Espanol,
        Some(2) => Idioma::Ingles,
        _ => Idioma::Automatico,
    }
}

pub fn guardar_idioma(i: Idioma) -> bool {
    guardar(IDIOMA, REG_DWORD, &(i as u32))
}

/// ¿Toca abrir la foto en una ventana y no a pantalla completa?
pub fn abrir_en_ventana() -> bool {
    match al_abrir() {
        AlAbrir::Ultima => leer::<u32>(MODO) == Some(1),
        AlAbrir::Completa => false,
        AlAbrir::Ventana => true,
    }
}

/// `true` una sola vez: la primera que se usa Zas.
pub fn estrenar() -> bool {
    leer::<u32>(PRESENTADO).is_none() && guardar(PRESENTADO, REG_DWORD, &1u32)
}

pub fn guardar_modo_ventana(si: bool) {
    guardar(MODO, REG_DWORD, &(si as u32));
}

pub fn lugar() -> Option<Lugar> {
    let [left, top, right, bottom, maximizada, ancho, alto] = leer::<[i32; 7]>(LUGAR)?;
    (right > left && bottom > top && ancho > 0 && alto > 0).then_some(Lugar {
        marco: RECT { left, top, right, bottom },
        maximizada: maximizada != 0,
        interior: (ancho as usize, alto as usize),
    })
}

pub fn guardar_lugar(l: &Lugar) {
    let m = l.marco;
    let (ancho, alto) = (l.interior.0 as i32, l.interior.1 as i32);
    let datos = [m.left, m.top, m.right, m.bottom, l.maximizada as i32, ancho, alto];
    guardar(LUGAR, REG_BINARY, &datos);
}

/// Los tipos que se guardan tal cual en el registro: cualquier combinación de bytes les sirve.
trait Plano: Copy + Default {
    const TIPO: u32;
}
impl Plano for u32 {
    const TIPO: u32 = 0x10; // RRF_RT_REG_DWORD
}
impl Plano for [i32; 7] {
    const TIPO: u32 = 0x08; // RRF_RT_REG_BINARY
}

fn leer<T: Plano>(nombre: PCWSTR) -> Option<T> {
    type F = unsafe extern "system" fn(
        isize,
        PCWSTR,
        PCWSTR,
        u32,
        *mut u32,
        *mut c_void,
        *mut u32,
    ) -> u32;
    // kernelbase ya está cargada en todo proceso; advapi32 no.
    let f = funcion(w!("kernelbase.dll"), s!("RegGetValueW")).ok()?;
    let (mut valor, mut largo) = (T::default(), size_of::<T>() as u32);
    let r = unsafe {
        let f: F = std::mem::transmute(f);
        let datos = (&raw mut valor).cast();
        f(HKCU, CLAVE, nombre, T::TIPO, std::ptr::null_mut(), datos, &mut largo)
    };
    (r == 0 && largo as usize == size_of::<T>()).then_some(valor)
}

fn guardar<T: Plano>(nombre: PCWSTR, tipo: u32, valor: &T) -> bool {
    type F = unsafe extern "system" fn(isize, PCWSTR, PCWSTR, u32, *const c_void, u32) -> u32;
    let Ok(f) = funcion(w!("advapi32.dll"), s!("RegSetKeyValueW")) else { return false };
    let datos = (&raw const *valor).cast();
    unsafe {
        let f: F = std::mem::transmute(f);
        f(HKCU, CLAVE, nombre, tipo, datos, size_of::<T>() as u32) == 0
    }
}
