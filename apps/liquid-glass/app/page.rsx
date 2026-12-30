// A window of liquid glass, after iOS's Control Center: the desktop seen
// through the window (a picture taken at launch, laid where the window
// is), and over it controls of liquid glass that bend it at their rim.

let mut airplane: bool = false;
let mut wifi: bool = true;
let mut bluetooth: bool = true;
let mut cellular: bool = true;
let mut playing: bool = false;
let mut focus: bool = false;
let mut lock: bool = true;
let mut torch: bool = false;
let mut brightness: i64 = 70;
let mut volume: i64 = 45;

fn Icon(path: String, size: u32) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={path} /></svg>;
}

/// What is under the glass: the desktop under the window as main.rs
/// publishes it (60 px past each edge, as main.rs's `MARGIN`), over a wallpaper for where the screen cannot be read.
fn Wall() -> Element {
    return <div style="position:absolute;inset:0;background:radial-gradient(circle at 20% 15%, #ff6b6b 0, transparent 42%), radial-gradient(circle at 85% 30%, #4d7cff 0, transparent 45%), radial-gradient(circle at 40% 85%, #20c997 0, transparent 45%), linear-gradient(160deg, #1b1f3a, #3a1c4a);">
        <img src={rustx::frame::url("desk")} alt="" style="position:absolute;left:-60px;top:-60px;width:calc(100% + 120px);height:calc(100% + 120px);" />
    </div>;
}

/// One round toggle: its colour when on. `kind` is `glass` alone on the
/// page, `chip` inside a glass block (already over glass: no second lens).
fn Toggle(kind: &str, label: String, path: String, on: bool, colour: String, which: String) -> Element {
    let class = if on { format!("{kind} round {colour}") } else { format!("{kind} round") };
    return <button aria-label={label.clone()} title={label} className={class} onClick={move |_| {
        match which.as_str() {
            "airplane" => airplane = !airplane,
            "wifi" => wifi = !wifi,
            "bluetooth" => bluetooth = !bluetooth,
            "cellular" => cellular = !cellular,
            "lock" => lock = !lock,
            "torch" => torch = !torch,
            _ => {}
        }
    }}>{Icon(path, 24)}</button>;
}

/// Airplane, Wi-Fi, Bluetooth, mobile data: four toggles in one glass block.
fn Connectivity() -> Element {
    return <div className="glass" style="grid-column:span 2;grid-row:span 2;border-radius:32px;padding:16px;display:grid;grid-template-columns:1fr 1fr;gap:14px;place-items:center;">
        {Toggle("chip", "Airplane mode".to_string(), "M17.8 19.2 16 11l3.5-3.5C21 6 21.5 4 21 3c-1-.5-3 0-4.5 1.5L13 8 4.8 6.2c-.5-.1-.9.1-1.1.5l-.3.5c-.2.5-.1 1 .3 1.3L9 12l-2 3H4l-1 1 3 2 2 3 1-1v-3l3-2 3.5 5.3c.3.4.8.5 1.3.3l.5-.2c.4-.3.6-.7.5-1.2z".to_string(), airplane, "on-orange".to_string(), "airplane".to_string())}
        {Toggle("chip", "Mobile data".to_string(), "M2 20h.01M7 20v-4M12 20v-8M17 20V8M22 4v16".to_string(), cellular, "on-green".to_string(), "cellular".to_string())}
        {Toggle("chip", "Wi-Fi".to_string(), "M12 20h.01M2 8.82a15 15 0 0 1 20 0M5 12.86a10 10 0 0 1 14 0M8.5 16.43a5 5 0 0 1 7 0".to_string(), wifi, "on-blue".to_string(), "wifi".to_string())}
        {Toggle("chip", "Bluetooth".to_string(), "m7 7 10 10-5 5V2l5 5L7 17".to_string(), bluetooth, "on-blue".to_string(), "bluetooth".to_string())}
    </div>;
}

/// Now playing: a title, play or pause, next.
fn Media() -> Element {
    let path = if playing { "M6 4h4v16H6zM14 4h4v16h-4z" } else { "M6 3l14 9-14 9z" };
    return <div className="glass" style="grid-column:span 2;grid-row:span 2;border-radius:32px;padding:18px;display:flex;flex-direction:column;justify-content:space-between;">
        <div style="display:flex;gap:12px;align-items:center;">
            <div style="width:44px;height:44px;border-radius:10px;background:linear-gradient(135deg,#ff375f,#bf5af2);box-shadow:0 4px 12px rgba(0,0,0,0.3);"></div>
            <div style="min-width:0;">
                <div className="label">Glass</div>
                <div className="sub">rustx</div>
            </div>
        </div>
        <div style="display:flex;justify-content:center;gap:26px;align-items:center;">
            <button aria-label="Previous" style="background:transparent;">{Icon("M19 20 9 12l10-8zM5 19V5".to_string(), 22)}</button>
            <button aria-label={if playing { "Pause" } else { "Play" }} style="background:transparent;" onClick={move |_| playing = !playing}>{Icon(path.to_string(), 26)}</button>
            <button aria-label="Next" style="background:transparent;">{Icon("m5 4 10 8-10 8zM19 5v14".to_string(), 22)}</button>
        </div>
    </div>;
}

