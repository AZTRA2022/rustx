//! Pixels to the window with one buffer: Vello CPU paints straight into the
//! window system's buffer (softbuffer), and the bytes are put in the order
//! the window wants in place. `anyrender_vello_cpu`'s own window renderer
//! keeps a second, full-window `Vec` for that copy.
//!
//! Only what changed since the last frame is painted and presented
//! (`crate::damage`): the buffer keeps the rest from the frame before.
//!
//! With the `gpu` feature, Vello on wgpu paints instead when the machine has
//! a GPU (`RUSTX_RENDERER=cpu` keeps the processor's painter, `=gpu` refuses
//! a software adapter's fallback). A frame that changed nothing is not
//! drawn; one that did is drawn whole, which costs a GPU next to nothing.

use std::{num::NonZero, sync::Arc};

use anyrender::{RenderContext, Scene, WindowHandle, WindowRenderer};
use softbuffer::{Context, Surface};

use crate::damage::{Painted, Painter};

struct Active {
    // Dropped before the window handle below.
    _context: Context<Arc<dyn WindowHandle>>,
    surface: Surface<Arc<dyn WindowHandle>, Arc<dyn WindowHandle>>,
}

/// The painter a window got.
enum Backend {
    Cpu(Active),
    #[cfg(feature = "gpu")]
    Gpu(Box<gpu::Gpu>),
}

