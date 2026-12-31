//! La capture d'écran, sous Linux : la racine X11, lue par MIT-SHM sur
//! une connexion gardée, ou par `GetImage` quand MIT-SHM manque.
//!
//! # Une connexion gardée, un segment partagé
//!
//! Un programme qui capture chaque seconde payait à chaque fois une
//! connexion au serveur et un `GetImage`, dont les 8 Mo d'un écran
//! 1920×1080 passent par le socket. Avec MIT-SHM, le serveur écrit
//! l'image dans un segment de mémoire partagée que ce processus lit sur
//! place : la connexion et le segment sont gardés d'un appel à l'autre.
//! Un serveur distant, un serveur sans l'extension, ou un segment
//! refusé : la capture repasse par `GetImage`, sur la même connexion,
//! et ne retente plus MIT-SHM. Une connexion perdue (serveur relancé)
//! est rouverte une fois, au prochain appel qui échoue.
//!
//! `RUSTX_NO_SHM=1` rend la capture d'avant, une connexion et un
//! `GetImage` à chaque appel : pour la mesurer à côté de l'autre, ou
//! pour un serveur où MIT-SHM se comporterait mal.
//!
//! # Wayland
//!
//! Refusé, et pas par manque de travail : Wayland ne laisse aucun
//! client lire l'écran d'un autre, par conception. La seule voie est le
//! portail `org.freedesktop.portal.Screenshot`, qui montre à
//! l'utilisateur un dialogue de consentement et rend un fichier — une
//! autre fonction, avec un autre contrat (asynchrone, refusable), et
//! non celle-ci. Sous XWayland, `$DISPLAY` existe mais ne voit que les
//! fenêtres X11, pas le bureau : une capture y serait silencieusement
//! fausse, donc elle est refusée aussi quand `$WAYLAND_DISPLAY` est là.

use crate::clipboard::Image;
use crate::error::OsError;
use crate::screen::Area;
use crate::window::Pane;

/// Les octets d'un `GetImage` en 24 ou 32 bits par pixel, vers le BGRA
/// que [`Image`] porte.
///
/// X11 rend ses lignes sans remplissage pour un format `ZPixmap` en 32
/// bits, et chaque pixel y est déjà B, G, R, puis un octet inutilisé —
/// il ne reste qu'à mettre l'alpha à 255, parce que X11 n'en a pas et
/// qu'un alpha à zéro donne une image entièrement transparente.
pub(crate) fn to_bgra(
    bytes: &[u8],
    width: u32,
    height: u32,
    depth: u8,
) -> Result<Vec<u8>, OsError> {
    let per_pixel = match depth {
        24 | 32 => 4,
        16 => 2,
        other => {
            return Err(OsError::Unsupported(match other {
                8 => "capturing a screen with an 8-bit palette",
                _ => "capturing a screen at this colour depth",
            }));
        }
    };
    let pixels = (width as usize) * (height as usize);
    if bytes.len() < pixels * per_pixel {
        return Err(OsError::Platform(format!(
            "the X server returned {} bytes for a {width}×{height} image at {depth} bits, \
             and {} were needed",
            bytes.len(),
            pixels * per_pixel
        )));
    }
    let mut bgra = Vec::with_capacity(pixels * 4);
    for index in 0..pixels {
        if per_pixel == 4 {
            let at = index * 4;
            bgra.extend_from_slice(&[bytes[at], bytes[at + 1], bytes[at + 2], 255]);
        } else {
            // 16 bits : cinq bits de rouge, six de vert, cinq de bleu,
            // remis à l'échelle de huit bits.
            let at = index * 2;
            let packed = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
            let red = ((packed >> 11) & 0x1F) as u8;
            let green = ((packed >> 5) & 0x3F) as u8;
            let blue = (packed & 0x1F) as u8;
            bgra.extend_from_slice(&[
                blue << 3 | blue >> 2,
                green << 2 | green >> 4,
                red << 3 | red >> 2,
                255,
            ]);
        }
    }
    Ok(bgra)
}

