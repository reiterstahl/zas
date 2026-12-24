use crate::pantalla::{Vigia, reloj};
use crate::visores::{self, Visor};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::{JobObjects::*, Performance::QueryPerformanceFrequency, Threading::*};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNORMAL, SetCursorPos};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

const LIMITE: Duration = Duration::from_secs(15);
const LIMITE_ETAPAS: Duration = Duration::from_secs(5);
const PAUSA: Duration = Duration::from_millis(250);

struct Medida {
    visor: usize,
    foto: usize,
    corrida: usize,
    ms: Option<f64>,
}

pub fn ejecutar(args: &[String]) -> Result<(), String> {
    let carpeta = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .ok_or("no se pudo ubicar el medidor")?;
    let mut lista = visores::encontrar(&carpeta);
    let mut corridas = 11;
    let mut todas = false;
    let mut args = args.iter();
    while let Some(a) = args.next() {
        let mut valor = || args.next().ok_or(format!("falta el valor de {a}"));
        match a.as_str() {
            "--corridas" => {
                corridas = valor()?.parse().map_err(|_| "--corridas espera un número")?
            }
            "--completo" => todas = true,
            "--solo" => {
                let parte = valor()?;
                lista.retain(|v| v.nombre.contains(parte.as_str()));
            }
            "--visor" => {
                let v = valor()?;
                let (nombre, exe) =
                    v.split_once('=').ok_or("--visor espera Nombre=C:\\ruta.exe")?;
                lista.push(Visor {
                    nombre: nombre.into(),
                    exe: exe.into(),
                    args: vec![],
                    clase: None,
                });
            }
            _ => {
                return Err(format!(
                    "opción desconocida: {a}\n\nUso: medidor [--corridas 11] [--completo] [--solo Nombre] [--visor Nombre=C:\\ruta.exe]..."
                ));
            }
        }
    }

    lista.retain(|v| {
        let abierto = visores::ya_abierto(&v.exe);
        if abierto {
            println!("Se omite {}: ya está abierto. Cerralo para medirlo.", v.nombre);
        }
        !abierto
    });
    if lista.is_empty() {
        return Err("no hay visores para medir".into());
    }

    println!("Preparando las fotos de prueba (solo la primera vez)...");
    let fotos = crate::muestras::preparar(&carpeta.join("muestras"), todas)?;

    unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Los visores suelen abrir donde está el cursor, y se vigila la pantalla principal.
        _ = SetCursorPos(40, 40);
    }
    let mut vigia = Vigia::nuevo();
    println!("Visores: {}", lista.iter().map(|v| v.nombre.as_str()).collect::<Vec<_>>().join(", "));
    println!("Método: {}. No uses la computadora mientras mide.\n", vigia.metodo());

    let mut medidas = Vec::new();
    for (f, foto) in fotos.iter().enumerate() {
        // Una lectura previa deja a todos con el archivo en la caché de Windows.
        std::fs::read(foto).map_err(|e| e.to_string())?;
        for corrida in 0..corridas {
            // Se rota el orden para que nadie salga siempre primero.
            for i in 0..lista.len() {
                let v = (i + corrida) % lista.len();
                let ms = medir(&lista[v], foto, &mut vigia)?;
                let texto = ms.map_or("no apareció".into(), |t| format!("{t:.1} ms"));
                println!(
                    "{} · {}/{corridas} · {}: {texto}",
                    nombre(foto),
                    corrida + 1,
                    lista[v].nombre
                );
                medidas.push(Medida { visor: v, foto: f, corrida, ms });
            }
        }
    }

    let informe = informe(&lista, &fotos, &medidas, corridas, vigia.metodo());
    println!("\n{informe}");
    let salida = carpeta.join("resultados");
    std::fs::create_dir_all(&salida).map_err(|e| e.to_string())?;
    let mut csv = String::from("foto;visor;corrida;ms\n");
    for m in &medidas {
        let ms = m.ms.map_or(String::new(), |t| format!("{t:.2}"));
        _ = writeln!(
            csv,
            "{};{};{};{ms}",
            nombre(&fotos[m.foto]),
            lista[m.visor].nombre,
            m.corrida + 1
        );
    }
    std::fs::write(salida.join("medidas.csv"), csv).map_err(|e| e.to_string())?;
    std::fs::write(salida.join("resumen.md"), informe).map_err(|e| e.to_string())?;
    etapas_de_zas(&carpeta, &fotos, &salida)?;
    println!("Guardado en {}", salida.display());
    Ok(())
}

