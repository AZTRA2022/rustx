//! L'icône de barre système, sous Linux.
//!
//! `org.kde.StatusNotifierItem` sur le bus de session, avec son menu en
//! `com.canonical.dbusmenu` : ce que KDE, XFCE (le greffon
//! StatusNotifier), Cinnamon, waybar et GNOME (avec l'extension
//! AppIndicator) affichent, et ce que `tray-icon` de Tauri publie
//! aussi. L'ancienne voie — une `GtkStatusIcon` — est retirée depuis
//! GTK 3.14.
//!
//! Le même contrat que sous Windows : un fil par icône, qui tient la
//! connexion au bus et sert les deux objets ; ce qu'on clique arrive
//! dans une file que [`Icon::clicked`] lit sans attendre. Lâchée,
//! l'icône ferme sa connexion : son nom quitte le bus, et l'hôte la
//! retire de la barre.
//!
//! L'image est celle du `.ico` (le même fichier sous les trois
//! systèmes), décodée en `IconPixmap` : chaque taille qu'il contient,
//! qu'elle y soit en PNG ou en BMP 32 bits.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use zbus::blocking::connection;
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::error::OsError;
use crate::notify::What;
use crate::tray::{CLICK, Chosen, Item};

pub const AVAILABLE: bool = true;

static SHOWN: AtomicUsize = AtomicUsize::new(0);
static NEXT: AtomicU32 = AtomicU32::new(1);

const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";

pub fn shown() -> usize {
    SHOWN.load(Ordering::Acquire)
}

/// Une image de l'icône : largeur, hauteur, pixels ARGB32 dans l'ordre
/// du réseau (gros-boutiste), ce que la spécification demande.
type Pixmap = (i32, i32, Vec<u8>);

/// Les images d'un `.ico`.
pub(crate) fn pixmaps(ico: &[u8]) -> Result<Vec<Pixmap>, String> {
    let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
    let mut out = Vec::new();
    for i in 0..count {
        let e = 6 + i * 16;
        let Some(entry) = ico.get(e..e + 16) else {
            break;
        };
        let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let at = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        let Some(data) = ico.get(at..at.saturating_add(size)) else {
            continue;
        };
        let image = if data.starts_with(b"\x89PNG") {
            png_image(data)
        } else {
            bmp_image(data)
        };
        if let Some(image) = image {
            out.push(image);
        }
    }
    if out.is_empty() {
        return Err("aucune image lisible dans ce .ico (PNG, ou BMP 32 bits)".into());
    }
    Ok(out)
}

fn png_image(data: &[u8]) -> Option<Pixmap> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let channels = info.color_type.samples();
    let mut argb = Vec::with_capacity(w * h * 4);
    for px in buf[..info.buffer_size()].chunks(channels) {
        let (r, g, b, a) = match channels {
            4 => (px[0], px[1], px[2], px[3]),
            2 => (px[0], px[0], px[0], px[1]),
            _ => return None,
        };
        argb.extend_from_slice(&[a, r, g, b]);
    }
    Some((w as i32, h as i32, argb))
}

/// Un DIB 32 bits d'icône : sa hauteur est doublée (le masque suit), et
/// ses lignes vont du bas vers le haut, en BGRA.
fn bmp_image(data: &[u8]) -> Option<Pixmap> {
    let header = u32::from_le_bytes(data.get(0..4)?.try_into().ok()?) as usize;
    let w = i32::from_le_bytes(data.get(4..8)?.try_into().ok()?);
    let h = i32::from_le_bytes(data.get(8..12)?.try_into().ok()?) / 2;
    let bits = u16::from_le_bytes(data.get(14..16)?.try_into().ok()?);
    if bits != 32 || w <= 0 || h <= 0 {
        return None;
    }
    let (w, h) = (w as usize, h as usize);
    let pixels = data.get(header..header + w * h * 4)?;
    let mut argb = Vec::with_capacity(w * h * 4);
    for row in (0..h).rev() {
        for px in pixels[row * w * 4..(row + 1) * w * 4].chunks(4) {
            argb.extend_from_slice(&[px[3], px[2], px[1], px[0]]);
        }
    }
    Some((w as i32, h as i32, argb))
}

