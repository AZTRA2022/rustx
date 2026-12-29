//! Recording the screen under Linux: X11 only, one capture per tick
//! through the connection and MIT-SHM segment that `capture.rs` keeps.
//!
//! Wayland is refused. The way there is the
//! `org.freedesktop.portal.ScreenCast` portal, which hands out a
//! PipeWire stream; reading that stream needs the `pipewire` crate and
//! the C library under it, which this crate does not take.

use crate::clipboard::Image;
use crate::error::OsError;
use crate::record::Grab;
use crate::screen::Area;

struct X11 {
    area: Option<Area>,
}

impl Grab for X11 {
    fn grab(&mut self) -> Result<Image, OsError> {
        super::capture::area(self.area)
    }
}

pub(crate) fn open(area: Option<Area>) -> Result<Box<dyn Grab>, OsError> {
    if std::env::var("WAYLAND_DISPLAY").is_ok_and(|value| !value.is_empty()) {
        return Err(OsError::Unsupported(
            "recording the screen on Wayland (it needs the ScreenCast portal and a PipeWire \
             stream, which this crate does not read; an X11 session records)",
        ));
    }
    let mut x11 = X11 { area };
    // The first picture now, so that a missing display is an error from
    // `start` and not from the first `frame`.
    x11.grab()?;
    Ok(Box::new(x11))
}
