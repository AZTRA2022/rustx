//! The webcam in a page, a microphone level meter, and a photo.
//!
//! ```text
//! app/page.rsx    the preview, the meter, the button
//! src/live.rs     the camera and the microphone, opened on the page's thread
//! ```
//!
//! The preview's pixels go to the window through `rustx::frame` (no
//! image encoded or decoded per frame). With no camera plugged in the
//! preview shows `rustx::os::camera::TEST_PATTERN`, and says so. `RUSTX_CAMERA=<id>` picks a camera, `RUSTX_CAMERA=test`
//! the pattern.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod live;

use rustx::{App, Config};

#[rustx::main]
fn main() -> Result<(), rustx::Error> {
    // `permissions` is what makes `rustx package` write
    // NSCameraUsageDescription and NSMicrophoneUsageDescription into the
    // macOS bundle: without them macOS ends the application on first use.
    let app = App::new(
        Config::new("Camera")
            .size(720, 560)
            .permissions(&["camera", "microphone"]),
    )?;
    app.run()
}
