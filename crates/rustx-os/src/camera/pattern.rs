//! The synthetic camera: colour bars, a band that moves, and nothing
//! of whoever is in front of the machine.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{Capture, Format, Pixels, Request, Source};
use crate::error::OsError;

/// The eight bars of a test card, left to right.
const BARS: [[u8; 3]; 8] = [
    [235, 235, 235],
    [235, 235, 16],
    [16, 235, 235],
    [16, 235, 16],
    [235, 16, 235],
    [235, 16, 16],
    [16, 16, 235],
    [16, 16, 16],
];

pub struct Pattern {
    width: u32,
    height: u32,
    period: Duration,
    next: Instant,
    count: u64,
}

impl Pattern {
    pub fn new(request: Request) -> Self {
        Self {
            width: request.width.clamp(2, 7680),
            height: request.height.clamp(2, 4320),
            period: Duration::from_secs_f64(1.0 / f64::from(request.fps.max(1))),
            next: Instant::now(),
            count: 0,
        }
    }

    /// The picture for frame `count`.
    pub fn draw(width: u32, height: u32, count: u64) -> Vec<u8> {
        let (w, h) = (width as usize, height as usize);
        let mut rgba = vec![255u8; w * h * 4];
        // A white band that crosses the picture once every 2 s at 30 fps.
        let band = (count as usize * w / 60) % w;
        let band_width = (w / 24).max(1);
        for y in 0..h {
            for x in 0..w {
                let at = (y * w + x) * 4;
                let colour = if y > h * 3 / 4 {
                    // A grey ramp along the bottom quarter.
                    let grey = (x * 255 / w.max(1)) as u8;
                    [grey, grey, grey]
                } else if x >= band && x < band + band_width {
                    [255, 255, 255]
                } else {
                    BARS[x * BARS.len() / w]
                };
                rgba[at..at + 3].copy_from_slice(&colour);
            }
        }
        rgba
    }
}

impl Capture for Pattern {
    fn format(&self) -> Format {
        Format {
            width: self.width,
            height: self.height,
            fps: 1.0 / self.period.as_secs_f32(),
            source: Source::Pattern,
        }
    }

    fn next(&mut self, timeout: Duration) -> Result<Option<(u32, u32, Pixels)>, OsError> {
        let now = Instant::now();
        if self.next > now {
            let wait = self.next - now;
            if wait > timeout {
                std::thread::sleep(timeout);
                return Ok(None);
            }
            std::thread::sleep(wait);
        }
        // Keep the rate even when a frame was late, without a burst to
        // catch up: a late camera does not send two frames at once.
        self.next = (self.next + self.period).max(Instant::now());
        self.count += 1;
        let rgba = Self::draw(self.width, self.height, self.count);
        Ok(Some((
            self.width,
            self.height,
            Pixels::Rgba(Arc::new(rgba)),
        )))
    }
}
