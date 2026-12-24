//! La ventana de Windows: crea, traduce mensajes en acciones y ofrece utilidades a `App`.

use crate::app::{App, Mensaje, Opciones};
use crate::tiempos::marcar;
use crate::{apertura, dinamico};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::*, Gdi::*};
use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, Result, w};
use zas_nucleo::Cargador;
use zas_nucleo::marca::TINTA;

pub const T_ESPERA: usize = 1;
pub const T_ROTULO: usize = 2;
pub const T_CUADRO: usize = 3;
const WM_MENSAJE: u32 = WM_APP;
/// `WS_CLIPCHILDREN`: lo que pinte la ventana no pisa el lienzo de la GPU.
const ESTILO_VENTANA: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPEDWINDOW.0 | WS_CLIPCHILDREN.0);
const ESTILO_COMPLETA: WINDOW_STYLE = WINDOW_STYLE(WS_POPUP.0 | WS_CLIPCHILDREN.0);

static VENTANA: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static RECIBIDOS: RefCell<Option<mpsc::Receiver<Mensaje>>> = const { RefCell::new(None) };
    static ARRASTRE: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    /// El borde de la ventana está siendo arrastrado: la foto se recarga al soltarlo.
    static REDIMENSIONANDO: Cell<bool> = const { Cell::new(false) };
}

/// Entrega mensajes a la ventana desde cualquier hilo.
#[derive(Clone)]
pub struct Buzon(mpsc::Sender<Mensaje>);

impl Buzon {
    pub fn enviar(&self, m: Mensaje) {
        _ = self.0.send(m);
        // Antes de que exista la ventana alcanza con encolarlo: se revisa al empezar.
        let hwnd = VENTANA.load(Ordering::SeqCst);
        if hwnd != 0 {
            unsafe { _ = PostMessageW(Some(HWND(hwnd as _)), WM_MENSAJE, WPARAM(0), LPARAM(0)) };
        }
    }
}

/// Windows llama a `procedimiento` dentro de algunas funciones que `App` usa. En ese caso `App`
/// ya está tomada y el mensaje recibe el trato por defecto.
fn con_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn ejecutar() {
    marcar("inicio");
    let (pantalla, cursor) = pantalla_del_cursor();
    let opciones = leer_opciones(cursor);
    let (tx, rx) = mpsc::channel();
    let buzon = Buzon(tx);
    RECIBIDOS.set(Some(rx));

    // La foto empieza a cargar antes de crear la ventana.
    let avisar = buzon.clone();
    let cargador = Cargador::nuevo(TINTA, move || avisar.enviar(Mensaje::FotoLista));
    if let Some(foto) = &opciones.foto {
        let r = pantalla.rcMonitor;
        let destino = ((r.right - r.left) as usize, (r.bottom - r.top) as usize);
        cargador.pedir(vec![foto.clone()], destino);
    }

    let hwnd = match crear(&pantalla, opciones.foto.is_some()) {
        Ok(h) => h,
        Err(e) => {
            let texto = HSTRING::from(format!("Zas no pudo abrir su ventana.\n\n{e}"));
            unsafe { MessageBoxW(None, &texto, w!("Zas"), MB_OK | MB_ICONERROR) };
            return;
        }
    };
    marcar("ventana");
    VENTANA.store(hwnd.0 as isize, Ordering::SeqCst);
    APP.set(Some(App::nueva(hwnd, buzon, cargador, opciones)));
    con_app(App::empezar);

    unsafe {
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    // Cerrar también es instantáneo: no espera a los hilos que decodifican ni a que se descargue
    // Direct3D, que puede dejar el proceso colgado sin ventana. A esta altura no hay nada por guardar.
    unsafe { _ = TerminateProcess(GetCurrentProcess(), 0) };
}

fn leer_opciones(cursor: POINT) -> Opciones {
    let mut o = Opciones::default();
    let mut efecto = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--pintor") => {
                o.esperar_gpu = args.next().is_some_and(|p| p == "d3d11");
                efecto = Some(Duration::ZERO); // son mediciones: nada de adornos
            }
            Some("--efecto") => {
                let ms = args.next().and_then(|v| v.to_str()?.parse().ok()).unwrap_or(0);
                efecto = Some(Duration::from_millis(ms));
            }
            Some("--tiempos") => o.tiempos = args.next().map(PathBuf::from),
            // Absoluta, para poder leer su carpeta y compararla con lo que haya adentro.
            _ => o.foto = std::path::absolute(&a).ok().or(Some(a.into())),
        }
    }
    let dura = efecto.or_else(|| dinamico::leer_efecto().then_some(apertura::DURACION));
    o.efecto = dura.filter(|d| !d.is_zero()).map(|d| (d, cursor));
    o
}

