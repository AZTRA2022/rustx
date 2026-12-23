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

/// A z-indexed box in a scroller that is no stacking context is still cut by
/// it (B-066: the week view's events were painted under the window).
#[test]
fn a_scroller_clips_its_z_indexed_descendants() {
    let css = "#s{overflow-y:auto;height:20px;width:100px} #in{position:relative;height:200px} #a{position:absolute;top:25px;left:0;width:50px;height:10px;background:#000;z-index:10} #b{position:absolute;top:5px;left:0;width:50px;height:10px;background:#000;z-index:10}";
    let p = paint(
        css,
        "<div id=s><div id=in><div id=a></div><div id=b></div></div></div>",
    );
    assert_eq!(ink(&p, 0..50, 25..35), 0, "below the scroller");
    assert_eq!(ink(&p, 0..50, 5..15), 500, "inside it");
}

/// Grey or darker pixels in the rectangle.
fn shade(pixels: &[u8], x: std::ops::Range<usize>, y: std::ops::Range<usize>) -> usize {
    y.flat_map(|y| x.clone().map(move |x| (y * 200 + x) * 4))
        .filter(|&i| pixels[i] < 200)
        .count()
}

/// An empty field shows its placeholder, also under a translucent overlay
/// (B-076: it vanished while a Radix dialog was open), and not once typed in.
#[test]
fn a_placeholder_is_painted_in_paint_order() {
    let css = "input{border:0;padding:0;width:150px;height:30px;font:20px sans-serif;color:#000;background:#fff;outline:0}";
    let empty = paint(css, "<input placeholder=Rechercher>");
    assert!(shade(&empty, 0..150, 0..30) > 50, "the placeholder");
    let covered = paint(
        &format!("{css} #o{{position:fixed;inset:0;background:rgba(0,0,0,.2)}}"),
        "<input placeholder=Rechercher><div id=o></div>",
    );
    let darker = (0..150)
        .flat_map(|x| (0..30).map(move |y| (y * 200 + x) * 4))
        .filter(|&i| covered[i] < 150)
        .count();
    assert!(darker > 50, "under the overlay");
    let typed = paint(css, "<input placeholder=Rechercher value=a>");
    assert_eq!(
        shade(&typed, 30..150, 0..30),
        0,
        "no placeholder once typed in"
    );
}

/// A placeholder set after the field was laid out is painted too.
#[test]
fn a_placeholder_set_later_is_painted() {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head><style>body{margin:0;background:#fff} input{border:0;padding:0;width:150px;height:30px;font:20px sans-serif;color:#000;background:#fff}</style></head><body><input id=f></body></html>",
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
    let frame = |doc: &mut rustx_native::NativeDoc| {
        doc.inner_mut()
            .resolve_frame(blitz_traits::time::Timestamp::ZERO);
        let mut pixels = vec![0u8; 200 * 40 * 4];
        let mut renderer = anyrender_vello_cpu::VelloCpuImageRenderer::new(200, 40);
        renderer.render(
            |scene| blitz_paint::paint_scene(scene, &mut doc.inner_mut(), 1.0, 200, 40, 0, 0),
            &mut pixels,
        );
        pixels
    };
    assert_eq!(shade(&frame(&mut doc), 0..150, 0..30), 0);
    let field = doc.inner_mut().query_selector("#f").unwrap().unwrap();
    let name = blitz_dom::QualName::new(
        None,
        blitz_dom::ns!(),
        blitz_dom::LocalName::from("placeholder"),
    );
    doc.inner_mut()
        .mutate()
        .set_attribute(field, name, "Rechercher");
    assert!(shade(&frame(&mut doc), 0..150, 0..30) > 50);
}
