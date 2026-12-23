//! The microphone: open one, read how loud it is, take its samples.
//!
//! [`crate::audio`] says which inputs exist and sets the machine's
//! volume; this module *listens*. The samples arrive on the audio
//! system's own thread, are mixed down to mono `f32` in `-1.0..=1.0`,
//! and wait in a bounded buffer for [`Microphone::take`]: a page that
//! only shows a level meter never reads them, and the buffer keeps the
//! last [`KEPT_SECONDS`] seconds instead of growing.
//!
//! ```no_run
//! use rustx_os::microphone;
//!
//! let mic = microphone::open_default()?;
//! std::thread::sleep(std::time::Duration::from_millis(200));
//! println!("{:.1} dBFS", microphone::decibels(mic.level()));
//! let samples: Vec<f32> = mic.take();   // mono, at mic.sample_rate()
//! # Ok::<(), rustx_os::OsError>(())
//! ```
//!
//! # Feature
//!
//! The capture is `cpal` (ALSA on Linux, WASAPI on Windows, CoreAudio
//! on macOS), behind the `microphone` feature: on Linux it links
//! `libasound`, which a program that never records should not need.
//! Without the feature [`microphones`] and [`open`] refuse and name it;
//! [`rms`], [`peak`] and [`decibels`] are plain arithmetic and are
//! always there.
//!
//! # Permission
//!
//! macOS asks the user the first time and ends an application whose
//! `Info.plist` has no `NSMicrophoneUsageDescription`:
//! `Config::permissions(&["microphone"])` makes `rustx package` write
//! it. Windows has a privacy switch per application; Linux asks nothing.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use crate::error::OsError;

/// How much of the signal [`Microphone::take`] can hand back at most.
pub const KEPT_SECONDS: usize = 10;

/// How much of the signal [`Microphone::level`] measures: 50 ms, what a
/// VU meter's needle integrates over (roughly).
pub const LEVEL_WINDOW_MS: usize = 50;

/// An input that can be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    /// What [`open`] takes back: the audio system's own id.
    pub id: String,
    /// What a person reads.
    pub name: String,
    pub default: bool,
}

/// The root mean square of a signal: its loudness, `0.0..=1.0` for a
/// signal in `-1.0..=1.0`. 0 for no samples.
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    (sum / samples.len() as f64).sqrt() as f32
}

/// The largest absolute sample.
pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |most, &s| most.max(s.abs()))
}

/// A level as dBFS: 0 for full scale, -6 for half, down to a floor of
/// -100 for silence (instead of minus infinity).
pub fn decibels(level: f32) -> f32 {
    if level <= 1e-5 {
        -100.0
    } else {
        (20.0 * level.log10()).max(-100.0)
    }
}

/// Interleaved frames of `channels` samples, mixed to mono.
pub fn to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return interleaved.to_vec();
    }
    interleaved
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

#[derive(Default)]
#[cfg_attr(not(feature = "microphone"), allow(dead_code))]
struct Heard {
    /// Everything not taken yet, at most `KEPT_SECONDS`.
    kept: VecDeque<f32>,
    /// The last `LEVEL_WINDOW_MS`, for the level, taken or not.
    recent: VecDeque<f32>,
    capacity: usize,
    window: usize,
    /// Why the stream ended, if it did.
    ended: Option<String>,
}

#[cfg_attr(not(feature = "microphone"), allow(dead_code))]
impl Heard {
    fn new(sample_rate: u32) -> Self {
        let rate = sample_rate as usize;
        Self {
            capacity: rate * KEPT_SECONDS,
            window: (rate * LEVEL_WINDOW_MS / 1000).max(1),
            ..Self::default()
        }
    }

    fn push(&mut self, mono: &[f32]) {
        for &sample in mono {
            if self.kept.len() == self.capacity {
                self.kept.pop_front();
            }
            self.kept.push_back(sample);
            if self.recent.len() == self.window {
                self.recent.pop_front();
            }
            self.recent.push_back(sample);
        }
    }
}

/// A microphone being listened to. Dropping it closes the stream.
pub struct Microphone {
    name: String,
    sample_rate: u32,
    channels: u16,
    heard: Arc<Mutex<Heard>>,
    /// Dropped to end the stream's thread.
    stop: Option<std::sync::mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl std::fmt::Debug for Microphone {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Microphone")
            .field("name", &self.name)
            .field("sample_rate", &self.sample_rate)
            .field("channels", &self.channels)
            .finish()
    }
}

impl Microphone {
    /// The input's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Samples per second of what [`Microphone::take`] returns.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// How many channels the input has (all mixed to one here).
    pub fn channels(&self) -> u16 {
        self.channels
    }

    fn heard(&self) -> std::sync::MutexGuard<'_, Heard> {
        self.heard.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The RMS of the last [`LEVEL_WINDOW_MS`] ms, `0.0..=1.0`.
    pub fn level(&self) -> f32 {
        let heard = self.heard();
        let (a, b) = heard.recent.as_slices();
        let sum: f64 = a
            .iter()
            .chain(b)
            .map(|&s| f64::from(s) * f64::from(s))
            .sum();
        let n = heard.recent.len();
        if n == 0 {
            0.0
        } else {
            (sum / n as f64).sqrt() as f32
        }
    }

