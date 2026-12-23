// Les autorisations de Remote Share, dites en mots : le réseau local et les
// fichiers (Config::permissions). Linux et macOS ne demandent rien pour
// elles ; c'est ce que l'application en fait qui est expliqué ici.

fn Row(name: String) -> Element {
    let (title, why) = if name == "network" {
        ("Réseau local", "Sert les fichiers de cette machine (port 7878 par défaut) aux machines qui connaissent son code, et annonce sa présence aux autres copies (port 7879).")
    } else if name == "files" {
        ("Fichiers", "Lit les dossiers de cette machine pour les montrer et les chercher ; écrit dans Téléchargements ce qu'on lui envoie ou ce que vous téléchargez.")
    } else {
        ("Autre", "Une autorisation que l'application déclare.")
    };
    return <div style={{ padding: "14px 0", borderBottom: "1px solid #262626" }}>
        <div style={{ fontSize: "15px", fontWeight: "500" }}>{title}</div>
        <div style={{ color: "#8c8c8c", fontSize: "13px", lineHeight: "1.5", marginTop: "3px" }}>{why}</div>
    </div>;
}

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
    let rows: Vec<Element> = rustx::setup::permissions().iter().map(|name| Row(name.clone())).collect();
    let button = "padding:8px 18px;border-radius:10px;border:1px solid #262626;background:#202020;color:#f2f2f2;cursor:pointer;font-size:14px;";
    return <div style={{ display: "flex", flexDirection: "column", position: "fixed", top: "0", left: "0", right: "0", bottom: "0", zIndex: "2147483000", fontFamily: "inherit", background: "#000000", color: "#f2f2f2" }}>
        {Chrome()}
        <main style={{ flex: "1", display: "flex", justifyContent: "center", padding: "64px 36px 0", overflow: "auto" }}>
            <div style={{ width: "560px", maxWidth: "100%" }}>
                <h1 style={{ fontSize: "26px", fontWeight: "500", margin: "0 0 6px" }}>Autorisations</h1>
                <p style={{ color: "#8c8c8c", fontSize: "14px", margin: "0 0 18px" }}>Ce que Remote Share utilise sur cette machine, et pourquoi.</p>
                {rows}
            </div>
        </main>
        <footer style={{ display: "flex", justifyContent: "center", padding: "16px 36px 28px" }}>
            <button style={button} onClick={move |_| { rustx::setup::close(); }}>Fermer</button>
        </footer>
    </div>;
}
