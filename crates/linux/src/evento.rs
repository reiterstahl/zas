//! Lo que le pasa a la ventana, igual para X11 y para Wayland. Los lugares van en píxeles desde arriba
//! a la izquierda, barra de título incluida.

use crate::memoria::Lienzo;
use crate::portapapeles::Imagen;
use std::error::Error;
use std::os::fd::RawFd;
use std::path::PathBuf;
use std::time::Instant;

pub type Res<T> = Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tecla {
    Escape,
    Siguiente,
    Anterior,
    Inicio,
    Fin,
    Arriba,
    Abajo,
    Entrar,
    F11,
    /// En minúscula.
    Letra(char),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Boton {
    Izquierdo,
    Derecho,
    Atras,
    Adelante,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Evento {
    Tecla {
        tecla: Tecla,
        ctrl: bool,
        repetida: bool,
    },
    Apretar(Boton),
    Soltar(Boton),
    Mover((f64, f64)),
    /// El cursor se fue de la ventana.
    Salir,
    /// Pasos de la rueda; hacia adelante es positivo.
    Rueda(f64),
    /// Con dos dedos sobre el panel táctil, en píxeles.
    Deslizar(f64, f64),
    FinDeslizar,
    /// Soltaron un archivo encima.
    Archivo(PathBuf),
    /// Cambió el tamaño, la densidad o el modo.
    Medidas,
    /// Hay que volver a pintar.
    Pintar,
    Cerrar,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Medidas {
    /// De la ventana entera.
    pub ancho: usize,
    pub alto: usize,
    /// Lo que ocupa la barra de título, si la dibuja Zas.
    pub barra: usize,
    /// Píxeles por punto.
    pub densidad: f64,
}

impl Medidas {
    /// Lugar para la foto.
    pub fn interior(&self) -> (usize, usize) {
        (self.ancho, self.alto - self.barra)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Borde {
    Arriba,
    Abajo,
    Izquierda,
    Derecha,
    ArribaIzquierda,
    ArribaDerecha,
    AbajoIzquierda,
    AbajoDerecha,
}

/// Cómo se llaman los archivos que se arrastran de un programa a otro.
pub const LISTA_DE_ARCHIVOS: &str = "text/uri-list";
/// De una lista de archivos alcanza con el comienzo: se abre el primero.
pub const MAX_LISTA: usize = 64 * 1024;

/// Si se puede ver lo que hay detrás de la ventana.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Detras {
    Si,
    /// A pantalla completa, el escritorio lo tapa.
    EnVentana,
    Nunca,
}

pub trait Ventana {
    /// Antes de crearla ya se sabe, o se supone, cómo va a ser: alcanza para pedir la foto.
    fn medidas(&self) -> Medidas;
    fn es_completa(&self) -> bool;
    fn esta_maximizada(&self) -> bool;
    /// `color` es lo que se ve hasta el primer cuadro, donde la ventana aparece antes.
    fn crear(&mut self, titulo: &str, color: [u8; 3]) -> Res<()>;
    /// Pide que lo que se pinte pueda dejar ver lo de atrás. También antes de crearla.
    fn traslucir(&mut self, si: bool) -> Res<()>;
    /// ¿El próximo lienzo admite un fondo que no sea opaco?
    fn es_traslucida(&self) -> bool;
    fn detras(&self) -> Detras;
    /// ¿Cuesta poco pasar de opaca a traslúcida, para hacerlo solo un momento?
    fn cambia_facil(&self) -> bool;
    /// Dónde está el mouse, en la ventana, si se sabe antes de que se mueva.
    fn mouse_al_abrir(&self) -> Option<(f64, f64)>;
    /// Junta lo que haya llegado, sin esperar.
    fn eventos(&mut self, llegaron: &mut Vec<Evento>) -> Res<()>;
    /// Para esperar a que llegue algo más.
    fn fd(&self) -> RawFd;
    /// Cuándo hay que volver a mirar aunque no llegue nada.
    fn plazo(&self) -> Option<Instant>;
    /// ¿Conviene pintar ahora? Si no, llega algo cuando convenga.
    fn lista(&self) -> bool;
    /// Dónde pintar el próximo cuadro. Puede traer cualquier cosa dibujada.
    fn lienzo(&mut self) -> Res<Option<Lienzo>>;
    fn presentar(&mut self, l: Lienzo) -> Res<()>;
    /// Espera a que el servidor haya recibido todo.
    fn asegurar(&mut self) -> Res<()>;
    fn titular(&mut self, titulo: &str) -> Res<()>;
    fn poner_completa(&mut self, completa: bool) -> Res<()>;
    fn alternar_maximizada(&mut self) -> Res<()>;
    fn minimizar(&mut self) -> Res<()>;
    /// Desde acá, el escritorio la mueve con el mouse.
    fn mover(&mut self) -> Res<()>;
    fn estirar(&mut self, borde: Borde) -> Res<()>;
    fn cursor(&mut self, borde: Option<Borde>);
    /// Se queda con el portapapeles. La imagen llega después: quien la pida antes la espera.
    fn ofrecer(&mut self) -> Res<()>;
    /// La imagen de lo último que se ofreció, o nada si no se pudo preparar.
    fn entregar(&mut self, png: Option<Imagen>) -> Res<()>;
    /// Lo que hay para pegar es de Zas, o alguien lo está recibiendo.
    fn ofrece(&self) -> bool;
    /// Cierra la ventana, pero sigue ofreciendo lo copiado.
    fn esconder(&mut self) -> Res<()>;
    /// Guarda el lugar para la próxima vez.
    fn recordar(&self);
    /// Cómo la nombra el escritorio, para que un diálogo aparezca adelante.
    fn nombre(&self) -> String;
}
