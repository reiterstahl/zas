//! Pintor principal: Direct2D sobre una cadena de intercambio de Direct3D 11.

use crate::apertura::Vuelo;
use crate::compositor::Compuesta;
use crate::{dinamico, ventana};
use std::cell::OnceCell;
use std::time::Duration;
use windows::Win32::Foundation::{DXGI_STATUS_OCCLUDED, E_INVALIDARG, HWND};
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::{Common::*, *};
use windows::core::{Interface, Result, w};
use windows_numerics::{Matrix3x2, Vector2};
use zas_nucleo::marca::{CHISPA, Pose, TINTA};
use zas_nucleo::{Mapa, Rectangulo};

/// Lo que tarda en crearse y no depende de la ventana: se hace en otro hilo.
pub struct Dispositivos {
    dxgi: IDXGIDevice1,
    d2d: ID2D1Device,
    provisional: bool,
}

// Se crean en un hilo y se entregan al de la ventana; nunca se usan desde dos a la vez.
unsafe impl Send for Dispositivos {}

impl Dispositivos {
    /// El controlador de una tarjeta gráfica puede tardar 200 ms en cargarse. WARP dibuja con el
    /// procesador y está listo en unos 15: con `provisional` alcanza para la primera foto, y la
    /// tarjeta toma la posta después (ver `Gpu::relevar`).
    pub fn crear(provisional: bool) -> Result<Self> {
        let warp = || dinamico::dispositivo_d3d(D3D_DRIVER_TYPE_WARP);
        let d3d = if provisional {
            warp()?
        } else {
            // Sin tarjeta utilizable, WARP hace lo mismo.
            dinamico::dispositivo_d3d(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| warp())?
        };
        let dxgi: IDXGIDevice1 = d3d.cast()?;
        let d2d = dinamico::dispositivo_d2d(&dxgi.cast()?)?;
        Ok(Self { dxgi, d2d, provisional })
    }

    fn cadena(
        &self,
        (ancho, alto): (usize, usize),
        lienzo: Option<HWND>,
    ) -> Result<IDXGISwapChain1> {
        let compuesta = lienzo.is_none();
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: ancho.max(1) as u32,
            Height: alto.max(1) as u32,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            // Son los valores que exige cada tipo de salida.
            Scaling: if compuesta { DXGI_SCALING_STRETCH } else { DXGI_SCALING_NONE },
            AlphaMode: if compuesta {
                DXGI_ALPHA_MODE_PREMULTIPLIED
            } else {
                DXGI_ALPHA_MODE_UNSPECIFIED
            },
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            ..Default::default()
        };
        unsafe {
            // Un solo cuadro en cola: lo que se ve sigue de cerca al ratón.
            self.dxgi.SetMaximumFrameLatency(1)?;
            let fabrica: IDXGIFactory2 = self.dxgi.GetAdapter()?.GetParent()?;
            let Some(h) = lienzo else {
                return fabrica.CreateSwapChainForComposition(&self.dxgi, &desc, None);
            };
            let cadena = fabrica.CreateSwapChainForHwnd(&self.dxgi, h, &desc, None, None)?;
            _ = fabrica.MakeWindowAssociation(h, DXGI_MWA_NO_ALT_ENTER);
            Ok(cadena)
        }
    }

    fn contexto(&self) -> Result<(ID2D1DeviceContext, ID2D1SolidColorBrush)> {
        unsafe {
            let contexto = self.d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            contexto.SetDpi(96.0, 96.0);
            // El suavizado por colores de ClearType necesita saber qué hay detrás del texto.
            contexto.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let pincel = contexto.CreateSolidColorBrush(&color(BLANCO, 1.0), None)?;
            Ok((contexto, pincel))
        }
    }
}

pub struct Gpu {
    contexto: ID2D1DeviceContext,
    cadena: IDXGISwapChain1,
    /// Se crea con el primer texto: la primera foto no lleva ninguno.
    texto: OnceCell<IDWriteFactory>,
    pincel: ID2D1SolidColorBrush,
    logo: Option<(ID2D1PathGeometry, ID2D1PathGeometry)>,
    tamano: (f32, f32),
    provisional: bool,
    /// Va al final para que se destruya después de la cadena que dibuja en ella.
    salida: Salida,
}

