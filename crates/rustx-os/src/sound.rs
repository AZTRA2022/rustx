//! Sound: the machine's outputs and volume ([`crate::audio`], re-exported
//! here), and playing samples on an output.
//!
//! ```no_run
//! use rustx_os::sound;
//!
//! sound::set_volume(0.5)?;
//! let beep = sound::tone(880.0, 200, 48_000);
//! sound::play(beep, 48_000, 1)?.wait();
//! # Ok::<(), rustx_os::OsError>(())
//! ```
//!
//! Samples are `f32` in `-1.0..=1.0`, interleaved when there are several
//! channels. They are converted to what the output takes (its rate and
//! channel count) before playing. Decoding a file (WAV, MP3, Opus) is a
//! codec's job, a crate's: hand its samples here.
//!
//! # Feature
//!
//! Playing goes through `cpal` (ALSA on Linux, WASAPI on Windows,
//! CoreAudio on macOS), behind the `sound` feature, as the microphone is
//! behind `microphone`. Without it [`play`] refuses and names it; the
//! volume, the outputs, [`tone`] and [`fit`] are always there.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub use crate::audio::*;
use crate::error::OsError;

/// A sine of `hz` for `millis` milliseconds at `sample_rate`, mono, with
/// 5 ms fades so it does not click.
pub fn tone(hz: f32, millis: u32, sample_rate: u32) -> Vec<f32> {
    let n = (sample_rate as u64 * millis as u64 / 1000) as usize;
    let fade = (sample_rate as usize / 200).max(1).min(n / 2 + 1);
    (0..n)
        .map(|i| {
            let edge = (i.min(n - 1 - i) as f32 / fade as f32).min(1.0);
            0.5 * edge * (std::f32::consts::TAU * hz * i as f32 / sample_rate as f32).sin()
        })
        .collect()
}

/// `samples` (`from_channels` interleaved, at `from_rate`) as `to_channels`
/// at `to_rate`: linear interpolation in time; mono goes to every channel,
/// more channels to fewer are averaged, the same count stays.
pub fn fit(
    samples: &[f32],
    from_rate: u32,
    from_channels: u16,
    to_rate: u32,
    to_channels: u16,
) -> Vec<f32> {
    let (fc, tc) = (from_channels.max(1) as usize, to_channels.max(1) as usize);
    let frames = samples.len() / fc;
    if frames == 0 || from_rate == 0 || to_rate == 0 {
        return Vec::new();
    }
    let frame = |i: usize| &samples[i.min(frames - 1) * fc..i.min(frames - 1) * fc + fc];
    let out_frames = (frames as u64 * to_rate as u64 / from_rate as u64).max(1) as usize;
    let mut out = Vec::with_capacity(out_frames * tc);
    for o in 0..out_frames {
        let t = o as f64 * from_rate as f64 / to_rate as f64;
        let (i, k) = (t.floor() as usize, (t - t.floor()) as f32);
        let (a, b) = (frame(i), frame(i + 1));
        let at = |c: usize| a[c] * (1.0 - k) + b[c] * k;
        for c in 0..tc {
            out.push(if fc == tc {
                at(c)
            } else if fc == 1 {
                at(0)
            } else if tc == 1 {
                (0..fc).map(at).sum::<f32>() / fc as f32
            } else {
                at(c % fc)
            });
        }
    }
    out
}

/// Samples being played. Dropping it stops them; [`Playing::wait`] lets
/// them finish.
pub struct Playing {
    done: Arc<AtomicBool>,
    stop: Option<std::sync::mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl std::fmt::Debug for Playing {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Playing")
            .field("finished", &self.finished())
            .finish()
    }
}

impl Playing {
    /// Every sample has been handed to the output.
    pub fn finished(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }

