//! Mira cada cuadro que compone Windows mientras se abre un visor: cuenta los del efecto de
//! apertura y avisa si la foto desaparece o el fondo salta. Copia una sola fila de la pantalla, así
//! alcanza a seguir un monitor de 240 Hz.
//!
//! `cuadros veces visor.exe [opciones] foto`. La foto tiene que ser una de las del medidor.

#[cfg(not(windows))]
fn main() {}

// Ante un error termina todo el programa: no hace falta cerrar el visor.
#[cfg(windows)]
#[allow(clippy::zombie_processes)]
fn main() -> windows::core::Result<()> {
    use std::process::Command;
    use std::time::{Duration, Instant};
    use windows::Win32::Graphics::{Direct3D::*, Direct3D11::*, Dxgi::Common::*, Dxgi::*};
    use windows::Win32::System::Performance::*;
    use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;
    use windows::core::Interface;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let veces: usize = args[0].parse().unwrap();
    unsafe {
        let fabrica: IDXGIFactory1 = CreateDXGIFactory1()?;
        let (adaptador, salida) = (0..)
            .map_while(|i| fabrica.EnumAdapters1(i).ok())
            .flat_map(|a| (0..).map_while(move |j| Some((a.clone(), a.EnumOutputs(j).ok()?))))
            .find(|(_, s)| {
                s.GetDesc()
                    .is_ok_and(|d| (d.DesktopCoordinates.left, d.DesktopCoordinates.top) == (0, 0))
            })
            .expect("sin pantalla principal");
        let (mut d3d, mut contexto) = (None, None);
        D3D11CreateDevice(
            &adaptador,
            D3D_DRIVER_TYPE_UNKNOWN,
            Default::default(),
            Default::default(),
            None,
            D3D11_SDK_VERSION,
            Some(&mut d3d),
            None,
            Some(&mut contexto),
        )?;
        let (d3d, contexto) = (d3d.unwrap(), contexto.unwrap());
        let copia_de = salida.cast::<IDXGIOutput1>()?.DuplicateOutput(&d3d)?;
        let modo = copia_de.GetDesc().ModeDesc;
        let (ancho, alto) = (modo.Width, modo.Height);
        let hz = modo.RefreshRate.Numerator as f64 / modo.RefreshRate.Denominator.max(1) as f64;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: ancho,
            Height: 1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut fila = None;
        d3d.CreateTexture2D(&desc, None, Some(&mut fila))?;
        let fila = fila.unwrap();
        let mut por_segundo = 0;
        _ = QueryPerformanceFrequency(&mut por_segundo);

        for vez in 1..=veces {
            _ = SetCursorPos(ancho as i32 / 3, alto as i32 / 3);
            std::thread::sleep(Duration::from_millis(400));
            while copia_de.AcquireNextFrame(0, &mut Default::default(), &mut None).is_ok() {
                copia_de.ReleaseFrame()?;
            }
            let mut inicio = 0;
            _ = QueryPerformanceCounter(&mut inicio);
            let mut visor = Command::new(&args[1]).args(&args[2..]).spawn().unwrap();
            let limite = Instant::now() + Duration::from_millis(1500);
            // Instante, cuadros compuestos desde el anterior, y píxeles: barra, foto junto a ella y centro.
            let mut vistos: Vec<(f64, u32, [[u8; 3]; 3])> = Vec::new();
            while Instant::now() < limite {
                let (mut info, mut recurso) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
                if copia_de.AcquireNextFrame(5, &mut info, &mut recurso).is_err() {
                    continue;
                }
                if info.LastPresentTime != 0 {
                    let pantalla: ID3D11Texture2D = recurso.unwrap().cast()?;
                    let (y, abajo) = (alto / 2, alto / 2 + 1);
                    let caja = D3D11_BOX {
                        left: 0,
                        top: y,
                        front: 0,
                        right: ancho,
                        bottom: abajo,
                        back: 1,
                    };
                    contexto.CopySubresourceRegion(&fila, 0, 0, 0, 0, &pantalla, 0, Some(&caja));
                    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                    contexto.Map(&fila, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
                    let datos =
                        std::slice::from_raw_parts(m.pData as *const u8, ancho as usize * 4);
                    let en = |x: u32| {
                        let p = &datos[x as usize * 4..][..3];
                        [p[2], p[1], p[0]]
                    };
                    let punto = [en(8), en((ancho - alto * 3 / 2) / 2 + 40), en(ancho / 2)];
                    contexto.Unmap(&fila, 0);
                    let ms = (info.LastPresentTime - inicio) as f64 * 1e3 / por_segundo as f64;
                    vistos.push((ms, info.AccumulatedFrames, punto));
                }
                copia_de.ReleaseFrame()?;
            }
            _ = visor.kill();
            _ = visor.wait();

            let magenta = |c: [u8; 3]| c[0] > 190 && c[1] < 90 && c[2] > 190;
            let ultimo = vistos.last().expect("nada cambió en la pantalla").2;
            // La foto llegó cuando la fila ya se ve como al final.
            let llegada = vistos.iter().position(|v| v.2 == ultimo).unwrap();
            let primero = vistos.iter().position(|v| v.2 != vistos[0].2 && v.0 > 0.0).unwrap_or(0);
            let (t0, t1) = (vistos[primero].0, vistos[llegada].0);
            let cuadros: u32 = vistos[primero + 1..=llegada.max(primero)].iter().map(|v| v.1).sum();
            let hueco = vistos[primero..=llegada.max(primero)]
                .windows(2)
                .map(|p| p[1].0 - p[0].0)
                .fold(0.0, f64::max);
            let saltos: Vec<_> = vistos[llegada..].iter().filter(|v| v.2 != ultimo).collect();
            let foto = vistos.iter().position(|v| magenta(v.2[2]));
            let perdida =
                foto.map_or(0, |f| vistos[f..].iter().filter(|v| !magenta(v.2[2])).count());
            println!(
                "{vez}: desde {t0:.0} hasta {t1:.0} ms, {cuadros} cuadros ({:.0} por segundo de {hz:.0}), hueco mayor {hueco:.1} ms; foto perdida en {perdida} cuadros; saltos tras llegar: {}{}",
                cuadros as f64 * 1e3 / (t1 - t0).max(1.0),
                saltos.len(),
                saltos
                    .iter()
                    .take(4)
                    .map(|v| format!(" [{:.0} {:?}]", v.0, v.2))
                    .collect::<String>()
            );
        }
        Ok(())
    }
}
