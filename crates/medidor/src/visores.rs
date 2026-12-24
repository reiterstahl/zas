use std::path::{Path, PathBuf};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, PWSTR, w};

#[derive(Clone)]
pub struct Visor {
    pub nombre: String,
    pub exe: PathBuf,
    pub args: Vec<String>,
    /// Las aplicaciones de la tienda no se abren por su programa, sino por su clase registrada,
    /// igual que con un doble clic en el Explorador.
    pub clase: Option<HSTRING>,
}

/// La clase con la que la app Fotos abre los JPEG, si está instalada.
fn clase_de_fotos() -> Option<HSTRING> {
    unsafe {
        let mut clave = HKEY::default();
        let lista = w!(".jpg\\OpenWithProgids");
        RegOpenKeyExW(HKEY_CLASSES_ROOT, lista, None, KEY_READ, &mut clave).ok().ok()?;
        let clase = (0..)
            .map_while(|i| {
                let (mut nombre, mut largo) = ([0u16; 256], 256);
                let r = RegEnumValueW(
                    clave,
                    i,
                    Some(PWSTR(nombre.as_mut_ptr())),
                    &mut largo,
                    None,
                    None,
                    None,
                    None,
                );
                r.is_ok().then(|| HSTRING::from_wide(&nombre[..largo as usize]))
            })
            .find(|clase| {
                let (mut dato, mut bytes) = ([0u16; 256], 512u32);
                RegGetValueW(
                    HKEY_CLASSES_ROOT,
                    &HSTRING::from(format!("{}\\Application", clase.to_string_lossy())),
                    w!("AppUserModelID"),
                    RRF_RT_REG_SZ,
                    None,
                    Some(dato.as_mut_ptr().cast()),
                    Some(&mut bytes),
                )
                .is_ok()
                    && String::from_utf16_lossy(&dato).starts_with("Microsoft.Windows.Photos_")
            });
        _ = RegCloseKey(clave);
        clase
    }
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
        for (nombre, pintor) in
            [("Zas", "gdi"), ("Zas (traslúcido)", "traslucido"), ("Zas (con efecto)", "efecto")]
        {
            lista.push(Visor {
                nombre: nombre.into(),
                exe: zas.clone(),
                args: vec!["--pintor".into(), pintor.into()],
                clase: None,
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
            lista.push(Visor { nombre: nombre.into(), exe, args: vec![], clase: None });
        }
    }
    if let Some(clase) = clase_de_fotos() {
        lista.push(Visor {
            nombre: "Fotos de Windows".into(),
            exe: "Photos.exe".into(),
            args: vec![],
            clase: Some(clase),
        });
    }
    lista
}

/// Un visor ya abierto recibiría la foto en su ventana y falsearía la medición.
pub fn ya_abierto(exe: &Path) -> bool {
    !procesos(exe).is_empty()
}

pub fn procesos(exe: &Path) -> Vec<u32> {
    let Some(nombre) = exe.file_name().map(|n| n.to_string_lossy().to_lowercase()) else {
        return vec![];
    };
    unsafe {
        let Ok(foto) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return vec![] };
        let mut p =
            PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut sigue = Process32FirstW(foto, &mut p).is_ok();
        let mut hallados = vec![];
        while sigue {
            let fin = p.szExeFile.iter().position(|&c| c == 0).unwrap_or(p.szExeFile.len());
            if String::from_utf16_lossy(&p.szExeFile[..fin]).to_lowercase() == nombre {
                hallados.push(p.th32ProcessID);
            }
            sigue = Process32NextW(foto, &mut p).is_ok();
        }
        _ = CloseHandle(foto);
        hallados
    }
}
