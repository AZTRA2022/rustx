//! Les raccourcis globaux, sous Linux.
//!
//! Sous X11 : `XGrabKey` sur la fenêtre racine, ce que font les
//! raccourcis de XFCE, de Cinnamon et le plugin de Tauri
//! (`global-hotkey`). Un fil par combinaison, sur sa propre connexion
//! au serveur, qui attend les appuis sans rien sonder.
//!
//! Sous Wayland, capter le clavier d'un autre client est précisément ce
//! que le protocole interdit : le chemin est le portail
//! `org.freedesktop.portal.GlobalShortcuts` (`shortcut_portal.rs`) — et
//! non XWayland, qui ne verrait les touches que lorsqu'une fenêtre X a le
//! focus, c'est-à-dire un raccourci qui marche parfois.
//!
//! Les codes de touche que `shortcut::parse` rend sont ceux de Windows ;
//! [`keysym`] les traduit.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;

use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, GrabMode, ModMask,
    WindowClass,
};
use x11rb::rust_connection::RustConnection;

use crate::error::OsError;
use crate::shortcut::{ALT, CONTROL, SHIFT, WIN};

pub const AVAILABLE: bool = true;

/// Une combinaison tenue : par le serveur X, ou par le portail sous Wayland.
pub struct Shortcut(Inner);

enum Inner {
    X11(X11),
    Portal(crate::platform::shortcut_portal::Portal),
}

/// Une session Wayland : le portail. Sinon, X11.
fn wayland() -> bool {
    std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland")
        || (std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_some())
}

impl Shortcut {
    pub fn listen(modifiers: u32, key: u32, keys: &str) -> Result<Self, OsError> {
        if wayland() {
            return Ok(Self(Inner::Portal(
                crate::platform::shortcut_portal::Portal::listen(modifiers, key, keys)?,
            )));
        }
        if std::env::var_os("DISPLAY").is_none() {
            return Err(OsError::Unsupported(
                "les raccourcis globaux sans serveur graphique",
            ));
        }
        Ok(Self(Inner::X11(X11::listen(modifiers, key, keys)?)))
    }

    pub fn pressed(&self) -> u64 {
        match &self.0 {
            Inner::X11(x) => x.pressed(),
            Inner::Portal(p) => p.pressed(),
        }
    }
}

struct X11 {
    count: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    link: Arc<RustConnection>,
    /// Fenêtre de la connexion du fil, à qui le `Drop` écrit pour le réveiller.
    wake: u32,
    thread: Option<JoinHandle<()>>,
}

/// Le keysym X11 d'un code de touche de Windows.
pub(crate) fn keysym(vk: u32) -> Option<u32> {
    Some(match vk {
        // Les lettres : le keysym est la minuscule ; les chiffres, eux-mêmes.
        0x41..=0x5A => vk + 0x20,
        0x30..=0x39 => vk,
        // F1…F24.
        0x70..=0x87 => 0xFFBE + (vk - 0x70),
        0x20 => 0x20,
        0x09 => 0xFF09,
        0x0D => 0xFF0D,
        0x1B => 0xFF1B,
        0x08 => 0xFF08,
        0x2E => 0xFFFF,
        0x2D => 0xFF63,
        0x24 => 0xFF50,
        0x23 => 0xFF57,
        0x21 => 0xFF55,
        0x22 => 0xFF56,
        0x25 => 0xFF51,
        0x26 => 0xFF52,
        0x27 => 0xFF53,
        0x28 => 0xFF54,
        _ => return None,
    })
}

/// Les modificateurs X11 des nôtres.
pub(crate) fn mask(modifiers: u32) -> u16 {
    let mut m = 0u16;
    if modifiers & SHIFT != 0 {
        m |= u16::from(ModMask::SHIFT);
    }
    if modifiers & CONTROL != 0 {
        m |= u16::from(ModMask::CONTROL);
    }
    if modifiers & ALT != 0 {
        m |= u16::from(ModMask::M1);
    }
    if modifiers & WIN != 0 {
        m |= u16::from(ModMask::M4);
    }
    m
}