/// La pantalla donde se hizo doble clic y el punto exacto.
fn pantalla_del_cursor() -> (MONITORINFO, POINT) {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mut p = POINT::default();
    unsafe {
        _ = GetCursorPos(&mut p);
        _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY), &mut info);
    }
    (info, p)
}

/// Con foto, ocupa la pantalla entera; sin foto, es una ventana común centrada.
fn crear(pantalla: &MONITORINFO, completa: bool) -> Result<HWND> {
    let r = if completa { pantalla.rcMonitor } else { centrado(&pantalla.rcWork) };
    unsafe {
        let modulo = GetModuleHandleW(None)?;
        let icono = |lado| {
            LoadImageW(Some(modulo.into()), PCWSTR(1 as _), IMAGE_ICON, lado, lado, LR_SHARED)
                .map(|h| HICON(h.0))
                .unwrap_or_default()
        };
        let clase = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(procedimiento),
            hInstance: modulo.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: icono(GetSystemMetrics(SM_CXICON)),
            hIconSm: icono(GetSystemMetrics(SM_CXSMICON)),
            lpszClassName: w!("Zas"),
            ..Default::default()
        };
        RegisterClassExW(&clase);
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            w!("Zas"),
            w!("Zas"),
            if completa { ESTILO_COMPLETA } else { ESTILO_VENTANA },
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            None,
            None,
            Some(modulo.into()),
            None,
        )?;
        // La animación de apertura de Windows retrasaría la foto.
        for atributo in [DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_USE_IMMERSIVE_DARK_MODE] {
            let si = BOOL::from(true);
            let valor = (&raw const si).cast();
            _ = DwmSetWindowAttribute(hwnd, atributo, valor, size_of::<BOOL>() as u32);
        }
        Ok(hwnd)
    }
}

/// Superficie de la GPU: cubre la ventana, nace oculta y deja pasar el ratón.
pub fn crear_lienzo(padre: HWND, (ancho, alto): (usize, usize)) -> Result<HWND> {
    unsafe {
        let modulo = GetModuleHandleW(None)?;
        let clase = WNDCLASSW {
            lpfnWndProc: Some(procedimiento_lienzo),
            hInstance: modulo.into(),
            lpszClassName: w!("ZasLienzo"),
            ..Default::default()
        };
        RegisterClassW(&clase); // la segunda vez falla sin consecuencias
        CreateWindowExW(
            WS_EX_NOPARENTNOTIFY,
            w!("ZasLienzo"),
            None,
            WS_CHILD,
            0,
            0,
            ancho as i32,
            alto as i32,
            Some(padre),
            None,
            Some(modulo.into()),
            None,
        )
    }
}

extern "system" fn procedimiento_lienzo(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            unsafe { _ = ValidateRect(Some(h), None) };
            con_app(App::pintar);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}

/// Ventana lisa del color de la marca, invisible para el ratón, el teclado y la barra de tareas.
pub fn crear_de_paso(r: &RECT) -> Result<HWND> {
    unsafe {
        let modulo = GetModuleHandleW(None)?;
        let [rojo, verde, azul] = TINTA.map(u32::from);
        let clase = WNDCLASSW {
            lpfnWndProc: Some(procedimiento_de_paso),
            hInstance: modulo.into(),
            hbrBackground: CreateSolidBrush(COLORREF(azul << 16 | verde << 8 | rojo)),
            lpszClassName: w!("ZasApertura"),
            ..Default::default()
        };
        RegisterClassW(&clase); // la segunda vez falla sin consecuencias
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("ZasApertura"),
            None,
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
        let si = BOOL::from(true);
        let valor = (&raw const si).cast();
        _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            valor,
            size_of::<BOOL>() as u32,
        );
        _ = ShowWindow(hwnd, SW_SHOWNA);
        Ok(hwnd)
    }
}

extern "system" fn procedimiento_de_paso(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, msg, wp, lp) }
}

pub fn con_opacidad(hwnd: HWND, opacidad: u8) {
    unsafe { _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), opacidad, LWA_ALPHA) };
}

pub fn marco(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { _ = GetWindowRect(hwnd, &mut r) };
    r
}