/// Por dónde llega a la pantalla lo que se dibuja.
enum Salida {
    /// Superficie propia encima de la ventana: mezclar GDI y GPU en una misma no es confiable.
    /// Es opaca, y lo más directo cuando no hace falta más.
    Lienzo { lienzo: Lienzo, a_la_vista: bool },
    /// Por el compositor: permite el fondo traslúcido y el efecto de apertura.
    Compuesta { ventana: HWND, c: Box<Compuesta> },
}

struct Lienzo(HWND);

impl Drop for Lienzo {
    fn drop(&mut self) {
        ventana::destruir(self.0);
    }
}

pub type Textura = ID2D1Bitmap1;

/// Todo lo que puede haber en un cuadro, de atrás hacia adelante.
#[derive(Default)]
pub struct Escena<'a> {
    /// Color y opacidad. La opacidad solo cuenta con la salida compuesta.
    pub fondo: ([u8; 3], f32),
    pub foto: Option<(&'a Textura, Rectangulo)>,
    pub logo: Option<Pose>,
    /// Texto grande al centro, o debajo del logo.
    pub mensaje: Option<&'a str>,
    /// Texto breve abajo, sobre una pastilla oscura.
    pub rotulo: Option<&'a str>,
    /// Segundos que lleva la espera.
    pub cargando: Option<f64>,
    /// 1.0 a 96 ppp.
    pub densidad: f32,
}

fn color([r, g, b]: [u8; 3], a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a }
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }
}

const BLANCO: [u8; 3] = [255; 3];
const FORMATO: D2D1_PIXEL_FORMAT =
    D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE };

impl Gpu {
    /// Con `compuesta` sale por el compositor. Si no se puede, sale por un lienzo opaco.
    pub fn nueva(
        d: Dispositivos,
        padre: HWND,
        tamano: (usize, usize),
        compuesta: bool,
    ) -> Result<Self> {
        if compuesta {
            match Self::sobre(&d, padre, tamano, true) {
                Err(e) => ventana::registrar(&format!("sin compositor: {e}")),
                lista => return lista,
            }
        }
        Self::sobre(&d, padre, tamano, false)
    }

    fn sobre(
        d: &Dispositivos,
        padre: HWND,
        (ancho, alto): (usize, usize),
        compuesta: bool,
    ) -> Result<Self> {
        let (cadena, salida) = if compuesta {
            let cadena = d.cadena((ancho, alto), None)?;
            let c = Compuesta::nueva(padre, &d.dxgi, &cadena, (ancho, alto))?;
            (cadena, Salida::Compuesta { ventana: padre, c: Box::new(c) })
        } else {
            let lienzo = Lienzo(ventana::crear_lienzo(padre, (ancho, alto))?);
            (d.cadena((ancho, alto), Some(lienzo.0))?, Salida::Lienzo { lienzo, a_la_vista: false })
        };
        let (contexto, pincel) = d.contexto()?;
        let mut g = Self {
            salida,
            contexto,
            cadena,
            texto: OnceCell::new(),
            pincel,
            logo: None,
            tamano: (0.0, 0.0),
            provisional: d.provisional,
        };
        g.enlazar((ancho, alto))?;
        Ok(g)
    }

    /// Sirve para la primera foto, pero falta que la tarjeta gráfica tome la posta.
    pub fn es_provisional(&self) -> bool {
        self.provisional
    }

    /// Sigue dibujando con otra gráfica, en la misma salida del compositor. Las texturas de antes
    /// ya no sirven. Lo que está a la vista cambia recién con el próximo dibujo.
    pub fn relevar(&mut self, d: Dispositivos, tamano: (usize, usize)) -> Result<()> {
        let Salida::Compuesta { c, .. } = &mut self.salida else { return Ok(()) };
        let cadena = d.cadena(tamano, None)?;
        let (contexto, pincel) = d.contexto()?;
        c.relevar(&cadena)?;
        (self.contexto, self.pincel, self.cadena) = (contexto, pincel, cadena);
        self.logo = None;
        self.provisional = d.provisional;
        self.enlazar(tamano)
    }