pub struct LeanRenderer {
    active: Option<Backend>,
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
        #[cfg(feature = "gpu")]
        if let Some(gpu) = gpu::Gpu::start(window.clone(), width, height) {
            self.active = Some(Backend::Gpu(Box::new(gpu)));
            self._window = Some(window);
            (self.width, self.height) = (width.max(1), height.max(1));
            on_ready();
            return;
        }
        let Ok(context) = Context::new(window.clone()) else {
            eprintln!("rustx-native: no display for a software surface");
            return;
        };
        let Ok(surface) = Surface::new(&context, window.clone()) else {
            eprintln!("rustx-native: no software surface for the window");
            return;
        };
        self.active = Some(Backend::Cpu(Active {
            _context: context,
            surface,
        }));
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
        #[cfg(feature = "gpu")]
        if let Some(Backend::Gpu(gpu)) = &mut self.active {
            gpu.resize(self.width, self.height);
        }
        if let Some(Backend::Cpu(active)) = &mut self.active {
            let _ = active.surface.resize(
                NonZero::new(self.width).unwrap(),
                NonZero::new(self.height).unwrap(),
            );
        }
        self.painter.forget();
    }

    fn render<F: FnOnce(&mut Self::ScenePainter<'_>)>(&mut self, draw_fn: F) {
        if self.active.is_none() {
            return;
        }
        crate::latency::paint_begun();
        let started = std::time::Instant::now();
        let scene = crate::damage::record(self.width, self.height, |p| {
            draw_fn(p);
        });
        let recorded = started.elapsed();
        let active = match &mut self.active {
            Some(Backend::Cpu(active)) => active,
            #[cfg(feature = "gpu")]
            Some(Backend::Gpu(gpu)) => {
                let drawn = gpu.draw(scene, self.width, self.height);
                crate::latency::presented(std::time::Instant::now(), drawn);
                if drawn {
                    STILL_FRAMES.store(0, std::sync::atomic::Ordering::Relaxed);
                } else {
                    STILL_FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                if frame_log() {
                    eprintln!(
                        "rustx-native frame (gpu): scene {:.2} ms, {} {:.2} ms",
                        recorded.as_secs_f64() * 1000.0,
                        if drawn { "drawn in" } else { "unchanged," },
                        (started.elapsed() - recorded).as_secs_f64() * 1000.0,
                    );
                }
                return;
            }
            None => return,
        };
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
            let share = painted.share(self.width, self.height) * 100.0;
            if let Painted::Scrolled { clip, parts } = &painted {
                eprintln!(
                    "rustx-native frame: scrolled {:.0}x{:.0} at ({:.0}, {:.0}) by copy, {} part(s) painted",
                    clip.width(),
                    clip.height(),
                    clip.x0,
                    clip.y0,
                    parts.len()
                );
            }
            if let Painted::Part(parts) = &painted {
                for r in parts {
                    eprintln!(
                        "rustx-native frame: part {:.0}x{:.0} at ({:.0}, {:.0})",
                        r.width(),
                        r.height(),
                        r.x0,
                        r.y0
                    );
                }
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
        let raster_done = std::time::Instant::now();
        let changed = !matches!(painted, Painted::Nothing);
        match painted {
            // The buffer still holds the last frame, already in 0RGB. Present
            // it anyway: a redraw nobody asked for is the window system's
            // (X11 without a compositor after another window covered this
            // one), and skipping it left that window's trails on screen.
            Painted::Nothing => {
                let _ = buffer.present();
            }
            Painted::Whole(_) => {
                // RGBA bytes to the 0RGB words softbuffer presents.
                for px in pixels.iter_mut() {
                    *px = to_0rgb(*px);
                }
                let _ = buffer.present();
            }
            Painted::Part(_) | Painted::Scrolled { .. } => {
                let mut damage = Vec::new();
                if let Painted::Scrolled { clip, .. } = &painted {
                    damage.push(*clip);
                }
                for (r, region) in self.painter.parts(&painted) {
                    let (x0, y0, rw) = (r.x0 as usize, r.y0 as usize, r.width() as usize);
                    for (row, line) in region.chunks_exact(rw * 4).enumerate() {
                        let at = (y0 + row) * width + x0;
                        for (px, rgba) in
                            pixels[at..at + rw].iter_mut().zip(line.as_chunks::<4>().0)
                        {
                            *px = to_0rgb(u32::from_ne_bytes(*rgba));
                        }
                    }
                    damage.push(r);
                }
                let damage: Vec<softbuffer::Rect> = damage
                    .iter()
                    .map(|r| softbuffer::Rect {
                        x: r.x0 as u32,
                        y: r.y0 as u32,
                        width: NonZero::new(r.width() as u32).unwrap_or(NonZero::<u32>::MIN),
                        height: NonZero::new(r.height() as u32).unwrap_or(NonZero::<u32>::MIN),
                    })
                    .collect();
                if WHOLE.swap(false, std::sync::atomic::Ordering::AcqRel) {
                    // The buffer holds the whole picture: send all of it.
                    let _ = buffer.present();
                } else {
                    let _ = buffer.present_with_damage(&damage);
                }
            }
        }
        crate::latency::presented(raster_done, changed);
    }
}

thread_local! {
    static LAST: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// Set when a window is shown again: its next frame is presented whole.
/// shortcut: one flag for every window, so with several windows only the next
/// one painted gets it; make it per window if an app opens more than one.
pub(crate) static WHOLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `RUSTX_FRAME_LOG=1`: one line per frame on stderr.
/// Frames in a row that were the same picture as the one before.
pub(crate) static STILL_FRAMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub(crate) fn frame_log() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("RUSTX_FRAME_LOG").is_some())
}

