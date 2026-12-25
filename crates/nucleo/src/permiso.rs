//! Quien pide una foto decide cuándo hay memoria para abrirla y si todavía hace falta.

use crate::Error;
use std::io::{self, BufRead, Cursor, Read, Seek, SeekFrom};

/// Lo que está por hacerse, con los bytes que va a ocupar.
#[derive(Clone, Copy)]
pub enum Paso<'a> {
    Leer(usize),
    Decodificar(usize),
    /// Nada nuevo: solo pregunta si conviene seguir.
    Seguir,
    /// Unas filas de la foto ya están terminadas. También pregunta si conviene seguir.
    Parte(Parte<'a>),
}

/// Filas seguidas de una foto que todavía se está abriendo.
#[derive(Clone, Copy)]
pub struct Parte<'a> {
    /// Tamaño que va a tener la foto entera.
    pub ancho: usize,
    pub alto: usize,
    /// Lugar de la primera fila.
    pub y: usize,
    pub pixeles: &'a [u8],
}

/// Puede demorar la respuesta hasta que haya memoria. Con `false` se abandona la foto.
pub type Permiso<'a> = &'a dyn Fn(Paso) -> bool;

pub fn siempre(_: Paso) -> bool {
    true
}

/// Pide permiso para decodificar una foto de tamaño `original` que va a ocupar `bytes`.
pub fn reservar(permiso: Permiso, bytes: usize, original: (usize, usize)) -> Result<(), Error> {
    /// Desde acá vale la pena preguntarle antes al sistema.
    const MUCHO: usize = 256 * 1024 * 1024;
    if !permiso(Paso::Decodificar(bytes)) {
        return Err(Error::Cancelada);
    }
    // Quedarse sin memoria a mitad de camino cierra el programa: mejor saberlo ahora.
    let mut prueba = Vec::<u8>::new();
    if bytes > MUCHO && std::hint::black_box(&mut prueba).try_reserve_exact(bytes).is_err() {
        return Err(Error::MuyGrande(original.0, original.1));
    }
    Ok(())
}

/// El archivo ya leído. Falla si la foto deja de hacer falta, para cortar la decodificación.
pub struct Lector<'a> {
    datos: Cursor<&'a [u8]>,
    permiso: Permiso<'a>,
    /// Desde qué posición toca volver a preguntar.
    proxima: u64,
}

impl<'a> Lector<'a> {
    const CADA: u64 = 4096;

    pub fn nuevo(datos: &'a [u8], permiso: Permiso<'a>) -> Self {
        Self { datos: Cursor::new(datos), permiso, proxima: 0 }
    }

    fn revisar(&mut self) -> io::Result<()> {
        let aca = self.datos.position();
        if aca >= self.proxima {
            self.proxima = aca + Self::CADA;
            if !(self.permiso)(Paso::Seguir) {
                return Err(io::Error::other("ya no hace falta"));
            }
        }
        Ok(())
    }
}

impl Read for Lector<'_> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.revisar()?;
        self.datos.read(b)
    }

    fn read_exact(&mut self, b: &mut [u8]) -> io::Result<()> {
        self.revisar()?;
        self.datos.read_exact(b)
    }
}

impl BufRead for Lector<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.revisar()?;
        self.datos.fill_buf()
    }

    fn consume(&mut self, n: usize) {
        self.datos.consume(n);
    }
}

impl Seek for Lector<'_> {
    fn seek(&mut self, a: SeekFrom) -> io::Result<u64> {
        self.datos.seek(a)
    }
}
