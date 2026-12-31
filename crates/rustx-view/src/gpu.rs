//! Vello on wgpu, for a window whose machine has a GPU (feature `gpu`). The
//! same scene as the processor's painter (`damage::record`), replayed into
//! Vello; the processor paints when there is no usable GPU.
//!
//! `RUSTX_RENDERER`: `cpu` keeps the processor; `gpu` takes any adapter,
//! software ones included (lavapipe); unset, a hardware GPU only.

use std::sync::Arc;

use anyrender::recording::Scene;
use anyrender::{ImageRenderer, WindowHandle, WindowRenderer};
use anyrender_vello::{AaConfig, VelloImageRenderer, VelloRendererOptions, VelloWindowRenderer};
use kurbo::Affine;

pub(crate) struct Gpu {
    renderer: VelloWindowRenderer,
    /// The last scene drawn: a frame equal to it is not drawn again.
    last: Option<Scene>,
}

fn wanted() -> Option<bool> {
    match std::env::var("RUSTX_RENDERER").ok()?.as_str() {
        "cpu" => Some(false),
        "gpu" => Some(true),
        _ => None,
    }
}

/// Whether wgpu sees a GPU that is not a software one, asked before any
/// shader is compiled.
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

/// wgpu's set-up panics when it finds no device: caught, it means "no GPU".
fn quietly<T>(loud: bool, f: impl FnOnce() -> Option<T>) -> Option<T> {
    let before = (!loud).then(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        before
    });
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .ok()
        .flatten();
    if let Some(before) = before {
        std::panic::set_hook(before);
    }
    out
}

impl Gpu {
    /// The GPU painter on `window`, or `None`: the processor paints then.
    /// `see_through`: a transparent window (`Config::transparent`), whose
    /// alpha reaches the compositor.
    pub(crate) fn start(
        window: Arc<dyn WindowHandle>,
        width: u32,
        height: u32,
        see_through: bool,
    ) -> Option<Gpu> {
        let wanted = wanted();
        if wanted == Some(false) || (wanted.is_none() && !hardware_adapter()) {
            return None;
        }
        let renderer = quietly(wanted == Some(true), || {
            // Area antialiasing, as the processor's painter: the same picture.
            let mut r = VelloWindowRenderer::with_options(
                VelloRendererOptions::new()
                    .antialiasing_method(AaConfig::Area)
                    .low_latency_present(true)
                    .base_color(if see_through {
                        peniko::Color::TRANSPARENT
                    } else {
                        peniko::Color::WHITE
                    })
                    .composite_alpha_mode(if see_through {
                        anyrender::CompositeAlphaMode::Transparent
                    } else {
                        anyrender::CompositeAlphaMode::Auto
                    }),
            );
            r.resume(window, width.max(1), height.max(1), || {});
            r.complete_resume().then_some(r)
        });
        let Some(renderer) = renderer else {
            eprintln!("rustx-view: no GPU for this window; painting on the processor");
            return None;
        };
        if std::env::var_os("RUSTX_FRAME_LOG").is_some()
            && let Some(i) = renderer
                .current_device_handle()
                .map(|d| d.adapter.get_info())
        {
            eprintln!(
                "rustx-view: painting on {} ({:?}, {:?})",
                i.name, i.device_type, i.backend
            );
        }
        Some(Gpu {
            renderer,
            last: None,
        })
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        self.renderer.set_size(width, height);
        self.last = None;
    }

    /// Draw `scene` unless it is the picture already on screen.
    pub(crate) fn draw(&mut self, scene: Scene, width: u32, height: u32) -> bool {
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

/// `scene` painted by Vello on wgpu into RGBA pixels, off screen: what a
/// headless run's `shot` takes with `RUSTX_RENDERER=gpu`. `None` without a
/// device.
pub(crate) fn render_image(scene: &Scene, width: u32, height: u32) -> Option<Vec<u8>> {
    quietly(true, || {
        let mut r = VelloImageRenderer::new(width, height);
        let mut out = Vec::new();
        r.render_to_vec(|p| scene.replay(p, Affine::IDENTITY), &mut out);
        Some(out)
    })
}