    /// The loudest sample of the last [`LEVEL_WINDOW_MS`] ms.
    pub fn peak(&self) -> f32 {
        self.heard()
            .recent
            .iter()
            .fold(0.0f32, |most, &s| most.max(s.abs()))
    }

    /// Every mono sample heard since the last call (at most
    /// [`KEPT_SECONDS`] seconds' worth).
    pub fn take(&self) -> Vec<f32> {
        self.heard().kept.drain(..).collect()
    }

    /// Why the stream stopped by itself, if it did (unplugged, say).
    pub fn ended(&self) -> Option<String> {
        self.heard().ended.clone()
    }

    /// Close the stream now. Dropping the `Microphone` does the same.
    pub fn stop(mut self) {
        self.halt();
    }

    fn halt(&mut self) {
        self.stop.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        self.halt();
    }
}

/// The inputs that can be opened, the system's default first.
pub fn microphones() -> Result<Vec<Input>, OsError> {
    crate::blocking::waiting("the list of microphones");
    backend::inputs()
}

/// Open this input (an [`Input::id`]).
pub fn open(id: &str) -> Result<Microphone, OsError> {
    crate::blocking::waiting("opening a microphone");
    backend::open(Some(id))
}

/// Open the system's default input.
pub fn open_default() -> Result<Microphone, OsError> {
    crate::blocking::waiting("opening a microphone");
    backend::open(None)
}

#[cfg(feature = "microphone")]
mod backend {
    use super::{Heard, Input, Microphone, to_mono};
    use crate::error::OsError;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{FromSample, SizedSample};
    use std::sync::{Arc, Mutex};

    fn said(what: &str, error: impl std::fmt::Display) -> OsError {
        OsError::Platform(format!("{what}: {error}"))
    }

    fn name_of(device: &cpal::Device) -> String {
        device
            .description()
            .map(|d| d.name().to_string())
            .or_else(|_| device.id().map(|id| id.to_string()))
            .unwrap_or_else(|_| "microphone".to_string())
    }

    pub fn inputs() -> Result<Vec<Input>, OsError> {
        let host = cpal::default_host();
        let default = host
            .default_input_device()
            .and_then(|d| d.id().ok())
            .map(|id| id.to_string());
        let mut found: Vec<Input> = host
            .input_devices()
            .map_err(|e| said("the list of microphones", e))?
            .filter_map(|device| {
                let id = device.id().ok()?.to_string();
                Some(Input {
                    name: name_of(&device),
                    default: Some(&id) == default.as_ref(),
                    id,
                })
            })
            .collect();
        found.sort_by_key(|input| !input.default);
        Ok(found)
    }

    pub fn open(id: Option<&str>) -> Result<Microphone, OsError> {
        let id = id.map(str::to_string);
        let (opened, answer) = std::sync::mpsc::channel();
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        // The stream lives on a thread of its own: on some systems it
        // may not leave the thread that made it, and it must outlive
        // the call.
        let thread = std::thread::Builder::new()
            .name("rustx-microphone".to_string())
            .spawn(move || {
                let started = start(id.as_deref());
                match started {
                    Ok((stream, name, rate, channels, heard)) => {
                        let _ = opened.send(Ok((name, rate, channels, heard)));
                        // Until the `Microphone` is dropped (the sender goes).
                        let _ = stopped.recv();
                        drop(stream);
                    }
                    Err(error) => {
                        let _ = opened.send(Err(error));
                    }
                }
            })
            .map_err(|e| OsError::Failed(format!("no thread for the microphone: {e}")))?;
        let (name, sample_rate, channels, heard) = answer.recv().map_err(|_| {
            OsError::Failed("the microphone thread ended before it opened".to_string())
        })??;
        Ok(Microphone {
            name,
            sample_rate,
            channels,
            heard,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    type Started = (cpal::Stream, String, u32, u16, Arc<Mutex<Heard>>);

    fn start(id: Option<&str>) -> Result<Started, OsError> {
        let host = cpal::default_host();
        let device = match id {
            None => host
                .default_input_device()
                .ok_or_else(|| OsError::NoSuchDevice("any microphone".to_string()))?,
            Some(id) => {
                let parsed = id
                    .parse()
                    .map_err(|_| OsError::NoSuchDevice(id.to_string()))?;
                host.device_by_id(&parsed)
                    .ok_or_else(|| OsError::NoSuchDevice(id.to_string()))?
            }
        };
        let name = name_of(&device);
        let config = device
            .default_input_config()
            .map_err(|e| said(&format!("the microphone {name}"), e))?;
        let rate = config.sample_rate();
        let channels = config.channels();
        let heard = Arc::new(Mutex::new(Heard::new(rate)));
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => build::<f32>(&device, config.into(), channels, &heard),
            cpal::SampleFormat::I16 => build::<i16>(&device, config.into(), channels, &heard),
            cpal::SampleFormat::I32 => build::<i32>(&device, config.into(), channels, &heard),
            cpal::SampleFormat::U16 => build::<u16>(&device, config.into(), channels, &heard),
            cpal::SampleFormat::U8 => build::<u8>(&device, config.into(), channels, &heard),
            cpal::SampleFormat::I8 => build::<i8>(&device, config.into(), channels, &heard),
            other => {
                return Err(OsError::Platform(format!(
                    "the microphone {name} sends {other} samples, which are not read here"
                )));
            }
        }
        .map_err(|e| said(&format!("the microphone {name}"), e))?;
        stream
            .play()
            .map_err(|e| said(&format!("the microphone {name}"), e))?;
        Ok((stream, name, rate, channels, heard))
    }

    fn build<T>(
        device: &cpal::Device,
        config: cpal::StreamConfig,
        channels: u16,
        heard: &Arc<Mutex<Heard>>,
    ) -> Result<cpal::Stream, cpal::Error>
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        let into = heard.clone();
        let ended = heard.clone();
        device.build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _| {
                let floats: Vec<f32> = data.iter().map(|s| s.to_sample::<f32>()).collect();
                let mono = to_mono(&floats, usize::from(channels));
                into.lock().unwrap_or_else(|e| e.into_inner()).push(&mono);
            },
            move |error| {
                ended.lock().unwrap_or_else(|e| e.into_inner()).ended = Some(error.to_string());
            },
            None,
        )
    }
}

