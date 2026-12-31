//! `navigator.mediaDevices`, `MediaStream`, `captureStream()` and
//! `MediaRecorder` in the native window (js/streams.js, src/usermedia.rs,
//! src/audio.rs). The camera is rustx-os's test pattern, which opens on
//! every machine; the sound is a realtime context, which on a machine with
//! no sound device renders to none.
#![cfg(feature = "js")]

use blitz_dom::Document as _;
use serde_json::json;

/// Runs `script` (an async function body that pushes to `out`, with
/// `root` the mounted container) and frames until it finished.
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
        "window.__rustx_react = {{ mount(name, root) {{ const out = []; const until = async (f) => {{ for (let i = 0; i < 400 && !f(); i++) await new Promise((d) => setTimeout(d, 10)); return f(); }}; (async () => {{ {script}; }})().catch((e) => out.push('error ' + e.name + ': ' + e.message)).finally(() => root.setAttribute('data-r', out.join(' '))); }}, unmount() {{}} }};"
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
fn a_camera_s_stream_plays_in_a_video() {
    let got = run(
        "const s = await navigator.mediaDevices.getUserMedia({ video: { deviceId: { exact: 'rustx:test-pattern' }, width: 64, height: 48 } }); const t = s.getVideoTracks()[0]; out.push(s.active, t.kind, t.readyState, t.getSettings().width); const v = document.createElement('video'); root.appendChild(v); let data = false; v.addEventListener('loadeddata', () => { data = true; }); v.srcObject = s; await v.play(); out.push(await until(() => v.readyState === 4 && data), v.videoWidth, v.videoHeight); const c = document.createElement('canvas'); c.width = 64; c.height = 48; root.appendChild(c); const x = c.getContext('2d'); x.drawImage(v, 0, 0); const p = x.getImageData(0, 0, 64, 48).data; let lit = 0; for (let i = 0; i < p.length; i += 4) if (p[i] + p[i + 1] + p[i + 2] > 0) lit++; out.push(lit > 1000); t.stop(); out.push(t.readyState, s.active)",
    );
    assert_eq!(got, "true video live 64 true 64 48 true ended false");
}

#[test]
fn a_canvas_s_stream_shows_what_it_draws() {
    let got = run(
        "const c = document.createElement('canvas'); c.width = 20; c.height = 10; root.appendChild(c); const x = c.getContext('2d'); x.fillStyle = 'rgb(255, 0, 0)'; x.fillRect(0, 0, 20, 10); const s = c.captureStream(); const v = document.createElement('video'); root.appendChild(v); v.srcObject = s; await v.play(); out.push(await until(() => v.videoWidth === 20), v.videoHeight); const d = document.createElement('canvas'); d.width = 20; d.height = 10; root.appendChild(d); const y = d.getContext('2d'); y.drawImage(v, 0, 0); out.push(Array.from(y.getImageData(5, 5, 1, 1).data).join(','))",
    );
    assert_eq!(got, "true 10 255,0,0,255");
}

#[test]
fn what_is_not_there_is_refused_by_name() {
    let got = run(
        "try { await navigator.mediaDevices.getUserMedia({}); } catch (e) { out.push(e.name); } try { await navigator.mediaDevices.getUserMedia({ video: { deviceId: { exact: 'no-such-camera' } } }); } catch (e) { out.push(e.name); } const devices = await navigator.mediaDevices.enumerateDevices(); out.push(Array.isArray(devices)); const c = document.createElement('canvas'); try { new MediaRecorder(c.captureStream()); } catch (e) { out.push(e.name); } out.push(MediaRecorder.isTypeSupported('video/webm'))",
    );
    assert_eq!(got, "TypeError NotFoundError true NotSupportedError false");
}

#[cfg(feature = "audio")]
#[test]
fn a_recorder_hands_over_a_wav_of_a_graph() {
    let got = run(
        "const c = new AudioContext(); const o = c.createOscillator(); const dest = c.createMediaStreamDestination(); o.connect(dest); o.start(); const r = new MediaRecorder(dest.stream); out.push(r.mimeType, MediaRecorder.isTypeSupported('audio/wav')); const chunks = []; let stopped = false; r.ondataavailable = (e) => chunks.push(e.data); r.onstop = () => { stopped = true; }; r.start(); out.push(r.state); await new Promise((d) => setTimeout(d, 300)); r.stop(); out.push(await until(() => stopped), chunks.length > 0); const b = new Blob(chunks); const head = new Uint8Array(await b.arrayBuffer()).slice(0, 4); out.push(String.fromCharCode(...head), b.size > 1000, chunks[0].type); const src = c.createMediaStreamSource(dest.stream); out.push(src.numberOfOutputs); c.close()",
    );
    assert_eq!(
        got,
        "audio/wav true recording true true RIFF true audio/wav 1"
    );
}

/// `start(timeslice)` hands a piece over every slice, `pause()` keeps what
/// plays meanwhile out, and `requestData()` hands over what is there now.
#[test]
fn a_recorder_cuts_pieces_pauses_and_hands_over_on_request() {
    let got = run(
        "const c = new AudioContext(); const o = c.createOscillator(); const dest = c.createMediaStreamDestination(); o.connect(dest); o.start(); const r = new MediaRecorder(dest.stream); const sizes = []; const seen = []; let stopped = false; r.ondataavailable = (e) => sizes.push(e.data.size); r.onpause = () => seen.push('pause'); r.onresume = () => seen.push('resume'); r.onstop = () => { stopped = true; }; r.start(50); await new Promise((d) => setTimeout(d, 400)); out.push(sizes.length >= 3, sizes.filter((n) => n > 0).length >= 2); r.pause(); out.push(r.state); await new Promise((d) => setTimeout(d, 60)); const before = sizes.length; r.requestData(); await until(() => sizes.length > before); await new Promise((d) => setTimeout(d, 200)); const quiet = sizes.slice(before + 1); out.push(quiet.length > 0, quiet.every((n) => n === 0)); r.resume(); out.push(r.state); await new Promise((d) => setTimeout(d, 150)); out.push(sizes[sizes.length - 1] > 0 || sizes[sizes.length - 2] > 0); r.stop(); out.push(await until(() => stopped), seen.join(',')); try { r.requestData(); } catch (e) { out.push(e.name); } c.close()",
    );
    assert_eq!(
        got,
        "true true paused true true recording true true pause,resume InvalidStateError"
    );
}

/// The screen, recorded: under X11 the stream shows its pictures. Elsewhere
/// it does, or the refusal names why.
#[test]
fn the_screen_s_stream_plays_or_says_why_not() {
    let got = run(
        "try { const s = await navigator.mediaDevices.getDisplayMedia({ video: true }); const v = document.createElement('video'); root.appendChild(v); v.srcObject = s; await v.play(); out.push(await until(() => v.videoWidth > 0)); s.getTracks()[0].stop(); } catch (e) { out.push(e.name); }",
    );
    if cfg!(target_os = "linux") && std::env::var_os("DISPLAY").is_some() {
        assert_eq!(got, "true");
    } else {
        // Windows and macOS record when the session lets them (macOS asks).
        assert!(got == "true" || got.ends_with("Error"), "{got}");
    }
}