fn nombre(foto: &Path) -> String {
    foto.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Milisegundos desde que se pide abrir el visor hasta el primer cuadro con la foto.
fn medir(visor: &Visor, foto: &Path, vigia: &mut Vigia) -> Result<Option<f64>, String> {
    esperar_pantalla_limpia(vigia)?;
    std::thread::sleep(PAUSA);
    while let Vigia::Duplicacion(_) = vigia {
        if vigia.mirar().is_none() {
            break;
        }
    }
    let mut por_segundo = 0;
    unsafe { _ = QueryPerformanceFrequency(&mut por_segundo) };

    let inicio = reloj();
    let limite = Instant::now() + LIMITE;
    let _proceso = Proceso::abrir(visor, foto)
        .map_err(|e| format!("no se pudo abrir {}: {e}", visor.nombre))?;
    while Instant::now() < limite {
        if let Some(c) = vigia.mirar()
            && c.magenta
            && c.momento >= inicio
        {
            return Ok(Some((c.momento - inicio) as f64 * 1e3 / por_segundo as f64));
        }
    }
    Ok(None)
}

fn esperar_pantalla_limpia(vigia: &mut Vigia) -> Result<(), String> {
    let limite = Instant::now() + Duration::from_secs(5);
    // Sin cambios en pantalla no llegan cuadros: vale el último que se vio.
    let mut quieta = Instant::now();
    let mut magenta = false;
    while Instant::now() < limite {
        if let Some(c) = vigia.mirar() {
            if c.magenta || magenta {
                quieta = Instant::now();
            }
            magenta = c.magenta;
        }
        if !magenta && quieta.elapsed() > Duration::from_millis(150) {
            return Ok(());
        }
    }
    Err("la foto de prueba sigue en pantalla; cerrá los visores abiertos y volvé a medir".into())
}

enum Proceso {
    /// Dentro de un grupo que Windows cierra completo al soltarlo, con sus hijos.
    Propio { grupo: HANDLE, proceso: HANDLE },
    /// El de una aplicación de la tienda lo crea Windows: se busca al cerrar. Antes de medir se
    /// comprobó que no estuviera abierta, así que es el que se lanzó acá.
    DeLaTienda { exe: PathBuf },
}

impl Proceso {
    fn abrir_por_clase(visor: &Visor, clase: &HSTRING, foto: &Path) -> Self {
        let (clase, foto) = (clase.clone(), HSTRING::from(foto));
        // En otro hilo: mientras Windows la abre, hay que seguir mirando la pantalla.
        std::thread::spawn(move || unsafe {
            _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut orden = SHELLEXECUTEINFOW {
                cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_CLASSNAME | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
                lpVerb: w!("open"),
                lpFile: PCWSTR(foto.as_ptr()),
                lpClass: PCWSTR(clase.as_ptr()),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            if let Err(e) = ShellExecuteExW(&mut orden) {
                eprintln!("Windows no pudo abrir la aplicación: {e}");
            }
        });
        Self::DeLaTienda { exe: visor.exe.clone() }
    }

    fn abrir(visor: &Visor, foto: &Path) -> windows::core::Result<Self> {
        if let Some(clase) = &visor.clase {
            return Ok(Self::abrir_por_clase(visor, clase, foto));
        }
        let mut orden = format!("\"{}\"", visor.exe.display());
        for a in &visor.args {
            orden += &format!(" {a}");
        }
        orden += &format!(" \"{}\"", foto.display());
        let mut orden: Vec<u16> = orden.encode_utf16().chain([0]).collect();
        unsafe {
            let grupo = CreateJobObjectW(None, None)?;
            let mut limites = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limites.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                grupo,
                JobObjectExtendedLimitInformation,
                (&raw const limites).cast(),
                size_of_val(&limites) as u32,
            )?;
            let inicio =
                STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
            let mut p = PROCESS_INFORMATION::default();
            CreateProcessW(
                &HSTRING::from(visor.exe.as_os_str()),
                Some(PWSTR(orden.as_mut_ptr())),
                None,
                None,
                false,
                CREATE_SUSPENDED,
                None,
                visor.exe.parent().map(HSTRING::from).as_ref().unwrap_or(&HSTRING::new()),
                &inicio,
                &mut p,
            )?;
            let unido = AssignProcessToJobObject(grupo, p.hProcess);
            ResumeThread(p.hThread);
            _ = CloseHandle(p.hThread);
            let este = Self::Propio { grupo, proceso: p.hProcess };
            unido.map(|_| este)
        }
    }
}

impl Drop for Proceso {
    fn drop(&mut self) {
        let cerrar = |proceso: HANDLE| unsafe {
            WaitForSingleObject(proceso, 3000);
            _ = CloseHandle(proceso);
        };
        match self {
            Self::Propio { grupo, proceso } => unsafe {
                _ = TerminateProcess(*proceso, 0);
                _ = CloseHandle(*grupo);
                cerrar(*proceso);
            },
            Self::DeLaTienda { exe } => {
                for pid in visores::procesos(exe) {
                    let permisos = PROCESS_TERMINATE | PROCESS_SYNCHRONIZE;
                    if let Ok(p) = unsafe { OpenProcess(permisos, false, pid) } {
                        unsafe { _ = TerminateProcess(p, 0) };
                        cerrar(p);
                    }
                }
            }
        }
    }
}

fn informe(
    lista: &[Visor],
    fotos: &[PathBuf],
    medidas: &[Medida],
    corridas: usize,
    metodo: &str,
) -> String {
    let mut t = String::from("# Medición de apertura\n\n");
    let mut modo = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe { _ = EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut modo) };
    _ = writeln!(
        t,
        "- Pantalla: {}×{} a {} Hz\n- Procesador: {} ({} hilos)\n- Método: {metodo}\n- Corridas por visor: {corridas}",
        modo.dmPelsWidth,
        modo.dmPelsHeight,
        modo.dmDisplayFrequency,
        std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_default(),
        std::thread::available_parallelism().map_or(0, |n| n.get()),
    );
    for (f, foto) in fotos.iter().enumerate() {
        _ = writeln!(
            t,
            "\n## {}\n\n| Visor | Primera (ms) | Mediana | Mínimo | Máximo | Fallos |\n|---|---:|---:|---:|---:|---:|",
            nombre(foto)
        );
        let mut filas: Vec<(f64, String)> = Vec::new();
        for (v, visor) in lista.iter().enumerate() {
            let de_este = || medidas.iter().filter(|m| m.foto == f && m.visor == v);
            let primera = de_este().find(|m| m.corrida == 0).and_then(|m| m.ms);
            let fallos = de_este().filter(|m| m.ms.is_none()).count();
            // La primera corrida incluye cargar el programa del disco: va aparte.
            let mut ms: Vec<f64> =
                de_este().filter(|m| m.corrida > 0 || corridas == 1).filter_map(|m| m.ms).collect();
            ms.sort_by(f64::total_cmp);
            let n = |x: Option<f64>| x.map_or("—".into(), |x| format!("{x:.1}"));
            let mediana =
                (!ms.is_empty()).then(|| (ms[(ms.len() - 1) / 2] + ms[ms.len() / 2]) / 2.0);
            filas.push((
                mediana.unwrap_or(f64::MAX),
                format!(
                    "| {} | {} | {} | {} | {} | {fallos} |",
                    visor.nombre,
                    n(primera),
                    n(mediana),
                    n(ms.first().copied()),
                    n(ms.last().copied())
                ),
            ));
        }
        filas.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, fila) in filas {
            t += &fila;
            t.push('\n');
        }
    }
    t
}

