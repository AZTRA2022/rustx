//! The framework's default font (`html { font-family: Inter, system-ui, … }`)
//! is the one text that names none is drawn in.

use blitz_dom::Document as _;

fn width(head: &str, style: &str) -> f32 {
    width_with(false, head, style)
}

fn width_with(inter: bool, head: &str, style: &str) -> f32 {
    let page = format!(
        "<html><head><style>{}</style>{head}</head><body><span id=t style='display:inline-block;font-size:20px;{style}'>Hamburgefonstiv quick</span></body></html>",
        rustx_runtime::base::css_with(inter)
    );
    let html = blitz_html::HtmlDocument::from_html(
        &page,
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            base_url: Some("rustx://app/".into()),
            net_provider: Some(std::sync::Arc::new(rustx_native::Files {
                root: std::env::temp_dir(),
            })),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
        window_size: (800, 200),
        ..Default::default()
    });
    for _ in 0..4 {
        doc.poll(None);
        doc.inner_mut()
            .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    }
    let id = doc.inner().query_selector("#t").unwrap().unwrap();
    doc.inner().get_node(id).unwrap().final_layout().size.width
}

#[test]
fn inherited_text_is_in_the_sans_serif_font() {
    let sans = width("", "font-family:system-ui,sans-serif");
    let serif = width("", "font-family:serif");
    let inherited = width("", "");
    let mono_face =
        "<style>@font-face{font-family:Mine;src:url(data:font/ttf;base64,AAAA)}</style>";
    let with_face = width(mono_face, "");
    eprintln!("sans {sans} serif {serif} inherited {inherited} with a face {with_face}");
    assert_ne!(sans, serif, "the machine has both kinds");
    assert_eq!(inherited, sans);
    assert_eq!(with_face, sans);
}

#[test]
fn the_inter_the_framework_ships_is_the_default_when_asked() {
    // Its faces were inside `@layer`, which Blitz does not load fonts from:
    // text naming only `Inter` fell back to serif.
    let serif = width("", "font-family:serif");
    let inter = width_with(true, "", "font-family:Inter");
    let inherited = width_with(true, "", "");
    assert_ne!(inter, serif, "Inter is drawn, not the serif fallback");
    assert_eq!(inherited, inter);
}

/// A page's own `@font-face` (a real font, loaded) leaves the default alone.
#[test]
fn a_page_font_face_leaves_inherited_text_alone() {
    let file = std::env::var("RUSTX_TEST_FONT")
        .unwrap_or("/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf".into());
    let Ok(bytes) = std::fs::read(&file) else {
        return;
    };
    let b64 = base64(&bytes);
    let face = format!(
        "<style>@font-face{{font-family:Mine;src:url(data:font/ttf;base64,{b64})}}</style>"
    );
    let sans = width("", "font-family:system-ui,sans-serif");
    let mine = width(&face, "font-family:Mine");
    let inherited = width(&face, "");
    let inherited_inter = width_with(true, &face, "");
    eprintln!("sans {sans} mine {mine} inherited {inherited} inherited+inter {inherited_inter}");
    assert_eq!(inherited, sans);
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char)
            } else {
                out.push('=')
            }
        }
    }
    out
}