struct StatusItem {
    id: String,
    tooltip: String,
    pixmaps: Vec<Pixmap>,
    chosen: Chosen,
}

#[interface(name = "org.kde.StatusNotifierItem")]
impl StatusItem {
    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }
    #[zbus(property)]
    fn id(&self) -> &str {
        &self.id
    }
    #[zbus(property)]
    fn title(&self) -> &str {
        &self.tooltip
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }
    #[zbus(property)]
    fn icon_name(&self) -> &str {
        ""
    }
    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<Pixmap> {
        self.pixmaps.clone()
    }
    #[zbus(property)]
    fn tool_tip(&self) -> (String, Vec<Pixmap>, String, String) {
        (
            String::new(),
            Vec::new(),
            self.tooltip.clone(),
            String::new(),
        )
    }
    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(MENU_PATH).expect("a valid path")
    }

    /// Le clic gauche.
    fn activate(&self, _x: i32, _y: i32) {
        self.chosen.push(CLICK);
    }
    fn secondary_activate(&self, _x: i32, _y: i32) {}
    fn context_menu(&self, _x: i32, _y: i32) {}
    fn scroll(&self, _delta: i32, _orientation: &str) {}
}

struct Menu {
    items: Vec<Item>,
    revision: u32,
    chosen: Chosen,
}

type Props = HashMap<String, OwnedValue>;

fn owned(v: Value<'_>) -> OwnedValue {
    v.try_to_owned().expect("a value without file descriptors")
}

impl Menu {
    /// Les propriétés de la ligne `id` (1 et plus ; 0 est la racine).
    fn props(&self, id: i32) -> Props {
        let mut p = Props::new();
        if id == 0 {
            p.insert("children-display".into(), owned(Value::from("submenu")));
            return p;
        }
        let Some(item) = self.items.get(id as usize - 1) else {
            return p;
        };
        if item.label.is_empty() && item.id.is_empty() {
            p.insert("type".into(), owned(Value::from("separator")));
            return p;
        }
        p.insert("label".into(), owned(Value::from(item.label.as_str())));
        p.insert("enabled".into(), owned(Value::from(true)));
        p.insert("visible".into(), owned(Value::from(true)));
        if let Some(on) = item.checked {
            p.insert("toggle-type".into(), owned(Value::from("checkmark")));
            p.insert("toggle-state".into(), owned(Value::from(i32::from(on))));
        }
        p
    }

    fn node(&self, id: i32, depth: i32) -> (i32, Props, Vec<OwnedValue>) {
        let children = if id == 0 && depth != 0 {
            (1..=self.items.len() as i32)
                .map(|c| {
                    let (cid, props, kids) = self.node(c, depth - 1);
                    owned(Value::from((cid, props, kids)))
                })
                .collect()
        } else {
            Vec::new()
        };
        (id, self.props(id), children)
    }
}

#[interface(name = "com.canonical.dbusmenu")]
impl Menu {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }
    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }
    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }

    fn get_layout(
        &self,
        parent_id: i32,
        recursion_depth: i32,
        _property_names: Vec<String>,
    ) -> (u32, (i32, Props, Vec<OwnedValue>)) {
        (self.revision, self.node(parent_id, recursion_depth))
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        _property_names: Vec<String>,
    ) -> Vec<(i32, Props)> {
        ids.into_iter().map(|id| (id, self.props(id))).collect()
    }

    fn get_property(&self, id: i32, name: String) -> OwnedValue {
        self.props(id)
            .remove(&name)
            .unwrap_or_else(|| owned(Value::from("")))
    }

    fn event(&self, id: i32, event_id: String, _data: OwnedValue, _timestamp: u32) {
        if event_id == "clicked"
            && let Some(item) = self.items.get((id as usize).wrapping_sub(1))
            && !item.id.is_empty()
        {
            self.chosen.push(item.id.clone());
        }
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
        for (id, event_id, data, timestamp) in events {
            self.event(id, event_id, data, timestamp);
        }
        Vec::new()
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (Vec::new(), Vec::new())
    }

    #[zbus(signal)]
    async fn layout_updated(
        emitter: &SignalEmitter<'_>,
        revision: u32,
        parent: i32,
    ) -> zbus::Result<()>;
}

