//! La ventana de Windows: crea, traduce mensajes en acciones y ofrece utilidades a `App`.

use crate::adelanto;
use crate::app::{App, Mensaje, Opciones, encargar_gpu};
use crate::idioma::{self, Idioma, textos};
use crate::menu::{self, Accion};
use crate::preferencias::{self, AlAbrir, Aspecto, Lugar};
use crate::tiempos::marcar;
use crate::{apertura, dinamico, gdi};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::*, Gdi::*};
use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, Result, w};
use zas_nucleo::Cargador;

pub const T_ESPERA: usize = 1;
pub const T_ROTULO: usize = 2;
pub const T_CUADRO: usize = 3;
pub const T_GPU: usize = 4;
const WM_MENSAJE: u32 = WM_APP;
/// `WS_CLIPCHILDREN`: lo que pinte la ventana no pisa el lienzo de la GPU.
const ESTILO_VENTANA: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPEDWINDOW.0 | WS_CLIPCHILDREN.0);
const ESTILO_COMPLETA: WINDOW_STYLE = WINDOW_STYLE(WS_POPUP.0 | WS_CLIPCHILDREN.0);

static VENTANA: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static RECIBIDOS: RefCell<Option<mpsc::Receiver<Mensaje>>> = const { RefCell::new(None) };
    static ARRASTRE: Cell<Option<Arrastre>> = const { Cell::new(None) };
    /// El borde de la ventana está siendo arrastrado: la foto se recarga al soltarlo.
    static REDIMENSIONANDO: Cell<bool> = const { Cell::new(false) };
    /// Cuándo se cerró el menú sin elegir nada: el clic que lo cierra no pide otra cosa.
    static MENU_CERRADO: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Cuándo se salió de la pantalla completa con un clic: puede ser la mitad de un doble clic.
    static SALIDA: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Qué se mueve con el botón apretado, y la última posición del ratón.
