//! Salida por el compositor de Windows (DirectComposition).
//!
//! La ventana no pinta fondo propio: lo pone un «telón» liso con la opacidad que se pida, y encima
//! va lo que dibuja la GPU. El efecto de apertura usa el mismo telón y lo anima el compositor por
//! su cuenta, al ritmo del monitor; al terminar, el cambio a la foto definitiva es un solo paso.

use crate::apertura::Vuelo;
use crate::{dinamico, ventana};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Direct3D11::{D3D11_BOX, ID3D11Device, ID3D11Texture2D};
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::{Common::*, IDXGIDevice1, IDXGISwapChain1};
use windows::core::{Interface, Result};
use zas_nucleo::Mapa;

/// Lado del cuadrito que se estira para hacer de telón.
const LADO: usize = 8;

pub struct Compuesta {
    dc: IDCompositionDevice,
    _destino: IDCompositionTarget,
    d3d: ID3D11Device,
    raiz: IDCompositionVisual,
    telon: IDCompositionVisual,
    estirado: IDCompositionScaleTransform,
    opacidad: IDCompositionEffectGroup,
    dibujo: IDCompositionVisual,
    /// Lo que se ve mientras dura el efecto, en lugar de `dibujo`.
    en_vuelo: Option<IDCompositionVisual>,
    dibujo_puesto: bool,
    /// El dibujo al que hay que darle paso, ver `relevar`.
    saliente: Option<IDCompositionVisual>,
    fondo: Option<([u8; 3], f32)>,
}

