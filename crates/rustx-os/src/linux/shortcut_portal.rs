//! Les raccourcis globaux sous Wayland : le portail
//! `org.freedesktop.portal.GlobalShortcuts`.
//!
//! Le protocole Wayland interdit d'écouter le clavier des autres ; c'est
//! le bureau (KDE, GNOME 48+, Hyprland, et ce qu'un `xdg-desktop-portal`
//! sert) qui tient la combinaison et dit quand elle est pressée. Le
//! même chemin que `ashpd` et le plugin de Tauri, écrit ici avec `zbus`.
//!
//! Le portail répond en deux temps : chaque appel rend le chemin d'une
//! « requête », et la réponse arrive en signal `Response` sur ce chemin.
//! Le chemin se déduit du nom de la connexion et d'un jeton choisi ; on
//! s'y abonne avant d'appeler, pour ne pas la manquer. Le bureau peut
//! montrer une boîte de dialogue pour confirmer la combinaison : `listen`
//! attend alors la réponse de l'utilisateur.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::thread::JoinHandle;

use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::error::OsError;
use crate::shortcut::{ALT, CONTROL, SHIFT, WIN};

const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const IFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
/// Où le `Drop` écrit pour réveiller le fil : aucun portail n'y parle.
const WAKE: &str = "/rustx/shortcut/wake";

static TOKEN: AtomicU32 = AtomicU32::new(0);

type Options = HashMap<String, OwnedValue>;

fn bus(what: impl std::fmt::Display) -> OsError {
    OsError::Platform(format!("portail GlobalShortcuts : {what}"))
}

fn owned(v: Value<'_>) -> OwnedValue {
    v.try_to_owned().expect("a value without file descriptors")
}

/// Le nom xkb de la touche, pour le déclencheur proposé au bureau.
pub(crate) fn key_name(vk: u32) -> Option<String> {
    Some(match vk {
        0x41..=0x5A => char::from_u32(vk + 0x20)?.to_string(),
        0x30..=0x39 => char::from_u32(vk)?.to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x20 => "space".into(),
        0x09 => "Tab".into(),
        0x0D => "Return".into(),
        0x1B => "Escape".into(),
        0x08 => "BackSpace".into(),
        0x2E => "Delete".into(),
        0x2D => "Insert".into(),
        0x24 => "Home".into(),
        0x23 => "End".into(),
        0x21 => "Page_Up".into(),
        0x22 => "Page_Down".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        _ => return None,
    })
}

/// `CTRL+SHIFT+r` : la forme de la spécification « shortcuts » de XDG.
pub(crate) fn trigger(modifiers: u32, vk: u32) -> Option<String> {
    let mut parts = Vec::new();
    for (bit, name) in [
        (CONTROL, "CTRL"),
        (ALT, "ALT"),
        (SHIFT, "SHIFT"),
        (WIN, "LOGO"),
    ] {
        if modifiers & bit != 0 {
            parts.push(name.to_string());
        }
    }
    parts.push(key_name(vk)?);
    Some(parts.join("+"))
}

/// Appelle `method` et rend les résultats du `Response` qui suit.
fn request(
    link: &Connection,
    method: &str,
    token: &str,
    call: impl FnOnce() -> zbus::Result<zbus::Message>,
) -> Result<Options, OsError> {
    let me = link
        .unique_name()
        .ok_or_else(|| bus("pas de nom sur le bus"))?;
    let sender = me.as_str().trim_start_matches(':').replace('.', "_");
    let path = format!("{PATH}/request/{sender}/{token}");
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.portal.Request")
        .map_err(bus)?
        .member("Response")
        .map_err(bus)?
        .path(path.as_str())
        .map_err(bus)?
        .build();
    let mut answers = MessageIterator::for_match_rule(rule, link, Some(4)).map_err(bus)?;
    call().map_err(|e| {
        bus(format!(
            "{method} : {e} (ce bureau ne sert pas le portail GlobalShortcuts)"
        ))
    })?;
    let answer = answers
        .next()
        .ok_or_else(|| bus("le bus s'est fermé avant la réponse"))?
        .map_err(bus)?;
    let (code, results): (u32, Options) = answer.body().deserialize().map_err(bus)?;
    match code {
        0 => Ok(results),
        1 => Err(bus(format!("{method} refusé par l'utilisateur"))),
        _ => Err(bus(format!("{method} n'a pas abouti"))),
    }
}

fn token() -> String {
    format!(
        "rustx_{}_{}",
        std::process::id(),
        TOKEN.fetch_add(1, Ordering::AcqRel)
    )
}

pub struct Portal {
    count: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    link: Connection,
    session: OwnedObjectPath,
    thread: Option<JoinHandle<()>>,
}

