use std::path::{Path, PathBuf};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::*;

#[derive(Clone)]
pub struct Visor {
    pub nombre: String,
    pub exe: PathBuf,
    pub args: Vec<String>,
}

/// Carpetas de instalación habituales, relativas a Archivos de programa o a AppData\Local.
const CONOCIDOS: [(&str, &[&str]); 9] = [
    ("IrfanView", &["IrfanView\\i_view64.exe", "IrfanView\\i_view32.exe"]),
    ("JPEGView", &["JPEGView\\JPEGView.exe"]),
    ("ImageGlass", &["ImageGlass\\ImageGlass.exe"]),
    ("FastStone", &["FastStone Image Viewer\\FSViewer.exe"]),
    ("XnView MP", &["XnViewMP\\xnviewmp.exe"]),
    ("Honeyview", &["Honeyview\\Honeyview.exe"]),
    ("nomacs", &["nomacs\\bin\\nomacs.exe"]),
    ("qView", &["qView\\qView.exe"]),
    ("QuickView", &["QuickView\\QuickView.exe", "Programs\\QuickView\\QuickView.exe"]),
];

pub fn encontrar(carpeta: &Path) -> Vec<Visor> {
    let mut lista = Vec::new();
    let zas = carpeta.join("zas.exe");
    if zas.exists() {
        for pintor in ["gdi", "d3d11"] {
            lista.push(Visor {
                nombre: format!("Zas ({pintor})"),
                exe: zas.clone(),
                args: vec!["--pintor".into(), pintor.into()],
            });
        }
    }
    let raices: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
        .collect();
    for (nombre, rutas) in CONOCIDOS {
        let hallado =
            raices.iter().flat_map(|r| rutas.iter().map(move |p| r.join(p))).find(|p| p.exists());
        if let Some(exe) = hallado {
            lista.push(Visor { nombre: nombre.into(), exe, args: vec![] });
        }
    }
    lista
}

/// Un visor ya abierto recibiría la foto en su ventana y falsearía la medición.
pub fn ya_abierto(exe: &Path) -> bool {
    let Some(nombre) = exe.file_name().map(|n| n.to_string_lossy().to_lowercase()) else {
        return false;
    };
    unsafe {
        let Ok(foto) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut p =
            PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut sigue = Process32FirstW(foto, &mut p).is_ok();
        let mut hallado = false;
        while sigue && !hallado {
            let fin = p.szExeFile.iter().position(|&c| c == 0).unwrap_or(p.szExeFile.len());
            hallado = String::from_utf16_lossy(&p.szExeFile[..fin]).to_lowercase() == nombre;
            sigue = Process32NextW(foto, &mut p).is_ok();
        }
        _ = CloseHandle(foto);
        hallado
    }
}