    pub fn es_compuesta(&self) -> bool {
        matches!(self.salida, Salida::Compuesta { .. })
    }

    /// Pide otro cuadro para cuando la ventana se desocupe.
    pub fn repintar(&self) {
        match &self.salida {
            Salida::Lienzo { lienzo, .. } => ventana::repintar(lienzo.0),
            Salida::Compuesta { ventana, .. } => ventana::repintar_sin_borrar(*ventana),
        }
    }

    /// Prepara el efecto de apertura. `false` si esta salida no puede hacerlo.
    pub fn despegar(&mut self, v: &Vuelo, mapa: &Mapa, fondo: ([u8; 3], f32)) -> bool {
        let Salida::Compuesta { c, .. } = &mut self.salida else { return false };
        c.despegar(v, mapa, fondo)
            .inspect_err(|e| ventana::registrar(&format!("sin efecto compuesto: {e}")))
            .is_ok()
    }

    pub fn iniciar_vuelo(&self) -> Result<()> {
        let Salida::Compuesta { c, .. } = &self.salida else { return Ok(()) };
        c.iniciar_vuelo()
    }

    pub fn esperar_vuelo(&self) -> Result<()> {
        let Salida::Compuesta { c, .. } = &self.salida else { return Ok(()) };
        c.esperar_vuelo()
    }

    pub fn terminar_vuelo(&mut self, falta: Duration, fondo: ([u8; 3], f32)) -> Result<()> {
        let Salida::Compuesta { c, .. } = &mut self.salida else { return Ok(()) };
        c.terminar_vuelo(falta, fondo)
    }

    pub fn redimensionar(&mut self, tamano: (usize, usize)) -> Result<()> {
        match &self.salida {
            Salida::Lienzo { lienzo, .. } => ventana::acomodar_lienzo(lienzo.0, tamano),
            Salida::Compuesta { c, .. } => c.acomodar(tamano)?,
        }
        unsafe {
            // Nadie puede tener tomado el búfer mientras cambia de tamaño.
            self.contexto.SetTarget(None);
            self.cadena.ResizeBuffers(
                0,
                tamano.0.max(1) as u32,
                tamano.1.max(1) as u32,
                DXGI_FORMAT_UNKNOWN,
                DXGI_SWAP_CHAIN_FLAG(0),
            )?;
        }
        self.enlazar(tamano)
    }

    fn enlazar(&mut self, tamano: (usize, usize)) -> Result<()> {
        let mut formato = FORMATO;
        if self.es_compuesta() {
            formato.alphaMode = D2D1_ALPHA_MODE_PREMULTIPLIED;
        }
        unsafe {
            let superficie: IDXGISurface = self.cadena.GetBuffer(0)?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: formato,
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let destino = self.contexto.CreateBitmapFromDxgiSurface(&superficie, Some(&props))?;
            self.contexto.SetTarget(&destino);
        }
        self.tamano = (tamano.0 as f32, tamano.1 as f32);
        Ok(())
    }

    /// Lado más grande que admite una textura en esta tarjeta.
    pub fn max_lado(&self) -> usize {
        unsafe { self.contexto.GetMaximumBitmapSize() as usize }
    }

    pub fn subir(&self, m: &Mapa) -> Result<Textura> {
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: FORMATO,
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let tamano = D2D_SIZE_U { width: m.ancho as u32, height: m.alto as u32 };
        let datos = Some(m.bgrx.as_ptr().cast());
        unsafe { self.contexto.CreateBitmap(tamano, datos, m.ancho as u32 * 4, &props) }
    }

