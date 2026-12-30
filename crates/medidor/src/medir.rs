use crate::pantalla::{Cuadro, Vigia, reloj};
use crate::visores::{self, Visor};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::{
    JobObjects::*, Performance::QueryPerformanceFrequency, ProcessStatus::*, Threading::*,
};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNORMAL, SetCursorPos};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

const LIMITE: Duration = Duration::from_secs(15);
const LIMITE_ETAPAS: Duration = Duration::from_secs(5);
const PAUSA: Duration = Duration::from_millis(250);
/// Con `--detalle`, cuánto se sigue mirando después de aparecer la foto: alcanza para que carguen
/// las vecinas y se vean los retoques.
const SEGUIR: Duration = Duration::from_secs(3);
const CORRIDAS_DETALLE: usize = 3;

struct Medida {
    visor: usize,
    foto: usize,
    corrida: usize,
    ms: Option<f64>,
}

/// Lo que pasa después del primer cuadro.
struct Detalle {
    visor: usize,
    foto: usize,
    primera: f64,
    /// Desde cuándo la imagen ya no cambió.
    definitiva: Option<f64>,
    /// Memoria máxima del visor con todos sus procesos, en MB.
    memoria: Option<f64>,
}

pub fn ejecutar(args: &[String]) -> Result<(), String> {
    let carpeta = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .ok_or("no se pudo ubicar el medidor")?;
    let mut lista = visores::encontrar(&carpeta);
    let mut corridas = 11;
    let mut todas = false;
    let mut detalle = false;
    let mut cuadros = None;
    let mut propias = Vec::new();
    let mut args = args.iter();
    while let Some(a) = args.next() {
        let mut valor = || args.next().ok_or(format!("falta el valor de {a}"));
        match a.as_str() {
            "--corridas" => {
                corridas = valor()?.parse().map_err(|_| "--corridas espera un número")?
            }
            "--completo" => todas = true,
            "--detalle" => detalle = true,
            "--cuadros" => {
                cuadros = Some(String::from(
                    "foto;visor;corrida;primero_ms;puntos_primero;umbral_ms;puntos_umbral;listo_ms;acumulados_primero;acumulados_umbral;qpc_inicio;qpc_hz\n",
                ))
            }
            "--foto" => propias.push(PathBuf::from(valor()?)),
            "--solo" => {
                let parte = valor()?;
                lista.retain(|v| v.nombre.contains(parte.as_str()));
            }
            "--visor" => {
                let v = valor()?;
                let (nombre, exe) =
                    v.split_once('=').ok_or("--visor espera Nombre=C:\\ruta.exe")?;
                // Una ruta no puede llevar «|»: lo que sigue son opciones para el visor, o «@» y la clase
                // con la que lo abriría un doble clic.
                let (exe, args) = exe.split_once('|').unwrap_or((exe, ""));
                let clase = args.strip_prefix('@').map(HSTRING::from);
                let args = if clase.is_some() { "" } else { args };
                lista.push(Visor {
                    nombre: nombre.into(),
                    exe: exe.into(),
                    args: args.split_whitespace().map(String::from).collect(),
                    clase,
                });
            }
            _ => {
                return Err(format!(
                    "opción desconocida: {a}\n\nUso: medidor [--corridas 11] [--completo] [--detalle] [--cuadros] [--foto archivo]... [--solo Nombre] [--visor \"Nombre=C:\\ruta.exe|opciones\", o \"|@Clase\" para abrirlo como un doble clic]..."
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

    let fotos = if propias.is_empty() {
        println!("Preparando las fotos de prueba (solo la primera vez)...");
        crate::muestras::preparar(&carpeta.join("muestras"), todas)?
    } else {
        propias
    };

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
                let abierta = abrir_y_esperar(&lista[v], foto, &mut vigia)?;
                if let (Some(csv), Some(a)) = (&mut cuadros, &abierta) {
                    a.anotar_cuadros(csv, foto, &lista[v], corrida + 1);
                }
                let ms = abierta.map(|a| a.ms);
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

    let mut detalles = Vec::new();
    if detalle {
        println!("\nAhora, la memoria y la imagen definitiva.");
        for (f, foto) in fotos.iter().enumerate() {
            for i in 0..CORRIDAS_DETALLE * lista.len() {
                let v = i % lista.len();
                if let Some(d) = detallar(&lista[v], foto, &mut vigia)? {
                    let d = Detalle { visor: v, foto: f, ..d };
                    println!("{} · {}: {}", nombre(foto), lista[v].nombre, d.texto());
                    detalles.push(d);
                }
            }
        }
    }

    let mut informe = informe(&lista, &fotos, &medidas, corridas, vigia.metodo());
    informe += &informe_de_detalles(&lista, &fotos, &detalles);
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
    if let Some(csv) = cuadros {
        std::fs::write(salida.join("cuadros.csv"), csv).map_err(|e| e.to_string())?;
    }
    if detalle {
        let mut csv = String::from("foto;visor;primera_ms;definitiva_ms;memoria_mb\n");
        for d in &detalles {
            let n = |x: Option<f64>| x.map_or(String::new(), |x| format!("{x:.1}"));
            let (foto, visor) = (nombre(&fotos[d.foto]), &lista[d.visor].nombre);
            let (definitiva, memoria) = (n(d.definitiva), n(d.memoria));
            _ = writeln!(csv, "{foto};{visor};{:.1};{definitiva};{memoria}", d.primera);
        }
        std::fs::write(salida.join("detalles.csv"), csv).map_err(|e| e.to_string())?;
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

/// Una foto que ya se ve. El visor se cierra al soltarla.
struct Abierta {
    ms: f64,
    inicio: i64,
    por_ms: f64,
    proceso: Proceso,
    primero: Cuadro,
    umbral: Cuadro,
    listo: i64,
}

impl Abierta {
    /// El primer punto puede aparecer varios refrescos antes de alcanzar el umbral.
    /// La hora de terminar la captura solo sirve para diagnosticar el medidor.
    fn anotar_cuadros(&self, csv: &mut String, foto: &Path, visor: &Visor, corrida: usize) {
        let ms = |t: i64| (t - self.inicio) as f64 / self.por_ms;
        let acumulados = |c: Cuadro| c.acumulados.map(|n| n.to_string()).unwrap_or_default();
        _ = writeln!(
            csv,
            "{};{};{corrida};{:.3};{};{:.3};{};{:.3};{};{};{};{:.0}",
            nombre(foto),
            visor.nombre,
            ms(self.primero.momento),
            self.primero.puntos,
            self.ms,
            self.umbral.puntos,
            ms(self.listo),
            acumulados(self.primero),
            acumulados(self.umbral),
            self.inicio,
            self.por_ms * 1000.0
        );
    }
}

impl Detalle {
    fn texto(&self) -> String {
        let n = |x: Option<f64>, u| x.map_or("—".into(), |x| format!("{x:.0} {u}"));
        let (definitiva, memoria) = (n(self.definitiva, "ms"), n(self.memoria, "MB"));
        format!("aparece a los {:.0} ms, definitiva {definitiva}, memoria {memoria}", self.primera)
    }
}

fn detallar(visor: &Visor, foto: &Path, vigia: &mut Vigia) -> Result<Option<Detalle>, String> {
    let Some(a) = abrir_y_esperar(visor, foto, vigia)? else { return Ok(None) };
    let mut vistos: Vec<(f64, Vec<u8>)> = vigia.recorte().map(|r| (a.ms, r)).into_iter().collect();
    let limite = Instant::now() + SEGUIR;
    while Instant::now() < limite {
        if let Some(c) = vigia.mirar()
            && let Some(r) = vigia.recorte()
            && vistos.last().is_none_or(|v| v.1 != r)
        {
            vistos.push(((c.momento - a.inicio) as f64 / a.por_ms, r));
        }
    }
    // El primero desde el cual todos se ven igual que el último.
    let definitiva = vistos.last().map(|ultimo| {
        let distinto = vistos.iter().rposition(|v| diferencia(&v.1, &ultimo.1) > 1.0);
        vistos[distinto.map_or(0, |i| i + 1)].0
    });
    let memoria = a.proceso.memoria().map(|b| b as f64 / (1024.0 * 1024.0));
    Ok(Some(Detalle { visor: 0, foto: 0, primera: a.ms, definitiva, memoria }))
}

/// Diferencia media entre dos recortes, de 0 a 255.
fn diferencia(a: &[u8], b: &[u8]) -> f64 {
    let suma: u64 = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b) as u64).sum();
    suma as f64 / a.len().max(1) as f64
}

fn abrir_y_esperar(
    visor: &Visor,
    foto: &Path,
    vigia: &mut Vigia,
) -> Result<Option<Abierta>, String> {
    esperar_pantalla_limpia(vigia)?;
    std::thread::sleep(PAUSA);
    while let Vigia::Duplicacion(_) = vigia {
        if vigia.mirar().is_none() {
            break;
        }
    }
    let mut por_segundo = 0;
    unsafe { _ = QueryPerformanceFrequency(&mut por_segundo) };

    let mut primer_punto = None;
    let inicio = reloj();
    let limite = Instant::now() + LIMITE;
    let proceso = Proceso::abrir(visor, foto)
        .map_err(|e| format!("no se pudo abrir {}: {e}", visor.nombre))?;
    while Instant::now() < limite {
        if let Some(c) = vigia.mirar()
            && c.momento >= inicio
            && c.puntos > 0
        {
            let primero = *primer_punto.get_or_insert(c);
            if !c.magenta() {
                continue;
            }
            let listo = reloj();
            let por_ms = por_segundo as f64 / 1e3;
            let ms = (c.momento - inicio) as f64 / por_ms;
            return Ok(Some(Abierta { ms, inicio, por_ms, proceso, primero, umbral: c, listo }));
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
            if c.magenta() || magenta {
                quieta = Instant::now();
            }
            magenta = c.magenta();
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
    /// El máximo de memoria privada que llegó a pedir, en bytes.
    fn memoria(&self) -> Option<usize> {
        match self {
            Self::Propio { grupo, .. } => unsafe {
                let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                let largo = size_of_val(&i) as u32;
                let destino = (&raw mut i).cast();
                let cual = JobObjectExtendedLimitInformation;
                QueryInformationJobObject(Some(*grupo), cual, destino, largo, None).ok()?;
                Some(i.PeakJobMemoryUsed)
            },
            Self::DeLaTienda { exe } => visores::procesos(exe)
                .into_iter()
                .map(|pid| unsafe {
                    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
                    let mut m = PROCESS_MEMORY_COUNTERS::default();
                    let r = GetProcessMemoryInfo(p, &mut m, size_of_val(&m) as u32);
                    _ = CloseHandle(p);
                    r.ok().map(|_| m.PeakPagefileUsage)
                })
                .sum(),
        }
    }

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
            "\n## {}\n\n| Visor | Primera (ms) | Mediana | P95 | Mínimo | Máximo | Fallos |\n|---|---:|---:|---:|---:|---:|---:|",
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
            // Con pocas corridas sería casi el máximo: no diría nada.
            let p95 = (ms.len() >= 20).then(|| ms[(ms.len() * 95).div_ceil(100) - 1]);
            filas.push((
                mediana.unwrap_or(f64::MAX),
                format!(
                    "| {} | {} | {} | {} | {} | {} | {fallos} |",
                    visor.nombre,
                    n(primera),
                    n(mediana),
                    n(p95),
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

fn informe_de_detalles(lista: &[Visor], fotos: &[PathBuf], detalles: &[Detalle]) -> String {
    let mut t = String::new();
    for (f, foto) in fotos.iter().enumerate().filter(|(f, _)| detalles.iter().any(|d| d.foto == *f))
    {
        _ = writeln!(
            t,
            "\n## {}: después del primer cuadro\n\nMediana de {CORRIDAS_DETALLE} aperturas.\n\n| Visor | Aparece (ms) | Definitiva (ms) | Memoria máxima (MB) |\n|---|---:|---:|---:|",
            nombre(foto)
        );
        for (v, visor) in lista.iter().enumerate() {
            let del = |que: fn(&Detalle) -> Option<f64>| {
                let mut x: Vec<f64> = detalles
                    .iter()
                    .filter(|d| d.foto == f && d.visor == v)
                    .filter_map(que)
                    .collect();
                x.sort_by(f64::total_cmp);
                x.get(x.len() / 2).map_or("—".into(), |x| format!("{x:.0}"))
            };
            _ = writeln!(
                t,
                "| {} | {} | {} | {} |",
                visor.nombre,
                del(|d| Some(d.primera)),
                del(|d| d.definitiva),
                del(|d| d.memoria)
            );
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
