//! Recording the screen: raw frames, one after the other, at a rate.
//!
//! The same shape as [`crate::camera::Camera`]: [`start`] opens the
//! capture on its own thread, [`Recording::frame`] waits for the next
//! picture, [`Recording::latest`] takes the newest without waiting, and
//! dropping the [`Recording`] (or [`Recording::stop`]) ends it.
//!
//! # Raw frames only
//!
//! Each [`Frame`] is BGRA, four bytes a pixel, no padding — the layout
//! of [`crate::capture`]'s images. Turning frames into a video file is
//! the application's choice of encoder (`openh264`, `rav1e`, a pipe into
//! `ffmpeg`), not this crate's.
//!
//! # Per platform
//!
//! - Linux X11: the MIT-SHM connection and segment kept by
//!   `linux/capture.rs`, read once per tick. `GetImage` when MIT-SHM is
//!   missing. Tested.
//! - Linux Wayland: refused. The ScreenCast portal hands out a PipeWire
//!   stream, and reading it needs the `pipewire` crate and its C library;
//!   that is not in this crate.
//! - Windows: DXGI Desktop Duplication of the primary monitor.
//!   Type-checked, not yet run.
//! - macOS: `CGDisplayStream` of the main display (deprecated since
//!   macOS 14 in favour of ScreenCaptureKit, still present). Needs the
//!   Screen Recording permission. Type-checked, not yet run.
//!
//! # Pacing
//!
//! Ticks are at `start + n × period`. A capture that takes longer than a
//! period skips the ticks it missed instead of catching up in a burst:
//! a slow machine records fewer frames, never a pile of stale ones.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::clipboard::Image;
use crate::error::OsError;
use crate::screen::Area;

/// What to record.
///
/// ```
/// use rustx_os::{record, screen::Area};
/// let request = record::Request::screen().area(Area::between(0, 0, 1280, 720)).fps(60);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    /// A rectangle of the desktop, in screen coordinates; `None` is the
    /// whole screen.
    pub area: Option<Area>,
    /// Frames per second asked for, 1 to 240.
    pub fps: u32,
}

impl Request {
    /// The whole screen at 30 frames a second.
    ///
    /// ```
    /// let request = rustx_os::record::Request::screen();
    /// assert_eq!(request.fps, 30);
    /// ```
    pub fn screen() -> Self {
        Self {
            area: None,
            fps: 30,
        }
    }

    /// Only this rectangle.
    ///
    /// ```
    /// let request = rustx_os::record::Request::screen().area(rustx_os::screen::Area::between(100, 100, 740, 580));
    /// ```
    pub fn area(mut self, area: Area) -> Self {
        self.area = Some(area);
        self
    }

    /// At this rate instead.
    ///
    /// ```
    /// let request = rustx_os::record::Request::screen().fps(15);
    /// ```
    pub fn fps(mut self, fps: u32) -> Self {
        self.fps = fps.clamp(1, 240);
        self
    }
}

impl Default for Request {
    fn default() -> Self {
        Self::screen()
    }
}

/// One picture of the screen.
///
/// ```no_run
/// let recording = rustx_os::record::start(rustx_os::record::Request::screen())?;
/// let frame = recording.frame(std::time::Duration::from_secs(1))?;
/// println!("frame {} is {}×{}", frame.index, frame.width, frame.height);
/// # Ok::<(), rustx_os::OsError>(())
/// ```
#[derive(Debug, Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// 1 for the first frame, and up from there. A gap is a frame that
    /// was replaced before anybody read it.
    pub index: u64,
    /// When the recording thread had it.
    pub captured: Instant,
    /// Four bytes a pixel, B G R A, row after row, no padding.
    pub bgra: Arc<Vec<u8>>,
}

/// One platform's way of taking the next picture. Made and used on the
/// recording thread only.
pub(crate) trait Grab {
    fn grab(&mut self) -> Result<Image, OsError>;
}

/// Start recording.
///
/// ```no_run
/// // rustx::os::record::start(…) in an application (`rustx::record(…)` is the Value builder)
/// let recording = rustx_os::record::start(rustx_os::record::Request::screen().fps(30))?;
/// while let Ok(frame) = recording.frame(std::time::Duration::from_millis(500)) {
///     // frame.bgra: four bytes a pixel
///     # break;
/// }
/// recording.stop();
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn start(request: Request) -> Result<Recording, OsError> {
    if let Some(area) = request.area
        && (area.width <= 0 || area.height <= 0)
    {
        return Err(OsError::Platform(format!(
            "a recording of {}×{} is not an image",
            area.width, area.height
        )));
    }
    let area = request.area;
    Recording::start(request.fps, move || crate::platform::record::open(area))
}