    /// Cambia solo una parte de una textura que ya se subió. `m` es la imagen entera.
    pub fn retocar(
        &self,
        t: &Textura,
        m: &Mapa,
        (x, y, ancho, alto): (usize, usize, usize, usize),
    ) -> Result<()> {
        let mide = unsafe { t.GetPixelSize() };
        let entra = x + ancho <= m.ancho && y + alto <= m.alto && ancho * alto > 0;
        if !entra || (mide.width as usize, mide.height as usize) != (m.ancho, m.alto) {
            return Err(E_INVALIDARG.into());
        }
        let zona = D2D_RECT_U {
            left: x as u32,
            top: y as u32,
            right: (x + ancho) as u32,
            bottom: (y + alto) as u32,
        };
        let datos = m.bgrx[(y * m.ancho + x) * 4..].as_ptr().cast();
        // Lee `alto` renglones de `ancho` píxeles, y recién se comprobó que entran en el mapa.
        unsafe { t.CopyFromMemory(Some(&zona), datos, m.ancho as u32 * 4) }
    }

    /// Pinta y presenta. Devuelve `false` si la ventana está tapada y no hace falta apurarse.
    pub fn dibujar(&mut self, e: &Escena) -> Result<bool> {
        unsafe {
            self.contexto.BeginDraw();
            // Compuesta, el fondo lo pone el telón: acá queda el hueco.
            let limpio =
                if self.es_compuesta() { color([0; 3], 0.0) } else { color(e.fondo.0, 1.0) };
            self.contexto.Clear(Some(&limpio));
            // Sin un texto o sin el logo el cuadro igual sirve: no es motivo para perder la GPU.
            if let Err(e) = self.componer(e) {
                ventana::registrar(&format!("no se pudo componer: {e}"));
            }
            self.contexto.EndDraw(None, None)?;
            let r = self.cadena.Present(1, DXGI_PRESENT(0));
            r.ok()?;
            match &mut self.salida {
                Salida::Compuesta { c, .. } => c.confirmar(e.fondo)?,
                Salida::Lienzo { lienzo, a_la_vista } if !*a_la_vista => {
                    // Recién ahora hay algo que mostrar: antes taparía la foto con un cuadro vacío.
                    *a_la_vista = true;
                    ventana::revelar_lienzo(lienzo.0);
                    return self.dibujar(e);
                }
                Salida::Lienzo { .. } => {}
            }
            Ok(r != DXGI_STATUS_OCCLUDED)
        }
    }

