//! A window of liquid glass, after iOS's Control Center.
//!
//! The window has no frame and no background. What is under it is read
//! from the screen as often as a capture allows (40 to 80 ms on an i3),
//! without the window itself
//! (`rustx::os::capture::under`) and handed to the page as pixels
//! (`rustx::frame`), so the window is see-through and follows what moves
//! behind it. The whole window is one pane of thick glass that bends the
//! desktop toward its edges, and every control over it is glass too.
//!
//! Where the screen cannot be read so (macOS, Wayland), the page draws a
//! wallpaper of its own under the glass.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;
use std::time::Duration;

use rustx::{App, Config};

/// The name the page shows the desktop under.
const DESK: &str = "desk";

/// How far past the window the desktop is read, in logical pixels: as far
/// as the glass at the edge bends (app/page.rsx places the picture so).
const MARGIN: u32 = 60;

/// What is under the window now, as RGBA, or `None` where it cannot be read.
fn under_the_window() -> Option<(u32, u32, Vec<u8>)> {
    let now = rustx::window::state();
    if now.outer_width == 0 || !now.visible || now.minimized {
        return None;
    }
    // A border of `MARGIN` around the window too: the glass at the window's
    // edge bends in what is just beyond it.
    let m = (f64::from(MARGIN) * now.scale.max(1.0)).round() as i32;
    let area = rustx::os::screen::Area {
        x: now.x - m,
        y: now.y - m,
        width: now.outer_width as i32 + 2 * m,
        height: now.outer_height as i32 + 2 * m,
    };
    let shot = rustx::os::capture::under(area).ok()?;
    let mut rgba = shot.bgra;
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    Some((shot.width, shot.height, rgba))
}

#[rustx::main]
fn main() -> Result<(), rustx::Error> {
    std::thread::spawn(|| {
        let mut last: Vec<u8> = Vec::new();
        loop {
            std::thread::sleep(Duration::from_millis(33));
            let Some((w, h, rgba)) = under_the_window() else {
                continue;
            };
            // Unchanged pixels are not published: the glass is not drawn again.
            if rgba != last {
                let _ = rustx::frame::publish_rgba(DESK, w, h, Arc::new(rgba.clone()));
                last = rgba;
            }
        }
    });
    let app = App::new(
        Config::new("Liquid Glass")
            .size(400, 700)
            .frameless()
            .transparent()
            .corner_radius(46.0),
    )?;
    app.run()
}