/// S'il y a un serveur X dont la capture veut dire quelque chose.
fn x11_only() -> Result<(), OsError> {
    let set = |name: &str| std::env::var(name).is_ok_and(|value| !value.is_empty());
    if set("WAYLAND_DISPLAY") {
        return Err(OsError::Unsupported(
            "capturing the screen on Wayland (no client may read another's pixels; the \
             org.freedesktop.portal.Screenshot portal, with its own consent dialog, is the \
             only way and is a different function)",
        ));
    }
    if !set("DISPLAY") {
        return Err(OsError::Platform(
            "there is no display to capture: $DISPLAY is not set".to_string(),
        ));
    }
    Ok(())
}

/// Essayer la mémoire partagée tant qu'elle marche, puis `GetImage` pour
/// de bon : `shared` passe à `false` au premier refus.
pub(crate) fn either<T>(
    shared: &mut bool,
    shm: impl FnOnce() -> Result<T, OsError>,
    plain: impl FnOnce() -> Result<T, OsError>,
) -> Result<T, OsError> {
    if *shared {
        match shm() {
            Ok(value) => return Ok(value),
            Err(_) => *shared = false,
        }
    }
    plain()
}

/// Le rectangle demandé, ou toute la racine.
fn rectangle(area: Option<Area>, width: u16, height: u16) -> (i16, i16, u16, u16) {
    // Un rectangle donné est en coordonnées d'écran, et la racine a son
    // origine à (0, 0) : l'un est l'autre.
    match area {
        Some(area) => (
            area.x as i16,
            area.y as i16,
            u16::try_from(area.width).unwrap_or(0),
            u16::try_from(area.height).unwrap_or(0),
        ),
        None => (0, 0, width, height),
    }
}

#[cfg(target_os = "linux")]
mod kept {
    use std::sync::Mutex;

