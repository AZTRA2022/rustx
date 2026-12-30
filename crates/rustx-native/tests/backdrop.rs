//! `backdrop-filter`: what the page drew behind a box, filtered, inside it.

use blitz_dom::Document as _;

const W: u32 = 480;
const H: u32 = 360;

fn paint(card: &str) -> Vec<u8> {
    let page = format!(
        "<html><head><style>
        body {{ margin: 0; width: {W}px; height: {H}px;
          background:
            radial-gradient(ellipse 420px 80px at 360px 170px, #2e7d32 60%, transparent 61%),
            repeating-linear-gradient(90deg, #1b5e20 0 3px, #66bb6a 3px 6px) 0 200px / 100% 160px no-repeat,
            linear-gradient(#7fb3d5, #cfe3ee 200px); }}
        #card {{ position: absolute; left: 60px; top: 110px; width: 360px; height: 200px;
          border-radius: 28px; {card} }}
        #card p {{ margin: 28px 32px; font: 600 64px sans-serif; color: #fff }}
        </style></head><body><div id=card>{text}</div></body></html>",
        text = if card.contains("color") { "<p>28°C</p>" } else { "" }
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
    let pixels = rustx_native::testing::whole(&mut doc);
    if let Some(dir) = std::env::var_os("RUSTX_TEST_SHOTS") {
        let name = if card.contains("color") {
            "card"
        } else if card.contains("liquid") {
            "liquid"
        } else if card.is_empty() {
            "plain"
        } else {
            "blur"
        };
        let file =
            std::fs::File::create(std::path::Path::new(&dir).join(format!("backdrop-{name}.png")))
                .unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), W, H);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    }
    pixels
}

/// How much neighbouring pixels differ along a row: the grass's stripes.
fn stripes(p: &[u8], y: u32, x: std::ops::Range<u32>) -> u32 {
    x.map(|x| {
        let i = ((y * W + x) * 4) as usize;
        (p[i + 1] as i32 - p[i + 5] as i32).unsigned_abs()
    })
    .sum()
}

#[test]
fn a_backdrop_blur_smooths_what_is_behind_the_box_and_nothing_else() {
    let plain = paint("");
    let blurred = paint("backdrop-filter: blur(12px)");
    // Inside the card, over the grass: the stripes are gone.
    let (inside, outside) = (
        stripes(&blurred, 280, 120..360),
        stripes(&blurred, 340, 120..360),
    );
    assert!(stripes(&plain, 280, 120..360) > 2000, "stripes to blur");
    assert!(inside * 10 < outside, "inside {inside}, outside {outside}");
    // Outside the card, the page is the same.
    assert_eq!(
        stripes(&blurred, 340, 120..360),
        stripes(&plain, 340, 120..360)
    );
    // The rounded corner: the very corner pixel is not blurred.
    let corner = ((309 * W + 61) * 4) as usize;
    assert_eq!(blurred[corner..corner + 4], plain[corner..corner + 4]);
}

#[test]
fn liquid_glass_bends_the_edge() {
    let blur = paint("backdrop-filter: blur(6px)");
    let liquid = paint("backdrop-filter: blur(6px) url(#liquid-glass)");
    // The middle is the same blur; near the edge, it differs.
    let at = |p: &[u8], x: u32, y: u32| {
        let i = ((y * W + x) * 4) as usize;
        [p[i], p[i + 1], p[i + 2]]
    };
    assert_eq!(at(&blur, 240, 200), at(&liquid, 240, 200), "middle");
    let edge = (60..76)
        .filter(|&x| at(&blur, x, 280) != at(&liquid, x, 280))
        .count();
    assert!(edge > 5, "{edge} pixels bent at the left edge");
    // Still blurred inside: the declaration was kept whole.
    assert!(stripes(&liquid, 280, 120..360) * 10 < stripes(&liquid, 340, 120..360));
}

/// A picture to look at (`RUSTX_TEST_SHOTS=dir`): the glass of a weather card.
#[test]
fn a_weather_card_of_glass() {
    paint(
        "backdrop-filter: blur(10px) saturate(1.3) url(#liquid-glass); \
           background: rgba(255,255,255,.14); border: 1px solid rgba(255,255,255,.45); \
           box-shadow: 0 12px 40px rgba(0,0,0,.18); color: #fff",
    );
}

/// What a glass card costs a frame: drawn, then kept (`--ignored`).
#[test]
#[ignore]
fn cost_of_a_glass_card() {
    let page = "<html><head><style>body{margin:0;background:repeating-linear-gradient(90deg,#1b5e20 0 3px,#66bb6a 3px 6px)}\
        #card{position:absolute;left:60px;top:110px;width:360px;height:200px;border-radius:28px;\
        backdrop-filter:blur(10px) saturate(1.3) url(#liquid-glass)}</style></head><body><div id=card></div></body></html>";
    let html = blitz_html::HtmlDocument::from_html(
        page,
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
    let mut painter = rustx_native::testing::WindowPixels::new();
    let t = std::time::Instant::now();
    painter.frame(&mut doc);
    let first = t.elapsed();
    let t = std::time::Instant::now();
    for _ in 0..20 {
        painter.frame(&mut doc);
    }
    let kept = t.elapsed() / 20;
    eprintln!("glass card 360x200: first frame {first:?}, unchanged frame {kept:?}");
}