pub fn acomodar_lienzo(lienzo: HWND, (ancho, alto): (usize, usize)) {
    let opciones = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE;
    unsafe { _ = SetWindowPos(lienzo, None, 0, 0, ancho as i32, alto as i32, opciones) };
}

pub fn revelar_lienzo(lienzo: HWND) {
    unsafe { _ = ShowWindow(lienzo, SW_SHOWNA) };
}

pub fn destruir(ventana: HWND) {
    unsafe { _ = DestroyWindow(ventana) };
}

fn centrado(area: &RECT) -> RECT {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    let (mx, my) = (w / 6, h / 6);
    RECT {
        left: area.left + mx,
        top: area.top + my,
        right: area.right - mx,
        bottom: area.bottom - my,
    }
}

extern "system" fn procedimiento(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let punto = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
    let en_foto = (punto.0 as f64, punto.1 as f64);
    let atendido = match msg {
        // Sin borrado previo: evita un destello del fondo antes de la foto.
        WM_ERASEBKGND => return LRESULT(1),
        WM_MENSAJE => {
            // Se saca de a uno, sin retener el canal mientras se atiende.
            while let Some(m) =
                RECIBIDOS.with_borrow(|r| r.as_ref().and_then(|r| r.try_recv().ok()))
            {
                con_app(|a| a.recibir(m));
            }
            Some(())
        }
        WM_PAINT => {
            unsafe { _ = ValidateRect(Some(hwnd), None) };
            con_app(App::pintar)
        }
        WM_TIMER => {
            unsafe { _ = KillTimer(Some(hwnd), wp.0) };
            con_app(|a| a.vencio(wp.0))
        }
        WM_KEYDOWN => tecla(hwnd, VIRTUAL_KEY(wp.0 as u16), lp.0 & (1 << 30) != 0),
        WM_MOUSEWHEEL => {
            // La rueda informa la posición en la pantalla, no en la ventana.
            let mut p = POINT { x: punto.0, y: punto.1 };
            unsafe { _ = ScreenToClient(hwnd, &mut p) };
            let pasos = (wp.0 >> 16) as i16 as f64 / WHEEL_DELTA as f64;
            con_app(|a| a.zoom(pasos, Some((p.x as f64, p.y as f64))))
        }
        WM_XBUTTONDOWN => {
            let pasos = if (wp.0 >> 16) as u16 == XBUTTON1 { -1 } else { 1 };
            con_app(|a| a.mover(pasos, false))
        }
        WM_LBUTTONDOWN => {
            if con_app(|a| a.arrastrable()) == Some(true) {
                ARRASTRE.set(Some(punto));
                unsafe { SetCapture(hwnd) };
            }
            Some(())
        }
        WM_MOUSEMOVE => {
            if let Some(antes) = ARRASTRE.get() {
                ARRASTRE.set(Some(punto));
                con_app(|a| a.arrastrar(punto.0 - antes.0, punto.1 - antes.1));
            }
            Some(())
        }
        WM_LBUTTONUP => {
            if ARRASTRE.take().is_some() {
                unsafe { _ = ReleaseCapture() };
            } else if con_app(|a| a.en_bienvenida()) == Some(true) {
                elegir(hwnd);
            }
            Some(())
        }
        WM_CAPTURECHANGED => {
            ARRASTRE.set(None);
            Some(())
        }
        WM_LBUTTONDBLCLK => con_app(|a| a.alternar_escala(en_foto)),
        WM_DROPFILES => {
            if let Some(ruta) = dinamico::archivo_soltado(wp.0 as _) {
                con_app(|a| a.abrir(ruta));
                unsafe { _ = SetForegroundWindow(hwnd) };
            }
            Some(())
        }
        WM_ENTERSIZEMOVE => {
            REDIMENSIONANDO.set(true);
            Some(())
        }
        WM_EXITSIZEMOVE => {
            REDIMENSIONANDO.set(false);
            con_app(|a| a.cambiar_tamano(true))
        }
        WM_SIZE => con_app(|a| a.cambiar_tamano(!REDIMENSIONANDO.get())),
        WM_DPICHANGED => {
            // Windows propone el rectángulo que conserva el tamaño aparente.
            unsafe {
                let r = *(lp.0 as *const RECT);
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                _ = SetWindowPos(hwnd, None, r.left, r.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            Some(())
        }
        WM_DESTROY => {
            terminar();
            Some(())
        }
        _ => None,
    };
    if atendido.is_some() { LRESULT(0) } else { unsafe { DefWindowProcW(hwnd, msg, wp, lp) } }
}

fn tecla(hwnd: HWND, vk: VIRTUAL_KEY, repetida: bool) -> Option<()> {
    let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
    match vk {
        VK_ESCAPE => {
            unsafe { _ = DestroyWindow(hwnd) };
            Some(())
        }
        VK_O if ctrl => {
            elegir(hwnd);
            Some(())
        }
        VK_F | VK_F11 if !repetida => {
            alternar_pantalla_completa(hwnd);
            con_app(|a| a.cambiar_tamano(true))
        }
        VK_RIGHT | VK_NEXT | VK_SPACE => con_app(|a| a.mover(1, repetida)),
        VK_LEFT | VK_PRIOR | VK_BACK => con_app(|a| a.mover(-1, repetida)),
        VK_HOME => con_app(|a| a.ir_al_extremo(false)),
        VK_END => con_app(|a| a.ir_al_extremo(true)),
        VK_ADD | VK_OEM_PLUS => con_app(|a| a.zoom(1.0, None)),
        VK_SUBTRACT | VK_OEM_MINUS => con_app(|a| a.zoom(-1.0, None)),
        VK_E if !repetida => con_app(App::alternar_efecto),
        VK_0 | VK_NUMPAD0 => con_app(App::ajustar),
        VK_1 | VK_NUMPAD1 => con_app(|a| a.escala_real(None)),
        VK_RETURN if con_app(|a| a.en_bienvenida()) == Some(true) => {
            elegir(hwnd);
            Some(())
        }
        _ => None,
    }
}

/// El diálogo atiende mensajes por su cuenta, así que corre con `App` libre.
fn elegir(hwnd: HWND) {
    if let Some(ruta) = dinamico::elegir_archivo(hwnd) {
        con_app(|a| a.abrir(ruta));
    }
}

fn alternar_pantalla_completa(hwnd: HWND) {
    unsafe {
        let mut info =
            MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info);
        let estilo = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let completa = estilo & WS_POPUP.0 != 0;
        // Una ventana maximizada conserva ese estado: se quita para que el tamaño sea el pedido.
        if !completa && estilo & WS_MAXIMIZE.0 != 0 {
            _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let (estilo, r) = if completa {
            (ESTILO_VENTANA, centrado(&info.rcWork))
        } else {
            (ESTILO_COMPLETA, info.rcMonitor)
        };
        SetWindowLongPtrW(hwnd, GWL_STYLE, (estilo | WS_VISIBLE).0 as isize);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        _ = SetWindowPos(hwnd, None, r.left, r.top, w, h, SWP_NOZORDER | SWP_FRAMECHANGED);
    }
}

// --- Utilidades para App -----------------------------------------------------------------------

pub fn tamano(hwnd: HWND) -> (usize, usize) {
    let mut r = RECT::default();
    unsafe { _ = GetClientRect(hwnd, &mut r) };
    (r.right as usize, r.bottom as usize)
}

pub fn densidad(hwnd: HWND) -> f32 {
    unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0
}

pub fn mostrar(hwnd: HWND) {
    unsafe {
        _ = ShowWindow(hwnd, SW_SHOW);
        _ = SetForegroundWindow(hwnd);
    }
}

pub fn repintar(hwnd: HWND) {
    unsafe { _ = InvalidateRect(Some(hwnd), None, false) };
}

/// Dispara una sola vez; volver a llamarlo reinicia la cuenta.
pub fn temporizar(hwnd: HWND, cual: usize, en: Duration) {
    unsafe { SetTimer(Some(hwnd), cual, en.as_millis() as u32, None) };
}

pub fn titular(hwnd: HWND, ruta: &Path) {
    let nombre = ruta.file_name().unwrap_or_default().to_string_lossy();
    unsafe { _ = SetWindowTextW(hwnd, &HSTRING::from(format!("{nombre} - Zas"))) };
}

/// Respeta «Efectos de animación» de la configuración de Windows.
pub fn con_animaciones() -> bool {
    let mut si = BOOL::from(true);
    unsafe {
        let valor = Some((&raw mut si).cast());
        _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, valor, Default::default());
    }
    si.as_bool()
}

/// Mensaje para DebugView; no se guarda en ningún lado.
pub fn registrar(texto: &str) {
    unsafe { OutputDebugStringW(&HSTRING::from(format!("Zas: {texto}\n"))) };
}

pub fn esperar_composicion() {
    unsafe { _ = DwmFlush() };
}

pub fn terminar() {
    unsafe { PostQuitMessage(0) };
}
