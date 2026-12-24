//! Primer cuadro con Direct3D 11, sin shaders: la imagen ya viene a su tamaño final.

use std::ffi::c_void;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::{Direct3D::*, Direct3D11::*, Dxgi::Common::*, Dxgi::*};
use windows::Win32::System::LibraryLoader::*;
use windows::core::{Error, HRESULT, Interface, Result, s, w};
use zas_nucleo::Mapa;

pub struct Dispositivo {
    dispositivo: ID3D11Device,
    contexto: ID3D11DeviceContext,
}

// Se crea en un hilo y se entrega al de la ventana; nunca se usa desde dos a la vez.
unsafe impl Send for Dispositivo {}

/// Firma de `D3D11CreateDevice` con punteros crudos, para llamarla sin enlazar la DLL.
type CrearDispositivo = unsafe extern "system" fn(
    adaptador: *mut c_void,
    tipo: D3D_DRIVER_TYPE,
    software: HMODULE,
    opciones: D3D11_CREATE_DEVICE_FLAG,
    niveles: *const D3D_FEATURE_LEVEL,
    cantidad: u32,
    sdk: u32,
    dispositivo: *mut Option<ID3D11Device>,
    nivel: *mut D3D_FEATURE_LEVEL,
    contexto: *mut Option<ID3D11DeviceContext>,
) -> HRESULT;

pub fn crear() -> Result<Dispositivo> {
    let mut dispositivo: Option<ID3D11Device> = None;
    let mut contexto: Option<ID3D11DeviceContext> = None;
    unsafe {
        // Se carga a mano para que el modo GDI no pague por una DLL que no usa.
        let dll = LoadLibraryExW(w!("d3d11.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let funcion =
            GetProcAddress(dll, s!("D3D11CreateDevice")).ok_or_else(Error::from_thread)?;
        let crear: CrearDispositivo = std::mem::transmute(funcion);
        crear(
            std::ptr::null_mut(),
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            std::ptr::null(),
            0,
            D3D11_SDK_VERSION,
            &mut dispositivo,
            std::ptr::null_mut(),
            &mut contexto,
        )
        .ok()?;
    }
    Ok(Dispositivo { dispositivo: dispositivo.unwrap(), contexto: contexto.unwrap() })
}

impl Dispositivo {
    pub fn cadena(&self, hwnd: HWND, ancho: u32, alto: u32) -> Result<IDXGISwapChain1> {
        let fabrica: IDXGIFactory2 =
            unsafe { self.dispositivo.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()? };
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: ancho,
            Height: alto,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            ..Default::default()
        };
        unsafe { fabrica.CreateSwapChainForHwnd(&self.dispositivo, hwnd, &desc, None, None) }
    }

    pub fn pintar(&self, cadena: &IDXGISwapChain1, mapa: &Mapa, x: u32, y: u32) -> Result<()> {
        unsafe {
            let fondo: ID3D11Texture2D = cadena.GetBuffer(0)?;
            let mut vista = None;
            self.dispositivo.CreateRenderTargetView(&fondo, None, Some(&mut vista))?;
            self.contexto.ClearRenderTargetView(&vista.unwrap(), &[0.07, 0.07, 0.07, 1.0]);
            let caja = D3D11_BOX {
                left: x,
                top: y,
                front: 0,
                right: x + mapa.ancho as u32,
                bottom: y + mapa.alto as u32,
                back: 1,
            };
            self.contexto.UpdateSubresource(
                &fondo,
                0,
                Some(&caja),
                mapa.bgrx.as_ptr().cast(),
                mapa.ancho as u32 * 4,
                0,
            );
            cadena.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
}