#[derive(Default)]
struct Latest {
    frame: Option<Frame>,
    /// Why the recording ended on its own, if it did.
    ended: Option<OsError>,
}

struct Shared {
    latest: Mutex<Latest>,
    arrived: Condvar,
    stop: AtomicBool,
    /// Frames delivered so far.
    count: AtomicU64,
}

/// A recording in progress. Dropping it stops the recording.
///
/// ```no_run
/// let recording = rustx_os::record::start(rustx_os::record::Request::screen())?;
/// println!("{:.1} fps of {}", recording.fps(), recording.fps_requested());
/// recording.stop();
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub struct Recording {
    fps: u32,
    shared: Arc<Shared>,
    seen: AtomicU64,
    started: Instant,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Recording {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Recording")
            .field("fps", &self.fps)
            .finish()
    }
}

impl Recording {
    pub(crate) fn start<F>(fps: u32, open: F) -> Result<Self, OsError>
    where
        F: FnOnce() -> Result<Box<dyn Grab>, OsError> + Send + 'static,
    {
        let fps = fps.clamp(1, 240);
        let shared = Arc::new(Shared {
            latest: Mutex::new(Latest::default()),
            arrived: Condvar::new(),
            stop: AtomicBool::new(false),
            count: AtomicU64::new(0),
        });
        let (opened, answer) = std::sync::mpsc::channel();
        let inside = shared.clone();
        let thread = std::thread::Builder::new()
            .name("rustx-record".to_string())
            .spawn(move || {
                // Opened on the thread that reads it: D3D11 and the X11
                // segment stay with one thread.
                let mut grab = match open() {
                    Ok(grab) => grab,
                    Err(error) => {
                        let _ = opened.send(Err(error));
                        return;
                    }
                };
                let _ = opened.send(Ok(()));
                run(grab.as_mut(), fps, &inside);
            })
            .map_err(|error| OsError::Failed(format!("no thread for the recording: {error}")))?;
        match answer.recv() {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                let _ = thread.join();
                return Err(error);
            }
            Err(_) => {
                return Err(OsError::Failed(
                    "the recording thread ended before it opened".to_string(),
                ));
            }
        }
        Ok(Self {
            fps,
            shared,
            seen: AtomicU64::new(0),
            started: Instant::now(),
            thread: Some(thread),
        })
    }

    /// The rate asked for, after clamping.
    ///
    /// ```no_run
    /// let recording = rustx_os::record::start(rustx_os::record::Request::screen().fps(24))?;
    /// assert_eq!(recording.fps_requested(), 24);
    /// # Ok::<(), rustx_os::OsError>(())
    /// ```
    pub fn fps_requested(&self) -> u32 {
        self.fps
    }

    /// Frames per second delivered since the start.
    ///
    /// ```no_run
    /// let recording = rustx_os::record::start(rustx_os::record::Request::screen())?;
    /// let measured = recording.fps();
    /// # Ok::<(), rustx_os::OsError>(())
    /// ```
    pub fn fps(&self) -> f32 {
        let count = self.shared.count.load(Ordering::Relaxed) as f32;
        count / self.started.elapsed().as_secs_f32().max(1e-3)
    }

    /// The next frame this `Recording` has not handed out yet, waiting
    /// up to `timeout` for it.
    ///
    /// ```no_run
    /// let recording = rustx_os::record::start(rustx_os::record::Request::screen())?;
    /// let next = recording.frame(std::time::Duration::from_millis(100))?;
    /// # Ok::<(), rustx_os::OsError>(())
    /// ```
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
                    "the screen recording delivered no frame in {} ms",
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

    /// The newest frame, read or not, without waiting.
    ///
    /// ```no_run
    /// let recording = rustx_os::record::start(rustx_os::record::Request::screen())?;
    /// if let Some(frame) = recording.latest() { /* draw it */ }
    /// # Ok::<(), rustx_os::OsError>(())
    /// ```
    pub fn latest(&self) -> Option<Frame> {
        self.shared
            .latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .frame
            .clone()
    }

    /// Stop now. Dropping the `Recording` does the same.
    ///
    /// ```no_run
    /// let recording = rustx_os::record::start(rustx_os::record::Request::screen())?;
    /// recording.stop();
    /// # Ok::<(), rustx_os::OsError>(())
    /// ```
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

impl Drop for Recording {
    fn drop(&mut self) {
        self.halt();
    }
}

