// The webcam, a microphone meter and a photo button.
//
// One task owns the camera and the microphone (src/live.rs): it waits
// for each frame and publishes its pixels under a name
// (`rustx::frame::publish`). The <img> below shows that name: the
// window paints the pixels as they are, with no picture encoded or
// decoded, and only the preview's box is painted again. A frame the
// window had no time for is replaced by the next, never queued.

let mut started = false;
let mut status = "Opening the camera…".to_string();
let mut level = 0.0f32;
let mut rates = String::new();
let mut saved = String::new();

fn Preview() -> Element {
    task(move |alive| {
        let live = crate::live::Live::start();
        let said = live.describe.clone();
        let _ = alive.post(move || status = said);

        let mut since = std::time::Instant::now();
        let mut metered = since;
        let mut counted = rustx::frame::shown(crate::live::PREVIEW);
        let mut first = true;
        while alive.get() {
            if live.show_next() && std::mem::take(&mut first) && alive.post(move || started = true).is_err() {
                break;
            }
            // The meter ten times a second: a picture needs no render of
            // the page, a meter does.
            let meter = live.level();
            if metered.elapsed().as_millis() >= 100 {
                metered = std::time::Instant::now();
                if alive.post(move || level = meter).is_err() {
                    break;
                }
            }
            if since.elapsed().as_secs_f32() >= 1.0 {
                let now = rustx::frame::shown(crate::live::PREVIEW);
                let text = format!(
                    "camera {:.1} fps · shown {:.1} fps",
                    live.camera.fps(),
                    (now - counted) as f32 / since.elapsed().as_secs_f32()
                );
                println!("camera-demo: {text}");
                counted = now;
                since = std::time::Instant::now();
                if alive.post(move || rates = text).is_err() {
                    break;
                }
            }
        }
    });

    let meter = format!("width:{:.0}%;height:100%;border-radius:4px;background:{};", level * 100.0, if level > 0.85 { "#ef4444" } else if level > 0.6 { "#f59e0b" } else { "#22c55e" });
    return <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
        <div style={{ position: "relative", width: "640px", height: "360px", borderRadius: "12px", overflow: "hidden", background: "#000" }}>
            <img id="preview" alt="camera" src={rustx::frame::url(crate::live::PREVIEW)} style={{ display: "block", width: "640px", height: "360px", objectFit: "cover" }} />
            {if !started {
                <div style={{ position: "absolute", top: "0", left: "0", color: "#888", padding: "20px" }}>Waiting for the first picture…</div>
            } else {
                <span></span>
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
