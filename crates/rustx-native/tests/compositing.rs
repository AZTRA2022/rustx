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
    doc.inner_mut().scroll_node_by(id, 0.0, dy);
}

#[test]
fn a_scrolled_box_paints_as_a_whole_paint() {
    let mut doc = doc(
        "#box { position: absolute; left: 20px; top: 30px; width: 200px; height: 150px; overflow: auto } .row { height: 24px }",
        &format!("<div id=box>{}</div><p>outside the box</p>", rows(60)),
    );
    let mut window = WindowPixels::new();
    same_as_whole(&mut window, &mut doc, "first frame");
    let mut parts = 0;
    for dy in [1.0, 37.0, 400.0, -120.0, 3.0] {
        scroll(&mut doc, "#box", dy);
        same_as_whole(&mut window, &mut doc, &format!("box scrolled by {dy}"));
        parts += usize::from(window.last == "part");
    }
    // The box is a part of the window: the test checks the part path, not
    // only whole repaints.
    assert!(parts > 0, "every scroll repainted the whole window");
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
