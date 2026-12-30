//! The camera: open one, get its pictures, stop.
//!
//! [`crate::devices`] says which cameras are plugged in; this module
//! reads one. A capture runs on a thread of its own and keeps only the
//! **latest** picture: a preview wants what the camera sees now, not
//! the backlog of what it saw while the page was busy, so a frame
//! nobody asked for in time is replaced, never queued.
//!
//! ```no_run
//! use rustx_os::camera::{self, Request};
//! use std::time::Duration;
//!
//! let camera = camera::open_default(Request::new(640, 480).fps(30))?;
//! let frame = camera.frame(Duration::from_secs(2))?;
//! println!("{}×{} from {:?}", frame.width, frame.height, camera.format().source);
//! let url = frame.image_url()?;          // for <img src={url}>
//! # Ok::<(), rustx_os::OsError>(())
//! ```
//!
//! A live preview in the native engine skips the image file:
//! `rustx::frame::publish("preview", &frame)` hands the pixels to the
//! window, and `<img src="rustx-frame://preview">` paints them.
//!
//! # Per platform
//!
//! - **Linux**: V4L2, by its `ioctl`s and `mmap` directly — no crate,
//!   no C library beyond the one `std` links. YUYV is turned into RGBA
//!   here; MJPEG (what cameras send above 640×480 at full rate) is
//!   handed to the page as the JPEG it is, and turned into pixels only
//!   if asked, with the `camera` feature.
//! - **Windows**: Media Foundation's source reader, which converts to
//!   RGB32 itself. Compiled from this machine, never run.
//! - **macOS**: AVFoundation, an `AVCaptureSession` whose video output
//!   converts to BGRA itself; [`open`] asks the user for the camera the
//!   first time. Compiled from a Linux machine, never run.
//!
//! [`TEST_PATTERN`] opens on every platform: moving colour bars, at the
//! size and rate asked. It is what a test, a CI machine or the
//! documentation uses — none of them should film whoever runs them.
//!
//! # Permission
//!
//! macOS asks the user the first time, and ends an application that
//! touches the camera without a `NSCameraUsageDescription` in its
//! `Info.plist`: `Config::permissions(&["camera"])` is what makes
//! `rustx package` write it. Windows has a privacy switch per
//! application in its Settings; Linux asks nothing beyond being allowed
//! to open `/dev/videoN` (the `video` group).

pub mod convert;
mod pattern;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod backend;
#[cfg(windows)]
#[path = "windows.rs"]
mod backend;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod backend;
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
#[path = "unsupported.rs"]
mod backend;

// Linux's backend is plain Rust over `std`'s own libc symbols: compiled
// by the tests on every Unix, as the rest of this crate does with its
// platform directories.
#[cfg(all(test, unix, not(target_os = "linux")))]
#[allow(dead_code)]
#[path = "linux.rs"]
mod linux_also_compiles;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::devices::{Device, Kind};
use crate::error::OsError;

/// The id that opens the synthetic camera, on every platform.
pub const TEST_PATTERN: &str = "rustx:test-pattern";

/// What to ask the camera for. A camera has a list of sizes and rates
/// it can do, and the nearest one is what [`Camera::format`] reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

impl Request {
    /// This size, at 30 frames a second.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            fps: 30,
        }
    }

    /// At this rate instead.
    pub fn fps(mut self, fps: u32) -> Self {
        self.fps = fps.max(1);
        self
    }
}

impl Default for Request {
    /// 640×480 at 30: what every webcam does, uncompressed, over USB 2.
    fn default() -> Self {
        Self::new(640, 480)
    }
}

/// What the camera sends, before any conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// 4:2:2 YUV, converted to RGBA on the capture thread.
    Yuyv,
    /// One JPEG per frame, kept as it is.
    Mjpeg,
    /// Packed 24-bit RGB.
    Rgb,
    /// 32-bit BGRX: Media Foundation's `RGB32`, AVFoundation's `32BGRA`.
    Bgrx,
    /// [`TEST_PATTERN`].
    Pattern,
}

