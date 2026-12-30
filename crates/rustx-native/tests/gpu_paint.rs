//! The GPU painter (Vello on wgpu) paints a page as the processor's painter
//! does. A window on a machine with a GPU paints through this same Vello
//! renderer and `paint_scene`; only the adapter and the surface differ.
//!
//! Run on any wgpu adapter, a software one included (llvmpipe/Lavapipe,
//! WARP). Without one it is skipped, unless `RUSTX_REQUIRE_GPU` is set, as
//! CI sets it: there a skip would hide a GPU painter that no longer works.
#![cfg(feature = "gpu")]

use anyrender::ImageRenderer as _;
use anyrender_vello::wgpu;
use blitz_dom::Document as _;

const W: u32 = 160;
const H: u32 = 120;

const PAGE: &str = r#"<html><head><style>
  body { margin: 0; background: #ffffff }
  #red { position: absolute; left: 10px; top: 10px; width: 40px; height: 30px; background: #d02020 }
  #blue { position: absolute; left: 60px; top: 10px; width: 40px; height: 30px; background: #2040d0; border-radius: 8px }
  #fade { position: absolute; left: 10px; top: 50px; width: 140px; height: 20px; background: linear-gradient(to right, #000000, #ffffff) }
  #line { position: absolute; left: 110px; top: 10px; width: 36px; height: 26px; border: 2px solid #20a040 }
  p { position: absolute; left: 10px; top: 80px; margin: 0; font: 16px sans-serif; color: #000 }
</style></head><body>
  <div id=red></div><div id=blue></div><div id=fade></div><div id=line></div>
  <p>GPU and CPU</p>
</body></html>"#;

fn page() -> rustx_native::NativeDoc {
    let html = blitz_html::HtmlDocument::from_html(
        PAGE,
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
        window_size: (W, H),
        ..Default::default()
    });
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    doc
}

fn paint<R: anyrender::ImageRenderer>(mut renderer: R) -> Vec<u8> {
    let mut doc = page();
    let mut pixels = vec![0u8; (W * H * 4) as usize];
    renderer.render(
        |scene| blitz_paint::paint_scene(scene, &mut doc.inner_mut(), 1.0, W, H, 0, 0),
        &mut pixels,
    );
    pixels
}

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    let at = ((y * W + x) * 4) as usize;
    pixels[at..at + 4].try_into().unwrap()
}

/// The adapter wgpu would give the renderer, if any.
fn adapter() -> Option<String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        force_fallback_adapter: false,
        ..Default::default()
    }))
    .ok()?;
    let info = adapter.get_info();
    Some(format!(
        "{} ({:?}, {:?})",
        info.name, info.device_type, info.backend
    ))
}

#[test]
fn the_gpu_painter_paints_a_page_as_the_processor_does() {
    let Some(adapter) = adapter() else {
        assert!(
            std::env::var_os("RUSTX_REQUIRE_GPU").is_none(),
            "RUSTX_REQUIRE_GPU is set and wgpu offers no adapter"
        );
        eprintln!("no wgpu adapter on this machine: skipped");
        return;
    };
    eprintln!("GPU painter on {adapter}");

    let gpu = paint(anyrender_vello::VelloImageRenderer::new(W, H));
    let cpu = paint(anyrender_vello_cpu::VelloCpuImageRenderer::new(W, H));

    // Inside flat boxes, the colours are the page's, on both painters.
    for (name, x, y, want) in [
        ("background", 155, 5, [255, 255, 255, 255]),
        ("red box", 30, 25, [0xd0, 0x20, 0x20, 255]),
        ("blue rounded box", 80, 25, [0x20, 0x40, 0xd0, 255]),
        ("green border", 111, 20, [0x20, 0xa0, 0x40, 255]),
        ("inside the border", 128, 22, [255, 255, 255, 255]),
    ] {
        for (painter, pixels) in [("GPU", &gpu), ("CPU", &cpu)] {
            let got = pixel(pixels, x, y);
            let close = got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 2);
            assert!(
                close,
                "{painter} painter, {name} at ({x}, {y}): {got:?}, not {want:?}"
            );
        }
    }
    // A rounded corner is cut: its very corner shows the background.
    assert_eq!(
        pixel(&gpu, 60, 10),
        pixel(&cpu, 60, 10),
        "the rounded corner"
    );
    // The gradient goes from dark to light on the GPU too.
    let (left, right) = (pixel(&gpu, 12, 60)[0], pixel(&gpu, 148, 60)[0]);
    assert!(left < 40 && right > 215, "gradient from {left} to {right}");

    // And over the whole picture (text, edges, the gradient), the two
    // painters agree up to antialiasing: few pixels differ, and by little.
    let mut differing = 0;
    let mut total = 0u64;
    for (a, b) in gpu.iter().zip(&cpu) {
        let d = a.abs_diff(*b);
        total += d as u64;
        if d > 24 {
            differing += 1;
        }
    }
    let mean = total as f64 / gpu.len() as f64;
    let share = differing as f64 / gpu.len() as f64;
    eprintln!(
        "mean difference {mean:.3}, {:.2}% of channels off by more than 24",
        share * 100.0
    );
    assert!(
        mean < 2.0,
        "the GPU painter's picture differs from the processor's: mean {mean}"
    );
    assert!(
        share < 0.02,
        "{:.2}% of channels differ by more than 24",
        share * 100.0
    );
    // Text was painted: dark pixels where the paragraph is.
    let dark = (80..100)
        .flat_map(|y| (10..100).map(move |x| (x, y)))
        .filter(|&(x, y)| pixel(&gpu, x, y)[0] < 100)
        .count();
    assert!(dark > 30, "{dark} dark pixels where the text is");
}
