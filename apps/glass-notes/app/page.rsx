// A note in a frosted-glass window, after a design of a notes editor
// floating over a room: a dark, half-clear panel with rounded corners,
// a bar of actions, a floating formatting bar, and the note itself.
//
// The note is a native <textarea> (parley's editor: no script runs on a
// keystroke). The formatting bar sets the style of the whole body;
// shortcut: per-selection formatting needs a rich-text editor, which
// rustx-ui is to bring (phase 4 of the pure-Rust plan).

let mut title = "Class 2: What is PM and Why?".to_string();
let mut bold = false;
let mut italic = false;
let mut underline = false;
let mut align = "left".to_string();
let mut note = rustx::data::read_text("note.txt").ok().flatten().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| SAMPLE.to_string());

const SAMPLE: &str = "A project manager is a professional who organizes, plans, and executes projects while working within restraints like budgets and schedules. Project managers lead entire teams, define project goals, communicate with stakeholders, and see a project through to its closure.

A project is typically divided into five different phases: initiation, planning, execution, and closure.

In this position, you play a key role in a company's success. These five skills can help you build a foundation for success in the field:

• Leadership: You'll lead a team to achieve a goal.
• Communication: You're often the first line of communication for team members, vendors, stakeholders, and customers.
• Organization: The ability to prioritize and multitask will keep projects running smoothly.
• Critical thinking: Analyzing and evaluating a situation critically helps prevent issues before they happen.
• A sense of humor: Approaching a project with a positive attitude can ease stress and energize your team.";

fn Glyph(path: String) -> Element {
    return <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={path} /></svg>;
}

fn Tool(label: String, path: String, on: bool, which: String) -> Element {
    let look = format!("width:30px;height:28px;display:flex;align-items:center;justify-content:center;border:0;border-radius:8px;color:#e8e8e8;background:{};", if on { "rgba(255,255,255,0.18)" } else { "transparent" });
    return <button aria-label={label} title={label.clone()} style={look} onClick={move |_| {
        match which.as_str() {
            "bold" => bold = !bold,
            "italic" => italic = !italic,
            "underline" => underline = !underline,
            other => align = other.to_string(),
        }
    }}>{Glyph(path)}</button>;
}

fn Bar() -> Element {
    let rule = "width:1px;height:16px;background:rgba(255,255,255,0.2);margin:0 4px;";
    return <div style={{ position: "absolute", top: "74px", left: "50%", transform: "translateX(-50%)", display: "flex", alignItems: "center", gap: "2px", padding: "4px 8px", borderRadius: "999px", background: "rgba(60,60,64,0.72)", border: "1px solid rgba(255,255,255,0.12)", boxShadow: "0 6px 24px rgba(0,0,0,0.35)", zIndex: "2" }}>
        {Tool("Gras".to_string(), "M7 5h6a3.5 3.5 0 0 1 0 7H7zM7 12h7a3.5 3.5 0 0 1 0 7H7z".to_string(), bold, "bold".to_string())}
        {Tool("Italique".to_string(), "M19 4h-9M14 20H5M15 4 9 20".to_string(), italic, "italic".to_string())}
        {Tool("Souligné".to_string(), "M6 4v6a6 6 0 0 0 12 0V4M4 20h16".to_string(), underline, "underline".to_string())}
        <span style={rule}></span>
        {Tool("Aligner à gauche".to_string(), "M4 6h16M4 12h10M4 18h14".to_string(), align == "left", "left".to_string())}
        {Tool("Centrer".to_string(), "M4 6h16M7 12h10M5 18h14".to_string(), align == "center", "center".to_string())}
        {Tool("Aligner à droite".to_string(), "M4 6h16M10 12h10M6 18h14".to_string(), align == "right", "right".to_string())}
        <span style={rule}></span>
        {Tool("Lien".to_string(), "M10 13a5 5 0 0 0 7 0l3-3a5 5 0 0 0-7-7l-1 1M14 11a5 5 0 0 0-7 0l-3 3a5 5 0 0 0 7 7l1-1".to_string(), false, "link".to_string())}
        {Tool("Citation".to_string(), "M7 7h4v4c0 3-2 5-4 6M15 7h4v4c0 3-2 5-4 6".to_string(), false, "quote".to_string())}
    </div>;
}

