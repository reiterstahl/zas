//! Lo que Zas recuerda entre una vez y otra, en las preferencias del usuario.

use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSUserDefaults, ns_string};

/// Cómo aparece una foto nueva.
#[derive(Clone, Copy, PartialEq)]
pub enum AlAbrir {
    Ultima,
    Completa,
    Ventana,
}

pub const MODOS: [AlAbrir; 3] = [AlAbrir::Ultima, AlAbrir::Completa, AlAbrir::Ventana];

pub fn al_abrir() -> AlAbrir {
    let n = NSUserDefaults::standardUserDefaults().integerForKey(ns_string!("AlAbrir"));
    MODOS.get(n as usize).copied().unwrap_or(AlAbrir::Ultima)
}

pub fn guardar_al_abrir(m: AlAbrir) {
    NSUserDefaults::standardUserDefaults().setInteger_forKey(m as isize, ns_string!("AlAbrir"));
}

/// ¿Toca abrir la foto en una ventana y no a pantalla completa?
pub fn abrir_en_ventana() -> bool {
    match al_abrir() {
        AlAbrir::Ultima => {
            NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("ModoVentana"))
        }
        AlAbrir::Completa => false,
        AlAbrir::Ventana => true,
    }
}

pub fn guardar_modo_ventana(si: bool) {
    NSUserDefaults::standardUserDefaults().setBool_forKey(si, ns_string!("ModoVentana"));
}

/// ¿Se repiten las animaciones? Nada si cada imagen hace lo suyo.
pub fn repetir() -> Option<bool> {
    match NSUserDefaults::standardUserDefaults().integerForKey(ns_string!("RepetirAnimacion")) {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

pub fn guardar_repetir(si: Option<bool>) {
    let n = si.map_or(0, |s| if s { 1 } else { 2 });
    NSUserDefaults::standardUserDefaults().setInteger_forKey(n, ns_string!("RepetirAnimacion"));
}

/// Dónde quedó la ventana la última vez, barra de título incluida.
pub fn lugar() -> Option<NSRect> {
    let texto = NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("Ventana"))?;
    let n: Vec<f64> = texto.to_string().split(' ').filter_map(|n| n.parse().ok()).collect();
    let [x, y, w, h] = n.try_into().ok()?;
    (w > 0.0 && h > 0.0).then(|| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)))
}

pub fn guardar_lugar(r: NSRect) {
    let texto = format!("{} {} {} {}", r.origin.x, r.origin.y, r.size.width, r.size.height);
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&NSString::from_str(&texto)), ns_string!("Ventana"));
    }
}