    unsafe fn componer(&mut self, e: &Escena) -> Result<()> {
        let (ancho, alto) = self.tamano;
        let k = e.densidad;
        unsafe {
            if let Some((textura, (x, y, w, h))) = e.foto {
                let escala = w / textura.GetPixelSize().width as f64;
                let modo = if escala >= 3.0 || (escala - 1.0).abs() < 1e-6 {
                    // Muy de cerca interesa ver los píxeles, y a escala 1 no hay que interpolar.
                    D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR
                } else if escala > 1.0 {
                    D2D1_INTERPOLATION_MODE_LINEAR
                } else {
                    D2D1_INTERPOLATION_MODE_MULTI_SAMPLE_LINEAR
                };
                let destino = rect(x as f32, y as f32, w as f32, h as f32);
                self.contexto.DrawBitmap(textura, Some(&destino), 1.0, modo, None, None);
            }
            let mut linea = alto / 2.0;
            if let Some(pose) = e.logo {
                let escala = (380.0 * k).min(ancho * 0.6) / 386.0;
                let arriba = alto * 0.44 - 62.0 * escala;
                self.dibujar_logo(pose, escala, ancho / 2.0 - 173.0 * escala, arriba)?;
                linea = arriba + 124.0 * escala + 64.0 * k;
            }
            if let Some(texto) = e.mensaje {
                let t = self.componer_texto(texto, 17.0 * k, ancho - 48.0 * k)?;
                let mut m = DWRITE_TEXT_METRICS::default();
                t.GetMetrics(&mut m)?;
                let punto = Vector2 { x: 24.0 * k, y: linea - m.height / 2.0 };
                if e.logo.is_none() {
                    // Sobre la foto o el escritorio no se sabe qué hay detrás.
                    let (w, h) = (m.width + 48.0 * k, m.height + 28.0 * k);
                    let caja = rect((ancho - w) / 2.0, linea - h / 2.0, w, h);
                    let radio = 10.0 * k;
                    let placa = D2D1_ROUNDED_RECT { rect: caja, radiusX: radio, radiusY: radio };
                    self.pincel.SetColor(&color(TINTA, 0.82));
                    self.contexto.FillRoundedRectangle(&placa, &self.pincel);
                }
                self.pincel.SetColor(&color(BLANCO, 0.82));
                self.contexto.DrawTextLayout(punto, &t, &self.pincel, D2D1_DRAW_TEXT_OPTIONS_CLIP);
            }
            let mut base = alto - 28.0 * k;
            if let Some(texto) = e.rotulo {
                let t = self.componer_texto(texto, 14.0 * k, (ancho - 80.0 * k).max(1.0))?;
                let mut m = DWRITE_TEXT_METRICS::default();
                t.GetMetrics(&mut m)?;
                let (w, h) = (m.width + 28.0 * k, m.height + 14.0 * k);
                let caja = rect((ancho - w) / 2.0, base - h, w, h);
                let pastilla = D2D1_ROUNDED_RECT { rect: caja, radiusX: h / 2.0, radiusY: h / 2.0 };
                self.pincel.SetColor(&color(TINTA, 0.82));
                self.contexto.FillRoundedRectangle(&pastilla, &self.pincel);
                self.pincel.SetColor(&color(BLANCO, 0.95));
                let punto = Vector2 { x: 40.0 * k, y: caja.top + 7.0 * k };
                self.contexto.DrawTextLayout(punto, &t, &self.pincel, D2D1_DRAW_TEXT_OPTIONS_CLIP);
                base = caja.top - 16.0 * k;
            }
            if let Some(s) = e.cargando {
                // El punto de la marca late mientras se espera. El borde lo separa de la foto.
                let latido = 0.5 + 0.5 * (s * std::f64::consts::TAU * 1.4).sin() as f32;
                let centro = Vector2 { x: ancho / 2.0, y: base - 10.0 * k };
                let r = (5.0 + 3.0 * latido) * k;
                for (radio, tinte) in [(r + 2.5 * k, color(TINTA, 0.8)), (r, color(CHISPA, 1.0))] {
                    self.pincel.SetColor(&tinte);
                    let circulo = D2D1_ELLIPSE { point: centro, radiusX: radio, radiusY: radio };
                    self.contexto.FillEllipse(&circulo, &self.pincel);
                }
            }
        }
        Ok(())
    }