/// A tall capsule filled to `level`: the upper half raises it, the lower lowers it.
fn Level(label: String, path: String, level: i64, which: String) -> Element {
    let up = which.clone();
    let fill = format!("position:absolute;left:0;right:0;bottom:0;height:{level}%;background:rgba(255,255,255,0.9);");
    return <div className="glass" aria-label={label} style="grid-row:span 2;border-radius:30px;position:relative;overflow:hidden;">
        <div style={fill}></div>
        <div style="position:absolute;left:0;right:0;bottom:16px;display:flex;justify-content:center;color:#3a3a3c;">{Icon(path, 24)}</div>
        <button aria-label="More" style="position:absolute;left:0;right:0;top:0;height:50%;background:transparent;" onClick={move |_| {
            if up == "brightness" { brightness = (brightness + 10).min(100); } else { volume = (volume + 10).min(100); }
        }}></button>
        <button aria-label="Less" style="position:absolute;left:0;right:0;bottom:0;height:50%;background:transparent;" onClick={move |_| {
            if which == "brightness" { brightness = (brightness - 10).max(0); } else { volume = (volume - 10).max(0); }
        }}></button>
    </div>;
}

fn Focus() -> Element {
    let class = if focus { "glass on-white" } else { "glass" };
    return <button className={class} style="grid-column:span 2;border-radius:30px;display:flex;align-items:center;gap:12px;padding:0 16px;" onClick={move |_| focus = !focus}>
        <span style="width:34px;height:34px;border-radius:999px;display:flex;align-items:center;justify-content:center;background:rgba(94,92,230,0.95);color:#fff;">{Icon("M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9z".to_string(), 18)}</span>
        <span className="label">Focus</span>
    </button>;
}

fn Page() -> Element {
    return <div style="position:relative;width:100vw;height:100vh;overflow:hidden;">
        {Wall()}
        // The window itself is a pane of thick glass: the desktop bent along
        // its edge, a rim of light, no blur.
        <div className="pane"></div>
        <div style="position:relative;padding:20px 22px;">
            <div style="display:flex;align-items:center;height:44px;margin-bottom:14px;">
                <div style="flex:1;align-self:stretch;" onMouseDown={move |_| { rustx::window::drag(); }}></div>
                <button aria-label="Close" className="glass round" style="width:36px;height:36px;" onClick={move |_| { rustx::window::shut(); }}>{Icon("M18 6 6 18M6 6l12 12".to_string(), 16)}</button>
            </div>
            <div style="display:grid;grid-template-columns:repeat(4, 76px);grid-auto-rows:76px;gap:14px;justify-content:center;">
                {Connectivity()}
                {Media()}
                {Focus()}
                {Level("Brightness".to_string(), "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4".to_string(), brightness, "brightness".to_string())}
                {Level("Volume".to_string(), "M11 5 6 9H2v6h4l5 4zM15.5 8.5a5 5 0 0 1 0 7M19 5a10 10 0 0 1 0 14".to_string(), volume, "volume".to_string())}
                {Toggle("glass", "Rotation lock".to_string(), "M21 12a9 9 0 1 1-3-6.7L21 8M21 3v5h-5M10 11V9a2 2 0 1 1 4 0v2M9 11h6v5H9z".to_string(), lock, "on-white".to_string(), "lock".to_string())}
                {Toggle("glass", "Flashlight".to_string(), "M18 6c0 2-2 2-2 4v10a2 2 0 0 1-2 2h-4a2 2 0 0 1-2-2V10c0-2-2-2-2-4V2h12zM6 6h12M12 12v2".to_string(), torch, "on-white".to_string(), "torch".to_string())}
            </div>
            <div className="glass" style="margin:26px auto 0;width:300px;height:64px;border-radius:999px;display:flex;align-items:center;justify-content:space-around;">
                <span aria-label="Timer">{Icon("M10 2h4M12 14l3-3M12 22a8 8 0 1 0 0-16 8 8 0 0 0 0 16z".to_string(), 22)}</span>
                <span aria-label="Calculator">{Icon("M6 2h12a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2zM8 6h8M8 14h.01M12 14h.01M16 14h.01M8 18h.01M12 18h.01M16 18h.01".to_string(), 22)}</span>
                <span aria-label="Camera">{Icon("M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3zM12 17a4 4 0 1 0 0-8 4 4 0 0 0 0 8z".to_string(), 22)}</span>
                <span aria-label="Notes">{Icon("M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z".to_string(), 22)}</span>
            </div>
        </div>
    </div>;
}
