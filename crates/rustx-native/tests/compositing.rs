//! Painting only what changed gives the same picture as painting
//! everything: scrolled boxes, sticky and fixed elements over them, nested
//! scrollers, transform animations. Any shortcut the window takes (scroll
//! by copy, layers) must keep these passing.

use blitz_dom::Document as _;
use rustx_native::testing::{WindowPixels, whole};

const W: u32 = 320;
const H: u32 = 240;

fn doc(css: &str, body: &str) -> rustx_native::NativeDoc {
    let page = format!(
        "<html><head><style>body {{ margin: 0; background: #fff; font: 14px sans-serif }} {css}</style></head><body>{body}</body></html>"
    );
    let html = blitz_html::HtmlDocument::from_html(
        &page,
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

fn rows(n: usize) -> String {
    (0..n)
        .map(|i| {
            format!(
                "<div class=row style='background: hsl({}, 60%, 80%)'>row {i}</div>",
                i * 37 % 360
            )
        })
        .collect()
}

/// The largest difference of one channel between two pictures, and where.
fn worst(a: &[u8], b: &[u8]) -> (u8, usize) {
    a.iter()
        .zip(b)
        .enumerate()
        .map(|(i, (x, y))| (x.abs_diff(*y), i / 4))
        .max()
        .unwrap_or((0, 0))
}

fn same_as_whole(window: &mut WindowPixels, doc: &mut rustx_native::NativeDoc, what: &str) {
    let painted = window.frame(doc).to_vec();
    let fresh = whole(doc);
    let (diff, at) = worst(&painted, &fresh);
    assert!(
        diff <= 2,
        "{what}: painted as '{}' differs from a whole paint by {diff} at ({}, {})",
        window.last,
        at % W as usize,
        at / W as usize
    );
}

fn scroll(doc: &mut rustx_native::NativeDoc, selector: &str, dy: f64) {
    let id = doc
        .inner()
        .query_selector(selector)
        .ok()
        .flatten()
        .expect("the element");
    // A wheel's delta moves the contents the other way: positive scrolls down.
    doc.inner_mut().scroll_node_by(id, 0.0, -dy);
}

#[test]
fn a_scrolled_box_paints_as_a_whole_paint() {
    let mut doc = doc(
        "#box { position: absolute; left: 20px; top: 30px; width: 200px; height: 150px; overflow: auto; background: #fff } .row { height: 24px }",
        &format!("<div id=box>{}</div><p>outside the box</p>", rows(60)),
    );
    let mut window = WindowPixels::new();
    same_as_whole(&mut window, &mut doc, "first frame");
    let mut copied = 0;
    for dy in [1.0, 37.0, 400.0, -120.0, 3.0, 2000.0, 1.0] {
        scroll(&mut doc, "#box", dy);
        same_as_whole(&mut window, &mut doc, &format!("box scrolled by {dy}"));
        copied += usize::from(window.last == "scrolled");
    }
    // Small scrolls of an opaque box move its pixels: the test checks the
    // copy, not only repaints.
    assert!(copied >= 3, "{copied} scrolls copied");
}

#[test]
fn sticky_and_fixed_elements_stay_over_a_scrolled_box() {
    let mut doc = doc(
        "#box { position: absolute; left: 10px; top: 10px; width: 220px; height: 200px; overflow: auto } \
         #box h2 { position: sticky; top: 0; margin: 0; height: 30px; background: #333; color: #fff } \
         .row { height: 24px } \
         #bar { position: fixed; left: 0; right: 0; bottom: 0; height: 24px; background: rgba(0, 0, 200, 0.5) }",
        &format!(
            "<div id=box><h2>header</h2>{}</div><div id=bar>toolbar</div>",
            rows(50)
        ),
    );
    let mut window = WindowPixels::new();
    same_as_whole(&mut window, &mut doc, "first frame");
    for dy in [5.0, 50.0, 300.0, -40.0] {
        scroll(&mut doc, "#box", dy);
        same_as_whole(&mut window, &mut doc, &format!("box scrolled by {dy}"));
    }
}

#[test]
fn nested_scrollers_keep_both_offsets() {
    let mut doc = doc(
        "#outer { position: absolute; inset: 10px; overflow: auto } \
         #inner { margin: 40px 20px; height: 120px; overflow: auto; border: 2px solid #000 } .row { height: 20px }",
        &format!(
            "<div id=outer>{}<div id=inner>{}</div>{}</div>",
            rows(10),
            rows(30),
            rows(10)
        ),
    );
    let mut window = WindowPixels::new();
    same_as_whole(&mut window, &mut doc, "first frame");
    scroll(&mut doc, "#inner", 60.0);
    same_as_whole(&mut window, &mut doc, "inner scrolled");
    scroll(&mut doc, "#outer", 90.0);
    same_as_whole(&mut window, &mut doc, "outer scrolled");
    scroll(&mut doc, "#inner", -20.0);
    same_as_whole(&mut window, &mut doc, "inner scrolled back");
}

#[test]
fn a_transform_animation_paints_as_a_whole_paint() {
    let mut doc = doc(
        "@keyframes slide { from { transform: translateX(0) } to { transform: translateX(200px) } } \
         #moving { position: absolute; top: 60px; width: 60px; height: 40px; background: #c33; animation: slide 1s linear infinite } \
         .row { height: 24px }",
        &format!("{}<div id=moving></div>", rows(10)),
    );
    let mut window = WindowPixels::new();
    same_as_whole(&mut window, &mut doc, "first frame");
    for ms in [100u64, 230, 470, 520, 990] {
        doc.inner_mut()
            .resolve_frame(blitz_traits::time::Timestamp::from_duration(
                std::time::Duration::from_millis(ms),
            ));
        same_as_whole(&mut window, &mut doc, &format!("at {ms} ms"));
    }
}

#[test]
fn a_box_over_a_gradient_is_painted_not_copied() {
    let mut doc = doc(
        "#wall { position: absolute; left: 0; top: 0; width: 320px; height: 240px; background: linear-gradient(#fff, #00f) } \
         #box { position: absolute; left: 20px; top: 30px; width: 200px; height: 150px; overflow: auto } \
         .row { height: 24px; margin-bottom: 6px; width: 60% }",
        &format!("<div id=wall><div id=box>{}</div></div>", rows(40)),
    );
    let mut window = WindowPixels::new();
    same_as_whole(&mut window, &mut doc, "first frame");
    for dy in [5.0, 9.0] {
        scroll(&mut doc, "#box", dy);
        same_as_whole(&mut window, &mut doc, &format!("box scrolled by {dy}"));
        assert_ne!(
            window.last, "scrolled",
            "the gradient behind the box would move"
        );
    }
}

/// Time to paint a scroll by copy against painting the box whole (its
/// scene once recorded, which both pay), on a settings-like list: `cargo test --release --test compositing -- --ignored --nocapture`.
#[test]
#[ignore]
fn a_scroll_by_copy_costs_a_fraction_of_a_repaint() {
    let css = "#box { position: absolute; left: 0; top: 0; width: 900px; height: 700px; overflow: auto; background: #fafafa } \
               .row { height: 24px; padding: 4px 12px; border-bottom: 1px solid #ddd }";
    let open = || {
        let mut d = doc(css, &format!("<div id=box>{}</div>", rows(400)));
        d.inner_mut().set_viewport(blitz_traits::shell::Viewport {
            window_size: (900, 700),
            ..Default::default()
        });
        d.inner_mut()
            .resolve_frame(blitz_traits::time::Timestamp::ZERO);
        d
    };
    let time = |copy: bool| {
        let mut d = open();
        let mut window = if copy {
            WindowPixels::new()
        } else {
            WindowPixels::without_scroll_copy()
        };
        window.frame(&mut d);
        let mut best = f64::MAX;
        for _ in 0..30 {
            scroll(&mut d, "#box", 40.0);
            window.frame(&mut d);
            assert_eq!(window.last, if copy { "scrolled" } else { "whole" });
            best = best.min(window.painted_in.as_secs_f64() * 1000.0);
        }
        best
    };
    let (repaint, copy) = (time(false), time(true));
    eprintln!("scroll 40 px, 900x700 list: repaint {repaint:.2} ms, copy {copy:.2} ms");
    assert!(
        copy < repaint * 0.3,
        "copy {copy:.2} ms, repaint {repaint:.2} ms"
    );
}

/// Where a frame's time goes when a small spinner turns over a heavy page:
/// recording the scene (the whole page is walked) against painting what
/// changed. `--ignored --nocapture`, release.
#[test]
#[ignore]
fn a_spinner_over_a_heavy_page_costs() {
    let cards: String = (0..1500)
        .map(|i| format!("<div class=card><h3>Card {i}</h3><p>Some text for card {i}, wrapped over a line or two.</p><button>Open</button></div>"))
        .collect();
    let mut d = doc(
        "@keyframes spin { to { transform: rotate(360deg) } } \
         #spin { position: fixed; right: 8px; top: 8px; width: 24px; height: 24px; border: 3px solid #36c; border-top-color: transparent; border-radius: 50%; animation: spin 1s linear infinite } \
         body { display: flex; flex-wrap: wrap } .card { width: 140px; margin: 6px; padding: 8px; border: 1px solid #ccc; border-radius: 6px; box-shadow: 0 1px 3px #0003 }",
        &format!("<div id=spin></div>{cards}"),
    );
    d.inner_mut().set_viewport(blitz_traits::shell::Viewport {
        window_size: (1280, 800),
        ..Default::default()
    });
    let (mut resolve, mut record) = (f64::MAX, f64::MAX);
    for f in 0..40u64 {
        let t = std::time::Instant::now();
        d.inner_mut()
            .resolve_frame(blitz_traits::time::Timestamp::from_duration(
                std::time::Duration::from_millis(f * 16),
            ));
        let r = t.elapsed().as_secs_f64() * 1000.0;
        let t = std::time::Instant::now();
        let mut scene = anyrender::Scene::new();
        blitz_paint::paint_scene(&mut scene, &mut d.inner_mut(), 1.0, 1280, 800, 0, 0);
        let p = t.elapsed().as_secs_f64() * 1000.0;
        if f > 2 {
            (resolve, record) = (resolve.min(r), record.min(p));
        }
    }
    eprintln!("spinner over 1500 cards, 1280x800: resolve {resolve:.2} ms, record {record:.2} ms");
}

/// What one scroll frame of a 5,000-row list costs where layers as textures
/// would save work: Vello on wgpu draws the whole scene every frame. Run on
/// lavapipe (this machine has no hardware GPU): `RUSTX_RENDERER=gpu
/// WGPU_BACKEND=vulkan cargo test --release --features gpu --test compositing
/// -- --ignored --nocapture gpu`. The read-back to the processor is part of
/// the time, which the window does not pay.
#[cfg(feature = "gpu")]
#[test]
#[ignore]
fn gpu_scroll_frame_of_a_long_list_costs() {
    use anyrender::ImageRenderer as _;
    let css = "#box { position: absolute; left: 0; top: 0; width: 900px; height: 700px; overflow: auto; background: #fafafa } \
               .row { height: 24px; padding: 4px 12px; border-bottom: 1px solid #ddd }";
    let mut d = doc(css, &format!("<div id=box>{}</div>", rows(5000)));
    d.inner_mut().set_viewport(blitz_traits::shell::Viewport {
        window_size: (900, 700),
        ..Default::default()
    });
    d.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    let mut gpu = anyrender_vello::VelloImageRenderer::new(900, 700);
    let mut cpu = anyrender_vello_cpu::VelloCpuImageRenderer::new(900, 700);
    let mut pixels = vec![0u8; 900 * 700 * 4];
    let (mut record, mut on_gpu, mut on_cpu, mut empty) = (f64::MAX, f64::MAX, f64::MAX, f64::MAX);
    for f in 0..12 {
        // The fixed cost of a frame: an empty scene, read-back included.
        let t = std::time::Instant::now();
        gpu.render(|_| {}, &mut pixels);
        empty = empty.min(t.elapsed().as_secs_f64() * 1000.0);
        scroll(&mut d, "#box", 40.0);
        let t = std::time::Instant::now();
        let mut scene = anyrender::Scene::new();
        blitz_paint::paint_scene(&mut scene, &mut d.inner_mut(), 1.0, 900, 700, 0, 0);
        let r = t.elapsed().as_secs_f64() * 1000.0;
        let t = std::time::Instant::now();
        gpu.render(|p| scene.replay(p, kurbo::Affine::IDENTITY), &mut pixels);
        let g = t.elapsed().as_secs_f64() * 1000.0;
        let t = std::time::Instant::now();
        cpu.render(|p| scene.replay(p, kurbo::Affine::IDENTITY), &mut pixels);
        let c = t.elapsed().as_secs_f64() * 1000.0;
        if f > 1 {
            (record, on_gpu, on_cpu) = (record.min(r), on_gpu.min(g), on_cpu.min(c));
        }
    }
    eprintln!(
        "5000-row list, 900x700, scroll 40 px: record {record:.2} ms, vello on wgpu (with read-back) {on_gpu:.1} ms (an empty scene: {empty:.1} ms), vello cpu {on_cpu:.1} ms"
    );
}