impl Compuesta {
    pub fn nueva(
        hwnd: HWND,
        gpu: &IDXGIDevice1,
        cadena: &IDXGISwapChain1,
        tamano: (usize, usize),
    ) -> Result<Self> {
        let dc = dinamico::compositor(&gpu.cast()?)?;
        unsafe {
            let destino = dc.CreateTargetForHwnd(hwnd, true)?;
            let (raiz, telon, dibujo) =
                (dc.CreateVisual()?, dc.CreateVisual()?, dc.CreateVisual()?);
            let (estirado, opacidad) = (dc.CreateScaleTransform()?, dc.CreateEffectGroup()?);
            telon.SetBitmapInterpolationMode(
                DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            )?;
            telon.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)?;
            telon.SetTransform(&estirado)?;
            telon.SetEffect(&opacidad)?;
            dibujo.SetContent(cadena)?;
            raiz.AddVisual(&telon, true, None)?;
            destino.SetRoot(&raiz)?;
            let c = Self {
                _destino: destino,
                d3d: gpu.cast()?,
                raiz,
                telon,
                estirado,
                opacidad,
                dibujo,
                en_vuelo: None,
                dibujo_puesto: false,
                saliente: None,
                fondo: None,
                dc,
            };
            c.acomodar(tamano)?;
            Ok(c)
        }
    }

    /// Estira el telón a toda la ventana. Se ve al confirmar.
    pub fn acomodar(&self, (ancho, alto): (usize, usize)) -> Result<()> {
        unsafe {
            self.estirado.SetScaleX2(ancho as f32 / LADO as f32)?;
            self.estirado.SetScaleY2(alto as f32 / LADO as f32)
        }
    }

    /// Cambia de dónde sale el dibujo. El anterior queda a la vista hasta que haya algo nuevo.
    pub fn relevar(&mut self, cadena: &IDXGISwapChain1) -> Result<()> {
        unsafe {
            let nuevo = self.dc.CreateVisual()?;
            nuevo.SetContent(cadena)?;
            let anterior = std::mem::replace(&mut self.dibujo, nuevo);
            // Con dos relevos seguidos, el del medio nunca llegó a verse.
            if std::mem::take(&mut self.dibujo_puesto) {
                self.saliente = Some(anterior);
            }
        }
        Ok(())
    }

    /// Pone el dibujo por debajo de lo que tapa, que se ve igual, y espera a que esté en pantalla
    /// para que eso se pueda quitar. En un solo paso podría faltar un cuadro.
    fn poner_debajo(&mut self) -> Result<()> {
        unsafe {
            if !self.dibujo_puesto {
                self.raiz.AddVisual(&self.dibujo, true, &self.telon)?;
                self.dibujo_puesto = true;
            }
            self.dc.Commit()?;
            self.dc.WaitForCommitCompletion()?;
        }
        for _ in 0..2 {
            ventana::esperar_composicion();
        }
        Ok(())
    }

    /// Lleva a la pantalla lo último que se dibujó, con este fondo. En pleno vuelo no toca nada.
    pub fn confirmar(&mut self, fondo: ([u8; 3], f32)) -> Result<()> {
        if self.en_vuelo.is_some() {
            return Ok(());
        }
        unsafe {
            if self.fondo != Some(fondo) {
                self.pintar_telon(fondo.0)?;
                self.opacidad.SetOpacity2(fondo.1)?;
                self.fondo = Some(fondo);
            }
            if self.saliente.is_some() {
                self.poner_debajo()?;
            }
            if let Some(anterior) = self.saliente.take() {
                self.raiz.RemoveVisual(&anterior)?;
            }
            if !self.dibujo_puesto {
                self.raiz.AddVisual(&self.dibujo, true, &self.telon)?;
                self.dibujo_puesto = true;
            }
            self.dc.Commit()
        }
    }

    fn pintar_telon(&self, [r, g, b]: [u8; 3]) -> Result<()> {
        if self.fondo.is_some_and(|f| f.0 == [r, g, b]) {
            return Ok(());
        }
        let liso = [b, g, r, 255].repeat(LADO * LADO);
        unsafe { self.telon.SetContent(&self.superficie(LADO, LADO, &liso)?) }
    }

    /// Prepara el efecto de apertura. Las posiciones son relativas a la ventana.
    pub fn despegar(&mut self, v: &Vuelo, mapa: &Mapa, fondo: ([u8; 3], f32)) -> Result<()> {
        let (de, a) = v.extremos(mapa);
        unsafe {
            // El lugar lo lleva un visual y la escala otro, adentro: así no se combinan.
            let foto = self.dc.CreateVisual()?;
            foto.SetContent(&self.superficie(mapa.ancho, mapa.alto, &mapa.bgrx)?)?;
            foto.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            let escala = self.dc.CreateScaleTransform()?;
            let crece = self.curva(de.escala, a.escala, v.dura)?;
            escala.SetScaleX(&crece)?;
            escala.SetScaleY(&crece)?;
            foto.SetTransform(&escala)?;
            let lugar = self.dc.CreateVisual()?;
            lugar.SetOffsetX(&self.curva(de.x, a.x, v.dura)?)?;
            lugar.SetOffsetY(&self.curva(de.y, a.y, v.dura)?)?;
            lugar.AddVisual(&foto, true, None)?;

            self.pintar_telon(fondo.0)?;
            self.opacidad.SetOpacity(&self.curva(0.0, fondo.1 as f64, v.dura)?)?;
            self.raiz.AddVisual(&lugar, true, &self.telon)?;
            self.en_vuelo = Some(lugar);
        }
        Ok(())
    }

    pub fn iniciar_vuelo(&self) -> Result<()> {
        unsafe { self.dc.Commit() }
    }

    pub fn esperar_vuelo(&self) -> Result<()> {
        unsafe { self.dc.WaitForCommitCompletion() }
    }

    /// Espera solo lo que queda de la animación y deja puesto el dibujo.
    pub fn terminar_vuelo(&mut self, falta: Duration, fondo: ([u8; 3], f32)) -> Result<()> {
        let Some(lugar) = self.en_vuelo.clone() else { return Ok(()) };
        unsafe {
            let comienzo = Instant::now();
            while comienzo.elapsed() < falta {
                ventana::esperar_composicion();
            }
            // La opacidad quedó a cargo de la animación: hay que fijarla.
            self.opacidad.SetOpacity2(fondo.1)?;
            self.poner_debajo()?;
            self.raiz.RemoveVisual(&lugar)?;
        }
        self.en_vuelo = None;
        self.fondo = Some(fondo);
        self.confirmar(fondo)
    }

    /// Sube píxeles a una superficie del compositor.
    fn superficie(&self, ancho: usize, alto: usize, bgrx: &[u8]) -> Result<IDCompositionSurface> {
        assert!(bgrx.len() >= ancho * alto * 4);
        let (w, h) = (ancho as u32, alto as u32);
        unsafe {
            let s =
                self.dc.CreateSurface(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_IGNORE)?;
            // Puede ser un pedazo de una textura más grande: hay que respetar su esquina.
            let mut p = POINT::default();
            let textura: ID3D11Texture2D = s.BeginDraw(None, &mut p)?;
            let (x, y) = (p.x as u32, p.y as u32);
            let caja =
                D3D11_BOX { left: x, top: y, front: 0, right: x + w, bottom: y + h, back: 1 };
            let datos = bgrx.as_ptr().cast();
            let contexto = self.d3d.GetImmediateContext()?;
            contexto.UpdateSubresource(&textura, 0, Some(&caja), datos, w * 4, 0);
            s.EndDraw()?;
            Ok(s)
        }
    }

    /// Va de un valor a otro: sale rápido y frena al llegar, igual que `apertura::frenar`.
    fn curva(&self, de: f64, a: f64, dura: Duration) -> Result<IDCompositionAnimation> {
        let (d, cambio) = (dura.as_secs_f64(), a - de);
        // de + cambio · (1 − (1 − t/d)³), desarrollado en potencias de t.
        let (t1, t2, t3) = (3.0 * cambio / d, -3.0 * cambio / (d * d), cambio / (d * d * d));
        unsafe {
            let c = self.dc.CreateAnimation()?;
            c.AddCubic(0.0, de as f32, t1 as f32, t2 as f32, t3 as f32)?;
            c.End(d, a as f32)?;
            Ok(c)
        }
    }
}