    use x11rb::connection::{Connection, RequestConnection};
    use x11rb::protocol::shm::ConnectionExt as _;
    use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};
    use x11rb::rust_connection::RustConnection;

    use super::{either, rectangle, to_bgra};
    use crate::clipboard::Image;
    use crate::error::OsError;
    use crate::screen::Area;

    fn said(what: &str) -> impl Fn(&dyn std::fmt::Display) -> OsError + '_ {
        move |error| OsError::Platform(format!("{what}: {error}"))
    }

    /// Un segment System V, attaché ici en lecture et chez le serveur en
    /// écriture. Marqué pour destruction dès que le serveur l'a attaché :
    /// le noyau le rend quand les deux l'ont lâché, même après un crash.
    struct Segment {
        xid: u32,
        addr: *mut libc::c_void,
        size: usize,
    }

    // SAFETY: le pointeur ne sort jamais du verrou de `KEPT`.
    unsafe impl Send for Segment {}

    impl Segment {
        fn new(link: &RustConnection, size: usize) -> Result<Segment, OsError> {
            // SAFETY: appels System V sans pointeur de Rust ; chaque
            // échec est vérifié avant d'utiliser ce qu'il rend.
            let id = unsafe { libc::shmget(libc::IPC_PRIVATE, size, libc::IPC_CREAT | 0o600) };
            if id < 0 {
                return Err(OsError::Platform(format!(
                    "no shared memory segment of {size} bytes: {}",
                    std::io::Error::last_os_error()
                )));
            }
            // SAFETY: `id` is the segment just created; read-only attach, detached on every path that does not keep it.
            let addr = unsafe { libc::shmat(id, std::ptr::null(), libc::SHM_RDONLY) };
            if addr as isize == -1 {
                // SAFETY: `id` is the segment just created; marking it for removal takes no pointer.
                unsafe { libc::shmctl(id, libc::IPC_RMID, std::ptr::null_mut()) };
                return Err(OsError::Platform(format!(
                    "the shared memory segment cannot be mapped: {}",
                    std::io::Error::last_os_error()
                )));
            }
            let attached = link
                .generate_id()
                .map_err(|e| said("no id for the segment")(&e))
                .and_then(|xid| {
                    link.shm_attach(xid, id as u32, false)
                        .map_err(|e| said("MIT-SHM refused the segment")(&e))?
                        .check()
                        .map_err(|e| said("MIT-SHM refused the segment")(&e))?;
                    Ok(xid)
                });
            // Attaché ou non, plus personne ne doit pouvoir le trouver.
            // SAFETY: `id` is the segment created above; marking it for removal takes no pointer.
            unsafe { libc::shmctl(id, libc::IPC_RMID, std::ptr::null_mut()) };
            match attached {
                Ok(xid) => Ok(Segment { xid, addr, size }),
                Err(error) => {
                    // SAFETY: `addr` was attached above and is not kept: detached once.
                    unsafe { libc::shmdt(addr) };
                    Err(error)
                }
            }
        }
    }

    impl Drop for Segment {
        fn drop(&mut self) {
            // SAFETY: `addr` vient de `shmat` et n'est lâché qu'ici.
            unsafe { libc::shmdt(self.addr) };
        }
    }

    struct Kept {
        link: RustConnection,
        root: u32,
        segment: Option<Segment>,
        /// MIT-SHM marche ici, jusqu'à preuve du contraire.
        shared: bool,
    }

    impl Kept {
        fn open() -> Result<Kept, OsError> {
            let (link, number) = x11rb::connect(None).map_err(|error| {
                OsError::Platform(format!("the X server could not be reached: {error}"))
            })?;
            let root = link.setup().roots[number].root;
            let shared = link
                .extension_information(x11rb::protocol::shm::X11_EXTENSION_NAME)
                .ok()
                .flatten()
                .is_some();
            Ok(Kept {
                link,
                root,
                segment: None,
                shared,
            })
        }

        fn grab(&mut self, area: Option<Area>) -> Result<Image, OsError> {
            let geometry = self
                .link
                .get_geometry(self.root)
                .map_err(|e| said("the geometry is unreadable")(&e))?
                .reply()
                .map_err(|e| said("the geometry is unreadable")(&e))?;
            let (x, y, width, height) = rectangle(area, geometry.width, geometry.height);
            let size = crate::capture::bytes_for(u32::from(width), u32::from(height))?;
            if self.shared && self.segment.as_ref().is_none_or(|s| s.size < size) {
                // Le segment d'avant est rendu avant d'en demander un plus grand.
                if let Some(old) = self.segment.take() {
                    let _ = self.link.shm_detach(old.xid);
                }
                self.segment = Segment::new(&self.link, size).ok();
                self.shared = self.segment.is_some();
            }
            let (link, root, segment) = (&self.link, self.root, self.segment.as_ref());
            let bgra = either(
                &mut self.shared,
                || {
                    let segment = segment.ok_or(OsError::Unsupported("MIT-SHM"))?;
                    let reply = link
                        .shm_get_image(
                            root,
                            x,
                            y,
                            width,
                            height,
                            !0,
                            ImageFormat::Z_PIXMAP.into(),
                            segment.xid,
                            0,
                        )
                        .map_err(|e| said("the capture was refused")(&e))?
                        .reply()
                        .map_err(|e| said("the capture was refused")(&e))?;
                    let length = (reply.size as usize).min(segment.size);
                    // SAFETY: le serveur a fini d'écrire (sa réponse est
                    // là) et le segment fait au moins `segment.size` octets.
                    let bytes =
                        unsafe { std::slice::from_raw_parts(segment.addr as *const u8, length) };
                    to_bgra(bytes, u32::from(width), u32::from(height), reply.depth)
                },
                || {
                    let image = link
                        .get_image(ImageFormat::Z_PIXMAP, root, x, y, width, height, !0)
                        .map_err(|e| said("the capture was refused")(&e))?
                        .reply()
                        .map_err(|e| said("the capture was refused")(&e))?;
                    to_bgra(
                        &image.data,
                        u32::from(width),
                        u32::from(height),
                        image.depth,
                    )
                },
            )?;
            Ok(Image {
                width: u32::from(width),
                height: u32::from(height),
                bgra,
            })
        }
    }

    impl Drop for Kept {
        fn drop(&mut self) {
            if let Some(segment) = &self.segment {
                let _ = self.link.shm_detach(segment.xid);
                let _ = self.link.flush();
            }
        }
    }

    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

    /// Une capture de la racine sur la connexion gardée ; rouverte une
    /// fois si elle ne répond plus.
    pub(super) fn grab(area: Option<Area>) -> Result<Image, OsError> {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(open) = kept.as_mut()
            && let Ok(image) = open.grab(area)
        {
            return Ok(image);
        }
        let mut fresh = Kept::open()?;
        let image = fresh.grab(area);
        *kept = Some(fresh);
        image
    }

    /// Si la dernière capture est passée par MIT-SHM.
    pub(super) fn shared() -> bool {
        KEPT.lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|k| k.shared)
    }
}