#[derive(Clone, Copy)]
enum Arrastre {
    /// La foto ampliada, dentro de la ventana.
    Foto(i32, i32),
    /// La ventana entera, tomada desde cualquier parte. Hasta que el ratón no se aleja es un clic.
    Ventana(i32, i32),
    /// Nada: a pantalla completa, un clic fuera de la foto pasa a la ventana.
    Salida(i32, i32),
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

/// Muchos programas (carteles de FPS, retoques de escritorio) se cargan dentro de cada proceso que
/// abre una ventana, y hacen esperar a la foto: se midieron más de 100 ms por uno solo. Windows
/// permite rechazarlos, pero solo antes de crear la primera ventana.
fn rechazar_intrusos() {
    // DisableExtensionPoints. Si Windows no lo acepta, Zas funciona igual, solo que más lento.
    politica(ProcessExtensionPointDisablePolicy, 1);
}

/// Lo que carguen Windows y sus componentes dentro de Zas sale de System32: ni de la carpeta del
/// programa, que puede ser la de descargas, ni de la de las fotos.
fn solo_bibliotecas_del_sistema() {
    dinamico::solo_del_sistema();
    // Windows reenvía algunas funciones a otra biblioteca, que busca por su cuenta. Las tres reglas:
    // nada de la red (1), nada escrito por un programa de baja confianza (2) y System32 primero (4).
    politica(ProcessImageLoadPolicy, 1 | 2 | 4);
}

fn politica(cual: PROCESS_MITIGATION_POLICY, valor: u32) {
    unsafe {
        _ = SetProcessMitigationPolicy(cual, (&raw const valor).cast(), size_of_val(&valor));
    }
}

pub fn ejecutar() {
    marcar("inicio");
    solo_bibliotecas_del_sistema();
    rechazar_intrusos();
    let (pantalla, cursor) = pantalla_del_cursor();
    let opciones = leer_opciones(cursor);
    // La bienvenida es siempre una ventana; las fotos, según lo elegido.
    let completa = opciones.foto.is_some() && !opciones.en_ventana;
    let lugar = if completa { None } else { preferencias::lugar().filter(alcanzable) };
    let (tx, rx) = mpsc::channel();
    let buzon = Buzon(tx);
    RECIBIDOS.set(Some(rx));

    // La foto empieza a cargar antes de crear la ventana.
    let avisar = buzon.clone();
    let lista = move || {
        adelanto::llego();
        avisar.enviar(Mensaje::FotoLista);
    };
    let cargador = if let Some(foto) = &opciones.foto {
        let cargador = Cargador::con_adelanto(lista, adelanto::pintar);
        let r = if completa { pantalla.rcMonitor } else { centrado(&pantalla.rcWork) };
        let destino = lugar
            .map_or(((r.right - r.left) as usize, (r.bottom - r.top) as usize), |l| l.interior);
        cargador.pedir(vec![foto.clone()], destino, opciones.aspecto.color, 0);
        cargador
    } else {
        // Al elegir desde la bienvenida ya no hay franjas que adelantar.
        Cargador::nuevo(lista)
    };

    let con_gpu = opciones.foto.is_some() && opciones.necesita_compositor();
    if con_gpu {
        encargar_gpu(&buzon, true, Duration::ZERO);
    }

    let hwnd = match crear(&pantalla, completa, lugar) {
        Ok(h) => h,
        Err(e) => {
            let texto = HSTRING::from(format!("{}\n\n{e}", textos().sin_ventana));
            unsafe { MessageBoxW(None, &texto, w!("Zas"), MB_OK | MB_ICONERROR) };
            return;
        }
    };
    marcar("ventana");
    VENTANA.store(hwnd.0 as isize, Ordering::SeqCst);
    APP.set(Some(App::nueva(hwnd, buzon, cargador, opciones, con_gpu)));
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
    let (mut efecto, mut medicion) = (None, false);
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--pintor") => {
                match args.next().as_ref().and_then(|p| p.to_str()) {
                    Some("traslucido") => o.aspecto.transparencia = 40,
                    Some("efecto") => o.efecto = Some((apertura::DURACION, cursor)),
                    _ => {}
                }
                medicion = true;
            }
            Some("--efecto") => {
                efecto = Some(milisegundos(args.next()));
            }
            Some("--demora-gpu") => o.demora_gpu = milisegundos(args.next()),
            Some("--tiempos") => o.tiempos = args.next().map(PathBuf::from),
            // Absoluta, para poder leer su carpeta y compararla con lo que haya adentro.
            _ => o.foto = std::path::absolute(&a).ok().or(Some(a.into())),
        }
    }
    if medicion {
        return o; // como recién instalado, salvo lo que se quiera medir
    }
    o.en_ventana = preferencias::abrir_en_ventana();
    o.aspecto = preferencias::aspecto();
    let dura = efecto.or_else(|| preferencias::efecto().then_some(apertura::DURACION));
    o.efecto = dura.filter(|d| !d.is_zero()).map(|d| (d, cursor));
    o
}

fn milisegundos(argumento: Option<std::ffi::OsString>) -> Duration {
    Duration::from_millis(argumento.and_then(|v| v.to_str()?.parse().ok()).unwrap_or(0))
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

/// A pantalla completa, o como ventana común en su último lugar; la primera vez, centrada.
fn crear(pantalla: &MONITORINFO, completa: bool, lugar: Option<Lugar>) -> Result<HWND> {
    let r = match lugar {
        _ if completa => pantalla.rcMonitor,
        Some(l) => l.marco,
        None => centrado(&pantalla.rcWork),
    };
    let mut estilo = if completa { ESTILO_COMPLETA } else { ESTILO_VENTANA };
    if lugar.is_some_and(|l| l.maximizada) {
        estilo |= WS_MAXIMIZE;
    }
    unsafe {
        let modulo = GetModuleHandleW(None)?;
        let cursor = LoadCursorW(None, IDC_ARROW)?;
        let iconos = (icono(SM_CXICON), icono(SM_CXSMICON));
        marcar("iconos");
        let clase = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(procedimiento),
            hInstance: modulo.into(),
            hCursor: cursor,
            hIcon: iconos.0,
            hIconSm: iconos.1,
            lpszClassName: w!("Zas"),
            ..Default::default()
        };
        RegisterClassExW(&clase);
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            w!("Zas"),
            w!("Zas"),
            estilo,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            None,
            None,
            Some(modulo.into()),
            None,
        )?;
        marcar("creada");
        // La animación de apertura de Windows retrasaría la foto.
        for atributo in [DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_USE_IMMERSIVE_DARK_MODE] {
            _ = dinamico::atributo_de_dwm(hwnd, atributo, true);
        }
        Ok(hwnd)
    }
}

