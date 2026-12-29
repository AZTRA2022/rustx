//! Ce que la machine est en ce moment : son thème, sa batterie, si
//! quelqu'un est devant, sa langue, son heure, sa densité d'écran.
//!
//! Des lectures, toutes : rien ici ne change l'état de la machine. Une
//! page qui veut suivre le thème sombre, se faire discrète sur batterie
//! ou mettre en pause ce que personne ne regarde a besoin de le
//! demander au système — le navigateur n'en dit qu'une partie, et
//! jamais le verrouillage ni l'inactivité.
//!
//! Chaque lecture qu'une plateforme ne sait pas faire est refusée en
//! nommant la plateforme et la lecture, jamais devinée : un thème
//! « clair » rendu par défaut parce qu'on n'a pas su lire est un
//! mensonge que l'application affiche.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::error::OsError;

/// Le thème que l'utilisateur a choisi pour ses applications.
///
/// ```no_run
/// let dark = rustx_os::system::theme()? == rustx_os::system::Theme::Dark;
/// # Ok::<(), rustx_os::OsError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

/// L'alimentation, telle que le système la rapporte.
///
/// Des `Option` partout où une machine peut ne pas savoir : un poste
/// fixe n'a pas de niveau de batterie, et « 100 % » n'en serait pas un.
///
/// ```no_run
/// let power = rustx_os::system::power()?;
/// if power.level.is_some_and(|level| level < 20) && power.charging != Some(true) {
///     println!("battery low");
/// }
/// # Ok::<(), rustx_os::OsError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Power {
    /// Branchée sur le secteur. `None` si le système ne le dit pas.
    pub plugged: Option<bool>,
    /// Le niveau, de 0 à 100. `None` sans batterie.
    pub level: Option<u8>,
    /// En charge. `None` sans batterie.
    pub charging: Option<bool>,
    /// Le mode économie d'énergie. `None` si la plateforme ne l'expose
    /// pas.
    pub saver: Option<bool>,
}

/// Le thème des applications, maintenant.
///
/// ```no_run
/// let theme = rustx_os::system::theme()?;
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn theme() -> Result<Theme, OsError> {
    crate::platform::system::theme()
}

/// L'alimentation, maintenant.
///
/// ```no_run
/// let on_battery = rustx_os::system::power()?.plugged == Some(false);
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn power() -> Result<Power, OsError> {
    crate::platform::system::power()
}

/// Depuis combien de temps personne n'a touché ni clavier ni souris.
///
/// ```no_run
/// let away = rustx_os::system::idle()? > std::time::Duration::from_secs(300);
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn idle() -> Result<Duration, OsError> {
    crate::platform::system::idle()
}

/// Si la session est verrouillée.
///
/// ```no_run
/// let pause = rustx_os::system::locked()?;
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn locked() -> Result<bool, OsError> {
    crate::platform::system::locked()
}

/// La langue de l'utilisateur, en étiquette BCP 47 : `fr-FR`, `en-US`.
///
/// ```no_run
/// let locale = rustx_os::system::locale()?; // "fr-FR"
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn locale() -> Result<String, OsError> {
    crate::platform::system::locale()
}

/// Le fuseau horaire.
///
/// Un nom IANA (`Europe/Paris`) sous Linux et macOS ; sous Windows, le
/// nom que Windows lui donne (`Romance Standard Time`), parce que c'est
/// le seul que le système tienne et qu'une table de correspondance
/// maintenue ici vieillirait plus vite que lui.
///
/// ```no_run
/// let zone = rustx_os::system::timezone()?; // "Europe/Paris"
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn timezone() -> Result<String, OsError> {
    crate::platform::system::timezone()
}

/// Le décalage de l'heure locale sur UTC, en secondes vers l'est, à
/// l'instant `at` (secondes Unix) : `3600` à Paris en hiver, `7200` en
/// été. `0` quand le système ne le dit pas.
///
/// ```no_run
/// let offset_seconds = rustx_os::system::utc_offset_at(1_700_000_000);
/// ```
pub fn utc_offset_at(at: i64) -> i64 {
    #[cfg(unix)]
    {
        unix_offset(at)
    }
    #[cfg(windows)]
    {
        // shortcut: Windows gives the offset of now, not of `at`; a date
        // on the other side of a DST change is an hour off there.
        let _ = at;
        crate::platform::system::utc_offset()
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = at;
        0
    }
}

/// `localtime_r` of the C library std already links: it reads `$TZ` and
/// `/etc/localtime`, rules and all.
#[cfg(unix)]
fn unix_offset(at: i64) -> i64 {
    use std::ffi::{c_char, c_int, c_long};
    #[repr(C)]
    struct Tm {
        fields: [c_int; 9],
        gmtoff: c_long,
        zone: *const c_char,
    }
    unsafe extern "C" {
        fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
    }
    let mut tm = Tm {
        fields: [0; 9],
        gmtoff: 0,
        zone: std::ptr::null(),
    };
    // SAFETY: two pointers to this stack; `time_t` is 64 bits on every
    // Unix rustx builds for.
    let answered = unsafe { localtime_r(&at, &mut tm) };
    if answered.is_null() {
        0
    } else {
        tm.gmtoff as i64
    }
}

/// Le facteur d'échelle de l'écran principal : `1.0` à 96 dpi, `2.0`
/// sur un écran Retina ou à 200 %.
///
/// ```no_run
/// let scale = rustx_os::system::scale()?; // 1.0, 1.25, 2.0…
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn scale() -> Result<f64, OsError> {
    crate::platform::system::scale()
}