#[cfg(not(feature = "microphone"))]
mod backend {
    use super::{Input, Microphone};
    use crate::error::OsError;

    fn refused() -> OsError {
        OsError::Failed(
            "listening to a microphone needs the `microphone` feature of rustx-os \
             (cpal; on Linux it links libasound)"
                .to_string(),
        )
    }

    pub fn inputs() -> Result<Vec<Input>, OsError> {
        Err(refused())
    }

    pub fn open(_id: Option<&str>) -> Result<Microphone, OsError> {
        Err(refused())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rms_of_known_signals() {
        assert_eq!(rms(&[]), 0.0);
        assert_eq!(rms(&[0.0; 64]), 0.0);
        assert!((rms(&[0.5, -0.5, 0.5, -0.5]) - 0.5).abs() < 1e-6);
        // A full-scale sine: 1/√2.
        let sine: Vec<f32> = (0..4800)
            .map(|i| (i as f32 * std::f32::consts::TAU / 48.0).sin())
            .collect();
        assert!(
            (rms(&sine) - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3,
            "{}",
            rms(&sine)
        );
        assert!((peak(&sine) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn decibels_of_full_scale_half_and_silence() {
        assert!(decibels(1.0).abs() < 1e-4);
        assert!((decibels(0.5) + 6.0206).abs() < 1e-3);
        assert_eq!(decibels(0.0), -100.0);
    }

    #[test]
    fn stereo_is_mixed_to_mono() {
        assert_eq!(to_mono(&[1.0, 0.0, 0.5, 0.5], 2), [0.5, 0.5]);
        assert_eq!(to_mono(&[0.25, 0.75], 1), [0.25, 0.75]);
    }

    #[test]
    fn what_is_kept_is_bounded_and_the_level_window_slides() {
        let mut heard = Heard::new(1000);
        assert_eq!(heard.window, 50);
        heard.push(&vec![1.0; 20_000]);
        assert_eq!(heard.kept.len(), 1000 * KEPT_SECONDS);
        heard.push(&[0.0; 50]);
        assert_eq!(heard.recent.len(), 50);
        assert!(
            heard.recent.iter().all(|&s| s == 0.0),
            "the window holds the last 50 ms only"
        );
    }

    /// The machine's real default input: `cargo test --features
    /// microphone -- --ignored hears`. Prints, keeps nothing.
    #[cfg(feature = "microphone")]
    #[test]
    #[ignore = "needs a real microphone"]
    fn the_default_microphone_hears() {
        for input in microphones().unwrap() {
            println!(
                "input: {} ({}){}",
                input.name,
                input.id,
                if input.default { " default" } else { "" }
            );
        }
        let opened = std::time::Instant::now();
        let mic = open_default().unwrap();
        println!(
            "opened {} at {} Hz, {} ch in {:?}",
            mic.name(),
            mic.sample_rate(),
            mic.channels(),
            opened.elapsed()
        );
        let first = std::time::Instant::now();
        while mic.heard().kept.is_empty() && first.elapsed() < std::time::Duration::from_secs(3) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        println!("first samples after {:?}", first.elapsed());
        std::thread::sleep(std::time::Duration::from_millis(500));
        let samples = mic.take();
        println!(
            "{} samples in ~0.5 s, level {:.1} dBFS, rms(all) {:.4}, peak {:.4}",
            samples.len(),
            decibels(mic.level()),
            rms(&samples),
            peak(&samples)
        );
        assert!(!samples.is_empty(), "no samples: {:?}", mic.ended());
    }

    #[cfg(not(feature = "microphone"))]
    #[test]
    fn without_the_feature_the_refusal_names_it() {
        let said = open_default().unwrap_err().to_string();
        assert!(said.contains("`microphone` feature"), "{said}");
    }
}