/// Si les captures passent par la mémoire partagée (MIT-SHM) plutôt que
/// par `GetImage`.
#[cfg(target_os = "linux")]
pub fn shared_memory() -> bool {
    kept::shared()
}

#[cfg(not(target_os = "linux"))]
pub fn shared_memory() -> bool {
    unreachable!("linux/capture.rs is never the platform module outside Linux")
}

fn shm_refused() -> bool {
    std::env::var_os("RUSTX_NO_SHM").is_some_and(|v| !v.is_empty() && v != "0")
}

#[cfg(target_os = "linux")]
fn grab(area: Option<Area>, from: Option<u32>) -> Result<Image, OsError> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};

    x11_only()?;
    if from.is_none() && !shm_refused() {
        return kept::grab(area);
    }
    let (link, number) = x11rb::connect(None).map_err(|error| {
        OsError::Platform(format!("the X server could not be reached: {error}"))
    })?;
    let screen = &link.setup().roots[number];
    let drawable = from.unwrap_or(screen.root);
    let geometry = link
        .get_geometry(drawable)
        .map_err(|error| OsError::Platform(format!("the geometry is unreadable: {error}")))?
        .reply()
        .map_err(|error| OsError::Platform(format!("the geometry is unreadable: {error}")))?;
    let (x, y, width, height) = rectangle(area, geometry.width, geometry.height);
    crate::capture::bytes_for(u32::from(width), u32::from(height))?;
    let image = link
        .get_image(
            ImageFormat::Z_PIXMAP,
            drawable,
            x,
            y,
            width,
            height,
            // Tous les plans : un masque de bits à un.
            !0,
        )
        .map_err(|error| OsError::Platform(format!("the capture was refused: {error}")))?
        .reply()
        .map_err(|error| OsError::Platform(format!("the capture was refused: {error}")))?;
    Ok(Image {
        width: u32::from(width),
        height: u32::from(height),
        bgra: to_bgra(
            &image.data,
            u32::from(width),
            u32::from(height),
            image.depth,
        )?,
    })
}

#[cfg(target_os = "linux")]
pub fn area(area: Option<Area>) -> Result<Image, OsError> {
    grab(area, None)
}