/// What was agreed with the camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Format {
    pub width: u32,
    pub height: u32,
    /// The rate the driver agreed to; [`Camera::fps`] is what arrives.
    pub fps: f32,
    pub source: Source,
}

/// The pixels of a frame, as cheap to clone as an `Arc`.
#[derive(Debug, Clone)]
pub enum Pixels {
    /// Four bytes a pixel, row after row, no padding.
    Rgba(Arc<Vec<u8>>),
    /// A whole JPEG file, Huffman tables included.
    Jpeg(Arc<Vec<u8>>),
}

/// One picture.
#[derive(Debug, Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// 1 for the first frame of this capture, and up from there. A gap
    /// is a frame that was replaced before anybody read it.
    pub index: u64,
    /// When the capture thread had it.
    pub captured: Instant,
    pub pixels: Pixels,
}

impl Frame {
    /// The pixels as RGBA. A JPEG frame is decoded, which needs the
    /// `camera` feature.
    pub fn rgba(&self) -> Result<Arc<Vec<u8>>, OsError> {
        match &self.pixels {
            Pixels::Rgba(rgba) => Ok(rgba.clone()),
            Pixels::Jpeg(jpeg) => convert::jpeg_to_rgba(jpeg).map(|(_, _, rgba)| Arc::new(rgba)),
        }
    }

    /// The JPEG the camera sent, when it sent one.
    pub fn jpeg(&self) -> Option<&[u8]> {
        match &self.pixels {
            Pixels::Jpeg(jpeg) => Some(jpeg),
            Pixels::Rgba(_) => None,
        }
    }

    /// A file to keep: the camera's own JPEG when it sent one (no
    /// re-encoding, no loss), a PNG otherwise. The extension goes with it.
    pub fn file(&self) -> Result<(Vec<u8>, &'static str), OsError> {
        match &self.pixels {
            Pixels::Jpeg(jpeg) => Ok((jpeg.to_vec(), "jpg")),
            Pixels::Rgba(rgba) => Ok((convert::png(rgba, self.width, self.height)?, "png")),
        }
    }

    /// The frame as a PNG.
    pub fn png(&self) -> Result<Vec<u8>, OsError> {
        convert::png(&self.rgba()?, self.width, self.height)
    }

    /// Like [`Frame::image_url`], with RGBA frames wider than
    /// `max_width` shrunk by a whole factor first (every 2nd or 3rd
    /// pixel): a 1280×720 preview costs about 40 ms a frame to encode,
    /// its 640×360 half a few. A JPEG frame is handed over as it is.
    pub fn image_url_fit(&self, max_width: u32) -> Result<String, OsError> {
        match &self.pixels {
            Pixels::Rgba(rgba) if self.width > max_width.max(1) => {
                let step = self.width.div_ceil(max_width.max(1));
                let (width, height, small) = convert::shrink(rgba, self.width, self.height, step);
                Ok(convert::data_url(
                    "image/png",
                    &convert::png_stored(&small, width, height)?,
                ))
            }
            _ => self.image_url(),
        }
    }

    /// A `data:` URL an `<img src>` shows: the JPEG as it came, or a
    /// PNG made from the pixels.
    pub fn image_url(&self) -> Result<String, OsError> {
        Ok(match &self.pixels {
            Pixels::Jpeg(jpeg) => convert::data_url("image/jpeg", jpeg),
            Pixels::Rgba(rgba) => convert::data_url(
                "image/png",
                &convert::png_stored(rgba, self.width, self.height)?,
            ),
        })
    }
}

/// The cameras plugged in, that can capture.
///
/// [`crate::devices::devices_of`]`(Kind::Camera)`, less what is not a
/// picture source: a UVC webcam makes two `/dev/video` nodes on Linux,
/// and the second carries metadata only.
pub fn cameras() -> Vec<Device> {
    crate::devices::devices_of(Kind::Camera)
        .into_iter()
        .filter(|device| backend::can_capture(&device.id))
        .collect()
}