    /// Texto centrado, sin partir los renglones: el que no entra se recorta con «…».
    unsafe fn componer_texto(&self, s: &str, cuerpo: f32, ancho: f32) -> Result<IDWriteTextLayout> {
        if self.texto.get().is_none() {
            _ = self.texto.set(dinamico::fabrica_de_texto()?);
        }
        let texto = self.texto.get().unwrap();
        unsafe {
            let formato = texto.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                cuerpo,
                w!("es"),
            )?;
            formato.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            formato.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            if let Ok(puntos) = texto.CreateEllipsisTrimmingSign(&formato) {
                let recorte = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                };
                _ = formato.SetTrimming(&recorte, &puntos);
            }
            let utf16: Vec<u16> = s.encode_utf16().collect();
            texto.CreateTextLayout(&utf16, &formato, ancho, cuerpo * 6.0)
        }
    }

    /// Mismas piezas que `arte/zas-animado.svg`.
    unsafe fn dibujar_logo(&mut self, p: Pose, escala: f32, x: f32, y: f32) -> Result<()> {
        unsafe {
            if self.logo.is_none() {
                self.logo = Some((self.letra_z()?, self.letra_s()?));
            }
            let (z, s) = self.logo.as_ref().unwrap();
            let c = &self.contexto;
            let en = |dx: f32| Matrix3x2 {
                m11: escala,
                m12: 0.0,
                m21: 0.0,
                m22: escala,
                m31: x + dx * escala,
                m32: y,
            };
            self.pincel.SetColor(&color(BLANCO, 1.0));
            c.SetTransform(&en(0.0));
            c.FillGeometry(z, &self.pincel, None);
            c.DrawGeometry(s, &self.pincel, 28.0, None);

            c.SetTransform(&en(p.letra_x as f32));
            let anillo = D2D1_ELLIPSE { point: v(176.0, 62.0), radiusX: 48.0, radiusY: 48.0 };
            c.DrawEllipse(&anillo, &self.pincel, 28.0, None);
            c.DrawLine(v(224.0, 0.0), v(224.0, 124.0), &self.pincel, 28.0, None);

            // El punto entra desde fuera del dibujo: el recorte lo oculta hasta que llega.
            c.SetTransform(&en(0.0));
            c.PushAxisAlignedClip(&rect(-20.0, -20.0, 386.0, 164.0), D2D1_ANTIALIAS_MODE_ALIASED);
            self.pincel.SetColor(&color(CHISPA, 1.0));
            let punto = D2D1_ELLIPSE {
                point: v(176.0 + p.punto_x as f32, 62.0),
                radiusX: 17.0 * p.punto_escala.0 as f32,
                radiusY: 17.0 * p.punto_escala.1 as f32,
            };
            c.FillEllipse(&punto, &self.pincel);
            c.PopAxisAlignedClip();
            c.SetTransform(&Matrix3x2::identity());
        }
        Ok(())
    }

    unsafe fn letra_z(&self) -> Result<ID2D1PathGeometry> {
        unsafe {
            let g = self.contexto.GetFactory()?.CreatePathGeometry()?;
            let trazo = g.Open()?;
            trazo.BeginFigure(v(4.0, 0.0), D2D1_FIGURE_BEGIN_FILLED);
            for (x, y) in [
                (96.0, 0.0),
                (96.0, 26.0),
                (38.0, 96.0),
                (96.0, 96.0),
                (96.0, 124.0),
                (0.0, 124.0),
                (0.0, 98.0),
                (58.0, 28.0),
                (4.0, 28.0),
            ] {
                trazo.AddLine(v(x, y));
            }
            trazo.EndFigure(D2D1_FIGURE_END_CLOSED);
            trazo.Close()?;
            Ok(g)
        }
    }

    unsafe fn letra_s(&self) -> Result<ID2D1PathGeometry> {
        // Cada curva es un cuarto de círculo de radio 24; C es la distancia de sus controles.
        const R: f32 = 24.0;
        const C: f32 = R * 0.552_284_8;
        let cuarto = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| D2D1_BEZIER_SEGMENT {
            point1: v(a.0, a.1),
            point2: v(b.0, b.1),
            point3: v(c.0, c.1),
        };
        unsafe {
            let g = self.contexto.GetFactory()?.CreatePathGeometry()?;
            let trazo = g.Open()?;
            trazo.BeginFigure(v(346.0, 14.0), D2D1_FIGURE_BEGIN_HOLLOW);
            trazo.AddLine(v(294.0, 14.0));
            let (x, y) = (294.0, 38.0); // centro de la curva de arriba, hacia la izquierda
            trazo.AddBezier(&cuarto((x - C, y - R), (x - R, y - C), (x - R, y)));
            trazo.AddBezier(&cuarto((x - R, y + C), (x - C, y + R), (x, y + R)));
            trazo.AddLine(v(318.0, 62.0));
            let (x, y) = (318.0, 86.0); // centro de la de abajo, hacia la derecha
            trazo.AddBezier(&cuarto((x + C, y - R), (x + R, y - C), (x + R, y)));
            trazo.AddBezier(&cuarto((x + R, y + C), (x + C, y + R), (x, y + R)));
            trazo.AddLine(v(262.0, 110.0));
            trazo.EndFigure(D2D1_FIGURE_END_OPEN);
            trazo.Close()?;
            Ok(g)
        }
    }
}

fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}
