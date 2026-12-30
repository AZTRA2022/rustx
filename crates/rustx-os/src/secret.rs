//! Un secret rangé là où le système range les siens : le Gestionnaire
//! d'identification de Windows, le trousseau de macOS, le Secret
//! Service de Linux (GNOME Keyring, KWallet).
//!
//! Un jeton d'API ou un mot de passe n'a rien à faire dans un fichier
//! de configuration en clair. Ces trois magasins le chiffrent avec la
//! session de l'utilisateur, et c'est l'utilisateur — pas l'application
//! — qui peut l'y voir et l'en retirer.
//!
//! Un secret est désigné par deux noms : le *service* (l'application,
//! ou le serveur auquel il ouvre) et le *compte*.

use crate::error::OsError;

/// Ranger un secret, en remplaçant celui qui portait ces deux noms.
///
/// ```no_run
/// rustx_os::secret::store("Notes sync", "me@example.com", "token-123")?;
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn store(service: &str, account: &str, secret: &str) -> Result<(), OsError> {
    named(service, account)?;
    if let Some(kept) = headless() {
        kept.lock().unwrap_or_else(|e| e.into_inner()).insert(
            (service.to_string(), account.to_string()),
            secret.to_string(),
        );
        return Ok(());
    }
    crate::blocking::waiting("the system's secret store");
    crate::platform::secret::store(service, account, secret)
}

/// Le secret rangé sous ces deux noms, ou `None` s'il n'y en a pas.
///
/// ```no_run
/// if let Some(token) = rustx_os::secret::fetch("Notes sync", "me@example.com")? {
///     // use it
/// }
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn fetch(service: &str, account: &str) -> Result<Option<String>, OsError> {
    named(service, account)?;
    if let Some(kept) = headless() {
        let kept = kept.lock().unwrap_or_else(|e| e.into_inner());
        return Ok(kept
            .get(&(service.to_string(), account.to_string()))
            .cloned());
    }
    crate::blocking::waiting("the system's secret store");
    crate::platform::secret::fetch(service, account)
}

/// Retirer le secret. Retirer ce qui n'existe pas n'est pas une erreur.
///
/// ```no_run
/// rustx_os::secret::forget("Notes sync", "me@example.com")?;
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn forget(service: &str, account: &str) -> Result<(), OsError> {
    named(service, account)?;
    if let Some(kept) = headless() {
        kept.lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(service.to_string(), account.to_string()));
        return Ok(());
    }
    crate::blocking::waiting("the system's secret store");
    crate::platform::secret::forget(service, account)
}

type Kept = std::sync::Mutex<std::collections::HashMap<(String, String), String>>;

/// In a run with no window (`RUSTX_HEADLESS`), the secrets the run stores,
/// kept in memory: a script or a `monkey` never writes to, nor reads, the
/// user's own keyring, and a secret stored is still found again.
fn headless() -> Option<&'static Kept> {
    static KEPT: std::sync::OnceLock<Kept> = std::sync::OnceLock::new();
    std::env::var_os("RUSTX_HEADLESS").is_some().then(|| {
        KEPT.get_or_init(|| {
            eprintln!("rustx headless: secrets are kept in memory, not in the system's store");
            Default::default()
        })
    })
}

fn named(service: &str, account: &str) -> Result<(), OsError> {
    if service.is_empty() || account.is_empty() {
        return Err(OsError::Platform(
            "a secret is named by a service and an account, and neither may be empty".to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_nameless_secret_is_refused() {
        assert!(super::store("", "me", "x").is_err());
        assert!(super::fetch("svc", "").is_err());
    }
}
