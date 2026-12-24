//! Funciones de Windows que se cargan recién al usarlas, para no demorar la primera foto.

use crate::gdi;
use crate::idioma::textos;
use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::{D2D1_CREATION_PROPERTIES, ID2D1Device};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_FEATURE_LEVEL};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::IDCompositionDevice;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::core::{BOOL, Error, GUID, HRESULT, Interface, PCSTR, PCWSTR, PWSTR, Result, s, w};

pub type Funcion = unsafe extern "system" fn() -> isize;

pub fn funcion(dll: PCWSTR, nombre: PCSTR) -> Result<Funcion> {
    unsafe {
        // Solo desde System32: una DLL plantada junto a las fotos no se carga nunca.
        let dll = LoadLibraryExW(dll, None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        GetProcAddress(dll, nombre).ok_or_else(Error::from_thread)
    }
}

pub fn dispositivo_d3d(tipo: D3D_DRIVER_TYPE) -> Result<ID3D11Device> {
    type F = unsafe extern "system" fn(
        *mut c_void,
        D3D_DRIVER_TYPE,
        HMODULE,
        D3D11_CREATE_DEVICE_FLAG,
        *const D3D_FEATURE_LEVEL,
        u32,
        u32,
        *mut Option<ID3D11Device>,
        *mut D3D_FEATURE_LEVEL,
        *mut Option<ID3D11DeviceContext>,
    ) -> HRESULT;
    let mut d = None;
    unsafe {
        let f: F = std::mem::transmute(funcion(w!("d3d11.dll"), s!("D3D11CreateDevice"))?);
        f(
            std::ptr::null_mut(),
            tipo,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            std::ptr::null(),
            0,
            D3D11_SDK_VERSION,
            &mut d,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
        .ok()?;
    }
    d.ok_or_else(Error::empty)
}

pub fn dispositivo_d2d(dxgi: &IDXGIDevice) -> Result<ID2D1Device> {
    type F = unsafe extern "system" fn(
        *mut c_void,
        *const D2D1_CREATION_PROPERTIES,
        *mut Option<ID2D1Device>,
    ) -> HRESULT;
    let mut d = None;
    unsafe {
        let f: F = std::mem::transmute(funcion(w!("d2d1.dll"), s!("D2D1CreateDevice"))?);
        f(dxgi.as_raw(), std::ptr::null(), &mut d).ok()?;
    }
    d.ok_or_else(Error::empty)
}

pub fn compositor(dxgi: &IDXGIDevice) -> Result<IDCompositionDevice> {
    type F = unsafe extern "system" fn(
        *mut c_void,
        *const GUID,
        *mut Option<IDCompositionDevice>,
    ) -> HRESULT;
    let mut d = None;
    unsafe {
        let f: F = std::mem::transmute(funcion(w!("dcomp.dll"), s!("DCompositionCreateDevice"))?);
        f(dxgi.as_raw(), &IDCompositionDevice::IID, &mut d).ok()?;
    }
    d.ok_or_else(Error::empty)
}

pub fn fabrica_de_texto() -> Result<IDWriteFactory> {
    type F = unsafe extern "system" fn(
        DWRITE_FACTORY_TYPE,
        *const GUID,
        *mut Option<IDWriteFactory>,
    ) -> HRESULT;
    let mut d = None;
    unsafe {
        let f: F = std::mem::transmute(funcion(w!("dwrite.dll"), s!("DWriteCreateFactory"))?);
        f(DWRITE_FACTORY_TYPE_SHARED, &IDWriteFactory::IID, &mut d).ok()?;
    }
    d.ok_or_else(Error::empty)
}

pub fn aceptar_arrastre(hwnd: HWND) {
    type F = unsafe extern "system" fn(HWND, BOOL);
    if let Ok(f) = funcion(w!("shell32.dll"), s!("DragAcceptFiles")) {
        unsafe { std::mem::transmute::<Funcion, F>(f)(hwnd, true.into()) }
    }
}

/// Primera ruta de lo que se soltó sobre la ventana.
pub fn archivo_soltado(hdrop: *mut c_void) -> Option<PathBuf> {
    type Consultar = unsafe extern "system" fn(*mut c_void, u32, *mut u16, u32) -> u32;
    type Terminar = unsafe extern "system" fn(*mut c_void);
    unsafe {
        let consultar: Consultar =
            std::mem::transmute(funcion(w!("shell32.dll"), s!("DragQueryFileW")).ok()?);
        let terminar: Terminar =
            std::mem::transmute(funcion(w!("shell32.dll"), s!("DragFinish")).ok()?);
        let largo = consultar(hdrop, 0, std::ptr::null_mut(), 0);
        let mut ruta = vec![0u16; largo as usize + 1];
        let n = consultar(hdrop, 0, ruta.as_mut_ptr(), ruta.len() as u32) as usize;
        terminar(hdrop);
        (n > 0).then(|| OsString::from_wide(&ruta[..n]).into())
    }
}

/// Diálogo de Windows para elegir un color. `None` si se cancela.
pub fn elegir_color(hwnd: HWND, actual: [u8; 3]) -> Option<[u8; 3]> {
    type F = unsafe extern "system" fn(*mut CHOOSECOLORW) -> BOOL;
    let mut propios = [gdi::colorref(actual); 16];
    let mut c = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: hwnd,
        rgbResult: gdi::colorref(actual),
        lpCustColors: propios.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    unsafe {
        let f: F = std::mem::transmute(funcion(w!("comdlg32.dll"), s!("ChooseColorW")).ok()?);
        f(&mut c).as_bool().then(|| {
            let [r, g, b, _] = c.rgbResult.0.to_le_bytes();
            [r, g, b]
        })
    }
}

/// Diálogo de Windows para elegir una imagen. `None` si se cancela.
pub fn elegir_archivo(hwnd: HWND) -> Option<PathBuf> {
    type F = unsafe extern "system" fn(*mut OPENFILENAMEW) -> BOOL;
    let patrones: Vec<String> = zas_nucleo::EXTENSIONES.iter().map(|e| format!("*.{e}")).collect();
    let t = textos();
    let filtro: Vec<u16> =
        format!("{}\0{}\0{}\0*.*\0\0", t.filtro_imagenes, patrones.join(";"), t.filtro_todos)
            .encode_utf16()
            .collect();
    let mut ruta = vec![0u16; 32 * 1024];
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filtro.as_ptr()),
        lpstrFile: PWSTR(ruta.as_mut_ptr()),
        nMaxFile: ruta.len() as u32,
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    unsafe {
        let f: F = std::mem::transmute(funcion(w!("comdlg32.dll"), s!("GetOpenFileNameW")).ok()?);
        if !f(&mut o).as_bool() {
            return None;
        }
    }
    let n = ruta.iter().position(|&c| c == 0)?;
    Some(OsString::from_wide(&ruta[..n]).into())
}