/// Verr. Num (Mod2) et Verr. Maj (Lock) ne doivent pas empêcher le
/// raccourci : chaque combinaison est prise avec et sans eux.
fn variants(m: u16) -> [u16; 4] {
    let (num, caps) = (u16::from(ModMask::M2), u16::from(ModMask::LOCK));
    [m, m | num, m | caps, m | num | caps]
}

fn x(what: impl std::fmt::Display) -> OsError {
    OsError::Platform(format!("X11 : {what}"))
}

impl X11 {
    fn listen(modifiers: u32, key: u32, keys: &str) -> Result<Self, OsError> {
        let sym = keysym(key).ok_or_else(|| x(format!("`{keys}` n'a pas de keysym")))?;
        let (link, screen) = x11rb::connect(None).map_err(x)?;
        let link = Arc::new(link);
        let root = link.setup().roots[screen].root;

        // Le keycode de ce keysym, dans la disposition en cours.
        let setup = link.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let map = link
            .get_keyboard_mapping(first, last - first + 1)
            .map_err(x)?
            .reply()
            .map_err(x)?;
        let per = usize::from(map.keysyms_per_keycode.max(1));
        let code = map
            .keysyms
            .chunks(per)
            .position(|syms| syms.contains(&sym))
            .map(|i| first + i as u8)
            .ok_or_else(|| x(format!("aucune touche du clavier ne donne `{keys}`")))?;

        let m = mask(modifiers);
        for each in variants(m) {
            let grabbed = link
                .grab_key(
                    false,
                    root,
                    each.into(),
                    code,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )
                .map_err(x)?
                .check();
            if grabbed.is_err() {
                // BadAccess : une autre application la tient.
                for done in variants(m) {
                    let _ = link.ungrab_key(code, root, done.into());
                }
                let _ = link.flush();
                return Err(OsError::Busy(keys.to_string()));
            }
        }

        // Une fenêtre jamais montrée : de quoi réveiller le fil au `Drop`.
        let wake = link.generate_id().map_err(x)?;
        link.create_window(
            0,
            wake,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new().event_mask(EventMask::NO_EVENT),
        )
        .map_err(x)?;
        link.flush().map_err(x)?;

        let count = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (link, count, stop) = (Arc::clone(&link), Arc::clone(&count), Arc::clone(&stop));
            std::thread::Builder::new()
                .name("rustx-shortcut".into())
                .spawn(move || {
                    while !stop.load(Ordering::Acquire) {
                        match link.wait_for_event() {
                            Ok(Event::KeyPress(e)) if e.detail == code => {
                                count.fetch_add(1, Ordering::AcqRel);
                                crate::woken();
                            }
                            Ok(_) => {}
                            Err(_) => break,
                        }
                    }
                    for each in variants(m) {
                        let _ = link.ungrab_key(code, root, each.into());
                    }
                    let _ = link.destroy_window(wake);
                    let _ = link.flush();
                })
                .map_err(|e| OsError::Platform(e.to_string()))?
        };
        Ok(Self {
            count,
            stop,
            link,
            wake,
            thread: Some(thread),
        })
    }

    fn pressed(&self) -> u64 {
        self.count.swap(0, Ordering::AcqRel)
    }
}

impl Drop for X11 {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // Le fil attend un évènement : lui en écrire un.
        let message = ClientMessageEvent::new(32, self.wake, x11rb::NONE, [0u32; 5]);
        let _ = self
            .link
            .send_event(false, self.wake, EventMask::NO_EVENT, message);
        let _ = self.link.flush();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_become_keysyms_and_masks() {
        assert_eq!(keysym(u32::from(b'R')), Some(u32::from(b'r')));
        assert_eq!(keysym(u32::from(b'7')), Some(u32::from(b'7')));
        assert_eq!(keysym(0x70), Some(0xFFBE)); // F1
        assert_eq!(keysym(0x87), Some(0xFFD5)); // F24
        assert_eq!(keysym(0x26), Some(0xFF52)); // Up
        assert_eq!(keysym(0x99), None);
        assert_eq!(
            mask(CONTROL | SHIFT),
            u16::from(ModMask::CONTROL) | u16::from(ModMask::SHIFT)
        );
        assert_eq!(
            mask(WIN | ALT),
            u16::from(ModMask::M4) | u16::from(ModMask::M1)
        );
    }
}
