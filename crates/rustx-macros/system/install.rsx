// The default install wizard. Write system/install.rsx in your project to
// replace it: the steps are the state of this page, and rustx::setup does the
// work (info, install, launch, quit).

let mut rx_install_step: u32 = 0;
let mut rx_install_percent: u32 = 0;
let mut rx_install_failed: String = String::new();

fn Heading(title: String, line: String) -> Element {
    return <div>
        <h1 style={{ fontSize: "22px", margin: "0 0 4px" }}>{title}</h1>
        <p style={{ color: "var(--rx-muted)", margin: "0 0 20px" }}>{line}</p>
    </div>;
}

fn Welcome() -> Element {
    let info = rustx::setup::info();
    return <div>
        {Heading(format!("Install {}", info.name), rustx::setup::version_line(&info))}
        <p style={{ color: "var(--rx-muted)", fontSize: "13px", margin: "0 0 6px" }}>Install in</p>
        <div style={{ padding: "8px 12px", border: "1px solid var(--rx-border)", borderRadius: "8px", wordBreak: "break-all" }}>{info.destination.clone()}</div>
    </div>;
}

fn Licence() -> Element {
    let info = rustx::setup::info();
    return <div>
        {Heading("Licence".to_string(), "Read it, then accept to continue.".to_string())}
        <pre style={{ maxHeight: "240px", overflow: "auto", padding: "12px", border: "1px solid var(--rx-border)", borderRadius: "8px", whiteSpace: "pre-wrap", fontSize: "12px" }}>{info.license.clone()}</pre>
    </div>;
}

fn Progress() -> Element {
    let bar = format!("{}%", rx_install_percent);
    return <div>
        {Heading("Installing…".to_string(), "This takes a moment.".to_string())}
        <div style={{ height: "8px", borderRadius: "4px", background: "var(--rx-border)", overflow: "hidden" }}>
            <div style={{ height: "100%", width: bar, background: "var(--rx-fg)" }}></div>
        </div>
    </div>;
}

fn Done() -> Element {
    let info = rustx::setup::info();
    return Heading("Ready".to_string(), format!("{} is installed.", info.name));
}

fn Failed() -> Element {
    return Heading("The installation failed".to_string(), rx_install_failed.clone());
}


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
    let has_license = !rustx::setup::info().license.is_empty();
    let button = "padding:8px 18px;border-radius:8px;border:1px solid var(--rx-border);background:transparent;color:var(--rx-fg);cursor:pointer;font-size:14px;";
    let primary = "padding:8px 18px;border-radius:8px;border:1px solid var(--rx-fg);background:var(--rx-fg);color:var(--rx-bg);cursor:pointer;font-size:14px;";
    let body = if !rx_install_failed.is_empty() {
        Failed()
    } else if rx_install_step == 0 {
        Welcome()
    } else if rx_install_step == 1 {
        Licence()
    } else if rx_install_step == 2 {
        Progress()
    } else {
        Done()
    };
    let over = rx_install_step >= 3 || !rx_install_failed.is_empty();

    return <div style={{ display: "flex", flexDirection: "column", position: "fixed", top: "0", left: "0", right: "0", bottom: "0", zIndex: "2147483000", fontFamily: "inherit", background: "var(--rx-bg)", color: "var(--rx-fg)" }}>
        {Chrome()}
        <main style={{ flex: "1", padding: "32px 36px 0", overflow: "auto" }}>{body}</main>
        <footer style={{ display: "flex", justifyContent: "flex-end", gap: "8px", padding: "16px 36px 24px" }}>
            <button style={button} disabled={rx_install_step == 2 && !over} onClick={move |_| { rustx::setup::quit(); }}>{if over { "Close" } else { "Cancel" }}</button>
            <button style={primary} disabled={rx_install_step == 2 && !over} onClick={move |_| {
                if over {
                    if rustx::setup::launch().is_ok() { rustx::setup::quit(); }
                } else if rx_install_step == 0 && has_license {
                    rx_install_step = 1;
                } else if rx_install_step < 2 {
                    rx_install_step = 2;
                    task(async move {
                        let result = rustx::setup::install(|done| { rx_install_percent = done as u32; });
                        match result {
                            Ok(()) => rx_install_step = 3,
                            Err(why) => rx_install_failed = why,
                        }
                    });
                }
            }}>{if over { "Start" } else if rx_install_step == 0 && has_license { "Next" } else if rx_install_step == 1 { "Accept and install" } else { "Install" }}</button>
        </footer>
    </div>;
}