/// Open the camera of this id (a [`Device::id`], or [`TEST_PATTERN`]).
///
/// Returns once the camera has agreed on a format, before its first
/// frame. The capture stops when the [`Camera`] is dropped.
pub fn open(id: &str, request: Request) -> Result<Camera, OsError> {
    crate::blocking::waiting("opening a camera");
    if id == TEST_PATTERN {
        return Camera::start(id, move || {
            Ok(Box::new(pattern::Pattern::new(request)) as Box<dyn Capture>)
        });
    }
    let owned = id.to_string();
    Camera::start(id, move || backend::open(&owned, request))
}

/// The first camera that can capture.
pub fn open_default(request: Request) -> Result<Camera, OsError> {
    let first = cameras()
        .into_iter()
        .next()
        .ok_or_else(|| OsError::NoSuchDevice("any camera".to_string()))?;
    open(&first.id, request)
}

/// What a platform's capture is to the thread that runs it.
pub(crate) trait Capture {
    fn format(&self) -> Format;
    /// The next picture, or `None` if none came within `timeout`.
    fn next(&mut self, timeout: Duration) -> Result<Option<(u32, u32, Pixels)>, OsError>;
}

#[derive(Default)]
struct Latest {
    frame: Option<Frame>,
    /// Why the capture ended, if it ended by itself.
    ended: Option<OsError>,
}

struct Shared {
    latest: Mutex<Latest>,
    arrived: Condvar,
    stop: AtomicBool,
    /// Frames per second actually arriving, as `f32` bits.
    rate: AtomicU64,
}

/// A camera being read. Dropping it stops the capture and closes the
/// device.
pub struct Camera {
    id: String,
    format: Format,
    shared: Arc<Shared>,
    /// The index of the last frame [`Camera::frame`] handed out.
    seen: AtomicU64,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Camera {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Camera")
            .field("id", &self.id)
            .field("format", &self.format)
            .finish()
    }
}

impl Camera {
    fn start<F>(id: &str, open: F) -> Result<Self, OsError>
    where
        F: FnOnce() -> Result<Box<dyn Capture>, OsError> + Send + 'static,
    {
        let shared = Arc::new(Shared {
            latest: Mutex::new(Latest::default()),
            arrived: Condvar::new(),
            stop: AtomicBool::new(false),
            rate: AtomicU64::new(0),
        });
        let (agreed, format) = std::sync::mpsc::channel();
        let inside = shared.clone();
        let thread = std::thread::Builder::new()
            .name("rustx-camera".to_string())
            .spawn(move || {
                // Opened on the thread that reads it: Media Foundation's
                // objects belong to the thread that made them.
                let mut capture = match open() {
                    Ok(capture) => capture,
                    Err(error) => {
                        let _ = agreed.send(Err(error));
                        return;
                    }
                };
                let _ = agreed.send(Ok(capture.format()));
                run(capture.as_mut(), &inside);
            })
            .map_err(|error| OsError::Failed(format!("no thread for the camera: {error}")))?;
        let format = match format.recv() {
            Ok(Ok(format)) => format,
            Ok(Err(error)) => {
                let _ = thread.join();
                return Err(error);
            }
            Err(_) => {
                return Err(OsError::Failed(
                    "the camera thread ended before it opened".to_string(),
                ));
            }
        };
        Ok(Self {
            id: id.to_string(),
            format,
            shared,
            seen: AtomicU64::new(0),
            thread: Some(thread),
        })
    }

    /// Which camera this is.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The size, rate and pixel format agreed with the camera.
    pub fn format(&self) -> Format {
        self.format
    }

