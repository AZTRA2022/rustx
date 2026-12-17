//! <video> and <audio> played by GStreamer (src/media.rs, feature `media`).
#![cfg(all(feature = "media", not(windows)))]

use blitz_dom::Document as _;
use serde_json::json;

/// A one-second 64×48 WebM made by GStreamer's own tools.
fn clip() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("rustx-media-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("clip.webm");
    let made = std::process::Command::new("gst-launch-1.0")
        .args([
            "-q",
            "videotestsrc",
            "num-buffers=25",
            "!",
            "video/x-raw,width=64,height=48,framerate=25/1",
            "!",
            "vp8enc",
            "!",
            "webmmux",
            "!",
            "filesink",
        ])
        .arg(format!("location={}", file.display()))
        .status()
        .expect("gst-launch-1.0");
    assert!(made.success());
    file
}

fn run(script: &str) -> String {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><body><div id=app></div></body></html>",
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.set_scripts(vec![format!(
        "window.__rustx_react = {{ mount(name, container) {{ const out = []; (async () => {{ {script}; }})().catch((e) => out.push('error ' + e.name + ': ' + e.message + ' ' + String(e.stack).slice(0, 700))).finally(() => container.setAttribute('data-r', out.join(' '))); }}, unmount() {{}} }};"
    )]);
    doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "P", {}, []])]);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        doc.run_js();
        let inner = doc.inner();
        let app = inner.get_element_by_id("app").unwrap();
        if let Some(r) = inner
            .get_node(app)
            .unwrap()
            .attr(blitz_dom::LocalName::from("data-r"))
        {
            return r.to_string();
        }
        drop(inner);
        assert!(
            std::time::Instant::now() < until,
            "the script did not finish"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn a_video_loads_plays_seeks_and_ends() {
    let url = rustx_webview::files::url(clip());
    let got = run(&format!(
        "const v = document.createElement('video'); container.appendChild(v); const seen = []; for (const t of ['loadstart', 'loadedmetadata', 'canplay', 'play', 'playing', 'seeked', 'ended']) v.addEventListener(t, () => seen.push(t)); \
         const once = (t) => new Promise((r) => v.addEventListener(t, r, {{ once: true }})); \
         v.muted = true; v.src = {url:?}; await once('loadedmetadata'); out.push(v.videoWidth, v.videoHeight, Math.abs(v.duration - 1) < 0.1); \
         v.currentTime = 0.5; await once('seeked'); out.push(Math.abs(v.currentTime - 0.5) < 0.1); \
         await v.play(); await once('ended'); out.push(v.ended, v.paused, seen.join(','), v.canPlayType('video/webm'))"
    ));
    assert_eq!(
        got,
        "64 48 true true true true loadstart,loadedmetadata,canplay,seeked,play,playing,ended maybe"
    );
}

#[test]
fn a_file_the_page_was_not_given_does_not_load() {
    let got = run(
        "const v = document.createElement('video'); v.src = 'file:///etc/hostname'; await new Promise((r) => v.addEventListener('error', r)); out.push(v.error.code, v.networkState); try { await v.play(); } catch (e) { out.push(e.name); }",
    );
    assert_eq!(got, "4 3 NotSupportedError");
}