impl Portal {
    pub fn listen(modifiers: u32, key: u32, keys: &str) -> Result<Self, OsError> {
        let preferred = trigger(modifiers, key)
            .ok_or_else(|| bus(format!("`{keys}` n'a pas de nom de touche")))?;
        let link = Connection::session().map_err(bus)?;

        let (t, s) = (token(), token());
        let mut options = Options::new();
        options.insert("handle_token".into(), owned(Value::from(t.as_str())));
        options.insert(
            "session_handle_token".into(),
            owned(Value::from(s.as_str())),
        );
        let created = request(&link, "CreateSession", &t, || {
            link.call_method(
                Some(DESKTOP),
                PATH,
                Some(IFACE),
                "CreateSession",
                &(options,),
            )
        })?;
        let session = created
            .get("session_handle")
            .and_then(|v| {
                String::try_from(v.clone())
                    .ok()
                    .and_then(|s| OwnedObjectPath::try_from(s).ok())
                    .or_else(|| OwnedObjectPath::try_from(v.clone()).ok())
            })
            .ok_or_else(|| bus("CreateSession n'a pas rendu de session"))?;

        // La combinaison, nommée par ce qu'elle est : c'est ce que le
        // bureau montre dans ses réglages.
        let mut properties = Options::new();
        properties.insert("description".into(), owned(Value::from(keys)));
        properties.insert(
            "preferred_trigger".into(),
            owned(Value::from(preferred.as_str())),
        );
        let t = token();
        let mut options = Options::new();
        options.insert("handle_token".into(), owned(Value::from(t.as_str())));
        let wanted = vec![(keys.to_string(), properties)];
        let bound = request(&link, "BindShortcuts", &t, || {
            link.call_method(
                Some(DESKTOP),
                PATH,
                Some(IFACE),
                "BindShortcuts",
                &(&session, wanted, "", options),
            )
        });
        let bound = match bound {
            Ok(bound) => bound,
            Err(e) => {
                close(&link, &session);
                return Err(e);
            }
        };
        // Le bureau rend ce qu'il a accepté : sans notre combinaison, il
        // l'a donnée à un autre, ou l'utilisateur l'a retirée.
        let accepted = bound
            .get("shortcuts")
            .and_then(|v| Vec::<(String, Options)>::try_from(v.clone()).ok())
            .is_some_and(|list| list.iter().any(|(id, _)| id == keys));
        if !accepted {
            close(&link, &session);
            return Err(OsError::Busy(keys.to_string()));
        }

        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(IFACE)
            .map_err(bus)?
            .member("Activated")
            .map_err(bus)?
            .build();
        let activated = MessageIterator::for_match_rule(rule, &link, Some(64)).map_err(bus)?;
        let count = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (count, stop, session, id) = (
                Arc::clone(&count),
                Arc::clone(&stop),
                session.clone(),
                keys.to_string(),
            );
            std::thread::Builder::new()
                .name("rustx-shortcut-portal".into())
                .spawn(move || {
                    for message in activated {
                        if stop.load(Ordering::Acquire) {
                            break;
                        }
                        let Ok(message) = message else { break };
                        let Ok((from, which, _, _)) =
                            message
                                .body()
                                .deserialize::<(OwnedObjectPath, String, u64, Options)>()
                        else {
                            continue;
                        };
                        if from == session && which == id {
                            count.fetch_add(1, Ordering::AcqRel);
                            crate::woken();
                        }
                    }
                })
                .map_err(|e| OsError::Platform(e.to_string()))?
        };
        Ok(Self {
            count,
            stop,
            link,
            session,
            thread: Some(thread),
        })
    }

    pub fn pressed(&self) -> u64 {
        self.count.swap(0, Ordering::AcqRel)
    }
}

/// Fermer la session : le bureau rend la combinaison.
fn close(link: &Connection, session: &OwnedObjectPath) {
    let _ = link.call_method(
        Some(DESKTOP),
        session.as_str(),
        Some("org.freedesktop.portal.Session"),
        "Close",
        &(),
    );
}

impl Drop for Portal {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        close(&self.link, &self.session);
        // Le fil attend un signal : lui en adresser un, à soi-même.
        if let Some(me) = self.link.unique_name() {
            let wake = (
                OwnedObjectPath::try_from(WAKE).expect("a valid path"),
                String::new(),
                0u64,
                Options::new(),
            );
            let _ = self
                .link
                .emit_signal(Some(me.as_str()), WAKE, IFACE, "Activated", &wake);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_combination_becomes_an_xdg_trigger() {
        assert_eq!(
            trigger(CONTROL | SHIFT, u32::from(b'R')).as_deref(),
            Some("CTRL+SHIFT+r")
        );
        assert_eq!(
            trigger(WIN | ALT, 0x21).as_deref(),
            Some("ALT+LOGO+Page_Up")
        );
        assert_eq!(trigger(0, 0x7B).as_deref(), Some("F12"));
        assert_eq!(trigger(CONTROL, 0x99), None);
    }
}