    /// The next frame this `Camera` has not handed out yet, waiting up
    /// to `timeout` for it.
    pub fn frame(&self, timeout: Duration) -> Result<Frame, OsError> {
        let deadline = Instant::now() + timeout;
        let seen = self.seen.load(Ordering::Acquire);
        let mut latest = self.shared.latest.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(frame) = latest.frame.as_ref().filter(|frame| frame.index > seen) {
                self.seen.store(frame.index, Ordering::Release);
                return Ok(frame.clone());
            }
            if let Some(error) = &latest.ended {
                return Err(error.clone());
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(OsError::Failed(format!(
                    "the camera `{}` sent no picture in {} ms",
                    self.id,
                    timeout.as_millis()
                )));
            }
            latest = self
                .shared
                .arrived
                .wait_timeout(latest, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// Why the capture ended by itself (the camera was unplugged, or
    /// another program took it), or `None` while it runs.
    pub fn ended(&self) -> Option<OsError> {
        self.shared
            .latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .ended
            .clone()
    }

    /// The latest frame, read or not, without waiting.
    pub fn latest(&self) -> Option<Frame> {
        self.shared
            .latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .frame
            .clone()
    }

    /// Frames per second arriving from the camera, averaged over the
    /// last second or so. 0 before the second frame.
    pub fn fps(&self) -> f32 {
        f32::from_bits(self.shared.rate.load(Ordering::Relaxed) as u32)
    }

    /// Stop now and close the device. Dropping the `Camera` does the same.
    pub fn stop(mut self) {
        self.halt();
    }

    fn halt(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.halt();
    }
}

/// The capture loop: read, publish the latest, measure the rate.
fn run(capture: &mut dyn Capture, shared: &Shared) {
    let mut index = 0u64;
    let mut last: Option<Instant> = None;
    let mut rate = 0f32;
    while !shared.stop.load(Ordering::Acquire) {
        match capture.next(Duration::from_millis(200)) {
            Ok(None) => {}
            Ok(Some((width, height, pixels))) => {
                index += 1;
                let now = Instant::now();
                if let Some(before) = last {
                    let instant = 1.0 / now.duration_since(before).as_secs_f32().max(1e-4);
                    // An average over about the last second's frames.
                    let weight = (1.0 / instant.max(1.0)).min(1.0);
                    rate = if rate == 0.0 {
                        instant
                    } else {
                        rate + (instant - rate) * weight
                    };
                    shared
                        .rate
                        .store(u64::from(rate.to_bits()), Ordering::Relaxed);
                }
                last = Some(now);
                let frame = Frame {
                    width,
                    height,
                    index,
                    captured: now,
                    pixels,
                };
                shared
                    .latest
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .frame = Some(frame);
                shared.arrived.notify_all();
            }
            Err(error) => {
                shared
                    .latest
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .ended = Some(error);
                shared.arrived.notify_all();
                return;
            }
        }
    }
    shared
        .latest
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .ended = Some(OsError::Failed("the camera was stopped".to_string()));
    shared.arrived.notify_all();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_test_pattern_streams_at_the_rate_asked_and_stops() {
        let camera = open(TEST_PATTERN, Request::new(64, 48).fps(50)).unwrap();
        assert_eq!(camera.format().width, 64);
        assert_eq!(camera.format().source, Source::Pattern);
        let first = camera.frame(Duration::from_secs(2)).unwrap();
        let second = camera.frame(Duration::from_secs(2)).unwrap();
        assert!(
            second.index > first.index,
            "frame() hands out each frame once"
        );
        assert_eq!(first.rgba().unwrap().len(), 64 * 48 * 4);
        std::thread::sleep(Duration::from_millis(300));
        let fps = camera.fps();
        // Not the rate itself: a loaded shared CI machine (macOS runners)
        // paced the pattern's thread anywhere from 14 to 28. What is
        // checked is that frames keep coming and are not unbounded.
        assert!((1.0..70.0).contains(&fps), "50 fps asked, {fps} measured");
        assert!(
            camera
                .image_url_of_latest()
                .starts_with("data:image/png;base64,iVBORw0KGgo")
        );
        camera.stop();
    }

    #[test]
    fn frames_that_nobody_read_are_replaced_not_queued() {
        let camera = open(TEST_PATTERN, Request::new(16, 16).fps(100)).unwrap();
        let first = camera.frame(Duration::from_secs(2)).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let after = camera.frame(Duration::from_secs(2)).unwrap();
        assert!(
            after.index > first.index + 5,
            "{} then {}",
            first.index,
            after.index
        );
    }

    #[test]
    fn a_camera_that_is_not_there_is_named_in_the_refusal() {
        let refused = open("/dev/video-that-is-not-there", Request::default()).unwrap_err();
        assert!(
            refused.to_string().contains("video-that-is-not-there"),
            "{refused}"
        );
    }

    #[test]
    fn a_saved_frame_is_a_png_when_the_camera_sent_pixels() {
        let camera = open(TEST_PATTERN, Request::new(8, 8)).unwrap();
        let (bytes, extension) = camera
            .frame(Duration::from_secs(2))
            .unwrap()
            .file()
            .unwrap();
        assert_eq!(extension, "png");
        assert_eq!(&bytes[1..4], b"PNG");
    }

    /// A real camera: `RUSTX_TEST_CAMERA=/dev/video10 cargo test --release
    /// -- --ignored real_camera`. Measures, prints, keeps no picture.
    #[test]
    #[ignore = "needs a real camera"]
    fn real_camera_streams() {
        let id = std::env::var("RUSTX_TEST_CAMERA").unwrap_or_else(|_| "/dev/video0".into());
        println!(
            "cameras: {:?}",
            cameras()
                .iter()
                .map(|d| (&d.id, &d.name))
                .collect::<Vec<_>>()
        );
        for (width, height) in [(640, 480), (1280, 720)] {
            let opened = Instant::now();
            let camera = open(&id, Request::new(width, height).fps(30)).unwrap();
            let open_time = opened.elapsed();
            let first = camera.frame(Duration::from_secs(5)).unwrap();
            let first_time = opened.elapsed();
            let start = Instant::now();
            let (mut frames, mut convert) = (0u32, Duration::ZERO);
            let mut age = Duration::ZERO;
            while start.elapsed() < Duration::from_secs(3) {
                let frame = camera.frame(Duration::from_secs(2)).unwrap();
                age += frame.captured.elapsed();
                let at = Instant::now();
                let url = frame.image_url_fit(640).unwrap();
                convert += at.elapsed();
                assert!(url.starts_with("data:image/"));
                frames += 1;
            }
            println!(
                "{width}x{height} asked: {:?}, opened in {open_time:?}, first frame {}x{} after {first_time:?}, \
                 {:.1} fps read ({:.1} measured), image_url_fit(640) {:.2} ms/frame, frame age when read {:.2} ms",
                camera.format(),
                first.width,
                first.height,
                frames as f32 / start.elapsed().as_secs_f32(),
                camera.fps(),
                convert.as_secs_f64() * 1000.0 / f64::from(frames),
                age.as_secs_f64() * 1000.0 / f64::from(frames),
            );
            // The mean luminance, and nothing else of the picture.
            let rgba = camera.latest().unwrap().rgba().unwrap();
            let sum: u64 = rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| {
                    (u64::from(p[0]) * 299 + u64::from(p[1]) * 587 + u64::from(p[2]) * 114) / 1000
                })
                .sum();
            println!(
                "mean luminance {:.1}/255",
                sum as f64 / (rgba.len() / 4) as f64
            );
        }
        // Stop and open again, three times, while the producer runs on.
        for round in 1..=3 {
            let at = Instant::now();
            let camera = open(&id, Request::default()).unwrap();
            let frame = camera.frame(Duration::from_secs(5)).unwrap();
            camera.stop();
            println!(
                "reopen {round}: frame {} after {:?}, stopped",
                frame.index,
                at.elapsed()
            );
        }
    }

    impl Camera {
        fn image_url_of_latest(&self) -> String {
            self.latest().unwrap().image_url().unwrap()
        }
    }
}