/// Lire `AppsUseLightTheme` à la main est ce que toutes les
/// plateformes font ; être *prévenu* d'un changement demande, sur
/// chacune, une boucle de messages différente (`WM_SETTINGCHANGE`,
/// une notification distribuée, un signal D-Bus). Ceci relit à
/// intervalle : une seconde de retard sur un changement de thème est
/// invisible, et c'est le même code partout.
///
/// ```no_run
/// let watch = rustx_os::system::ThemeWatch::start()?;
/// // Each frame, or on a timer:
/// if let Some(theme) = watch.changed() {
///     println!("now {theme:?}");
/// }
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub struct ThemeWatch {
    changed: Arc<Mutex<Option<Theme>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ThemeWatch {
    /// Commencer à surveiller. Refusé si la plateforme ne sait pas lire
    /// le thème du tout.
    ///
    /// ```no_run
    /// let watch = rustx_os::system::ThemeWatch::start()?;
    /// # Ok::<(), rustx_os::OsError>(())
    /// ```
    pub fn start() -> Result<Self, OsError> {
        Self::every(Duration::from_secs(1))
    }

    /// Idem, à l'intervalle donné.
    ///
    /// ```no_run
    /// let watch = rustx_os::system::ThemeWatch::every(std::time::Duration::from_secs(5))?;
    /// # Ok::<(), rustx_os::OsError>(())
    /// ```
    pub fn every(interval: Duration) -> Result<Self, OsError> {
        let first = theme()?;
        let changed = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let (theirs, halt) = (changed.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("rustx-theme".to_string())
            .spawn(move || {
                let mut last = first;
                while !halt.load(Ordering::Acquire) {
                    std::thread::sleep(interval);
                    if let Ok(now) = theme()
                        && now != last
                    {
                        last = now;
                        *theirs.lock().unwrap_or_else(|p| p.into_inner()) = Some(now);
                    }
                }
            })
            .map_err(|error| {
                OsError::Platform(format!("the theme thread did not start: {error}"))
            })?;
        Ok(Self {
            changed,
            stop,
            thread: Some(thread),
        })
    }

    /// Le nouveau thème, s'il a changé depuis la dernière lecture.
    ///
    /// ```no_run
    /// let watch = rustx_os::system::ThemeWatch::start()?;
    /// let new_theme = watch.changed();
    /// # Ok::<(), rustx_os::OsError>(())
    /// ```
    pub fn changed(&self) -> Option<Theme> {
        self.changed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }
}

impl Drop for ThemeWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

// Lus par `linux/` et `macos/` ; Windows a ses propres appels.
#[cfg_attr(windows, allow(dead_code))]
/// `fr_FR.UTF-8`, `fr_FR@euro`, `fr_FR` → `fr-FR`. Ce que POSIX et
/// macOS écrivent, en étiquette BCP 47.
pub(crate) fn bcp47(posix: &str) -> Option<String> {
    let bare = posix.split(['.', '@']).next()?.trim();
    if bare.is_empty() || bare == "C" || bare == "POSIX" {
        return None;
    }
    Some(bare.replace('_', "-"))
}

#[cfg_attr(windows, allow(dead_code))]
/// Le nom IANA dans la cible du lien `/etc/localtime`.
pub(crate) fn zone_from_link(target: &str) -> Option<String> {
    let (_, zone) = target.split_once("zoneinfo/")?;
    let zone = zone.trim_matches('/');
    (!zone.is_empty()).then(|| zone.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_posix_locale_becomes_a_bcp47_tag() {
        assert_eq!(bcp47("fr_FR.UTF-8").as_deref(), Some("fr-FR"));
        assert_eq!(bcp47("de_DE@euro").as_deref(), Some("de-DE"));
        assert_eq!(bcp47("en").as_deref(), Some("en"));
        assert_eq!(bcp47("C.UTF-8"), None, "C is no language at all");
        assert_eq!(bcp47(""), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_offset_follows_tz() {
        // A child process: `TZ` is read once per process by the C library.
        if std::env::var("RUSTX_OFFSET_CHILD").is_ok() {
            // 2026-01-15 and 2026-07-15, noon UTC.
            println!(
                "{} {}",
                utc_offset_at(1_768_478_400),
                utc_offset_at(1_784_116_800)
            );
            return;
        }
        let me = std::env::current_exe().unwrap();
        let out = std::process::Command::new(me)
            .args([
                "--exact",
                "system::tests::the_offset_follows_tz",
                "--nocapture",
            ])
            .env("RUSTX_OFFSET_CHILD", "1")
            .env("TZ", "Europe/Paris")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("3600 7200"), "{text}");
    }

    #[test]
    fn the_zone_is_read_from_the_localtime_link() {
        assert_eq!(
            zone_from_link("/usr/share/zoneinfo/Europe/Paris").as_deref(),
            Some("Europe/Paris")
        );
        assert_eq!(
            zone_from_link("/var/db/timezone/zoneinfo/America/New_York").as_deref(),
            Some("America/New_York")
        );
        assert_eq!(zone_from_link("/etc/something"), None);
    }

    #[test]
    fn this_machine_answers_or_refuses_by_name() {
        // Aucune valeur n'est épinglée — c'est la machine de celui qui
        // lance les tests — mais une réponse est soit une réponse, soit
        // un refus qui dit quoi.
        for answer in [
            theme().map(|_| ()),
            power().map(|_| ()),
            locale().map(|_| ()),
        ] {
            if let Err(refused) = answer {
                assert!(!refused.to_string().is_empty());
            }
        }
    }
}
