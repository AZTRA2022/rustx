//! For tests: the window's own way of painting (`crate::damage::Painter`,
//! only what changed since the last frame), with its parts put back into a
//! whole picture as the window's buffer keeps it, and the picture painted
//! from scratch to compare it with.

use blitz_dom::Document as _;

use crate::NativeDoc;
use crate::damage::{Painted, Painter};

/// The window's buffer, painted frame after frame as the window paints.
pub struct WindowPixels {
    painter: Painter,
    buffer: Vec<u8>,
    /// What the last frame painted: "nothing", "whole" or "part".
    pub last: &'static str,
}

impl Default for WindowPixels {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowPixels {
    pub fn new() -> Self {
        Self {
            painter: Painter::new(),
            buffer: Vec::new(),
            last: "nothing",
        }
    }

    /// Paint `doc`'s current frame into the buffer; its whole picture, RGBA.
    pub fn frame(&mut self, doc: &mut NativeDoc) -> &[u8] {
        let (w, h, scene) = scene_of(doc);
        self.buffer.resize((w * h * 4) as usize, 0);
        let painted = self.painter.paint(scene, w, h, 1, &mut self.buffer);
        self.last = match painted {
            Painted::Nothing => "nothing",
            Painted::Whole(_) => "whole",
            Painted::Part(r) => {
                let (x0, y0, rw) = (r.x0 as usize, r.y0 as usize, r.width() as usize);
                for (row, line) in self.painter.region.chunks_exact(rw * 4).enumerate() {
                    let at = ((y0 + row) * w as usize + x0) * 4;
                    self.buffer[at..at + rw * 4].copy_from_slice(line);
                }
                "part"
            }
        };
        &self.buffer
    }
}

/// `doc`'s current frame painted from scratch, RGBA.
pub fn whole(doc: &mut NativeDoc) -> Vec<u8> {
    let (w, h, scene) = scene_of(doc);
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    Painter::new().paint(scene, w, h, 0, &mut pixels);
    pixels
}

fn scene_of(doc: &mut NativeDoc) -> (u32, u32, anyrender::Scene) {
    let (w, h) = doc.inner().viewport().window_size;
    let scale = doc.inner().viewport().scale_f64();
    doc.inner_mut().resolve_at_frame_time();
    let mut inner = doc.inner_mut();
    let scene = crate::damage::record(w, h, |p| {
        blitz_paint::paint_scene(p, &mut inner, scale, w, h, 0, 0);
    });
    (w, h, scene)
}
