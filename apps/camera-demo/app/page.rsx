// The webcam, a microphone meter and a photo button.
//
// One task owns the camera and the microphone (src/live.rs): it waits
// for each frame, turns it into an <img src> and posts it. A frame is
// posted only once the one before it has reached the page, so a slow
// frame drops pictures instead of queueing them.

let mut picture = String::new();
let mut status = "Opening the camera…".to_string();
let mut level = 0.0f32;
let mut rates = String::new();
let mut saved = String::new();

fn Preview() -> Element {
    task(move |alive| {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

        let live = crate::live::Live::start();
        let said = live.describe.clone();
        let _ = alive.post(move || status = said);

        let waiting = Arc::new(AtomicBool::new(false));
        let shown = Arc::new(AtomicU64::new(0));
        let mut since = std::time::Instant::now();
        let mut counted = 0u64;
        while alive.get() {
            let meter = live.level();
            if let Some(url) = live.next()
                && !waiting.swap(true, Ordering::AcqRel)
            {
                let (waiting, shown) = (waiting.clone(), shown.clone());
                let posted = alive.post(move || {
                    picture = url;
                    level = meter;
                    waiting.store(false, Ordering::Release);
                    shown.fetch_add(1, Ordering::Relaxed);
                });
                if posted.is_err() {
                    break;
                }
            }
            if since.elapsed().as_secs_f32() >= 1.0 {
                let now = shown.load(Ordering::Relaxed);
                let text = format!(
                    "camera {:.1} fps · shown {:.1} fps",
                    live.camera.fps(),
                    (now - counted) as f32 / since.elapsed().as_secs_f32()
                );
                println!("camera-demo: {text}");
                counted = now;
                since = std::time::Instant::now();
                let _ = alive.post(move || rates = text);
            }
        }
    });

    let meter = format!("width:{:.0}%;height:100%;border-radius:4px;background:{};", level * 100.0, if level > 0.85 { "#ef4444" } else if level > 0.6 { "#f59e0b" } else { "#22c55e" });
    return <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
        <div style={{ width: "640px", height: "480px", borderRadius: "12px", overflow: "hidden", background: "#000" }}>
            {if picture.is_empty() {
                <div style={{ color: "#888", padding: "20px" }}>Waiting for the first picture…</div>
            } else {
                <img id="preview" alt="camera" width="640" height="480" src={picture.clone()} style={{ display: "block", width: "640px", height: "480px", objectFit: "cover" }} />
            }}
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: "10px" }}>
            <span style={{ fontSize: "12px", color: "#9aa0a6", width: "40px" }}>Mic</span>
            <div style={{ flex: "1", height: "10px", borderRadius: "4px", background: "#26292e" }}>
                <div id="meter" style={meter}></div>
            </div>
        </div>
    </div>;
}

fn Page() -> Element {
    return <main style={{ padding: "20px 40px", display: "flex", flexDirection: "column", gap: "12px" }}>
        <div id="status" style={{ fontSize: "13px", color: "#c9ced4" }}>{status.clone()}</div>
        {Preview()}
        <div style={{ display: "flex", alignItems: "center", gap: "14px" }}>
            <button id="photo" style={{ padding: "8px 18px", borderRadius: "999px", border: "0", background: "#2f7cf6", color: "#fff", fontWeight: "600" }} onClick={move |_| {
                saved = match crate::live::photo() {
                    Ok(path) => format!("Saved {path}"),
                    Err(error) => format!("Not saved: {error}"),
                };
            }}>Take a photo</button>
            <span id="rates" style={{ fontSize: "12px", color: "#9aa0a6" }}>{rates.clone()}</span>
        </div>
        <div id="saved" style={{ fontSize: "12px", color: "#9aa0a6" }}>{saved.clone()}</div>
    </main>;
}