pub struct Icon {
    link: zbus::blocking::Connection,
    chosen: Chosen,
    revision: Arc<Mutex<u32>>,
    /// Set when dropped: the re-registering thread stops.
    gone: Arc<AtomicBool>,
}

fn bus(what: impl std::fmt::Display) -> OsError {
    OsError::Platform(format!("D-Bus : {what}"))
}

impl Icon {
    pub fn new(icon: &Path, tooltip: &str) -> Result<Self, OsError> {
        let bytes =
            std::fs::read(icon).map_err(|e| OsError::File(format!("{}: {e}", icon.display())))?;
        let pixmaps =
            pixmaps(&bytes).map_err(|e| OsError::File(format!("{} : {e}", icon.display())))?;
        let chosen = Chosen::new();
        let name = format!(
            "org.kde.StatusNotifierItem-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::AcqRel)
        );
        let id = icon
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "rustx".into());
        let link = connection::Builder::session()
            .map_err(bus)?
            .name(name.as_str())
            .map_err(bus)?
            .serve_at(
                ITEM_PATH,
                StatusItem {
                    id,
                    tooltip: tooltip.to_string(),
                    pixmaps,
                    chosen: chosen.clone(),
                },
            )
            .map_err(bus)?
            .serve_at(
                MENU_PATH,
                Menu {
                    items: Vec::new(),
                    revision: 1,
                    chosen: chosen.clone(),
                },
            )
            .map_err(bus)?
            .build()
            .map_err(bus)?;
        // L'hôte (la barre) apprend l'icône du veilleur. Sans veilleur,
        // aucune barre ne la montrerait : refusé en le disant.
        register(&link, &name)
        .map_err(|e| OsError::Platform(format!("aucune barre système ne l'a acceptée (pas de StatusNotifierWatcher sur le bus de session) : {e}")))?;
        let gone = Arc::new(AtomicBool::new(false));
        watch_the_watcher(name, Arc::clone(&gone));
        SHOWN.fetch_add(1, Ordering::AcqRel);
        Ok(Self {
            link,
            chosen,
            revision: Arc::new(Mutex::new(1)),
            gone,
        })
    }

    // Seul le notificateur de Windows s'en sert : ailleurs ce nom
    // n'existe que pour garder la même API d'une plateforme à l'autre.
    #[allow(dead_code)]
    pub fn hidden() -> Result<Self, OsError> {
        Err(OsError::Unsupported("une icône cachée (Windows seulement)"))
    }

    pub fn menu(&self, items: &[Item]) -> Result<(), OsError> {
        let revision = {
            let mut r = self.revision.lock().unwrap_or_else(|p| p.into_inner());
            *r += 1;
            *r
        };
        let menu = self
            .link
            .object_server()
            .interface::<_, Menu>(MENU_PATH)
            .map_err(bus)?;
        {
            let mut m = menu.get_mut();
            m.items = items.to_vec();
            m.revision = revision;
        }
        zbus::block_on(Menu::layout_updated(menu.signal_emitter(), revision, 0)).map_err(bus)
    }

    pub fn clicked(&self) -> Option<String> {
        self.chosen.take()
    }

    pub fn notify(&self, what: &What) -> Result<(), OsError> {
        crate::platform::notify::show(what)
    }
}

/// Hand the item `name` to the watcher (the panel's side of the bus).
fn register(link: &zbus::blocking::Connection, name: &str) -> zbus::Result<()> {
    link.call_method(
        Some("org.kde.StatusNotifierWatcher"),
        "/StatusNotifierWatcher",
        Some("org.kde.StatusNotifierWatcher"),
        "RegisterStatusNotifierItem",
        &(name,),
    )
    .map(|_| ())
}

