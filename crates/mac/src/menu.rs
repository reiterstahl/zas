//! El menú del clic derecho y la barra de menú.

use crate::idioma::textos;
use crate::lienzo::Lienzo;
use crate::preferencias::{MODOS, al_abrir};
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::*;
use objc2_foundation::*;

/// Sin destinatario fijo: macOS se lo ofrece primero a `Lienzo`, que es quien tiene el teclado.
fn renglon(
    m: &NSMenu,
    texto: &str,
    accion: Sel,
    tecla: &str,
    con: NSEventModifierFlags,
) -> Retained<NSMenuItem> {
    let (texto, tecla) = (NSString::from_str(texto), NSString::from_str(tecla));
    let r = unsafe { m.addItemWithTitle_action_keyEquivalent(&texto, Some(accion), &tecla) };
    r.setKeyEquivalentModifierMask(con);
    r
}

fn nuevo(hilo: MainThreadMarker, titulo: &str) -> Retained<NSMenu> {
    NSMenu::initWithTitle(NSMenu::alloc(hilo), &NSString::from_str(titulo))
}

fn colgar(m: &NSMenu, hijo: &NSMenu) {
    let r = NSMenuItem::new(m.mtm());
    r.setTitle(&hijo.title());
    m.addItem(&r);
    m.setSubmenu_forItem(Some(hijo), &r);
}

pub fn mostrar(lienzo: &Lienzo, e: &NSEvent, hay_foto: bool, completa: bool) {
    let hilo = lienzo.mtm();
    let (t, sola, cmd) = (textos(), NSEventModifierFlags::empty(), NSEventModifierFlags::Command);
    let m = nuevo(hilo, "Zas");
    let modo = if completa { t.ver_en_ventana } else { t.ver_completa };
    renglon(&m, modo, sel!(zasAlternar:), "f", sola);
    renglon(&m, t.abrir_otra, sel!(zasAbrir:), "o", cmd);
    if hay_foto {
        renglon(&m, t.girar, sel!(zasGirar:), "r", sola);
    }
    m.addItem(&NSMenuItem::separatorItem(hilo));
    let modos = nuevo(hilo, t.al_abrir);
    for (i, (texto, modo)) in t.modos.into_iter().zip(MODOS).enumerate() {
        let r = renglon(&modos, texto, sel!(zasModo:), "", sola);
        r.setTag(i as isize);
        r.setState(if al_abrir() == modo { NSControlStateValueOn } else { NSControlStateValueOff });
    }
    colgar(&m, &modos);
    m.addItem(&NSMenuItem::separatorItem(hilo));
    renglon(&m, t.cerrar, sel!(zasCerrar:), "\u{1b}", sola);
    NSMenu::popUpContextMenu_withEvent_forView(&m, e, lienzo);
}

/// La barra de arriba. Sin ella no funcionan ⌘Q, ⌘W ni ⌘O.
pub fn poner_barra(app: &NSApplication) {
    let hilo = app.mtm();
    let (t, cmd) = (textos(), NSEventModifierFlags::Command);
    let barra = nuevo(hilo, "");
    let zas = nuevo(hilo, "Zas");
    renglon(&zas, t.salir, sel!(terminate:), "q", cmd);
    colgar(&barra, &zas);
    let archivo = nuevo(hilo, t.archivo);
    renglon(&archivo, t.abrir_otra, sel!(zasAbrir:), "o", cmd);
    renglon(&archivo, t.cerrar, sel!(zasCerrar:), "w", cmd);
    colgar(&barra, &archivo);
    app.setMainMenu(Some(&barra));
}
