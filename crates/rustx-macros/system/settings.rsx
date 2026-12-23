// The default settings screen: what the system lets an application be asked
// about. Write system/settings.rsx in your project to replace it. Open it with
// rustx::setup::open("settings").

let mut rx_settings_on_login: bool = false;
let mut rx_settings_said: String = String::new();
let mut rx_settings_news: String = String::new();
let mut rx_settings_found: bool = false;
let mut rx_settings_busy: bool = false;
let mut rx_settings_percent: u32 = 0;
let mut rx_settings_updated: bool = false;


// A window without the system's frame gets a bar to move it and the three marks back.
fn Chrome() -> Element {
    if !rustx::window::is_frameless() {
        return <div></div>;
    }
    let mark = "width:40px;height:28px;border:0;background:transparent;color:var(--rx-muted);cursor:pointer;font-size:13px;";
    return <div style={{ position: "absolute", top: "0", left: "0", right: "0", height: "32px", display: "flex", alignItems: "center", zIndex: "10" }}>
        <div style={{ flex: "1", height: "32px" }} onMouseDown={move |_| { rustx::window::drag(); }}></div>
        <button aria-label="Minimize" style={mark} onClick={move |_| { rustx::window::minimize(); }}>{"\u{2013}"}</button>
        <button aria-label="Maximize" style={mark} onClick={move |_| { rustx::window::toggle_maximize(); }}>{"\u{25A1}"}</button>
        <button aria-label="Close" style={mark} onClick={move |_| { rustx::window::shut(); }}>{"\u{2715}"}</button>
    </div>;
}

fn Page() -> Element {
    let name = rustx::window::about().name;
    let supported = rustx::autostart::supported();
    let current = rustx::autostart::is_on(&name) || rx_settings_on_login;
    let button = "padding:8px 18px;border-radius:8px;border:1px solid var(--rx-border);background:transparent;color:var(--rx-fg);cursor:pointer;font-size:14px;";
    let label = if current { "On" } else { "Off" };
    let help = if supported { "Open this application when you sign in." } else { "This system cannot do it from here." };
    return <div style={{ display: "flex", flexDirection: "column", position: "fixed", top: "0", left: "0", right: "0", bottom: "0", zIndex: "2147483000", fontFamily: "inherit", background: "var(--rx-bg)", color: "var(--rx-fg)" }}>
        {Chrome()}
        <main style={{ flex: "1", padding: "32px 36px 0" }}>
            <h1 style={{ fontSize: "22px", margin: "0 0 20px" }}>Settings</h1>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", padding: "12px 0", borderBottom: "1px solid var(--rx-border)" }}>
                <div>
                    <div style={{ fontWeight: "600" }}>Start with the session</div>
                    <div style={{ color: "var(--rx-muted)", fontSize: "13px" }}>{help}</div>
                </div>
                <button style={button} disabled={!supported} onClick={move |_| {
                    let name = rustx::window::about().name;
                    let next = !rustx::autostart::is_on(&name);
                    match rustx::autostart::set(next, &name) {
                        Ok(()) => { rx_settings_on_login = next; rx_settings_said = String::new(); }
                        Err(why) => rx_settings_said = why.to_string(),
                    }
                }}>{label}</button>
            </div>
            {if rustx::setup::updates_known() {
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", padding: "12px 0", borderBottom: "1px solid var(--rx-border)" }}>
                    <div>
                        <div style={{ fontWeight: "600" }}>Updates</div>
                        <div style={{ color: "var(--rx-muted)", fontSize: "13px" }}>{if rx_settings_news.is_empty() { "Look for a newer version.".to_string() } else { rx_settings_news.clone() }}</div>
                    </div>
                    <button style={button} disabled={rx_settings_busy} onClick={move |_| {
                        if rx_settings_updated {
                            // The new copy is started: this one leaves, or two run.
                            match rustx::setup::restart() {
                                Ok(()) => rustx::setup::quit(),
                                Err(why) => rx_settings_news = why,
                            }
                        } else if rx_settings_found {
                            rx_settings_busy = true;
                            task(async move {
                                match rustx::setup::install_update(|done| { rx_settings_percent = done as u32; rx_settings_news = format!("Downloading… {}%", rx_settings_percent); }) {
                                    Ok(()) => { rx_settings_updated = true; rx_settings_news = "Updated. Restart to use it.".to_string(); }
                                    Err(why) => rx_settings_news = why,
                                }
                                rx_settings_busy = false;
                            });
                        } else {
                            rx_settings_busy = true;
                            rx_settings_news = "Checking…".to_string();
                            task(async move {
                                match rustx::setup::check_for_update() {
                                    Ok(Some(version)) => { rx_settings_found = true; rx_settings_news = format!("Version {} is available.", version); }
                                    Ok(None) => rx_settings_news = "You have the latest version.".to_string(),
                                    Err(why) => rx_settings_news = why,
                                }
                                rx_settings_busy = false;
                            });
                        }
                    }}>{if rx_settings_updated { "Restart" } else if rx_settings_found { "Install" } else { "Check" }}</button>
                </div>
            } else {
                <div></div>
            }}
            <p style={{ color: "var(--rx-danger)", fontSize: "13px" }}>{rx_settings_said.clone()}</p>
        </main>
        <footer style={{ display: "flex", justifyContent: "flex-end", padding: "16px 36px 24px" }}>
            <button style={button} onClick={move |_| { rustx::setup::close(); }}>Close</button>
        </footer>
    </div>;
}