/// The part of `area` (desktop coordinates) that is on this screen, in
/// the screen's own coordinates: `(x, y, width, height)`.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) fn crop(
    area: Option<Area>,
    origin: (i32, i32),
    size: (u32, u32),
) -> Result<(u32, u32, u32, u32), OsError> {
    let Some(area) = area else {
        return Ok((0, 0, size.0, size.1));
    };
    let left = (area.x - origin.0).clamp(0, size.0 as i32);
    let top = (area.y - origin.1).clamp(0, size.1 as i32);
    let right = (area.x + area.width - origin.0).clamp(0, size.0 as i32);
    let bottom = (area.y + area.height - origin.1).clamp(0, size.1 as i32);
    if right <= left || bottom <= top {
        return Err(OsError::Platform(
            "the rectangle to record is not on the screen being recorded".to_string(),
        ));
    }
    Ok((
        left as u32,
        top as u32,
        (right - left) as u32,
        (bottom - top) as u32,
    ))
}

/// The tick after `now`: the first `start + n × period` strictly later
/// than the tick `done`, and not earlier than `now`. Missed ticks are
/// skipped, never made up.
pub(crate) fn next_tick(start: Instant, period: Duration, done: u64, now: Instant) -> u64 {
    let elapsed = now.saturating_duration_since(start).as_nanos();
    let period = period.as_nanos().max(1);
    let due = elapsed.div_ceil(period) as u64;
    due.max(done + 1)
}