/// `area` as it is under this program's windows: the windows below them,
/// each read from its own pixels and laid in their order, bottom first.
///
/// A window's pixels are whole only while a compositor keeps them (it
/// redirects every window off screen): without one, the part another
/// window covers is whatever the server has, often black.
#[cfg(target_os = "linux")]
pub fn under(area: Area) -> Result<Image, OsError> {
    use x11rb::connection::Connection;
    use x11rb::protocol::composite::ConnectionExt as _;
    use x11rb::protocol::xproto::{
        AtomEnum, ConnectionExt as _, ImageFormat, MapState, WindowClass,
    };

    x11_only()?;
    let fail =
        |what: &str, error: &dyn std::fmt::Display| OsError::Platform(format!("{what}: {error}"));
    let (link, number) =
        x11rb::connect(None).map_err(|e| fail("the X server could not be reached", &e))?;
    let root = link.setup().roots[number].root;
    let (width, height) = (
        u32::try_from(area.width).unwrap_or(0),
        u32::try_from(area.height).unwrap_or(0),
    );
    crate::capture::bytes_for(width, height)?;
    let pid_atom = link
        .intern_atom(false, b"_NET_WM_PID")
        .map_err(|e| fail("an atom could not be named", &e))?
        .reply()
        .map_err(|e| fail("an atom could not be named", &e))?
        .atom;
    let ours = std::process::id();
    // This program's window, or the frame a window manager put it in.
    let is_ours = |window: u32, depth: u8| -> bool {
        let mut look = vec![(window, depth)];
        while let Some((w, d)) = look.pop() {
            let pid = link
                .get_property(false, w, pid_atom, AtomEnum::CARDINAL, 0, 1)
                .ok()
                .and_then(|c| c.reply().ok())
                .and_then(|r| r.value32().and_then(|mut v| v.next()));
            if pid == Some(ours) {
                return true;
            }
            if d < 2
                && let Some(tree) = link.query_tree(w).ok().and_then(|c| c.reply().ok())
            {
                look.extend(tree.children.into_iter().map(|c| (c, d + 1)));
            }
        }
        false
    };
    let tree = link
        .query_tree(root)
        .map_err(|e| fail("the windows could not be listed", &e))?
        .reply()
        .map_err(|e| fail("the windows could not be listed", &e))?;
    // Where no window is (off the screen): transparent.
    let mut bgra = vec![0u8; width as usize * height as usize * 4];
    // Bottom first; stop at this program's own window.
    for window in tree.children {
        let Some(seen) = link
            .get_window_attributes(window)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            continue;
        };
        if seen.map_state != MapState::VIEWABLE || seen.class != WindowClass::INPUT_OUTPUT {
            continue;
        }
        let Some(at) = link.get_geometry(window).ok().and_then(|c| c.reply().ok()) else {
            continue;
        };
        if is_ours(window, 0) {
            break;
        }
        // Where the window and the area meet, in the area's coordinates.
        let (wx, wy) = (i64::from(at.x), i64::from(at.y));
        let x0 = wx.max(i64::from(area.x));
        let y0 = wy.max(i64::from(area.y));
        let x1 = (wx + i64::from(at.width)).min(i64::from(area.x) + i64::from(area.width));
        let y1 = (wy + i64::from(at.height)).min(i64::from(area.y) + i64::from(area.height));
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let (w, h) = ((x1 - x0) as u16, (y1 - y0) as u16);
        // The compositor's copy of the window, its frame and title bar
        // included; the window itself where there is no compositor.
        let (sx, sy) = ((x0 - wx) as i16, (y0 - wy) as i16);
        let pixmap = link.generate_id().ok().filter(|&p| {
            link.composite_name_window_pixmap(window, p)
                .ok()
                .is_some_and(|c| c.check().is_ok())
        });
        let border = at.border_width as i16;
        let image = match pixmap {
            Some(p) => {
                let got = link
                    .get_image(ImageFormat::Z_PIXMAP, p, sx + border, sy + border, w, h, !0)
                    .ok()
                    .and_then(|c| c.reply().ok());
                let _ = link.free_pixmap(p);
                got
            }
            None => None,
        };
        let Some(image) = image.or_else(|| {
            link.get_image(ImageFormat::Z_PIXMAP, window, sx, sy, w, h, !0)
                .ok()
                .and_then(|c| c.reply().ok())
        }) else {
            continue;
        };
        let Ok(part) = to_bgra(&image.data, u32::from(w), u32::from(h), image.depth) else {
            continue;
        };
        let (ox, oy) = (
            (x0 - i64::from(area.x)) as usize,
            (y0 - i64::from(area.y)) as usize,
        );
        let row = usize::from(w) * 4;
        for line in 0..usize::from(h) {
            let to = ((oy + line) * width as usize + ox) * 4;
            bgra[to..to + row].copy_from_slice(&part[line * row..(line + 1) * row]);
        }
    }
    Ok(Image {
        width,
        height,
        bgra,
    })
}

