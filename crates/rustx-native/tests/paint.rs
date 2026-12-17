//! What the native engine paints that Blitz does not on its own.

use anyrender::ImageRenderer as _;
use blitz_dom::Document as _;

/// RGBA pixels of `body` (with `css`) painted at 200×40.
fn paint(css: &str, body: &str) -> Vec<u8> {
    let page = format!(
        "<html><head><style>body {{ margin: 0; background: #fff }} {css}</style></head><body>{body}</body></html>"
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
        window_size: (200, 40),
        ..Default::default()
    });
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    let mut pixels = vec![0u8; 200 * 40 * 4];
    let mut renderer = anyrender_vello_cpu::VelloCpuImageRenderer::new(200, 40);
    renderer.render(
        |scene| blitz_paint::paint_scene(scene, &mut doc.inner_mut(), 1.0, 200, 40, 0, 0),
        &mut pixels,
    );
    pixels
}

/// Dark pixels in the rectangle.
fn ink(pixels: &[u8], x: std::ops::Range<usize>, y: std::ops::Range<usize>) -> usize {
    y.flat_map(|y| x.clone().map(move |x| (y * 200 + x) * 4))
        .filter(|&i| pixels[i] < 128)
        .count()
}

#[test]
fn text_overflow_ellipsis_cuts_the_line_and_draws_an_ellipsis() {
    let box_css = "#t { width: 100px; white-space: nowrap; overflow: hidden; font: 20px sans-serif; line-height: 30px }";
    let text = "<div id=t>WWWWWWWWWWWW</div>";
    let clipped = paint(box_css, text);
    let ellipsis = paint(&format!("{box_css} #t {{ text-overflow: ellipsis }}"), text);
    // Clipped, a W reaches the right edge from the top of the line; with an
    // ellipsis, the last pixels hold only dots, on the baseline.
    assert!(ink(&clipped, 88..100, 6..16) > 10, "the clipped W");
    assert_eq!(ink(&ellipsis, 88..100, 6..16), 0, "nothing tall at the end");
    assert!(ink(&ellipsis, 80..100, 18..26) > 2, "the ellipsis dots");
    assert_eq!(ink(&ellipsis, 100..200, 0..40), 0, "nothing past the box");
}
