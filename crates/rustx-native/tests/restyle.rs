//! A restyle that changes only colours and radii repaints, and paints what a
//! fresh document with the same class would paint.

use anyrender::ImageRenderer as _;
use blitz_dom::Document as _;

const CSS: &str = "body { margin: 0; background: #fff }
    .card { display: flex; gap: 4px; padding: 4px; border: 3px solid #ccc; border-radius: 0;
            background: #fff; color: #111; width: 180px }
    .card b { font: 700 14px sans-serif }
    .card i { font: 14px sans-serif; color: inherit }
    .dark .card { background: #222; color: #eee; border-color: #c33; border-radius: 12px }
    .wide .card { border-width: 8px }";

const BODY: &str =
    "<div class=card><b>Aa</b>loose text<i>bb</i></div><div class=card><p>para</p></div>";

fn page(class: &str) -> String {
    format!("<html><head><style>{CSS}</style></head><body class=\"{class}\">{BODY}</body></html>")
}

fn open(class: &str) -> rustx_native::NativeDoc {
    let html = blitz_html::HtmlDocument::from_html(
        &page(class),
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
        window_size: (200, 120),
        ..Default::default()
    });
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    doc
}

fn paint(doc: &mut rustx_native::NativeDoc) -> Vec<u8> {
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    let mut pixels = vec![0u8; 200 * 120 * 4];
    let mut renderer = anyrender_vello_cpu::VelloCpuImageRenderer::new(200, 120);
    renderer.render(
        |scene| blitz_paint::paint_scene(scene, &mut doc.inner_mut(), 1.0, 200, 120, 0, 0),
        &mut pixels,
    );
    pixels
}

fn switched_to(from: &str, to: &str) -> Vec<u8> {
    let mut doc = open(from);
    paint(&mut doc);
    let body = doc.inner_mut().query_selector("body").unwrap().unwrap();
    let class =
        blitz_dom::QualName::new(None, blitz_dom::ns!(), blitz_dom::LocalName::from("class"));
    doc.inner_mut().mutate().set_attribute(body, class, to);
    paint(&mut doc)
}

fn fresh(class: &str) -> Vec<u8> {
    paint(&mut open(class))
}

#[test]
fn a_colour_and_radius_switch_paints_like_a_fresh_document() {
    let after = switched_to("", "dark");
    assert_eq!(after, fresh("dark"));
    assert_ne!(after, fresh(""), "the switch must change the pixels");
    // and back
    assert_eq!(switched_to("dark", ""), fresh(""));
}

#[test]
fn a_switch_that_also_changes_a_border_width_still_lays_out() {
    assert_eq!(switched_to("", "dark wide"), fresh("dark wide"));
    assert_eq!(switched_to("dark", "dark wide"), fresh("dark wide"));
    assert_eq!(switched_to("dark wide", "dark"), fresh("dark"));
}
