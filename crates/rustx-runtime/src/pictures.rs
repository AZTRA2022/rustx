//! Pictures handed to the window as pixels: a camera preview, a video a
//! task decodes, anything that changes 30 times a second.
//!
//! An `<img src={url}>` with a `data:` URL costs an encode on one side
//! and a decode on the other, every frame: a PNG of 640×480 is about
//! 60 ms of the two. Here the task publishes the RGBA pixels under a
//! name, the page shows them with `<img src="rustx-frame://name">`, and
//! the native engine paints them as they are: no encoding, no decoding,
//! no restyle and no relayout while the size stays the same, and only
//! the picture's box is painted again.
//!
//! ```ignore
//! // In a task:
//! let frame = camera.frame(Duration::from_millis(500))?;
//! rustx::frame::publish("preview", &frame)?;
//! // In the page:
//! <img src={rustx::frame::url("preview")} style={{ width: "640px" }} />
//! ```
//!
//! Only the latest picture of a name is kept: a publication the window
//! had no time to paint is replaced, never queued. The native engine
//! only; the webview shows nothing for such a URL (use
//! `Frame::image_url` there).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use rustx_os::OsError;

/// What a `src` starts with to show a published picture.
pub const SCHEME: &str = "rustx-frame://";

/// The latest picture of a name.
#[derive(Clone, Debug)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Four bytes a pixel (straight alpha), row after row, no padding.
    pub rgba: Arc<Vec<u8>>,
    /// 1 for the first publication of the name, and up from there.
    pub generation: u64,
}

#[derive(Default)]
struct Slot {
    latest: Option<Picture>,
    generation: u64,
    /// Publications the window took into the page.
    shown: u64,
}

static SLOTS: Mutex<Option<HashMap<String, Slot>>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut HashMap<String, Slot>) -> T) -> T {
    let mut slots = SLOTS.lock().unwrap_or_else(|e| e.into_inner());
    f(slots.get_or_insert_with(HashMap::new))
}

/// The `src` that shows the pictures published as `name`.
///
/// ```
/// # use rustx_runtime::pictures;
/// assert_eq!(pictures::url("camera"), "rustx-frame://camera");
/// ```
pub fn url(name: &str) -> String {
    format!("{SCHEME}{name}")
}

/// The name in a `src`, when it is one of [`url`]'s.
pub fn name_of(src: &str) -> Option<&str> {
    src.strip_prefix(SCHEME)
}

/// Show these pixels wherever `name` is shown, from any thread. Returns
/// the publication's generation. `rgba` is four bytes a pixel.
///
/// ```no_run
/// # use rustx_runtime::pictures;
/// // A 2×2 red square, shown by <img src={rustx::frame::url("swatch")}>.
/// let red = std::sync::Arc::new([255u8, 0, 0, 255].repeat(4));
/// pictures::publish_rgba("swatch", 2, 2, red)?;
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn publish_rgba(
    name: &str,
    width: u32,
    height: u32,
    rgba: Arc<Vec<u8>>,
) -> Result<u64, OsError> {
    let wanted = width as usize * height as usize * 4;
    if width == 0 || height == 0 || rgba.len() != wanted {
        return Err(OsError::Failed(format!(
            "{width}×{height} RGBA is {wanted} bytes, not {}",
            rgba.len()
        )));
    }
    let generation = with(|slots| {
        let slot = slots.entry(name.to_string()).or_default();
        slot.generation += 1;
        slot.latest = Some(Picture {
            width,
            height,
            rgba,
            generation: slot.generation,
        });
        slot.generation
    });
    crate::host::wake();
    Ok(generation)
}

/// Show a camera frame wherever `name` is shown. An RGBA frame is handed
/// over as it is (its pixels are shared, not copied); a JPEG one is
/// decoded first, which needs rustx-os's `camera` feature.
pub fn publish(name: &str, frame: &rustx_os::camera::Frame) -> Result<u64, OsError> {
    publish_rgba(name, frame.width, frame.height, frame.rgba()?)
}

/// The latest picture of `name`, if it is newer than `seen`.
///
/// ```no_run
/// # use rustx_runtime::pictures;
/// let mut seen = 0;
/// if let Some(picture) = pictures::newer("camera", seen) {
///     seen = picture.generation;
/// }
/// ```
pub fn newer(name: &str, seen: u64) -> Option<Picture> {
    with(|slots| {
        let slot = slots.get(name)?;
        slot.latest.clone().filter(|p| p.generation != seen)
    })
}

/// The window took this publication of `name` into the page (the engine
/// says so; [`shown`] counts it).
pub fn taken(name: &str) {
    with(|slots| {
        if let Some(slot) = slots.get_mut(name) {
            slot.shown += 1;
        }
    });
}

/// How many publications of `name` the window has taken into the page:
/// over a second, the rate the picture changes on screen.
pub fn shown(name: &str) -> u64 {
    with(|slots| slots.get(name).map_or(0, |s| s.shown))
}

/// Forget the picture of `name` (its pixels are freed once nothing shows
/// them). An element still showing it keeps the last one.
///
/// ```no_run
/// # use rustx_runtime::pictures;
/// pictures::clear("camera");
/// ```
pub fn clear(name: &str) {
    with(|slots| slots.remove(name));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(w: u32, h: u32, v: u8) -> Arc<Vec<u8>> {
        Arc::new(vec![v; (w * h * 4) as usize])
    }

    #[test]
    fn a_name_keeps_only_its_latest_picture() {
        let name = "test-latest";
        assert!(newer(name, 0).is_none());
        assert_eq!(publish_rgba(name, 2, 1, pixels(2, 1, 1)).unwrap(), 1);
        assert_eq!(publish_rgba(name, 2, 1, pixels(2, 1, 2)).unwrap(), 2);
        let p = newer(name, 0).unwrap();
        assert_eq!((p.generation, p.rgba[0]), (2, 2));
        clear(name);
        assert!(newer(name, 0).is_none());
    }

    #[test]
    fn what_was_seen_is_not_newer() {
        let name = "test-seen";
        let generation = publish_rgba(name, 1, 1, pixels(1, 1, 0)).unwrap();
        assert!(newer(name, generation).is_none());
        publish_rgba(name, 1, 1, pixels(1, 1, 0)).unwrap();
        assert_eq!(newer(name, generation).unwrap().generation, generation + 1);
        clear(name);
    }

    #[test]
    fn pixels_must_fill_the_size() {
        assert!(publish_rgba("test-size", 2, 2, pixels(1, 1, 0)).is_err());
        assert!(publish_rgba("test-size", 0, 0, Arc::new(Vec::new())).is_err());
        assert!(newer("test-size", 0).is_none());
    }

    #[test]
    fn the_pixels_are_shared_not_copied() {
        let rgba = pixels(4, 4, 9);
        publish_rgba("test-shared", 4, 4, rgba.clone()).unwrap();
        assert!(Arc::ptr_eq(&newer("test-shared", 0).unwrap().rgba, &rgba));
        clear("test-shared");
    }

    #[test]
    fn shown_counts_what_the_window_took() {
        let name = "test-shown";
        publish_rgba(name, 1, 1, pixels(1, 1, 0)).unwrap();
        taken(name);
        taken(name);
        assert_eq!(shown(name), 2);
        assert_eq!(shown("test-nobody"), 0);
        assert_eq!(name_of(&url(name)), Some(name));
        assert_eq!(name_of("data:image/png;base64,"), None);
        clear(name);
    }
}
