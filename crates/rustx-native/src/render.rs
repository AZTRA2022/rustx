//! Pixels to the window with one buffer: Vello CPU paints straight into the
//! window system's buffer (softbuffer), and the bytes are put in the order
//! the window wants in place. `anyrender_vello_cpu`'s own window renderer
//! keeps a second, full-window `Vec` for that copy.
//!
//! Only what changed since the last frame is painted and presented
//! (`crate::damage`): the buffer keeps the rest from the frame before.

use std::{num::NonZero, sync::Arc};

use anyrender::{RenderContext, Scene, WindowHandle, WindowRenderer};
use softbuffer::{Context, Surface};

use crate::damage::{Painted, Painter};

struct Active {
    // Dropped before the window handle below.
    _context: Context<Arc<dyn WindowHandle>>,
    surface: Surface<Arc<dyn WindowHandle>, Arc<dyn WindowHandle>>,
}

pub struct LeanRenderer {
    active: Option<Active>,
    _window: Option<Arc<dyn WindowHandle>>,
    painter: Painter,
    width: u32,
    height: u32,
}

impl LeanRenderer {
    pub fn new() -> Self {
        Self {
            active: None,
            _window: None,
            painter: Painter::new(),
            width: 0,
            height: 0,
        }
    }
}

impl RenderContext for LeanRenderer {}

impl WindowRenderer for LeanRenderer {
    type ScenePainter<'a>
        = Scene
    where
        Self: 'a;

    fn is_active(&self) -> bool {
        self.active.is_some()
    }

    fn resume<F: FnOnce() + 'static>(
        &mut self,
        window: Arc<dyn WindowHandle>,
        width: u32,
        height: u32,
        on_ready: F,
    ) {
        let Ok(context) = Context::new(window.clone()) else {
            eprintln!("rustx-native: no display for a software surface");
            return;
        };
        let Ok(surface) = Surface::new(&context, window.clone()) else {
            eprintln!("rustx-native: no software surface for the window");
            return;
        };
        self.active = Some(Active {
            _context: context,
            surface,
        });
        self._window = Some(window);
        self.set_size(width, height);
        on_ready();
    }

    fn complete_resume(&mut self) -> bool {
        true
    }

    fn suspend(&mut self) {
        self.active = None;
        self.painter.forget();
    }

    fn set_size(&mut self, width: u32, height: u32) {
        (self.width, self.height) = (width.max(1), height.max(1));
        if let Some(active) = &mut self.active {
            let _ = active.surface.resize(
                NonZero::new(self.width).unwrap(),
                NonZero::new(self.height).unwrap(),
            );
        }
        self.painter.forget();
    }

    fn render<F: FnOnce(&mut Self::ScenePainter<'_>)>(&mut self, draw_fn: F) {
        let Some(active) = &mut self.active else {
            return;
        };
        let started = std::time::Instant::now();
        let scene = crate::damage::record(self.width, self.height, |p| {
            draw_fn(p);
            crate::placeholder::paint(p);
        });
        let recorded = started.elapsed();
        let Ok(mut buffer) = active.surface.buffer_mut() else {
            return;
        };
        let age = buffer.age();
        let width = self.width as usize;
        let pixels: &mut [u32] = &mut buffer;
        // SAFETY: a `[u32]` is a valid `[u8]` four times as long, same memory, alignment 1.
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(pixels.as_mut_ptr().cast::<u8>(), pixels.len() * 4)
        };
        let painted = self
            .painter
            .paint(scene, self.width, self.height, age, bytes);
        if frame_log() {
            let share = match &painted {
                Painted::Nothing => 0.0,
                Painted::Whole(_) => 100.0,
                Painted::Part(r) => r.area() * 100.0 / (self.width as f64 * self.height as f64),
            };
            if let Painted::Part(r) = &painted {
                eprintln!(
                    "rustx-native frame: part {:.0}x{:.0} at ({:.0}, {:.0})",
                    r.width(),
                    r.height(),
                    r.x0,
                    r.y0
                );
            }
            if let Painted::Whole(Some(r)) = &painted {
                eprintln!(
                    "rustx-native frame: whole repaint for a change of {:.0}x{:.0} at ({:.0}, {:.0})",
                    r.width(),
                    r.height(),
                    r.x0,
                    r.y0
                );
            }
            let now = std::time::Instant::now();
            let since = LAST
                .with(|l| l.replace(Some(now)))
                .map_or(0.0, |t| (now - t).as_secs_f64() * 1000.0);
            eprintln!(
                "rustx-native frame: {:.1} ms since last; scene {:.2} ms, raster {:.2} ms; {share:.1}% of {}x{} painted (buffer age {age})",
                since,
                recorded.as_secs_f64() * 1000.0,
                (started.elapsed() - recorded).as_secs_f64() * 1000.0,
                self.width,
                self.height
            );
        }
        // How many frames in a row changed no pixel (src/host.rs slows an
        // animation nobody can see down on it).
        if matches!(painted, Painted::Nothing) {
            STILL_FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        } else {
            STILL_FRAMES.store(0, std::sync::atomic::Ordering::Relaxed);
        }
        match painted {
            Painted::Nothing => {}
            Painted::Whole(_) => {
                // RGBA bytes to the 0RGB words softbuffer presents.
                for px in pixels.iter_mut() {
                    *px = to_0rgb(*px);
                }
                let _ = buffer.present();
            }
            Painted::Part(r) => {
                let (x0, y0, rw) = (r.x0 as usize, r.y0 as usize, r.width() as usize);
                for (row, line) in self.painter.region.chunks_exact(rw * 4).enumerate() {
                    let at = (y0 + row) * width + x0;
                    for (px, rgba) in pixels[at..at + rw].iter_mut().zip(line.as_chunks::<4>().0) {
                        *px = (rgba[0] as u32) << 16 | (rgba[1] as u32) << 8 | rgba[2] as u32;
                    }
                }
                let damage = softbuffer::Rect {
                    x: r.x0 as u32,
                    y: r.y0 as u32,
                    width: NonZero::new(rw as u32).unwrap_or(NonZero::<u32>::MIN),
                    height: NonZero::new(r.height() as u32).unwrap_or(NonZero::<u32>::MIN),
                };
                let _ = buffer.present_with_damage(&[damage]);
            }
        }
    }
}

thread_local! {
    static LAST: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// `RUSTX_FRAME_LOG=1`: one line per frame on stderr.
/// Frames in a row that were the same picture as the one before.
pub(crate) static STILL_FRAMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub(crate) fn frame_log() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("RUSTX_FRAME_LOG").is_some())
}

fn to_0rgb(px: u32) -> u32 {
    let [r, g, b, _] = px.to_ne_bytes();
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}
