use std::sync::{Mutex, OnceLock, mpsc};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::*, Gdi::*};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Performance::*;
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, w};
use zas_nucleo::{Factores, Mapa, decodificar_para, encajar, reducir};

const FONDO: COLORREF = COLORREF(0x0012_1212);

/// Imagen que pinta WM_PAINT. En modo D3D11 queda vacía: de eso se encarga la cadena.
static IMAGEN: OnceLock<Mapa> = OnceLock::new();
static MARCAS: Mutex<Vec<(&str, i64)>> = Mutex::new(Vec::new());

fn reloj() -> i64 {
    let mut t = 0;
    unsafe { _ = QueryPerformanceCounter(&mut t) };
    t
}

fn marcar(etapa: &'static str) {
    MARCAS.lock().unwrap().push((etapa, reloj()));
}

struct Opciones {
    foto: String,
    d3d11: bool,
    tiempos: Option<String>,
}

fn opciones() -> Option<Opciones> {
    let mut o = Opciones { foto: String::new(), d3d11: false, tiempos: None };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--pintor" => o.d3d11 = args.next()? == "d3d11",
            "--tiempos" => o.tiempos = Some(args.next()?),
            _ => o.foto = a,
        }
    }
    (!o.foto.is_empty()).then_some(o)
}

fn avisar(texto: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(texto), w!("Zas"), MB_OK | MB_ICONINFORMATION) };
}

pub fn ejecutar() {
    marcar("inicio");
    let Some(o) = opciones() else {
        return avisar("Arrastrá un JPEG sobre zas.exe, o usá: zas foto.jpg");
    };
    if let Err(e) = abrir(&o) {
        avisar(&format!("No se pudo abrir la imagen.\n\n{e}"));
    }
}

fn abrir(o: &Opciones) -> Result<(), String> {
    let texto = |e: windows::core::Error| e.to_string();
    let pantalla = unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        pantalla_del_cursor()
    };
    let (ancho, alto) = (pantalla.right - pantalla.left, pantalla.bottom - pantalla.top);

    // La imagen, la ventana y la GPU avanzan a la vez; manda la más lenta, no la suma.
    let (tx, rx) = mpsc::channel();
    let foto = o.foto.clone();
    std::thread::spawn(move || {
        _ = tx.send(cargar(&foto, ancho as usize, alto as usize));
    });
    let gpu = o.d3d11.then(|| {
        std::thread::spawn(|| {
            let d = crate::d3d::crear();
            marcar("gpu");
            d
        })
    });

    let hwnd = unsafe { crear_ventana(&pantalla).map_err(texto)? };
    marcar("ventana");

    let gpu = match gpu {
        Some(hilo) => {
            let d = hilo.join().map_err(|_| "falló el hilo de la GPU")?.map_err(texto)?;
            let cadena = d.cadena(hwnd, ancho as u32, alto as u32).map_err(texto)?;
            marcar("cadena");
            Some((d, cadena))
        }
        None => None,
    };

    let mapa = rx.recv().map_err(|_| "falló el hilo de decodificación")??;
    unsafe {
        if let Some((d, cadena)) = &gpu {
            let x = (ancho as usize - mapa.ancho) / 2;
            let y = (alto as usize - mapa.alto) / 2;
            _ = ShowWindow(hwnd, SW_SHOW);
            d.pintar(cadena, &mapa, x as u32, y as u32).map_err(texto)?;
        } else {
            _ = IMAGEN.set(mapa);
            _ = ShowWindow(hwnd, SW_SHOW);
            _ = UpdateWindow(hwnd);
        }
        marcar("pintado");
        _ = SetForegroundWindow(hwnd);

        if let Some(archivo) = &o.tiempos {
            _ = DwmFlush();
            marcar("compuesto");
            return anotar(archivo, if o.d3d11 { "d3d11" } else { "gdi" });
        }

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    Ok(())
}