/// Register again each time a new watcher appears on the bus.
///
/// A panel that restarts (Plasma after a crash, the GNOME extension when
/// it is turned off and on) comes back with an empty list of items: the
/// icon would stay gone until the program restarts. Its new
/// `StatusNotifierWatcher` is announced by `NameOwnerChanged`, and the
/// item, still on the bus under its own name, registers again.
///
/// On its own connection, so that this thread never keeps the item's
/// connection — and its name — alive after the [`Icon`] is dropped. It
/// ends at the first announcement after the drop.
fn watch_the_watcher(name: String, gone: Arc<AtomicBool>) {
    let _ = std::thread::Builder::new()
        .name("rustx-tray-watcher".to_string())
        .spawn(move || {
            let Ok(link) = connection::Builder::session().and_then(|b| b.build()) else {
                return;
            };
            let Ok(bus) = zbus::blocking::fdo::DBusProxy::new(&link) else {
                return;
            };
            let Ok(changes) =
                bus.receive_name_owner_changed_with_args(&[(0, "org.kde.StatusNotifierWatcher")])
            else {
                return;
            };
            for change in changes {
                if gone.load(Ordering::Acquire) {
                    return;
                }
                let arrived = change
                    .args()
                    .is_ok_and(|args| args.new_owner().as_ref().is_some());
                if arrived {
                    let _ = register(&link, &name);
                }
            }
        });
}

impl Drop for Icon {
    fn drop(&mut self) {
        self.gone.store(true, Ordering::Release);
        SHOWN.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un `.ico` d'une image BMP 32 bits de 2×1 : rouge puis bleu transparent.
    fn ico() -> Vec<u8> {
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&2i32.to_le_bytes());
        dib.extend_from_slice(&2i32.to_le_bytes()); // hauteur doublée
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&32u16.to_le_bytes());
        dib.extend_from_slice(&[0; 24]);
        dib.extend_from_slice(&[0, 0, 255, 255, 255, 0, 0, 128]); // BGRA
        dib.extend_from_slice(&[0; 4]); // masque
        let mut ico = vec![0, 0, 1, 0, 1, 0];
        ico.extend_from_slice(&[2, 1, 0, 0, 1, 0, 32, 0]);
        ico.extend_from_slice(&(dib.len() as u32).to_le_bytes());
        ico.extend_from_slice(&22u32.to_le_bytes());
        ico.extend_from_slice(&dib);
        ico
    }

    #[test]
    fn an_ico_becomes_argb_pixmaps() {
        let p = pixmaps(&ico()).unwrap();
        assert_eq!(p, vec![(2, 1, vec![255, 255, 0, 0, 128, 0, 0, 255])]);
    }

    #[test]
    fn the_menu_layout_is_dbusmenu() {
        let m = Menu {
            items: vec![
                Item::new("open", "Open"),
                Item::separator(),
                Item::new("dark", "Dark").checked(true),
            ],
            revision: 3,
            chosen: Chosen::new(),
        };
        let (id, _, kids) = m.node(0, -1);
        assert_eq!((id, kids.len()), (0, 3));
        assert_eq!(
            m.props(2).get("type").map(|v| v.to_string()),
            Some("\"separator\"".into())
        );
        assert_eq!(
            m.props(3).get("toggle-state").map(|v| v.to_string()),
            Some("1".into())
        );
        m.event(1, "clicked".into(), owned(Value::from(0i32)), 0);
        m.event(2, "clicked".into(), owned(Value::from(0i32)), 0);
        m.event(9, "clicked".into(), owned(Value::from(0i32)), 0);
        assert_eq!(m.chosen.take().as_deref(), Some("open"));
        assert_eq!(
            m.chosen.take(),
            None,
            "a separator or a missing line is not a choice"
        );
    }
}