#[cfg(target_os = "linux")]
pub fn window(pane: Pane) -> Result<Image, OsError> {
    let xid = super::window::xid(pane)?;
    grab(None, Some(xid))
}

/// Jamais la plateforme choisie hors de Linux — voir `lib.rs`.
#[cfg(not(target_os = "linux"))]
pub fn area(_area: Option<Area>) -> Result<Image, OsError> {
    unreachable!("linux/capture.rs is never the platform module outside Linux")
}

/// Jamais la plateforme choisie hors de Linux — voir `lib.rs`.
#[cfg(not(target_os = "linux"))]
pub fn window(_pane: Pane) -> Result<Image, OsError> {
    unreachable!("linux/capture.rs is never the platform module outside Linux")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_32_bit_pixel_keeps_its_channels_and_gains_an_alpha() {
        // Deux pixels : bleu pur, puis rouge pur, en B G R X.
        let bytes = [255, 0, 0, 0, 0, 0, 255, 0];
        let bgra = to_bgra(&bytes, 2, 1, 24).expect("an image");
        assert_eq!(bgra, vec![255, 0, 0, 255, 0, 0, 255, 255]);
    }

    #[test]
    fn x11_has_no_alpha_so_the_image_is_never_transparent() {
        let bytes = [1, 2, 3, 0];
        let bgra = to_bgra(&bytes, 1, 1, 32).expect("an image");
        assert_eq!(
            bgra[3], 255,
            "an alpha of zero would be an invisible capture"
        );
    }

    #[test]
    fn a_sixteen_bit_screen_is_spread_back_over_eight_bits() {
        // Blanc en 5-6-5 : tous les bits à un.
        let bytes = u16::MAX.to_le_bytes();
        assert_eq!(
            to_bgra(&bytes, 1, 1, 16).expect("an image"),
            vec![255, 255, 255, 255]
        );
        // Noir reste noir.
        assert_eq!(
            to_bgra(&[0, 0], 1, 1, 16).expect("an image"),
            vec![0, 0, 0, 255]
        );
    }

    #[test]
    fn too_few_bytes_is_a_sentence_and_not_a_panic() {
        let said = to_bgra(&[0, 0, 0], 10, 10, 24).expect_err("refused");
        assert!(said.to_string().contains("were needed"), "got {said}");
    }

    #[test]
    fn a_refused_shared_memory_falls_back_to_get_image_and_stays_there() {
        let mut shared = true;
        let refused = || Err::<&str, _>(OsError::Unsupported("MIT-SHM"));
        assert_eq!(
            either(&mut shared, refused, || Ok("plain")).ok(),
            Some("plain")
        );
        assert!(!shared, "a refusal is remembered");
        let tried = std::cell::Cell::new(false);
        let shm = || {
            tried.set(true);
            Ok("shm")
        };
        assert_eq!(either(&mut shared, shm, || Ok("plain")).ok(), Some("plain"));
        assert!(!tried.get(), "MIT-SHM is not asked again");
    }

    #[test]
    fn working_shared_memory_never_asks_get_image() {
        let mut shared = true;
        let plain = || -> Result<&str, OsError> { panic!("GetImage asked") };
        assert_eq!(either(&mut shared, || Ok("shm"), plain).ok(), Some("shm"));
        assert!(shared);
    }

    #[test]
    fn a_palette_screen_is_refused_by_name() {
        let said = to_bgra(&[0; 64], 8, 8, 8).expect_err("refused");
        assert!(said.to_string().contains("8-bit palette"), "got {said}");
    }
}