fn cargar(foto: &str, ancho: usize, alto: usize) -> Result<Mapa, String> {
    let jpeg = std::fs::read(foto).map_err(|e| format!("{foto}: {e}"))?;
    marcar("leido");
    let mapa = decodificar_para(&jpeg, ancho, alto, Factores::Potencias)?;
    marcar("decodificado");
    let (w, h) = encajar(mapa.ancho, mapa.alto, ancho, alto);
    let mapa = if (w, h) == (mapa.ancho, mapa.alto) { mapa } else { reducir(&mapa, w, h) };
    marcar("reducido");
    Ok(mapa)
}

unsafe fn pantalla_del_cursor() -> RECT {
    unsafe {
        let mut p = POINT::default();
        _ = GetCursorPos(&mut p);
        let mut info =
            MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY), &mut info);
        info.rcMonitor
    }
}

unsafe fn crear_ventana(r: &RECT) -> windows::core::Result<HWND> {
    unsafe {
        let modulo = GetModuleHandleW(None)?;
        let clase = WNDCLASSW {
            lpfnWndProc: Some(procedimiento),
            hInstance: modulo.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("Zas"),
            ..Default::default()
        };
        RegisterClassW(&clase);
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            w!("Zas"),
            w!("Zas"),
            WS_POPUP,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            None,
            None,
            Some(modulo.into()),
            None,
        )?;
        // La animación de apertura de Windows retrasa la imagen completa.
        let si = BOOL::from(true);
        _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&raw const si).cast(),
            size_of::<BOOL>() as u32,
        );
        Ok(hwnd)
    }
}

extern "system" fn procedimiento(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            // Sin borrado previo: evita un destello del fondo antes de la imagen.
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                if let Some(mapa) = IMAGEN.get() {
                    pintar_gdi(hwnd, dc, mapa);
                }
                _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => {
                _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

unsafe fn pintar_gdi(hwnd: HWND, dc: HDC, mapa: &Mapa) {
    unsafe {
        let mut r = RECT::default();
        _ = GetClientRect(hwnd, &mut r);
        let (w, h) = (mapa.ancho as i32, mapa.alto as i32);
        let (x, y) = ((r.right - w) / 2, (r.bottom - h) / 2);

        let pincel = CreateSolidBrush(FONDO);
        for barra in [
            RECT { left: 0, top: 0, right: r.right, bottom: y },
            RECT { left: 0, top: y + h, right: r.right, bottom: r.bottom },
            RECT { left: 0, top: y, right: x, bottom: y + h },
            RECT { left: x + w, top: y, right: r.right, bottom: y + h },
        ] {
            FillRect(dc, &barra, pincel);
        }
        _ = DeleteObject(pincel.into());

        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // negativo: la primera fila es la de arriba
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        SetDIBitsToDevice(
            dc,
            x,
            y,
            w as u32,
            h as u32,
            0,
            0,
            0,
            h as u32,
            mapa.bgrx.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );
    }
}

/// Agrega una fila con los milisegundos de cada etapa, contados desde que Windows creó el proceso.
fn anotar(archivo: &str, pintor: &str) -> Result<(), String> {
    use std::io::Write;
    let mut por_segundo = 0;
    let desde_creacion = unsafe {
        _ = QueryPerformanceFrequency(&mut por_segundo);
        let [mut creado, mut x, mut y, mut z] = [FILETIME::default(); 4];
        _ = GetProcessTimes(GetCurrentProcess(), &mut creado, &mut x, &mut y, &mut z);
        let entero = |f: FILETIME| ((f.dwHighDateTime as i64) << 32) | f.dwLowDateTime as i64;
        entero(GetSystemTimePreciseAsFileTime()) - entero(creado)
    };
    let ahora = reloj();
    let ms = |t: i64| desde_creacion as f64 / 1e4 - (ahora - t) as f64 * 1e3 / por_segundo as f64;

    let mut marcas = MARCAS.lock().unwrap().clone();
    marcas.sort_by_key(|m| m.1);
    let mut fila = pintor.to_string();
    for (etapa, t) in marcas {
        fila += &format!(";{etapa}={:.1}", ms(t));
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(archivo)
        .and_then(|mut f| writeln!(f, "{fila}"))
        .map_err(|e| format!("{archivo}: {e}"))
}
