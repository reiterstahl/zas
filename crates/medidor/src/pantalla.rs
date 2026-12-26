//! Vigila la pantalla y avisa en qué momento aparece el magenta.

use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::{Direct3D::*, Direct3D11::*, Dxgi::Common::*, Dxgi::*, Gdi::*};
use windows::Win32::System::Performance::QueryPerformanceCounter;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, Result};

const COLUMNAS: i32 = 96;
const FILAS: i32 = 54;
/// Puntos magenta que hacen falta para dar la imagen por visible (0,5 % de la pantalla).
const MINIMO: usize = (COLUMNAS * FILAS) as usize / 200;
/// Lado del recorte con el que se sabe si la imagen todavía cambia.
const LADO: usize = 64;

#[derive(Clone, Copy)]
pub struct Cuadro {
    pub puntos: usize,
    /// Solo si Desktop Duplication dio la hora de presentación del cuadro.
    pub acumulados: Option<u32>,
    pub momento: i64,
}

impl Cuadro {
    pub fn magenta(self) -> bool {
        self.puntos >= MINIMO
    }
}

pub fn reloj() -> i64 {
    let mut t = 0;
    unsafe { _ = QueryPerformanceCounter(&mut t) };
    t
}

pub enum Vigia {
    /// Desktop Duplication: Windows informa el instante en que presentó cada cuadro.
    Duplicacion(Option<Duplicacion>),
    /// Respaldo si no hay duplicación: el instante es el de la copia, algo menos preciso.
    Gdi(CopiaGdi),
}

impl Vigia {
    pub fn nuevo() -> Self {
        match Duplicacion::nueva() {
            Ok(d) => Vigia::Duplicacion(Some(d)),
            Err(_) => Vigia::Gdi(CopiaGdi::nueva()),
        }
    }

    pub fn metodo(&self) -> &'static str {
        match self {
            Vigia::Duplicacion(_) => "Desktop Duplication",
            Vigia::Gdi(_) => "copia GDI",
        }
    }

    /// Un recorte del último cuadro, arriba del bloque magenta: ahí la foto tiene detalle.
    pub fn recorte(&self) -> Option<Vec<u8>> {
        match self {
            Vigia::Duplicacion(Some(d)) => d.recorte().ok(),
            _ => None,
        }
    }

    /// `None` si la pantalla no cambió.
    pub fn mirar(&mut self) -> Option<Cuadro> {
        match self {
            Vigia::Gdi(g) => Some(g.mirar()),
            Vigia::Duplicacion(d) => {
                // Los cambios de modo de pantalla invalidan la duplicación: se rehace.
                if d.is_none() {
                    *d = Duplicacion::nueva().ok();
                }
                match d.as_mut()?.mirar() {
                    Ok(c) => c,
                    Err(_) => {
                        *d = None;
                        None
                    }
                }
            }
        }
    }
}

fn es_magenta(bgrx: &[u8]) -> bool {
    bgrx[0] > 190 && bgrx[1] < 90 && bgrx[2] > 190
}

pub struct Duplicacion {
    contexto: ID3D11DeviceContext,
    salida: IDXGIOutputDuplication,
    copia: ID3D11Texture2D,
    ancho: usize,
    alto: usize,
    primera: bool,
}

impl Duplicacion {
    fn nueva() -> Result<Self> {
        unsafe {
            let fabrica: IDXGIFactory1 = CreateDXGIFactory1()?;
            let mut fallo = windows::core::Error::from(DXGI_ERROR_NOT_FOUND);
            // En portátiles con dos GPU hay que dar con la que maneja la pantalla principal.
            for i in 0.. {
                let Ok(adaptador) = fabrica.EnumAdapters1(i) else { break };
                for j in 0.. {
                    let Ok(salida) = adaptador.EnumOutputs(j) else { break };
                    let r = salida.GetDesc()?.DesktopCoordinates;
                    if (r.left, r.top) != (0, 0) {
                        continue;
                    }
                    match Self::de(&adaptador, &salida) {
                        Ok(d) => return Ok(d),
                        Err(e) => fallo = e,
                    }
                }
            }
            Err(fallo)
        }
    }

