//! The Web Audio API in the native window (src/audio.rs, js/audio.js):
//! graphs rendered offline and read back, and a realtime context, which on
//! a machine with no sound device renders to none.
#![cfg(feature = "audio")]

use blitz_dom::Document as _;
use serde_json::json;

/// Runs `script` (an async function body that pushes to `out`) and frames
/// until it finished.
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
        "window.__rustx_react = {{ mount(name, container) {{ const out = []; (async () => {{ {script}; }})().catch((e) => out.push('error ' + e.name + ': ' + e.message)).finally(() => container.setAttribute('data-r', out.join(' '))); }}, unmount() {{}} }};"
    )]);
    doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "P", {}, []])]);
    // 30 s and not 10: a realtime context took 9.4 s alone on a loaded
    // machine, and failed under a full parallel test run. A test that
    // finishes returns at once, so the margin costs nothing.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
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
fn an_oscillator_through_a_gain_renders_offline() {
    let got = run(
        "const c = new OfflineAudioContext(1, 4410, 44100); const o = c.createOscillator(); o.frequency.value = 441; const g = c.createGain(); g.gain.value = 0.5; o.connect(g).connect(c.destination); o.start(); const b = await c.startRendering(); const d = b.getChannelData(0); let peak = 0; for (const v of d) peak = Math.max(peak, Math.abs(v)); out.push(b.length, b.sampleRate, b.numberOfChannels, peak > 0.45 && peak < 0.55, Math.abs(d[25] - 0.5) < 0.01)",
    );
    assert_eq!(got, "4410 44100 1 true true");
}

#[test]
fn a_buffer_source_plays_the_page_samples_and_ends() {
    let got = run(
        "const c = new OfflineAudioContext(2, 100, 8000); const b = c.createBuffer(2, 50, 8000); b.getChannelData(0).fill(0.25); b.copyToChannel(new Float32Array(50).fill(-1), 1); const s = new AudioBufferSourceNode(c, { buffer: b }); let ended = false; s.onended = () => { ended = true; }; s.connect(c.destination); s.start(0, 0); const r = await c.startRendering(); for (let i = 0; i < 100 && !ended; i++) await new Promise((d) => setTimeout(d, 20)); out.push(r.getChannelData(0)[10], r.getChannelData(1)[10], r.getChannelData(0)[80], ended)",
    );
    assert_eq!(got, "0.25 -1 0 true");
}

#[test]
fn params_automate_and_errors_are_the_spec_s() {
    let got = run(
        "const c = new OfflineAudioContext(1, 8000, 8000); const s = c.createConstantSource(); s.offset.setValueAtTime(0, 0); s.offset.linearRampToValueAtTime(1, 1); s.connect(c.destination); s.start(); const r = (await c.startRendering()).getChannelData(0); out.push(Math.abs(r[4000] - 0.5) < 0.01); const a = c.createAnalyser(); try { a.fftSize = 100; } catch (e) { out.push(e.name); } try { s.start(); } catch (e) { out.push(e.name); } try { s.offset.exponentialRampToValueAtTime(0, 1); } catch (e) { out.push(e.name); } const other = new OfflineAudioContext(1, 10, 8000); try { s.connect(other.destination); } catch (e) { out.push(e.name); } out.push(c.createGain().gain.defaultValue, c.createBiquadFilter().type, c.destination.numberOfInputs)",
    );
    assert_eq!(
        got,
        "true IndexSizeError InvalidStateError RangeError InvalidAccessError 1 lowpass 1"
    );
}

#[test]
fn a_wav_file_decodes() {
    // 8 samples of 16-bit mono PCM at 8000 Hz, half scale.
    let got = run(
        "const n = 8, bytes = new Uint8Array(44 + n * 2), v = new DataView(bytes.buffer); const s = (o, t) => { for (let i = 0; i < 4; i++) bytes[o + i] = t.charCodeAt(i); }; s(0, 'RIFF'); v.setUint32(4, 36 + n * 2, true); s(8, 'WAVE'); s(12, 'fmt '); v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true); v.setUint32(24, 8000, true); v.setUint32(28, 16000, true); v.setUint16(32, 2, true); v.setUint16(34, 16, true); s(36, 'data'); v.setUint32(40, n * 2, true); for (let i = 0; i < n; i++) v.setInt16(44 + i * 2, 16384, true); const c = new OfflineAudioContext(1, 8, 8000); const b = await c.decodeAudioData(bytes.buffer); out.push(b.length, b.getChannelData(0)[3]); try { await c.decodeAudioData(new Uint8Array([1, 2, 3]).buffer); } catch (e) { out.push(e.name); }",
    );
    assert_eq!(got, "8 0.5 EncodingError");
}

#[test]
fn a_realtime_context_runs_its_clock() {
    let got = run(
        "const c = new AudioContext(); const o = c.createOscillator(); const g = c.createGain(); g.gain.value = 0; o.connect(g).connect(c.destination); o.start(); await c.resume(); const t0 = c.currentTime; await new Promise((d) => setTimeout(d, 300)); out.push(c.currentTime > t0, c.sampleRate > 0, c.state); await c.close(); out.push(c.state)",
    );
    assert_eq!(got, "true true running closed");
}
