//! The camera and the microphone, for the page.
//!
//! Opened by the page's `task`, on its thread, and closed when it ends:
//! leaving the page stops the capture.

use std::sync::Mutex;
use std::time::Duration;

use rustx::os::camera::{self, Camera, Frame, Request};
use rustx::os::microphone::{self, Microphone};

/// The name the preview's pixels are published under (`rustx::frame`).
pub const PREVIEW: &str = "preview";

/// The last frame shown, for the photo button.
static SHOWN: Mutex<Option<Frame>> = Mutex::new(None);

pub struct Live {
    pub camera: Camera,
    pub microphone: Option<Microphone>,
    /// What the page says above the preview.
    pub describe: String,
}

impl Live {
    pub fn start() -> Live {
        // 60 asked: a camera that cannot gives its fastest. `RUSTX_CAMERA_FPS`
        // asks another rate.
        let fps = std::env::var("RUSTX_CAMERA_FPS")
            .ok()
            .and_then(|f| f.parse().ok())
            .unwrap_or(60);
        let request = Request::new(1280, 720).fps(fps);
        let chosen = std::env::var("RUSTX_CAMERA").ok();
        let (camera, why) = match chosen.as_deref() {
            Some("test") => (camera::open(camera::TEST_PATTERN, request), None),
            Some(id) => (camera::open(id, request), None),
            None => match camera::open_default(request) {
                Ok(camera) => (Ok(camera), None),
                Err(error) => (
                    camera::open(camera::TEST_PATTERN, request),
                    Some(error.to_string()),
                ),
            },
        };
        let camera =
            camera.unwrap_or_else(|error| panic!("not even the test pattern opened: {error}"));
        let format = camera.format();
        let mut describe = if camera.id() == camera::TEST_PATTERN {
            format!(
                "Test pattern {}×{}{}",
                format.width,
                format.height,
                why.map(|w| format!(" — no camera: {w}"))
                    .unwrap_or_default()
            )
        } else {
            format!(
                "{} — {}×{} {:?} at {:.0} fps",
                camera.id(),
                format.width,
                format.height,
                format.source,
                format.fps
            )
        };
        // `RUSTX_MICROPHONE=none`: no microphone (a screenshot, a test).
        let wanted = std::env::var("RUSTX_MICROPHONE").map_or(true, |v| v != "none");
        let opened = if wanted {
            microphone::open_default()
        } else {
            Err(rustx::OsError::Failed("turned off".to_string()))
        };
        let microphone = match opened {
            Ok(mic) => {
                describe.push_str(&format!(
                    " · mic: {} ({} Hz)",
                    mic.name(),
                    mic.sample_rate()
                ));
                Some(mic)
            }
            Err(error) => {
                describe.push_str(&format!(" · no microphone: {error}"));
                None
            }
        };
        Live {
            camera,
            microphone,
            describe,
        }
    }

    /// Wait for the next frame and hand its pixels to the window, under
    /// [`PREVIEW`]: no picture is encoded, the page's `<img>` paints them
    /// as they are. Whether a frame came.
    pub fn show_next(&self) -> bool {
        let Ok(frame) = self.camera.frame(Duration::from_millis(500)) else {
            return false;
        };
        if rustx::frame::publish(PREVIEW, &frame).is_err() {
            return false;
        }
        *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(frame);
        true
    }

    /// The microphone's level, 0 to 1, on a dB scale (-60 dBFS is 0).
    pub fn level(&self) -> f32 {
        let Some(mic) = &self.microphone else {
            return 0.0;
        };
        // Nobody reads the samples here: drop them so they do not pile up.
        let _ = mic.take();
        ((microphone::decibels(mic.level()) + 60.0) / 60.0).clamp(0.0, 1.0)
    }
}

/// Keep the frame on screen in the application's data folder.
pub fn photo() -> Result<String, rustx::OsError> {
    let frame = SHOWN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or_else(|| rustx::OsError::Failed("no picture yet".to_string()))?;
    let (bytes, extension) = frame.file()?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let name = format!("photo-{stamp}.{extension}");
    rustx::data::write(&name, &bytes)?;
    Ok(rustx::data::path(&name)?.display().to_string())
}
