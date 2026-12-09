//! E0 step 1: render a saved page (HTML + its inline CSS) with Blitz to a PNG,
//! off screen (vello_cpu), and time each stage. Scripts are dropped: this is
//! the static frame the webview had drawn.
//! usage: shot <page.html> <out.png> [width height scale] [dark]
use anyrender::ImageRenderer;
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;
use blitz_traits::shell::{ColorScheme, Viewport};
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (w, h, scale): (u32, u32, f32) = (
        a.get(3).and_then(|v| v.parse().ok()).unwrap_or(1280),
        a.get(4).and_then(|v| v.parse().ok()).unwrap_or(700),
        a.get(5).and_then(|v| v.parse().ok()).unwrap_or(1.0),
    );
    let dark = a.iter().any(|v| v == "dark");
    let t0 = Instant::now();
    let html = std::fs::read_to_string(&a[1]).expect("read html");
    let html = strip_scripts(&html);
    let mut doc = HtmlDocument::from_html(&html, DocumentConfig::default());
    let t_parse = t0.elapsed();
    doc.set_viewport(Viewport::new(w, h, scale, if dark { ColorScheme::Dark } else { ColorScheme::Light }));
    doc.resolve_at_time_origin();
    let t_layout = t0.elapsed();
    let mut r = VelloCpuImageRenderer::new(w, h);
    let mut buf = Vec::new();
    r.render_to_vec(|s| blitz_paint::paint_scene(s, &mut doc, scale as f64, w, h, 0, 0), &mut buf);
    let t_paint = t0.elapsed();
    // A second frame: what a redraw costs once styles and layout are warm.
    let t1 = Instant::now();
    doc.resolve_at_time_origin();
    let mut buf2 = Vec::new();
    r.render_to_vec(|s| blitz_paint::paint_scene(s, &mut doc, scale as f64, w, h, 0, 0), &mut buf2);
    let t_frame2 = t1.elapsed();
    let f = std::fs::File::create(&a[2]).expect("png");
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&buf).unwrap();
    let rss = std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().find(|l| l.starts_with("VmHWM")).unwrap_or("").to_string();
    println!(
        "parse_ms={} style_layout_ms={} paint_ms={} second_frame_ms={} {}",
        t_parse.as_millis(),
        (t_layout - t_parse).as_millis(),
        (t_paint - t_layout).as_millis(),
        t_frame2.as_millis(),
        rss.split_whitespace().collect::<Vec<_>>().join("_")
    );
}

fn strip_scripts(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("<script") {
        out.push_str(&rest[..i]);
        match rest[i..].find("</script>") {
            Some(j) => rest = &rest[i + j + 9..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}
