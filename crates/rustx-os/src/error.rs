//! What the machine can refuse, said in words a developer can act on.
//!
//! Every variant names the thing it is about — the device, the
//! platform, the file — because the whole difference between a usable
//! error and a useless one is whether the reader has to go looking for
//! which of their three webcams it meant.

/// What went wrong between the program and the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum OsError {
    /// Nothing of that id is plugged in — or it was, a moment ago.
    NoSuchDevice(String),
    /// Something else is holding it. A meeting, usually.
    Busy(String),
    /// This platform does not do this, and says which platform it is.
    Unsupported(&'static str),
    /// The platform refused, in its own words.
    Platform(String),
    /// A file that could not be written, and why.
    File(String),
    /// Something this crate did that did not work -- a download, an
    /// archive, an install -- said whole: it is not the system refusing,
    /// and saying "the system refused" in front of "the download does not
    /// match its digest" sends the reader to the wrong place.
    Failed(String),
}

impl std::fmt::Display for OsError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSuchDevice(which) => write!(
                out,
                "there is no device called `{which}` — it may have been unplugged. \
                 `devices()` lists what is there now."
            ),
            Self::Busy(which) => write!(
                out,
                "`{which}` is being used by another application. Close whatever has \
                 it open, or choose another device."
            ),
            Self::Unsupported(what) => write!(
                out,
                "{what} is not available on this platform ({}).",
                std::env::consts::OS
            ),
            Self::Platform(said) => write!(out, "the system refused: {said}"),
            Self::File(said) | Self::Failed(said) => write!(out, "{said}"),
        }
    }
}

impl std::error::Error for OsError {}

#[cfg(test)]
mod tests {
    use super::OsError;

    /// Only what the system itself refused says so.
    #[test]
    fn a_failure_of_ours_is_not_said_to_be_the_systems_refusal() {
        let ours = OsError::Failed("the download stopped early".into());
        assert_eq!(ours.to_string(), "the download stopped early");
        let theirs = OsError::Platform("access denied".into());
        assert_eq!(theirs.to_string(), "the system refused: access denied");
    }

    /// What is unsupported is named, with the platform, and nothing about
    /// a capture layer when it was a notification that was refused.
    #[test]
    fn an_unsupported_feature_is_named_with_the_platform_and_nothing_else() {
        let said = OsError::Unsupported("notifications").to_string();
        assert_eq!(
            said,
            format!(
                "notifications is not available on this platform ({}).",
                std::env::consts::OS
            )
        );
        assert!(!said.contains("capture"), "{said}");
    }
}