fn run(grab: &mut dyn Grab, fps: u32, shared: &Shared) {
    let period = Duration::from_nanos(1_000_000_000 / u64::from(fps.max(1)));
    let start = Instant::now();
    let mut tick = 0u64;
    let mut index = 0u64;
    while !shared.stop.load(Ordering::Acquire) {
        let image = match grab.grab() {
            Ok(image) => image,
            Err(error) => {
                shared
                    .latest
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .ended = Some(error);
                shared.arrived.notify_all();
                return;
            }
        };
        index += 1;
        let frame = Frame {
            width: image.width,
            height: image.height,
            index,
            captured: Instant::now(),
            bgra: Arc::new(image.bgra),
        };
        shared
            .latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .frame = Some(frame);
        shared.count.fetch_add(1, Ordering::Relaxed);
        shared.arrived.notify_all();
        tick = next_tick(start, period, tick, Instant::now());
        let at = start + period * (tick as u32);
        // Short naps, so that `stop` is answered within 50 ms even at 1 fps.
        loop {
            if shared.stop.load(Ordering::Acquire) {
                return;
            }
            let left = at.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            std::thread::sleep(left.min(Duration::from_millis(50)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        took: Duration,
        calls: Arc<AtomicU64>,
        fail_after: Option<u64>,
    }

    impl Grab for Fake {
        fn grab(&mut self) -> Result<Image, OsError> {
            let n = self.calls.fetch_add(1, Ordering::Relaxed) + 1;
            if self.fail_after.is_some_and(|limit| n > limit) {
                return Err(OsError::Platform("the display went away".to_string()));
            }
            std::thread::sleep(self.took);
            Ok(Image {
                width: 2,
                height: 1,
                bgra: vec![0; 8],
            })
        }
    }

    fn fake(
        took: Duration,
        fail_after: Option<u64>,
    ) -> (
        Arc<AtomicU64>,
        impl FnOnce() -> Result<Box<dyn Grab>, OsError> + Send,
    ) {
        let calls = Arc::new(AtomicU64::new(0));
        let inside = calls.clone();
        (calls, move || {
            Ok(Box::new(Fake {
                took,
                calls: inside,
                fail_after,
            }) as Box<dyn Grab>)
        })
    }

    #[test]
    fn a_rectangle_is_cut_to_the_screen_it_is_on() {
        let whole = crop(None, (0, 0), (1920, 1080)).expect("whole");
        assert_eq!(whole, (0, 0, 1920, 1080));
        let half_off = Area {
            x: -100,
            y: 1000,
            width: 300,
            height: 300,
        };
        assert_eq!(
            crop(Some(half_off), (0, 0), (1920, 1080)).expect("cut"),
            (0, 1000, 200, 80)
        );
        let elsewhere = Area {
            x: 3000,
            y: 0,
            width: 10,
            height: 10,
        };
        assert!(crop(Some(elsewhere), (0, 0), (1920, 1080)).is_err());
    }

    #[test]
    fn the_next_tick_skips_what_was_missed_and_never_repeats() {
        let start = Instant::now();
        let period = Duration::from_millis(100);
        assert_eq!(next_tick(start, period, 0, start), 1);
        assert_eq!(
            next_tick(start, period, 0, start + Duration::from_millis(30)),
            1
        );
        // 350 ms in: ticks 1, 2 and 3 are gone; the next is 4, not 1.
        assert_eq!(
            next_tick(start, period, 0, start + Duration::from_millis(350)),
            4
        );
        // Exactly on a tick that was already done: the one after.
        assert_eq!(
            next_tick(start, period, 2, start + Duration::from_millis(200)),
            3
        );
    }

    #[test]
    fn one_second_at_ten_fps_is_about_ten_frames() {
        let (calls, open) = fake(Duration::ZERO, None);
        let recording = Recording::start(10, open).expect("started");
        std::thread::sleep(Duration::from_millis(1000));
        recording.stop();
        let n = calls.load(Ordering::Relaxed);
        assert!((6..=12).contains(&n), "{n} frames in one second at 10 fps");
    }

    #[test]
    fn a_slow_capture_records_fewer_frames_not_a_burst() {
        // 120 ms a capture at 20 fps (50 ms): at most one in 120 ms.
        let (calls, open) = fake(Duration::from_millis(120), None);
        let started = std::time::Instant::now();
        let recording = Recording::start(20, open).expect("started");
        std::thread::sleep(Duration::from_millis(1000));
        recording.stop();
        let n = calls.load(Ordering::Relaxed);
        // What is checked is that no burst makes up for the slow captures:
        // never more than one per 120 ms of what really elapsed. A loaded
        // runner (macOS CI) may give fewer, which is not a failure.
        let most = (started.elapsed().as_millis() / 120) as u64 + 1;
        assert!(
            (1..=most).contains(&n),
            "{n} frames from a 120 ms capture, at most {most}"
        );
    }

    #[test]
    fn frames_are_handed_out_once_in_order() {
        let (_, open) = fake(Duration::ZERO, None);
        let recording = Recording::start(50, open).expect("started");
        let first = recording.frame(Duration::from_secs(2)).expect("a frame");
        let second = recording.frame(Duration::from_secs(2)).expect("a frame");
        assert!(second.index > first.index);
        assert_eq!((first.width, first.height, first.bgra.len()), (2, 1, 8));
    }

    #[test]
    fn a_capture_that_fails_ends_the_recording_with_its_reason() {
        let (_, open) = fake(Duration::ZERO, Some(1));
        let recording = Recording::start(30, open).expect("started");
        let _ = recording
            .frame(Duration::from_secs(2))
            .expect("the first frame");
        let said = recording.frame(Duration::from_secs(2)).expect_err("ended");
        assert!(said.to_string().contains("went away"), "got {said}");
    }

    #[test]
    fn a_platform_that_cannot_open_refuses_at_start() {
        let refused = Recording::start(30, || Err(OsError::Unsupported("recording here")));
        assert!(refused.is_err());
    }

    #[test]
    fn an_empty_rectangle_is_refused_before_anything_is_opened() {
        let flat = Area {
            x: 0,
            y: 0,
            width: 0,
            height: 10,
        };
        assert!(start(Request::screen().area(flat)).is_err());
    }

    #[test]
    fn the_rate_is_kept_between_one_and_two_hundred_forty() {
        assert_eq!(Request::screen().fps(0).fps, 1);
        assert_eq!(Request::screen().fps(1000).fps, 240);
    }

    /// The real thing, on this machine's X server: at 10 fps, five frames
    /// of the screen's size keep coming. Skipped without an X11
    /// `$DISPLAY`. Not a rate: with the other tests running, one second
    /// gave fewer than five (1 run in 5 here), so the wait is generous.
    #[cfg(target_os = "linux")]
    #[test]
    fn linux_x11_records_frames_of_the_screen() {
        let set = |name: &str| std::env::var(name).is_ok_and(|value| !value.is_empty());
        if !set("DISPLAY") || set("WAYLAND_DISPLAY") {
            eprintln!("skipped: no X11 display");
            return;
        }
        let recording = start(Request::screen().fps(10)).expect("recording starts");
        let started = Instant::now();
        let mut frames = Vec::new();
        while frames.len() < 5 && started.elapsed() < Duration::from_secs(10) {
            if let Ok(frame) = recording.frame(Duration::from_millis(500)) {
                frames.push(frame);
            }
        }
        recording.stop();
        assert!(frames.len() >= 5, "{} frames in ten seconds", frames.len());
        let first = &frames[0];
        assert!(first.width > 0 && first.height > 0);
        assert_eq!(
            first.bgra.len(),
            first.width as usize * first.height as usize * 4
        );
        assert!(
            frames
                .iter()
                .all(|f| (f.width, f.height) == (first.width, first.height))
        );
        eprintln!(
            "X11 recording: {} frames of {}×{} in {:?}, shared memory: {}",
            frames.len(),
            first.width,
            first.height,
            started.elapsed(),
            crate::capture::shared_memory()
        );
    }
}
