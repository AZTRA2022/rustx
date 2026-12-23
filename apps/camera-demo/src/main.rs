//! The webcam in a page, a microphone level meter, and a photo.
//!
//! ```text
//! app/page.rsx    the preview, the meter, the button
//! src/live.rs     the camera and the microphone, opened on the page's thread
//! ```
//!
//! With no camera plugged in (or on macOS, where reading one is not
//! written yet) the preview shows `rustx::os::camera::TEST_PATTERN`,
//! and says so. `RUSTX_CAMERA=<id>` picks a camera, `RUSTX_CAMERA=test`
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
            .size(720, 640)
            .permissions(&["camera", "microphone"]),
    )?;
    app.run()
}
