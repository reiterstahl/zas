//! Preparar la primera foto.
//!
//! El antivirus de Windows revisa `zas.exe` entero antes de dejarlo arrancar, y se olvida al apagar la PC,
//! cuando él mismo termina de arrancar, cerca de un minuto después, y cada vez que se actualiza: la próxima
//! foto espera cerca de 100 ms. Leer el archivo no alcanza para que lo revise; ejecutarlo, sí. Con esta
//! opción, una tarea de Windows lo ejecuta en esos momentos. Zas termina enseguida: no muestra nada ni
//! queda en memoria.

use crate::dinamico;
use windows::Win32::System::TaskScheduler::*;
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, Error, HRESULT, Result};

/// Con esto solo, Zas termina apenas arranca.
pub const ORDEN: &str = "--preparar";

const NO_EXISTE: HRESULT = HRESULT(0x8007_0002_u32 as i32); // ERROR_FILE_NOT_FOUND

pub fn es_la_tarea() -> bool {
    let mut args = std::env::args_os().skip(1);
    args.next().is_some_and(|a| a == ORDEN) && args.next().is_none()
}

/// Crea la tarea o la borra. En un hilo aparte: los diálogos de Windows necesitan que el de la ventana
/// use COM de otra manera.
pub fn poner(si: bool) -> bool {
    std::thread::spawn(move || if si { crear() } else { borrar() }).join().is_ok_and(|r| r.is_ok())
}

fn crear() -> Result<()> {
    let programa = std::env::current_exe().map_err(|_| Error::empty())?;
    let programa = programa.to_str().ok_or_else(Error::empty)?;
    let texto = BSTR::from(tarea(programa, &format!("{}\\{}", entorno("USERDOMAIN")?, usuario()?)));
    let (nombre, nada) = (nombre()?, VARIANT::default());
    let (como, entrada) = (TASK_CREATE_OR_UPDATE.0, TASK_LOGON_INTERACTIVE_TOKEN);
    unsafe { carpeta()?.RegisterTask(&nombre, &texto, como, &nada, &nada, entrada, &nada) }
        .map(|_| ())
}

fn borrar() -> Result<()> {
    match unsafe { carpeta()?.DeleteTask(&nombre()?, 0) } {
        Err(e) if e.code() == NO_EXISTE => Ok(()),
        r => r,
    }
}

fn carpeta() -> Result<ITaskFolder> {
    let nada = VARIANT::default();
    unsafe {
        let servicio: ITaskService = dinamico::crear(&TaskScheduler)?;
        servicio.Connect(&nada, &nada, &nada, &nada)?;
        servicio.GetFolder(&BSTR::from("\\"))
    }
}

/// Las tareas son de toda la PC: con el usuario en el nombre, cada uno tiene la suya. El desinstalador
/// arma el mismo.
fn nombre() -> Result<BSTR> {
    Ok(BSTR::from(format!("Zas {}", usuario()?)))
}

fn usuario() -> Result<String> {
    entorno("USERNAME")
}

fn entorno(cual: &str) -> Result<String> {
    std::env::var(cual).map_err(|_| Error::empty())
}

fn escapar(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Defender avisa con el evento 2000 que se actualizó, y con el 5007, que terminó de arrancar. Lo que
/// olvida, lo olvida uno o dos segundos después de avisar: por eso la espera.
fn tarea(programa: &str, usuario: &str) -> String {
    let (programa, usuario) = (escapar(programa), escapar(usuario));
    let aviso = escapar(
        "<QueryList><Query><Select Path=\"Microsoft-Windows-Windows Defender/Operational\">\
         *[System[EventID=2000]] or *[System[EventID=5007] and \
         EventData[Data='Default\\ServiceStartStates = 0x0']]</Select></Query></QueryList>",
    );
    format!(
        "<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\
         <RegistrationInfo><Author>Zas</Author><Description>{}</Description></RegistrationInfo>\
         <Triggers>\
         <LogonTrigger><UserId>{usuario}</UserId></LogonTrigger>\
         <EventTrigger><Subscription>{aviso}</Subscription><Delay>PT10S</Delay></EventTrigger>\
         </Triggers>\
         <Principals><Principal id=\"A\"><UserId>{usuario}</UserId>\
         <LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>\
         <Settings><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\
         <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\
         <ExecutionTimeLimit>PT1M</ExecutionTimeLimit></Settings>\
         <Actions Context=\"A\"><Exec><Command>{programa}</Command><Arguments>{ORDEN}</Arguments></Exec></Actions>\
         </Task>",
        escapar(crate::idioma::textos().tarea)
    )
}