/// RGBA bytes (premultiplied, as vello paints them) to the word softbuffer
/// presents. The top byte is alpha: a 24-bit window ignores it, and a
/// 32-bit (transparent) one hands it to the compositor, which expects it
/// premultiplied too.
fn to_0rgb(px: u32) -> u32 {
    let [r, g, b, a] = px.to_ne_bytes();
    (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

#[cfg(test)]
mod alpha {
    #[test]
    fn a_pixel_keeps_its_alpha_on_top() {
        // RGBA bytes 10, 20, 30, 128 (premultiplied, as vello paints them).
        let word = super::to_0rgb(u32::from_ne_bytes([10, 20, 30, 128]));
        assert_eq!(word, 0x800a141e);
    }
}

/// Vello on wgpu, for a window whose machine has a GPU.
#[cfg(feature = "gpu")]
mod gpu {
    use std::sync::Arc;

    use anyrender::{Scene, WindowHandle, WindowRenderer};
    use anyrender_vello::{AaConfig, VelloRendererOptions, VelloWindowRenderer};
    use kurbo::Affine;

    pub(super) struct Gpu {
        renderer: VelloWindowRenderer,
        /// The last scene drawn: a frame equal to it is not drawn again.
        last: Option<Scene>,
    }

    /// `RUSTX_RENDERER`: `cpu`, `gpu`, or unset (the GPU unless it is a
    /// software adapter, which is slower than this crate's own painter).
    fn wanted() -> Option<bool> {
        match std::env::var("RUSTX_RENDERER").ok()?.as_str() {
            "cpu" => Some(false),
            "gpu" => Some(true),
            _ => None,
        }
    }

    /// Whether wgpu sees a GPU that is not a software one, asked before
    /// compiling any shader (a second or more on a software adapter).
    /// OpenGL needs the window's display to list its adapters: asked for
    /// (`WGPU_BACKEND`), it is taken on trust.
    fn hardware_adapter() -> bool {
        use anyrender_vello::wgpu;
        let backends = wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY);
        if backends.contains(wgpu::Backends::GL) {
            return true;
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        pollster::block_on(instance.enumerate_adapters(backends))
            .iter()
            .any(|a| a.get_info().device_type != wgpu::DeviceType::Cpu)
    }

    impl Gpu {
        /// The GPU painter on `window`, or `None` when there is no usable GPU:
        /// wgpu's set-up panics then, and the window falls back to the
        /// processor's painter.
        pub(super) fn start(window: Arc<dyn WindowHandle>, width: u32, height: u32) -> Option<Gpu> {
            let wanted = wanted();
            if wanted == Some(false) {
                return None;
            }
            // A see-through window is painted on the processor: its alpha
            // reaches the compositor through softbuffer, where the GPU
            // surface's alpha mode is not chosen here.
            if crate::damage::SEE_THROUGH.load(std::sync::atomic::Ordering::Relaxed) {
                return None;
            }
            if wanted.is_none() && !hardware_adapter() {
                if super::frame_log() {
                    eprintln!("rustx-native: no hardware GPU; painting on the processor");
                }
                return None;
            }
            // Asked for by name, the reason it fails is printed.
            let quiet = wanted.is_none().then(|| {
                let before = std::panic::take_hook();
                std::panic::set_hook(Box::new(|_| {}));
                before
            });
            let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // Area antialiasing, as the processor's painter: the same picture,
                // and one set of shaders to compile instead of three.
                let mut renderer = VelloWindowRenderer::with_options(
                    VelloRendererOptions::new()
                        .antialiasing_method(AaConfig::Area)
                        .low_latency_present(true),
                );
                renderer.resume(window, width.max(1), height.max(1), || {});
                renderer.complete_resume().then_some(renderer)
            }));
            if let Some(before) = quiet {
                std::panic::set_hook(before);
            }
            let Ok(Some(renderer)) = started else {
                eprintln!("rustx-native: no GPU for this window; painting on the processor");
                return None;
            };
            let info = renderer
                .current_device_handle()
                .map(|d| d.adapter.get_info());
            let software = info
                .as_ref()
                .is_some_and(|i| i.device_type == anyrender_vello::wgpu::DeviceType::Cpu);
            if software && wanted != Some(true) {
                eprintln!(
                    "rustx-native: the GPU is a software adapter ({}); painting on the processor",
                    info.map(|i| i.name).unwrap_or_default()
                );
                return None;
            }
            if super::frame_log()
                && let Some(i) = &info
            {
                eprintln!(
                    "rustx-native: painting on {} ({:?}, {:?})",
                    i.name, i.device_type, i.backend
                );
            }
            Some(Gpu {
                renderer,
                last: None,
            })
        }

        pub(super) fn resize(&mut self, width: u32, height: u32) {
            self.renderer.set_size(width, height);
            self.last = None;
        }

        /// Draw `scene` unless it is the picture already on screen.
        pub(super) fn draw(&mut self, scene: Scene, width: u32, height: u32) -> bool {
            if let Some(last) = &self.last
                && crate::damage::changed(last, &scene, width as f64, height as f64).is_none()
            {
                return false;
            }
            self.renderer
                .render(|painter| scene.replay(painter, Affine::IDENTITY));
            self.last = Some(scene);
            true
        }
    }
}