    /// Block until they have been played.
    pub fn wait(mut self) {
        while !self.finished() {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // What the output still holds: one buffer.
        std::thread::sleep(std::time::Duration::from_millis(60));
        self.halt();
    }

    /// Stop now. Dropping the `Playing` does the same.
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

impl Drop for Playing {
    fn drop(&mut self) {
        self.halt();
    }
}

/// Play `samples` (`channels` interleaved, at `sample_rate`) on the
/// system's default output.
pub fn play(samples: Vec<f32>, sample_rate: u32, channels: u16) -> Result<Playing, OsError> {
    crate::blocking::waiting("opening the sound output");
    backend::play(samples, sample_rate, channels)
}

#[cfg(feature = "sound")]
mod backend {
    use super::{Playing, fit};
    use crate::error::OsError;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn said(error: impl std::fmt::Display) -> OsError {
        OsError::Platform(format!("the sound output: {error}"))
    }

    pub fn play(samples: Vec<f32>, rate: u32, channels: u16) -> Result<Playing, OsError> {
        let done = Arc::new(AtomicBool::new(false));
        let (opened, answer) = std::sync::mpsc::channel();
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let finished = done.clone();
        // The stream on a thread of its own, as the microphone's: it may
        // not leave the thread that made it.
        let thread = std::thread::Builder::new()
            .name("rustx-sound".to_string())
            .spawn(move || match start(samples, rate, channels, finished) {
                Ok(stream) => {
                    let _ = opened.send(Ok(()));
                    let _ = stopped.recv();
                    drop(stream);
                }
                Err(error) => {
                    let _ = opened.send(Err(error));
                }
            })
            .map_err(|e| OsError::Failed(format!("no thread for the sound: {e}")))?;
        answer.recv().map_err(|_| {
            OsError::Failed("the sound thread ended before it opened".to_string())
        })??;
        Ok(Playing {
            done,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    fn start(
        samples: Vec<f32>,
        rate: u32,
        channels: u16,
        done: Arc<AtomicBool>,
    ) -> Result<cpal::Stream, OsError> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or_else(|| OsError::NoSuchDevice("any sound output".to_string()))?;
        let config = device.default_output_config().map_err(said)?;
        let (out_rate, out_channels) = (config.sample_rate(), config.channels());
        let fitted = fit(&samples, rate, channels, out_rate, out_channels);
        let mut at = 0usize;
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_output_stream::<f32, _, _>(
                config.into(),
                move |out: &mut [f32], _| {
                    for slot in out.iter_mut() {
                        *slot = fitted.get(at).copied().unwrap_or(0.0);
                        at += 1;
                    }
                    if at >= fitted.len() {
                        done.store(true, Ordering::Release);
                    }
                },
                |_| {},
                None,
            ),
            cpal::SampleFormat::I16 => device.build_output_stream::<i16, _, _>(
                config.into(),
                move |out: &mut [i16], _| {
                    for slot in out.iter_mut() {
                        let v = fitted.get(at).copied().unwrap_or(0.0).clamp(-1.0, 1.0);
                        *slot = (v * i16::MAX as f32) as i16;
                        at += 1;
                    }
                    if at >= fitted.len() {
                        done.store(true, Ordering::Release);
                    }
                },
                |_| {},
                None,
            ),
            other => {
                return Err(OsError::Platform(format!(
                    "the sound output takes {other} samples, which are not written here"
                )));
            }
        }
        .map_err(said)?;
        stream.play().map_err(said)?;
        Ok(stream)
    }
}

#[cfg(not(feature = "sound"))]
mod backend {
    use super::Playing;
    use crate::error::OsError;

    pub fn play(_: Vec<f32>, _: u32, _: u16) -> Result<Playing, OsError> {
        Err(OsError::Failed(
            "playing sound needs the `sound` feature of rustx-os (cpal; on Linux it links libasound)"
                .to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_is_as_long_as_asked_and_starts_silent() {
        let t = tone(440.0, 100, 48_000);
        assert_eq!(t.len(), 4800);
        assert!(t[0].abs() < 1e-6 && t.iter().all(|s| s.abs() <= 0.5));
        assert!(t.iter().any(|s| *s > 0.45));
    }

    #[test]
    fn samples_are_fitted_to_the_output() {
        // Mono 2 frames to stereo, same rate: each channel the same.
        assert_eq!(fit(&[0.2, 0.4], 10, 1, 10, 2), vec![0.2, 0.2, 0.4, 0.4]);
        // Stereo to mono: averaged.
        assert_eq!(fit(&[0.2, 0.4, 1.0, 0.0], 10, 2, 10, 1), vec![0.3, 0.5]);
        // Twice the rate: twice the frames, the middle interpolated.
        let up = fit(&[0.0, 1.0], 10, 1, 20, 1);
        assert_eq!(up.len(), 4);
        assert!((up[1] - 0.5).abs() < 1e-6);
        assert!(fit(&[], 10, 1, 20, 1).is_empty());
    }

    #[cfg(not(feature = "sound"))]
    #[test]
    fn without_the_feature_playing_names_it() {
        let refused = play(vec![0.0], 48_000, 1).unwrap_err();
        assert!(refused.to_string().contains("`sound` feature"));
    }
}