fn icono(lado: SYSTEM_METRICS_INDEX) -> HICON {
    unsafe {
        let modulo = GetModuleHandleW(None).unwrap_or_default();
        let lado = GetSystemMetrics(lado);
        LoadImageW(Some(modulo.into()), PCWSTR(1 as _), IMAGE_ICON, lado, lado, LR_SHARED)
            .map(|h| HICON(h.0))
            .unwrap_or_default()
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

/// Ventana lisa, invisible para el ratón, el teclado y la barra de tareas.
pub fn crear_de_paso(r: &RECT, color: [u8; 3]) -> Result<HWND> {
    unsafe {
        let modulo = GetModuleHandleW(None)?;
        let clase = WNDCLASSW {
            lpfnWndProc: Some(procedimiento_de_paso),
            hInstance: modulo.into(),
            hbrBackground: CreateSolidBrush(gdi::colorref(color)),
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
        _ = dinamico::atributo_de_dwm(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, true);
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

/// La ventana sin sus bordes, en coordenadas de pantalla.
pub fn interior(hwnd: HWND) -> RECT {
    let (ancho, alto) = tamano(hwnd);
    let mut p = POINT::default();
    unsafe { _ = ClientToScreen(hwnd, &mut p) };
    RECT { left: p.x, top: p.y, right: p.x + ancho as i32, bottom: p.y + alto as i32 }
}

/// Hace que Windows respete la opacidad de cada píxel en vez de dar la ventana por opaca.
pub fn transparentar(hwnd: HWND, si: bool) {
    unsafe {
        // Una región vacía: solo interesa la transparencia, sin desenfoque.
        let region = CreateRectRgn(0, 0, -1, -1);
        let pedido = DWM_BLURBEHIND {
            dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
            fEnable: si.into(),
            hRgnBlur: region,
            fTransitionOnMaximized: false.into(),
        };
        if let Err(e) = dinamico::transparencia_de_dwm(hwnd, &pedido) {
            registrar(&format!("sin transparencia: {e}"));
        }
        _ = DeleteObject(region.into());
    }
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
            // Sin región pendiente, es un cuadro que pidió `repintar_sin_borrar`.
            let borrada = unsafe {
                let r = GetUpdateRect(hwnd, None, false).as_bool();
                _ = ValidateRect(Some(hwnd), None);
                r
            };
            con_app(|a| a.repintar(borrada))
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
            let completa = a_pantalla_completa(hwnd);
            let fuera = con_app(|a| !a.en_bienvenida() && !a.cae_en_la_foto(en_foto));
            if completa && fuera == Some(true) {
                if !hace_menos(MENU_CERRADO.get(), Duration::from_millis(150)) {
                    ARRASTRE.set(Some(Arrastre::Salida(punto.0, punto.1)));
                }
            } else if con_app(|a| a.arrastrable()) == Some(true) {
                ARRASTRE.set(Some(Arrastre::Foto(punto.0, punto.1)));
                unsafe { SetCapture(hwnd) };
            } else if !completa {
                ARRASTRE.set(Some(Arrastre::Ventana(punto.0, punto.1)));
            }
            Some(())
        }
        WM_MOUSEMOVE => {
            match ARRASTRE.get() {
                Some(Arrastre::Foto(x, y)) => {
                    ARRASTRE.set(Some(Arrastre::Foto(punto.0, punto.1)));
                    con_app(|a| a.arrastrar(punto.0 - x, punto.1 - y));
                }
                Some(Arrastre::Ventana(x, y)) => llevar_ventana(hwnd, (x, y), punto, wp),
                // Si se mueve ya no es un clic, y desde ahí también se puede correr la foto ampliada.
                Some(Arrastre::Salida(x, y)) if se_alejo((x, y), punto) => {
                    let foto = con_app(|a| a.arrastrable()) == Some(true);
                    ARRASTRE.set(foto.then_some(Arrastre::Foto(punto.0, punto.1)));
                    if foto {
                        unsafe { SetCapture(hwnd) };
                    }
                }
                Some(Arrastre::Salida(..)) => {}
                None => {}
            }
            Some(())
        }
        WM_LBUTTONUP => {
            let arrastre = ARRASTRE.take();
            if let Some(Arrastre::Foto(..)) = arrastre {
                unsafe { _ = ReleaseCapture() };
            } else if let Some(Arrastre::Salida(..)) = arrastre {
                SALIDA.set(Some(Instant::now()));
                alternar_pantalla_completa(hwnd);
            } else if con_app(|a| a.en_bienvenida()) == Some(true) {
                elegir(hwnd);
            }
            Some(())
        }
        WM_CONTEXTMENU => abrir_menu(hwnd, punto),
        WM_CAPTURECHANGED => {
            ARRASTRE.set(None);
            Some(())
        }
        // La ventana recién aparecida puede quedar justo con un botón bajo el cursor.
        WM_LBUTTONDBLCLK | WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK
            if hace_menos(SALIDA.get(), Duration::from_millis(600)) =>
        {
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
            con_app(App::terminar_de_copiar);
            recordar_lugar(hwnd);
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
        VK_C | VK_INSERT if ctrl && !repetida => con_app(App::copiar),
        VK_F | VK_F11 if !repetida => {
            alternar_pantalla_completa(hwnd);
            Some(())
        }
        VK_RIGHT | VK_NEXT | VK_SPACE => con_app(|a| a.mover(1, repetida)),
        VK_LEFT | VK_PRIOR | VK_BACK => con_app(|a| a.mover(-1, repetida)),
        VK_HOME => con_app(|a| a.ir_al_extremo(false)),
        VK_END => con_app(|a| a.ir_al_extremo(true)),
        VK_ADD | VK_OEM_PLUS => con_app(|a| a.zoom(1.0, None)),
        VK_SUBTRACT | VK_OEM_MINUS => con_app(|a| a.zoom(-1.0, None)),
        VK_R if !repetida && !ctrl => con_app(App::girar),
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

fn a_pantalla_completa(hwnd: HWND) -> bool {
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_POPUP.0 != 0 }
}

fn alternar_pantalla_completa(hwnd: HWND) {
    let completa = a_pantalla_completa(hwnd);
    recordar_lugar(hwnd);
    if con_app(|a| a.en_bienvenida()) == Some(false) {
        preferencias::guardar_modo_ventana(completa);
    }
    unsafe {
        let pantalla = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let info = datos(pantalla);
        // Una ventana maximizada conserva ese estado: se quita para que el tamaño sea el pedido.
        if !completa && IsZoomed(hwnd).as_bool() {
            _ = ShowWindow(hwnd, SW_RESTORE);
        }
        // Vuelve a su último lugar, salvo que sea en otra pantalla.
        let lugar = preferencias::lugar().filter(alcanzable).filter(|l| {
            completa && MonitorFromRect(&l.marco, MONITOR_DEFAULTTONEAREST) == pantalla
        });
        let (estilo, r) = match lugar {
            _ if !completa => (ESTILO_COMPLETA, info.rcMonitor),
            Some(l) => (ESTILO_VENTANA, l.marco),
            None => (ESTILO_VENTANA, centrado(&info.rcWork)),
        };
        SetWindowLongPtrW(hwnd, GWL_STYLE, (estilo | WS_VISIBLE).0 as isize);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        _ = SetWindowPos(hwnd, None, r.left, r.top, w, h, SWP_NOZORDER | SWP_FRAMECHANGED);
        if completa {
            // Nació sin barra de título: al agregarla, Windows no busca el icono por su cuenta.
            for (cual, lado) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
                let (cual, icono) = (WPARAM(cual as usize), LPARAM(icono(lado).0 as isize));
                SendMessageW(hwnd, WM_SETICON, Some(cual), Some(icono));
            }
        }
        if lugar.is_some_and(|l| l.maximizada) {
            _ = ShowWindow(hwnd, SW_MAXIMIZE);
        }
    }
    con_app(|a| a.cambiar_tamano(true));
}

fn datos(pantalla: HMONITOR) -> MONITORINFO {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { _ = GetMonitorInfoW(pantalla, &mut info) };
    info
}

/// ¿Se puede agarrar la ventana en ese lugar? El monitor donde estaba puede ya no existir.
fn alcanzable(l: &Lugar) -> bool {
    let m = l.marco;
    let barra = RECT { left: m.left + 40, top: m.top, right: m.right - 40, bottom: m.top + 24 };
    unsafe { !MonitorFromRect(&barra, MONITOR_DEFAULTTONULL).is_invalid() }
}

/// Guarda dónde está la ventana, para la próxima vez. A pantalla completa no hay nada que guardar.
fn recordar_lugar(hwnd: HWND) {
    unsafe {
        if a_pantalla_completa(hwnd) || IsIconic(hwnd).as_bool() {
            return;
        }
        let maximizada = IsZoomed(hwnd).as_bool();
        let mut marco = RECT::default();
        if maximizada {
            let mut p = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            if GetWindowPlacement(hwnd, &mut p).is_err() {
                return;
            }
            // Viene contado desde el área de trabajo, no desde la pantalla.
            let info = datos(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST));
            let dx = info.rcWork.left - info.rcMonitor.left;
            let dy = info.rcWork.top - info.rcMonitor.top;
            let n = p.rcNormalPosition;
            marco = RECT {
                left: n.left + dx,
                top: n.top + dy,
                right: n.right + dx,
                bottom: n.bottom + dy,
            };
        } else if GetWindowRect(hwnd, &mut marco).is_err() {
            return;
        }
        preferencias::guardar_lugar(&Lugar { marco, maximizada, interior: tamano(hwnd) });
    }
}

/// Ya es un arrastre y no un clic con el pulso flojo.
fn se_alejo(antes: (i32, i32), ahora: (i32, i32)) -> bool {
    let (dx, dy) = unsafe { (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG)) };
    (ahora.0 - antes.0).abs() >= dx || (ahora.1 - antes.1).abs() >= dy
}

fn hace_menos(desde: Option<Instant>, tiempo: Duration) -> bool {
    desde.is_some_and(|t| t.elapsed() < tiempo)
}

/// Cuando el ratón se aleja lo suficiente, Windows sigue como si se tomara la barra de título.
fn llevar_ventana(hwnd: HWND, antes: (i32, i32), ahora: (i32, i32), botones: WPARAM) {
    const BOTON_IZQUIERDO: usize = 1; // MK_LBUTTON
    unsafe {
        if botones.0 & BOTON_IZQUIERDO == 0 {
            return ARRASTRE.set(None); // se soltó fuera de la ventana
        }
        if se_alejo(antes, ahora) {
            ARRASTRE.set(None);
            let mut p = POINT { x: antes.0, y: antes.1 };
            _ = ClientToScreen(hwnd, &mut p);
            let donde = LPARAM(((p.y as u16 as isize) << 16) | p.x as u16 as isize);
            _ = ReleaseCapture();
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(donde));
        }
    }
}

fn cambiar_idioma(i: Idioma) {
    let guardado = preferencias::guardar_idioma(i);
    idioma::aplicar(i);
    con_app(|a| a.cambiar_idioma(guardado));
}

/// `punto` está en coordenadas de pantalla, o es (-1, -1) si se pidió con el teclado.
fn abrir_menu(hwnd: HWND, punto: (i32, i32)) -> Option<()> {
    let r = interior(hwnd);
    let mut p = POINT { x: punto.0, y: punto.1 };
    if punto == (-1, -1) {
        p = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
    } else if p.x < r.left || p.x >= r.right || p.y < r.top || p.y >= r.bottom {
        return None; // la barra de título tiene su propio menú
    }
    let (aspecto, hay_foto, repite) = con_app(|a| (a.aspecto(), !a.en_bienvenida(), a.repite()))?;
    let estado = menu::Estado {
        hay_foto,
        repite,
        completa: a_pantalla_completa(hwnd),
        efecto: preferencias::efecto(),
        prepara: (!dinamico::vino_de_la_tienda()).then(preferencias::preparar),
        aspecto,
        al_abrir: preferencias::al_abrir(),
        idioma: preferencias::idioma(),
    };
    let cambiar = |nuevo: Aspecto| con_app(|a| a.cambiar_aspecto(nuevo));
    match menu::elegir(hwnd, p, &estado) {
        Some(Accion::AlternarVentana) => alternar_pantalla_completa(hwnd),
        Some(Accion::AbrirOtra) => elegir(hwnd),
        Some(Accion::Copiar) => _ = con_app(App::copiar),
        Some(Accion::Girar) => _ = con_app(App::girar),
        Some(Accion::Repetir) => _ = con_app(App::alternar_repeticion),
        Some(Accion::AlternarEfecto) => _ = con_app(App::alternar_efecto),
        Some(Accion::AlternarPreparar) => _ = con_app(App::alternar_preparar),
        Some(Accion::Transparencia(transparencia)) => {
            _ = cambiar(Aspecto { transparencia, ..aspecto });
        }
        Some(Accion::Color(color)) => _ = cambiar(Aspecto { color, ..aspecto }),
        Some(Accion::OtroColor) => {
            if let Some(color) = dinamico::elegir_color(hwnd, aspecto.color) {
                cambiar(Aspecto { color, ..aspecto });
            }
        }
        Some(Accion::AlAbrir(m)) => {
            let texto = match m {
                _ if !preferencias::guardar_al_abrir(m) => textos().sin_guardar,
                AlAbrir::Ultima => textos().abriran_como_ultima,
                AlAbrir::Completa => textos().abriran_completas,
                AlAbrir::Ventana => textos().abriran_en_ventana,
            };
            con_app(|a| {
                a.rotular(texto.into());
                a.pintar();
            });
        }
        Some(Accion::Idioma(i)) => cambiar_idioma(i),
        Some(Accion::Cerrar) => destruir(hwnd),
        // Se conecta el navegador o la Store, y solo si se pide: Zas nunca usa la red.
        Some(Accion::VerSiHayNueva) => {
            let (pagina, si_falla) = if dinamico::vino_de_la_tienda() {
                ("ms-windows-store://downloadsandupdates", textos().sin_tienda)
            } else {
                (textos().pagina_version, textos().sin_navegador)
            };
            if dinamico::abrir_direccion(hwnd, pagina).is_err() {
                con_app(|a| {
                    a.rotular(si_falla.into());
                    a.pintar();
                });
            }
        }
        None => MENU_CERRADO.set(Some(Instant::now())),
    }
    Some(())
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
    mostrar_con(hwnd, SW_SHOW);
    activar(hwnd);
}

/// Antes de iniciar el vuelo, deja visible la ventana y difiere la activación
/// hasta haber enviado el primer cuadro. La maximizada mantiene el trato habitual.
pub fn mostrar_para_efecto(hwnd: HWND) {
    mostrar_con(hwnd, SW_SHOWNA);
}

fn mostrar_con(hwnd: HWND, normal: SHOW_WINDOW_CMD) {
    unsafe {
        // El Explorador pide «normal» para la primera ventana, y eso desharía la maximizada.
        let como = if IsZoomed(hwnd).as_bool() { SW_SHOWMAXIMIZED } else { normal };
        _ = ShowWindow(hwnd, como);
    }
}

pub fn activar(hwnd: HWND) {
    unsafe { _ = SetForegroundWindow(hwnd) };
}

/// La muestra sin que se vea, para pintarla con tiempo. `false`: no se puede, y sigue oculta.
pub fn mostrar_tapada(hwnd: HWND) -> bool {
    let puede = tapar(hwnd, true);
    if puede {
        // Sin activarla: Windows no toma en cuenta una ventana tapada para esconder la barra de
        // tareas, y después no lo revisa.
        unsafe { _ = ShowWindow(hwnd, SW_SHOWNA) };
    }
    puede
}

/// Lo que haya pintado aparece de una vez.
pub fn destapar(hwnd: HWND) {
    unsafe { _ = ValidateRect(Some(hwnd), None) };
    marcar("validada");
    tapar(hwnd, false);
    marcar("destapada");
    unsafe { _ = SetForegroundWindow(hwnd) };
}

fn tapar(hwnd: HWND, si: bool) -> bool {
    dinamico::atributo_de_dwm(hwnd, DWMWA_CLOAK, si).is_ok()
}

pub fn repintar(hwnd: HWND) {
    unsafe { _ = InvalidateRect(Some(hwnd), None, false) };
}

/// Pide un cuadro nuevo sin dar por perdido lo que ya hay en la ventana.
pub fn repintar_sin_borrar(hwnd: HWND) {
    unsafe { _ = RedrawWindow(Some(hwnd), None, None, RDW_INTERNALPAINT) };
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
    _ = dinamico::esperar_a_dwm();
}

pub fn terminar() {
    unsafe { PostQuitMessage(0) };
}
