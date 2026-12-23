// « À propos » de Remote Share : ce que l'application dit d'elle-même
// (nom, version et description viennent de Config et de Cargo.toml), dans
// les couleurs de l'explorateur. S'ouvre depuis le logo de la barre du haut.

// La fenêtre n'a pas de cadre : une barre pour la déplacer et les trois boutons.
fn Chrome() -> Element {
    if !rustx::window::is_frameless() {
        return <div></div>;
    }
    let mark = "width:40px;height:28px;border:0;background:transparent;color:#8c8c8c;cursor:pointer;font-size:13px;";
    return <div style={{ position: "absolute", top: "0", left: "0", right: "0", height: "32px", display: "flex", alignItems: "center", zIndex: "10" }}>
        <div style={{ flex: "1", height: "32px" }} onMouseDown={move |_| { rustx::window::drag(); }}></div>
        <button aria-label="Réduire" style={mark} onClick={move |_| { rustx::window::minimize(); }}>{"\u{2013}"}</button>
        <button aria-label="Agrandir" style={mark} onClick={move |_| { rustx::window::toggle_maximize(); }}>{"\u{25A1}"}</button>
        <button aria-label="Fermer" style={mark} onClick={move |_| { rustx::window::shut(); }}>{"\u{2715}"}</button>
    </div>;
}

fn Page() -> Element {
    let about = rustx::window::about();
    let license = rustx::setup::info().license;
    let button = "padding:8px 18px;border-radius:10px;border:1px solid #262626;background:#202020;color:#f2f2f2;cursor:pointer;font-size:14px;";
    return <div style={{ display: "flex", flexDirection: "column", position: "fixed", top: "0", left: "0", right: "0", bottom: "0", zIndex: "2147483000", fontFamily: "inherit", background: "#000000", color: "#f2f2f2" }}>
        {Chrome()}
        <main style={{ flex: "1", display: "flex", justifyContent: "center", padding: "64px 36px 0", overflow: "auto" }}>
            <div style={{ width: "560px", maxWidth: "100%" }}>
                <div style={{ display: "flex", alignItems: "center", gap: "18px", marginBottom: "28px" }}>
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "center", width: "72px", height: "72px", borderRadius: "18px", background: "#161616", border: "1px solid #262626", color: "#f2f2f2" }}>
                        <svg width="40" height="40" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><rect x="2.75" y="3" width="9" height="6.5" rx="1.5" /><rect x="12.25" y="14.5" width="9" height="6.5" rx="1.5" /><path d="M14.5 6.25h3.25a2 2 0 0 1 2 2v3.25" /><path d="m17.5 9.5 2.25 2.25 2.25-2.25" /><path d="M9.5 17.75H6.25a2 2 0 0 1-2-2V12.5" /><path d="m2 14.75 2.25-2.25 2.25 2.25" /></svg>
                    </div>
                    <div>
                        <h1 style={{ fontSize: "26px", fontWeight: "500", margin: "0" }}>Remote Share</h1>
                        <p style={{ color: "#8c8c8c", fontSize: "14px", margin: "4px 0 0" }}>{format!("{} · version {}", about.name, about.version)}</p>
                    </div>
                </div>
                <p style={{ fontSize: "15px", lineHeight: "1.55", margin: "0 0 10px" }}>{about.description.clone()}</p>
                <p style={{ color: "#8c8c8c", fontSize: "13px", margin: "0 0 24px" }}>{about.publisher.clone()}</p>
                {if license.is_empty() {
                    <span></span>
                } else {
                    <pre style={{ maxHeight: "220px", overflow: "auto", whiteSpace: "pre-wrap", fontSize: "12px", lineHeight: "1.5", color: "#8c8c8c", background: "#161616", border: "1px solid #262626", borderRadius: "12px", padding: "14px 16px", margin: "0" }}>{license}</pre>
                }}
            </div>
        </main>
        <footer style={{ display: "flex", justifyContent: "center", gap: "10px", padding: "16px 36px 28px" }}>
            <button style={button} onClick={move |_| { rustx::setup::open("permissions"); }}>Autorisations</button>
            <button style={button} onClick={move |_| { rustx::setup::close(); }}>Fermer</button>
        </footer>
    </div>;
}
