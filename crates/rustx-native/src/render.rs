//! Pixels to the window with one buffer: Vello CPU paints straight into the
//! window system's buffer (softbuffer), and the bytes are put in the order
//! the window wants in place. `anyrender_vello_cpu`'s own window renderer
//! keeps a second, full-window `Vec` for that copy.

use std::{num::NonZero, sync::Arc};

use anyrender::{AntiAliasing, ImageRenderer, PaintScene, RenderContext, WindowHandle, WindowRenderer};
use anyrender_vello_cpu::VelloCpuImageRenderer;
use kurbo::{Affine, Rect};
use softbuffer::{Context, Surface};

struct Active {
    // Dropped before the window handle below.
    _context: Context<Arc<dyn WindowHandle>>,
    surface: Surface<Arc<dyn WindowHandle>, Arc<dyn WindowHandle>>,
}

pub struct LeanRenderer {
    active: Option<Active>,
    _window: Option<Arc<dyn WindowHandle>>,
    renderer: VelloCpuImageRenderer,
    width: u32,
    height: u32,
}

impl LeanRenderer {
    pub fn new() -> Self {
        Self { active: None, _window: None, renderer: VelloCpuImageRenderer::new(1, 1), width: 0, height: 0 }
    }
}

impl RenderContext for LeanRenderer {}

impl WindowRenderer for LeanRenderer {
    type ScenePainter<'a>
        = <VelloCpuImageRenderer as ImageRenderer>::ScenePainter<'a>
    where
        Self: 'a;

    fn is_active(&self) -> bool {
        self.active.is_some()
    }

    fn resume<F: FnOnce() + 'static>(&mut self, window: Arc<dyn WindowHandle>, width: u32, height: u32, on_ready: F) {
        let Ok(context) = Context::new(window.clone()) else {
            eprintln!("rustx-native: no display for a software surface");
            return;
        };
        let Ok(surface) = Surface::new(&context, window.clone()) else {
            eprintln!("rustx-native: no software surface for the window");
            return;
        };
        self.active = Some(Active { _context: context, surface });
        self._window = Some(window);
        self.set_size(width, height);
        on_ready();
    }

    fn complete_resume(&mut self) -> bool {
        true
    }

    fn suspend(&mut self) {
        self.active = None;
    }

    fn set_size(&mut self, width: u32, height: u32) {
        (self.width, self.height) = (width.max(1), height.max(1));
        if let Some(active) = &mut self.active {
            let _ = active.surface.resize(NonZero::new(self.width).unwrap(), NonZero::new(self.height).unwrap());
            self.renderer.resize(self.width, self.height);
        }
    }

    fn render<F: FnOnce(&mut Self::ScenePainter<'_>)>(&mut self, draw_fn: F) {
        let Some(active) = &mut self.active else { return };
        let Ok(mut buffer) = active.surface.buffer_mut() else { return };
        let (w, h) = (self.width as f64, self.height as f64);
        let pixels: &mut [u32] = &mut buffer;
        // SAFETY: a `[u32]` is a valid `[u8]` four times as long, same memory, alignment 1.
        let bytes = unsafe { std::slice::from_raw_parts_mut(pixels.as_mut_ptr().cast::<u8>(), pixels.len() * 4) };
        self.renderer.render(
            |p| {
                p.fill(peniko::Fill::NonZero, Affine::IDENTITY, peniko::Color::WHITE, None, &Rect::new(0.0, 0.0, w, h), AntiAliasing::Enabled);
                draw_fn(p);
            },
            bytes,
        );
        // RGBA bytes to the 0RGB words softbuffer presents.
        for px in pixels.iter_mut() {
            let [r, g, b, _] = px.to_ne_bytes();
            *px = (r as u32) << 16 | (g as u32) << 8 | b as u32;
        }
        let _ = buffer.present();
        self.renderer.reset();
    }
}