fn Header() -> Element {
    let pill = "height:32px;padding:0 18px;border-radius:999px;font-size:13px;";
    return <header style={{ display: "flex", alignItems: "center", gap: "10px", padding: "18px 18px 0 22px", height: "40px" }}>
        <span style={{ fontSize: "17px", fontWeight: "600", color: "#ffffff" }}>Notes</span>
        <div style={{ flex: "1", alignSelf: "stretch" }} onMouseDown={move |_| { rustx::window::drag(); }}></div>
        <button aria-label="Partager" style={{ width: "32px", height: "32px", borderRadius: "999px", border: "1px solid rgba(255,255,255,0.22)", background: "rgba(255,255,255,0.06)", color: "#e8e8e8", display: "flex", alignItems: "center", justifyContent: "center" }}>{Glyph("M18 8a3 3 0 1 0-3-3M6 15a3 3 0 1 0 0-6M18 22a3 3 0 1 0-3-3M8.6 13.5l6.8 4M15.4 6.5l-6.8 4".to_string())}</button>
        <button style={format!("{pill}border:1px solid rgba(255,255,255,0.22);background:rgba(255,255,255,0.06);color:#e8e8e8;")} onClick={move |_| { rustx::window::shut(); }}>Discard</button>
        <button style={format!("{pill}border:0;background:#2f7cf6;color:#ffffff;font-weight:500;")} onClick={move |_| {
            let _ = rustx::data::write_text("note.txt", &note);
            rustx::window::shut();
        }}>Save &amp; Close</button>
        <button aria-label="Fermer" style={{ width: "32px", height: "32px", borderRadius: "999px", border: "0", background: "rgba(255,255,255,0.12)", color: "#e8e8e8", display: "flex", alignItems: "center", justifyContent: "center" }} onClick={move |_| { rustx::window::shut(); }}>{Glyph("M6 6l12 12M18 6 6 18".to_string())}</button>
    </header>;
}

fn Body() -> Element {
    let text = format!("width:100%;min-height:340px;margin-top:14px;resize:none;border:0;font-family:inherit;background:transparent;font-size:13px;line-height:1.6;color:#e6e6e6;outline:none;text-align:{};font-weight:{};font-style:{};text-decoration:{};", align, if bold { "600" } else { "400" }, if italic { "italic" } else { "normal" }, if underline { "underline" } else { "none" });
    return <div style={{ margin: "34px 18px 18px", flex: "1", minHeight: "0", overflowY: "auto", borderRadius: "18px", background: "rgba(20,20,22,0.55)", border: "1px solid rgba(255,255,255,0.08)", padding: "44px 26px 24px" }}>
        <div style={{ fontSize: "10px", letterSpacing: "0.08em", textTransform: "uppercase", color: "#a8a8a8" }}>Title</div>
        <input style={{ width: "100%", marginTop: "6px", paddingBottom: "12px", border: "0", borderBottom: "1px solid rgba(255,255,255,0.14)", background: "transparent", color: "#ffffff", fontSize: "15px", fontWeight: "500", outline: "none" }} value={title.clone()} onInput={move |event| { title = event.value; }} />
        <textarea aria-label="Note" style={text} value={note.clone()} onInput={move |event| { note = event.value; }}></textarea>
    </div>;
}

fn Page() -> Element {
    // The window: a dark tint over whatever is behind, rounded by the page.
    return <div style={{ position: "relative", height: "100vh", boxSizing: "border-box", display: "flex", flexDirection: "column", borderRadius: "28px", background: "rgba(38,40,44,0.62)", border: "1px solid rgba(255,255,255,0.16)", overflow: "hidden" }}>
        {Header()}
        {Bar()}
        {Body()}
    </div>;
}