    unsafe fn de(adaptador: &IDXGIAdapter1, salida: &IDXGIOutput) -> Result<Self> {
        unsafe {
            let (mut dispositivo, mut contexto) = (None, None);
            D3D11CreateDevice(
                adaptador,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dispositivo),
                None,
                Some(&mut contexto),
            )?;
            let dispositivo: ID3D11Device = dispositivo.unwrap();
            let dup = salida.cast::<IDXGIOutput1>()?.DuplicateOutput(&dispositivo)?;
            let modo = dup.GetDesc().ModeDesc;
            let desc = D3D11_TEXTURE2D_DESC {
                Width: modo.Width,
                Height: modo.Height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..Default::default()
            };
            let mut copia = None;
            dispositivo.CreateTexture2D(&desc, None, Some(&mut copia))?;
            Ok(Self {
                contexto: contexto.unwrap(),
                salida: dup,
                copia: copia.unwrap(),
                ancho: modo.Width as usize,
                alto: modo.Height as usize,
                primera: true,
            })
        }
    }

    fn mirar(&mut self) -> Result<Option<Cuadro>> {
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut recurso = None;
            match self.salida.AcquireNextFrame(5, &mut info, &mut recurso) {
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
                r => r?,
            }
            // Sin hora de presentación solo se movió el cursor, salvo en el cuadro inicial.
            let momento = match info.LastPresentTime {
                0 if self.primera => Some(reloj()),
                0 => None,
                t => Some(t),
            };
            self.primera = false;
            let cuadro = match momento {
                Some(momento) => {
                    let textura: ID3D11Texture2D = recurso.unwrap().cast()?;
                    self.contexto.CopyResource(&self.copia, &textura);
                    Some(Cuadro {
                        puntos: self.contar()?,
                        acumulados: (info.LastPresentTime != 0).then_some(info.AccumulatedFrames),
                        momento,
                    })
                }
                None => None,
            };
            self.salida.ReleaseFrame()?;
            Ok(cuadro)
        }
    }

    fn recorte(&self) -> Result<Vec<u8>> {
        let (x, y) = ((self.ancho - LADO) / 2, self.alto / 4);
        // SAFETY: el recorte entra en la copia, que mide `paso` × `alto` bytes mientras está mapeada.
        unsafe {
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.contexto.Map(&self.copia, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let paso = m.RowPitch as usize;
            let datos = std::slice::from_raw_parts(m.pData as *const u8, paso * self.alto);
            let r = (y..y + LADO).flat_map(|f| &datos[f * paso + x * 4..][..LADO * 4]).copied();
            let r = r.collect();
            self.contexto.Unmap(&self.copia, 0);
            Ok(r)
        }
    }

    unsafe fn contar(&self) -> Result<usize> {
        unsafe {
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.contexto.Map(&self.copia, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let paso = m.RowPitch as usize;
            let datos = std::slice::from_raw_parts(m.pData as *const u8, paso * self.alto);
            let mut n = 0;
            for f in 0..FILAS as usize {
                let y = (2 * f + 1) * self.alto / (2 * FILAS as usize);
                for c in 0..COLUMNAS as usize {
                    let x = (2 * c + 1) * self.ancho / (2 * COLUMNAS as usize);
                    n += es_magenta(&datos[y * paso + x * 4..][..4]) as usize;
                }
            }
            self.contexto.Unmap(&self.copia, 0);
            Ok(n)
        }
    }
}

pub struct CopiaGdi {
    pantalla: HDC,
    memoria: HDC,
    puntos: *const u8,
}

impl CopiaGdi {
    fn nueva() -> Self {
        unsafe {
            let pantalla = GetDC(None::<HWND>);
            let memoria = CreateCompatibleDC(Some(pantalla));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: COLUMNAS,
                    biHeight: -FILAS,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut puntos = std::ptr::null_mut();
            let mapa = CreateDIBSection(Some(memoria), &info, DIB_RGB_COLORS, &mut puntos, None, 0)
                .expect("sin memoria para copiar la pantalla");
            SelectObject(memoria, mapa.into());
            SetStretchBltMode(memoria, COLORONCOLOR);
            Self { pantalla, memoria, puntos: puntos.cast() }
        }
    }

    fn mirar(&mut self) -> Cuadro {
        unsafe {
            let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            _ = StretchBlt(
                self.memoria,
                0,
                0,
                COLUMNAS,
                FILAS,
                Some(self.pantalla),
                0,
                0,
                w,
                h,
                SRCCOPY,
            );
            _ = GdiFlush();
            let momento = reloj();
            let puntos = std::slice::from_raw_parts(self.puntos, (COLUMNAS * FILAS * 4) as usize);
            let n = puntos.as_chunks::<4>().0.iter().filter(|p| es_magenta(*p)).count();
            Cuadro { puntos: n, acumulados: None, momento }
        }
    }
}