/// Pide a Zas su propio desglose por etapas, para saber qué conviene mejorar.
fn etapas_de_zas(carpeta: &Path, fotos: &[PathBuf], salida: &Path) -> Result<(), String> {
    let zas = carpeta.join("zas.exe");
    if !zas.exists() {
        return Ok(());
    }
    for foto in fotos {
        let archivo = salida.join(format!("etapas-{}.txt", nombre(foto)));
        _ = std::fs::remove_file(&archivo);
        for _ in 0..5 {
            for pintor in ["gdi", "traslucido"] {
                let mut proceso = std::process::Command::new(&zas)
                    .args(["--pintor", pintor, "--tiempos"])
                    .arg(&archivo)
                    .arg(foto)
                    .spawn()
                    .map_err(|e| e.to_string())?;
                // Sin este límite, una apertura fallida dejaría la medición esperando para siempre.
                let limite = Instant::now() + LIMITE_ETAPAS;
                while proceso.try_wait().map_err(|e| e.to_string())?.is_none() {
                    if Instant::now() > limite {
                        println!("Zas ({pintor}) no terminó a tiempo; se sigue sin ese dato.");
                        _ = proceso.kill();
                        _ = proceso.wait();
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                std::thread::sleep(PAUSA);
            }
        }
    }
    Ok(())
}
