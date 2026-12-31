// The explorer: a bar across the top, the rail of sections on the left,
// the machine's folders beside it, and the folder you are in on the
// right. Nothing is made up: every machine, folder, file and address is
// the user's, read from their machines over the local network.
//
// The parts are shadcn/ui (Dialog, Button), recharts (the two charts)
// and lucide's icons drawn as native SVG (`icon`, at the end), on Tailwind.
//
// Keys: Ctrl+F searches the machine; Backspace goes to the parent
// folder; Ctrl+B shows or hides the folders; Ctrl+I the file's panel.

let mut me: Me = Me::default();
let mut devices: Vec<Device> = Vec::new();
let mut loaded: bool = false;
let mut current: String = String::new();
let mut path: String = String::new();
let mut tree: Vec<(String, String, Vec<Entry>)> = Vec::new();
let mut opened: Vec<String> = Vec::new();
let mut recent: Vec<Entry> = Vec::new();
// `found`, `failed` et `busy` sont pris par les pages système de rustx
// (paramètres, installation, mise à jour) : un même nom y est un même état.
let mut results: Vec<Entry> = Vec::new();
let mut query: String = String::new();
let mut searched: String = String::new();
let mut tab: String = "dirs".to_string();
let mut section: String = "files".to_string();
let mut side_open: bool = true;
let mut info_open: bool = false;
let mut selected: String = String::new();
let mut card: String = String::new();
let mut tags: Vec<(String, String, String)> = Vec::new();
let mut tag_pick: String = String::new();
let mut new_tag: String = String::new();
let mut usage: Vec<Usage> = Vec::new();
let mut usage_error: String = String::new();
let mut activity: Vec<Transfer> = Vec::new();
let mut heard: Vec<Peer> = Vec::new();
let mut peer_tick: u32 = 0;
// Nos invitations en cours (adresses), et celle reçue qui attend une réponse.
let mut inviting: Vec<String> = Vec::new();
let mut invite_open: bool = false;
let mut invite_id: u64 = 0;
let mut invite_name: String = String::new();
let mut invite_addr: String = String::new();
let mut unreachable: Vec<(String, String)> = Vec::new();
let mut pair_open: bool = false;
let mut pair_addr: String = String::new();
let mut pair_code: String = String::new();
let mut pair_error: String = String::new();
let mut send_open: bool = false;
let mut send_files: Vec<String> = Vec::new();
let mut send_entry: String = String::new();
let mut send_targets: Vec<String> = Vec::new();
let mut chooser: bool = false;
let mut path_menu: bool = false;
let mut loading_files: Vec<String> = Vec::new();
let mut toast: String = String::new();
let mut toast_tick: u32 = 0;
// A press on a file of this machine: where, and which, until it moves far
// enough to become a drag out of the window, or is released.
let mut grab: (f64, f64, String) = (0.0, 0.0, String::new());

fn Page() -> Element {
    effect((), || {
        if !loaded {
            me = load_me();
            devices = load_devices();
            tags = load_tags();
            activity = load_activity();
            let all = machines(&me, &devices);
            current = all[0].addr.clone();
            ask_list(&all[0], "");
            ask_recent(&all[0]);
            loaded = true;
        }
    });

    // Answers from the network, as they come.
    async move {
        loop {
            rustx::time::sleep(std::time::Duration::from_millis(120)).await;
            // Les machines du réseau, en direct : une lecture par seconde, et
            // l'écran ne change que si la liste change.
            peer_tick += 1;
            if peer_tick >= 8 {
                peer_tick = 0;
                let now = peers();
                if now != heard {
                    heard = now;
                }
            }
            for done in take_done() {
                match done {
                    Done::Listed { device, path: at, entries } => match entries {
                        Ok(list) => {
                            tree = with_listing(&tree, &device, &at, list);
                            unreachable = unreachable.iter().filter(|f| f.0 != device).cloned().collect();
                        }
                        Err(problem) => {
                            if at.is_empty() {
                                unreachable = unreachable.iter().filter(|f| f.0 != device).cloned().chain([(device.clone(), problem)]).collect();
                            }
                        }
                    },
                    Done::Recent { device, entries } => {
                        if device == current {
                            recent = entries.unwrap_or_default();
                        }
                    }
                    Done::Found { device, query: q, entries } => {
                        if device == current && q == searched {
                            results = entries.unwrap_or_default();
                        }
                    }
                    Done::Used { device, usage: u } => {
                        if device == current {
                            match u {
                                Ok(list) => {
                                    usage = list;
                                    usage_error = String::new();
                                }
                                Err(problem) => usage_error = problem,
                            }
                        }
                    }
                    Done::Fetched { name, result } => {
                        loading_files = loading_files.iter().filter(|b| **b != name).cloned().collect();
                        toast = match result {
                            Ok(at) => format!("{name} est dans {}", at.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()),
                            Err(problem) => format!("{name} : {problem}"),
                        };
                        toast_tick = 0;
                        activity = load_activity();
                    }
                    Done::Sent { name, to, result } => {
                        loading_files = loading_files.iter().filter(|b| **b != name).cloned().collect();
                        toast = match result {
                            Ok(_) => format!("{name} envoyé à {to}."),
                            Err(problem) => format!("{name} n'a pas pu aller sur {to} : {problem}"),
                        };
                        toast_tick = 0;
                        activity = load_activity();
                        let d = find(&machines(&me, &devices), &current);
                        ask_list(&d, &path);
                        ask_recent(&d);
                    }
                    Done::Greeted { addr, result } => match result {
                        Ok(hello) => {
                            let named = if hello.name.is_empty() { addr.clone() } else { hello.name.clone() };
                            let mut all: Vec<Device> = devices.iter().filter(|d| d.addr != addr).cloned().collect();
                            let added = Device { name: named.clone(), addr: addr.clone(), code: pair_code.trim().to_string(), email: hello.email };
                            all.push(added.clone());
                            if let Some(problem) = save_devices(&all) {
                                pair_error = format!("Enregistrement impossible : {problem}");
                            } else {
                                devices = all;
                                pair_open = false;
                                current = addr.clone();
                                usage = Vec::new();
                                path = String::new();
                                ask_list(&added, "");
                                ask_recent(&added);
                                toast = format!("{named} est associé.");
                                toast_tick = 0;
                            }
                        }
                        Err(problem) => pair_error = format!("{addr} ne répond pas : {problem}"),
                    },
                    Done::Invited { addr, result } => {
                        inviting = inviting.iter().filter(|a| **a != addr).cloned().collect();
                        match result {
                            Ok(added) => {
                                let all = with_device(&devices, &added);
                                toast = match save_devices(&all) {
                                    Some(problem) => format!("Enregistrement impossible : {problem}"),
                                    None => format!("{} a accepté : les deux machines sont associées.", added.name),
                                };
                                devices = all;
                                ask_list(&added, "");
                            }
                            Err(problem) => toast = format!("Invitation à {addr} : {problem}"),
                        }
                        toast_tick = 0;
                    }
                    Done::Asked { id, name, addr } => {
                        invite_id = id;
                        invite_name = name;
                        invite_addr = addr;
                        invite_open = true;
                    }
                    Done::Settled { id } => {
                        if id == invite_id {
                            invite_open = false;
                        }
                    }
                    Done::Paired { device } => {
                        let all = with_device(&devices, &device);
                        toast = match save_devices(&all) {
                            Some(problem) => format!("Enregistrement impossible : {problem}"),
                            None => format!("{} est associé.", device.name),
                        };
                        toast_tick = 0;
                        devices = all;
                        ask_list(&device, "");
                    }
                }
            }
        }
    };

    // The folder on screen follows its machine; the network is listened to.
    async move {
        loop {
            rustx::time::sleep(std::time::Duration::from_secs(4)).await;
            if loaded {
                let d = find(&machines(&me, &devices), &current);
                ask_list(&d, &path);
                ask_recent(&d);
            }
            if !toast.is_empty() {
                toast_tick += 1;
                if toast_tick >= 2 {
                    toast = String::new();
                    toast_tick = 0;
                }
            }
        }
    };

    // The two chart screens stay mounted, invisible when not shown: mounting
    // recharts again cost 100 ms of JavaScript at each visit.
    let middle = match section.as_str() {
        "home" => Machines(),
        "storage" | "activity" => <span className="hidden"></span>,
        _ => Files(),
    };
    let shown = |on: bool| if on { "flex min-w-0 flex-1" } else { "invisible pointer-events-none absolute inset-0 flex" };
    let storage = <div className={shown(section == "storage")} aria-hidden={if section == "storage" { "false" } else { "true" }}>{Storage()}</div>;
    let activity_screen = <div className={shown(section == "activity")} aria-hidden={if section == "activity" { "false" } else { "true" }}>{Activity()}</div>;

    return <div className="flex h-screen w-screen select-none flex-col overflow-hidden bg-pane font-sans text-text" tabindex="-1" autofocus="" onKeyDown={move |event| {
        let key = event.key.to_lowercase();
        if event.control && key == "b" {
            side_open = !side_open;
        } else if event.control && key == "i" {
            info_open = !info_open;
        } else if event.control && key == "f" {
            section = "files".to_string();
            side_open = true;
        } else if key == "escape" {
            chooser = false;
            path_menu = false;
        }
    }}>
        <header className="flex h-[68px] shrink-0 items-center justify-between border-b border-rule px-[17px]">
            <button className="text-[#e8e8e8] hover:text-white" title="À propos de Remote Share" onClick={move |_| { rustx::setup::open("about"); }}>{app_logo(26, "")}</button>
            <div className="h-full flex-1 self-stretch" onMouseDown={move |_| { rustx::window::drag(); }}></div>
            {Status()}
            <div className="ml-3">{WindowButtons()}</div>
        </header>
        <div className="flex min-h-0 flex-1">
            {Rail()}
            <div className="relative flex min-w-0 flex-1">
                {middle}
                {storage}
                {activity_screen}
            </div>
        </div>
        {Pair()}
        {InviteAsk()}
        {Send()}
        {Toast()}
    </div>;
}

// ---- the top bar and the rail -----------------------------------------------

/// The window has no system frame (`Config::frameless`): these three give
/// back what its buttons did.
fn WindowButtons() -> Element {
    let k = "flex h-7 w-7 items-center justify-center rounded-md text-[#8a8a8a] hover:bg-[#1f1f1f] hover:text-white";
    return <div className="flex shrink-0 items-center gap-0.5">
        <button className={k} aria-label="Réduire" onClick={move |_| { rustx::window::minimize(); }}>
            <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.3" aria-hidden="true"><line x1="2" y1="6" x2="10" y2="6"></line></svg>
        </button>
        <button className={k} aria-label="Agrandir" onClick={move |_| { rustx::window::toggle_maximize(); }}>
            <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.3" aria-hidden="true"><rect x="2" y="2" width="8" height="8" rx="1"></rect></svg>
        </button>
        <button className="flex h-7 w-7 items-center justify-center rounded-md text-[#8a8a8a] hover:bg-[#e5484d] hover:text-white" aria-label="Fermer" onClick={move |_| { rustx::window::shut(); }}>
            <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.3" aria-hidden="true"><line x1="2.5" y1="2.5" x2="9.5" y2="9.5"></line><line x1="9.5" y1="2.5" x2="2.5" y2="9.5"></line></svg>
        </button>
    </div>;
}

fn Status() -> Element {
    let shown = format!("{} · port {} · code {}", me.name, port(), me.code);
    return <button className="flex items-center gap-2 rounded-lg px-3 py-1.5 text-[12px] text-muted hover:bg-well hover:text-text" title="Ce que les autres machines doivent saisir pour lire ce dossier" onClick={move |_| { section = "home".to_string(); }}>
        <span className="h-[7px] w-[7px] rounded-full bg-[#3ecf6e]"></span>
        <span>{shown}</span>
    </button>;
}

fn Rail() -> Element {
    return <nav className="flex w-[57px] shrink-0 flex-col items-center gap-[11px] border-r border-rule pt-[11px]">
        {RailButton("home".to_string(), "Machines".to_string())}
        {RailButton("files".to_string(), "Fichiers".to_string())}
        {RailButton("storage".to_string(), "Stockage".to_string())}
        {RailButton("activity".to_string(), "Activité".to_string())}
    </nav>;
}

fn RailButton(id: String, label: String) -> Element {
    let on = section == id;
    let look = if on { "bg-[#232323] text-[#f2f2f2]" } else { "text-[#8a8a8a] hover:text-[#d0d0d0]" };
    let icon = match id.as_str() {
        "home" => {icon("IconHome", 21, 1.6, "")},
        "files" => {icon("IconFiles", 21, 1.6, "")},
        "storage" => {icon("IconStorage", 21, 1.6, "")},
        _ => {icon("IconActivity", 21, 1.6, "")},
    };
    let goes = id.clone();
    return <div className="relative flex w-full justify-center">
        {if on {
            <span className="absolute left-0 top-1/2 h-[24px] w-[5px] -translate-y-1/2 rounded-r-[3px] bg-mark shadow-[0_0_14px_3px_rgba(229,41,47,0.55)]"></span>
        } else {
            <span className="hidden"></span>
        }}
        <button className={format!("flex h-[40px] w-[40px] items-center justify-center rounded-[10px] {look}")} title={label} onClick={move |_| {
            section = goes.clone();
            if goes == "storage" {
                // The last reading stays on screen while the new one comes:
                // its chart stays mounted (a new one is 100 ms of JavaScript).
                usage_error = String::new();
                ask_usage(&find(&machines(&me, &devices), &current));
            }
            if goes == "activity" {
                activity = load_activity();
            }
        }}>{icon}</button>
    </div>;
}

// ---- the folders of a machine ---------------------------------------------------

fn Files() -> Element {
    return <div className="flex min-w-0 flex-1">
        {if side_open { Side() } else { <span className="hidden"></span> }}
        {Main()}
        {if info_open { Info() } else { <span className="hidden"></span> }}
    </div>;
}

fn Side() -> Element {
    let all = machines(&me, &devices);
    let here = find(&all, &current);
    let body = if !query.trim().is_empty() && searched == query.trim() {
        Found()
    } else if tab == "tags" {
        Tags()
    } else {
        Tree()
    };
    return <aside className="flex w-[300px] shrink-0 flex-col border-r border-rule">
        <div className="relative flex h-[50px] shrink-0 items-center justify-between border-b border-rule pl-[20px] pr-[14px]">
            <button className="flex min-w-0 items-center gap-1.5 text-[17px] font-medium tracking-[-0.01em] text-[#f2f2f2]" title="Changer de machine" onClick={move |_| { chooser = !chooser; }}>
                <span className="truncate">{here.name.clone()}</span>
            </button>
            <div className="flex items-center gap-[10px] text-[#8a8a8a]">
                <button className="hover:text-text" title="Associer une machine" onClick={move |_| {
                    pair_addr = String::new();
                    pair_code = String::new();
                    pair_error = String::new();
                    pair_open = true;
                }}>{icon("IconPlus", 21, 1.5, "")}</button>
                <button className="hover:text-text" title="Masquer les dossiers (Ctrl+B)" onClick={move |_| { side_open = false; }}>{icon("IconSidebar", 19, 1.5, "")}</button>
            </div>
            {if chooser { Chooser() } else { <span className="hidden"></span> }}
        </div>
        <label className="flex h-[50px] shrink-0 items-center gap-[12px] border-b border-rule px-[20px] text-[#8a8a8a]">
            {icon("IconSearch", 20, 1.6, "")}
            <input className="min-w-0 flex-1 bg-transparent text-[17px] text-text" placeholder="Rechercher" value={query.clone()} onInput={move |event| {
                query = event.value;
                if query.trim().is_empty() {
                    results = Vec::new();
                    searched = String::new();
                } else {
                    // The index answers in milliseconds: search as one types.
                    searched = query.trim().to_string();
                    ask_search(&find(&machines(&me, &devices), &current), &searched);
                }
            }} />
            {if query.is_empty() {
                <span className="hidden"></span>
            } else {
                <button className="hover:text-text" title="Effacer" onClick={move |_| {
                    query = String::new();
                    searched = String::new();
                    results = Vec::new();
                }}>{icon("IconClose", 16, 2.0, "")}</button>
            }}
        </label>
        <div className="mx-[10px] mt-[8px] flex h-[39px] shrink-0 rounded-[10px] bg-[#000] p-[3px]">
            {Segment("dirs".to_string(), "Dossiers".to_string())}
            {Segment("tags".to_string(), "Tags".to_string())}
        </div>
        <div className="thin-scroll mt-[10px] min-h-0 flex-1 overflow-y-auto px-[10px] pb-4">
            {body}
        </div>
    </aside>;
}

fn Segment(id: String, label: String) -> Element {
    let on = tab == id;
    let look = if on { "bg-[#232323] text-[#f2f2f2]" } else { "text-[#a8a8a8] hover:text-text" };
    return <button className={format!("flex flex-1 items-center justify-center rounded-[8px] text-[14px] {look}")} onClick={move |_| {
        tab = id.clone();
        tag_pick = String::new();
    }}>{label}</button>;
}

/// The list of machines, under the name of the one shown.
fn Chooser() -> Element {
    let all = machines(&me, &devices);
    return <div className="absolute left-[12px] top-[46px] z-40 w-[276px] rounded-xl bg-raise p-1.5 shadow-2xl ring-1 ring-rule">
        {all.iter().enumerate().map(|(i, d)| MachineOption(d.clone(), i == 0)).collect::<Vec<_>>()}
        <div className="my-1 h-px bg-rule"></div>
        <button className="flex h-9 w-full items-center gap-2 rounded-lg px-2.5 text-[13px] text-muted hover:bg-chip hover:text-text" onClick={move |_| {
            chooser = false;
            pair_addr = String::new();
            pair_code = String::new();
            pair_error = String::new();
            pair_open = true;
        }}>{icon("IconPlus", 15, 2.0, "")}Associer une machine</button>
    </div>;
}

fn MachineOption(d: Device, local: bool) -> Element {
    let on = d.addr == current;
    let down = unreachable.iter().any(|f| f.0 == d.addr);
    let note = if local { "cet ordinateur".to_string() } else { d.addr.clone() };
    let addr = d.addr.clone();
    let picked = d.clone();
    return <button className={format!("flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left hover:bg-chip {}", if on { "bg-chip" } else { "" })} onClick={move |_| {
        current = addr.clone();
        usage = Vec::new();
        path = String::new();
        selected = String::new();
        card = String::new();
        recent = Vec::new();
        results = Vec::new();
        searched = String::new();
        query = String::new();
        chooser = false;
        ask_list(&picked, "");
        ask_recent(&picked);
    }}>
        {icon("IconMachine", 16, 1.6, "")}
        <span className="min-w-0 flex-1">
            <span className="block truncate text-[13px] text-text">{d.name.clone()}</span>
            <span className="block truncate text-[11px] text-faint">{note}</span>
        </span>
        {if down { {icon("IconOffline", 14, 2.0, "text-[#e5484d]")} } else if on { {icon("IconCheck", 14, 2.0, "")} } else { <span></span> }}
    </button>;
}

fn Tree() -> Element {
    let top: Vec<Entry> = cached(&tree, &current, "").into_iter().filter(|e| e.dir).collect();
    let down = unreachable.iter().find(|f| f.0 == current).map(|f| f.1.clone()).unwrap_or_default();
    if !down.is_empty() {
        return <div className="px-3 py-6 text-[13px] leading-relaxed text-muted">
            <p className="text-text">Machine injoignable</p>
            <p className="mt-1">{down}</p>
        </div>;
    }
    if top.is_empty() {
        let empty = if is_cached(&tree, &current, "") { "Aucun dossier ici. Les fichiers sont à droite." } else { "Lecture…" };
        return <p className="px-3 py-6 text-[13px] text-muted">{empty}</p>;
    }
    let last = top.len() - 1;
    return <div>
        {top.iter().enumerate().map(|(i, e)| Branch(e.clone(), 0, i == last)).collect::<Vec<_>>()}
    </div>;
}

/// A folder and, when open, its folders under it, joined by guide lines.
fn Branch(e: Entry, depth: u32, last: bool) -> Element {
    let key = format!("{}|{}", current, e.path);
    let open = has(&opened, &key);
    let kids: Vec<Entry> = if open { cached(&tree, &current, &e.path).into_iter().filter(|k| k.dir).collect() } else { Vec::new() };
    let count = kids.len();
    let at = e.path.clone();
    let on = path == e.path && section == "files";
    let files = e.count.saturating_sub(e.dirs);
    let text = if on || depth == 0 { "text-[#e6e6e6]" } else { "text-[#8f8f8f]" };
    let badge = if on { "bg-[#3a3a3a] text-[#f2f2f2]" } else { "bg-[#1f1f1f] text-[#8f8f8f]" };
    let indent = format!("padding-left: {}px", 10 + depth * 29);
    let line_x = format!("left: {}px", (depth * 29).saturating_sub(14));
    return <div className="relative">
        {if depth > 0 {
            <span className="pointer-events-none absolute top-0 h-[19px] w-[12px] rounded-bl-[6px] border-b border-l border-[#333]" style={line_x.clone()}></span>
        } else {
            <span className="hidden"></span>
        }}
        {if depth > 0 && !last {
            <span className="pointer-events-none absolute bottom-0 top-[19px] border-l border-[#333]" style={line_x.clone()}></span>
        } else {
            <span className="hidden"></span>
        }}
        <button className={format!("flex h-[38px] w-full items-center gap-[12px] rounded-[9px] pr-[6px] text-left text-[16px] {} {}", text, if on { "bg-[#232323]" } else { "hover:bg-[#1b1b1b]" })} style={indent} title={e.name.clone()} onClick={move |_| {
            section = "files".to_string();
            path = at.clone();
            selected = String::new();
            card = String::new();
            let d = find(&machines(&me, &devices), &current);
            ask_list(&d, &at);
            if !(open && on) {
                opened = if open { opened.clone() } else { toggled(&opened, &key) };
            } else {
                opened = toggled(&opened, &key);
            }
        }}>
            {if depth < 2 {
                {icon_painted("IconFolder", 19, 1.4, "", "#707070", "#707070")}
            } else {
                {icon_painted("IconFolder", 19, 1.4, "", "none", "#707070")}
            }}
            <span className="min-w-0 flex-1 truncate">{e.name.clone()}</span>
            {if files > 0 {
                <span className={format!("flex h-[25px] min-w-[25px] items-center justify-center rounded-[6px] px-1.5 text-[15px] {badge}")}>{files.to_string()}</span>
            } else {
                <span className="hidden"></span>
            }}
        </button>
        {if count > 0 {
            <div>
                {kids.iter().enumerate().map(|(i, k)| Branch(k.clone(), depth + 1, i + 1 == count)).collect::<Vec<_>>()}
            </div>
        } else {
            <span className="hidden"></span>
        }}
    </div>;
}

fn Found() -> Element {
    if results.is_empty() {
        return <p className="px-3 py-6 text-[13px] text-muted">{format!("Rien ne s'appelle « {} » ici.", searched)}</p>;
    }
    return <div className="flex flex-col">
        <p className="px-2 pb-2 text-[12px] text-faint">{format!("{} résultat(s)", results.len())}</p>
        {results.iter().map(|e| FoundRow(e.clone())).collect::<Vec<_>>()}
    </div>;
}

fn FoundRow(e: Entry) -> Element {
    let at = e.path.clone();
    // A folder found opens itself; a file opens its folder, picked.
    let folder = if e.dir { e.path.clone() } else { parent_of(&e.path) };
    let shown = if folder.is_empty() { "ordinateur".to_string() } else { folder.clone() };
    return <button className={format!("flex w-full items-center gap-[10px] rounded-[9px] px-[10px] py-[7px] text-left hover:bg-[#1b1b1b] {}", if selected == e.path { "bg-[#232323]" } else { "" })} onClick={move |_| {
        section = "files".to_string();
        path = folder.clone();
        selected = at.clone();
        info_open = true;
        ask_list(&find(&machines(&me, &devices), &current), &folder);
    }}>
        {logo_of(&e, 18, "shrink-0")}
        <span className="min-w-0 flex-1">
            <span className="block truncate text-[14px] text-text">{e.name.clone()}</span>
            <span className="block truncate text-[11px] text-faint">{shown}</span>
        </span>
    </button>;
}

fn Tags() -> Element {
    let counts = tag_counts(&tags);
    if counts.is_empty() {
        return <p className="px-3 py-6 text-[13px] leading-relaxed text-muted">Aucun tag. Choisissez un fichier, ouvrez son panneau (Ctrl+I) et ajoutez-lui un mot.</p>;
    }
    return <div className="flex flex-col gap-[2px]">
        {counts.iter().map(|(w, n)| TagRow(w.clone(), *n)).collect::<Vec<_>>()}
    </div>;
}

fn TagRow(word: String, count: usize) -> Element {
    let on = tag_pick == word;
    let w = word.clone();
    return <button className={format!("flex h-[38px] w-full items-center gap-[12px] rounded-[9px] px-[10px] text-left text-[16px] {}", if on { "bg-[#232323] text-[#e6e6e6]" } else { "text-[#bdbdbd] hover:bg-[#1b1b1b]" })} onClick={move |_| {
        tag_pick = if tag_pick == w { String::new() } else { w.clone() };
        section = "files".to_string();
    }}>
        {icon("IconTag", 17, 1.5, "text-[#707070]")}
        <span className="min-w-0 flex-1 truncate">{word.clone()}</span>
        <span className={format!("flex h-[25px] min-w-[25px] items-center justify-center rounded-[6px] px-1.5 text-[15px] {}", if on { "bg-[#3a3a3a] text-[#f2f2f2]" } else { "bg-[#1f1f1f] text-[#8f8f8f]" })}>{count.to_string()}</span>
    </button>;
}

// ---- the folder you are in ---------------------------------------------------------

fn Main() -> Element {
    let all = machines(&me, &devices);
    let here = find(&all, &current);
    let entries = cached(&tree, &current, &path);
    let dirs: Vec<Entry> = entries.iter().filter(|e| e.dir).cloned().collect();
    let files: Vec<Entry> = entries.iter().filter(|e| !e.dir).cloned().collect();
    let title = if !tag_pick.is_empty() { format!("# {}", tag_pick) } else if path.is_empty() { "Ordinateur".to_string() } else { name_of(&path) };
    let at_root = path.is_empty();
    let tagged_list: Vec<Entry> = tagged(&tags, &tag_pick).iter().filter(|(m, _)| *m == here.name).map(|(_, p)| entry_at(&tree, &recent, &results, &current, p).unwrap_or(Entry { name: name_of(p), path: p.clone(), ..Entry::default() })).collect();
    let body = if !tag_pick.is_empty() {
        Table(format!("Fichiers tagués « {} »", tag_pick), tagged_list, "Aucun fichier de cette machine ne porte ce tag.".to_string())
    } else {
        Contents(dirs, files, at_root)
    };
    return <main className="flex min-w-0 flex-1 flex-col">
        <div className="relative flex h-[50px] shrink-0 items-center justify-between border-b border-rule pl-[18px] pr-[14px]">
            <div className="flex min-w-0 items-center gap-[10px]">
                {if side_open {
                    <span className="hidden"></span>
                } else {
                    <button className="text-[#8a8a8a] hover:text-text" title="Afficher les dossiers (Ctrl+B)" onClick={move |_| { side_open = true; }}>{icon("IconSidebar", 19, 1.5, "")}</button>
                }}
                <button className="flex min-w-0 items-center gap-[8px] text-[17px] text-[#f2f2f2]" title="Dossiers parents" onClick={move |_| { path_menu = !path_menu; }}>
                    <span className="truncate">{title}</span>
                    {icon("IconDown", 16, 1.6, "text-[#7a7a7a]")}
                </button>
            </div>
            <div className="flex items-center gap-[10px] text-[#8a8a8a]">
                <button className="hover:text-text" title="Ajouter des fichiers dans ce dossier" onClick={move |_| {
                    send_files = Vec::new();
                    send_entry = String::new();
                    send_targets = vec![current.clone()];
                    send_open = true;
                }}>{icon("IconPlus", 21, 1.5, "")}</button>
                <button className={if info_open { "text-text" } else { "hover:text-text" }} title="Panneau du fichier (Ctrl+I)" onClick={move |_| { info_open = !info_open; }}>{icon("IconPanel", 19, 1.5, "")}</button>
            </div>
            {if path_menu { PathMenu() } else { <span className="hidden"></span> }}
        </div>
        <div className="thin-scroll min-h-0 flex-1 overflow-y-auto bg-stage px-[18px] pb-8 pt-[28px]">
            {body}
        </div>
    </main>;
}

/// The folders of the folder as cards, then its files.
fn Contents(dirs: Vec<Entry>, files: Vec<Entry>, at_root: bool) -> Element {
    return <div className="flex flex-col">
        {if dirs.is_empty() {
            <span className="hidden"></span>
        } else {
            <section className="mb-[30px]">
                <h2 className="text-[25px] font-normal tracking-[-0.015em] text-[#f2f2f2]">Types de fichiers</h2>
                <div className="thin-scroll -mx-1 mt-[17px] flex gap-[25px] overflow-x-auto px-1 pb-2">
                    {dirs.iter().map(|d| Card(d.clone())).collect::<Vec<_>>()}
                </div>
            </section>
        }}
        {if at_root {
            Table("Récemment téléchargés".to_string(), recent.clone(), "Aucun fichier pour l'instant. Ajoutez-en avec le + en haut à droite.".to_string())
        } else {
            Table("Fichiers".to_string(), files.clone(), "Ce dossier ne contient aucun fichier.".to_string())
        }}
        {if at_root && !files.is_empty() {
            Table("À la racine".to_string(), files.clone(), String::new())
        } else {
            <span className="hidden"></span>
        }}
    </div>;
}

/// The folders from the root down to this one.
fn PathMenu() -> Element {
    let steps = crumbs(&path);
    return <div className="absolute left-[12px] top-[46px] z-40 min-w-[240px] rounded-xl bg-raise p-1.5 shadow-2xl ring-1 ring-rule">
        {Crumb("Ordinateur".to_string(), String::new(), 0)}
        {steps.iter().enumerate().map(|(i, (n, p))| Crumb(n.clone(), p.clone(), i as u32 + 1)).collect::<Vec<_>>()}
    </div>;
}

fn Crumb(name: String, at: String, depth: u32) -> Element {
    let pad = format!("padding-left: {}px", 10 + depth * 14);
    let on = at == path;
    return <button className={format!("flex h-9 w-full items-center gap-2 rounded-lg pr-3 text-[13px] hover:bg-chip {}", if on { "text-text" } else { "text-muted" })} style={pad} onClick={move |_| {
        path = at.clone();
        tag_pick = String::new();
        path_menu = false;
        selected = String::new();
        ask_list(&find(&machines(&me, &devices), &current), &at);
    }}>
        {icon("IconFolder", 15, 1.5, "")}
        {name.clone()}
    </button>;
}

/// A folder as a card: its picture, its name, how many kinds of file.
fn Card(e: Entry) -> Element {
    let on = card == e.path;
    let at = e.path.clone();
    let into = e.path.clone();
    let key = format!("{}|{}", current, e.path);
    let label = find(&machines(&me, &devices), &current).name;
    return <button className={format!("flex w-[203px] shrink-0 flex-col items-center rounded-[13px] pb-[20px] pt-[20px] {}", if on { "bg-[#1b1b1b]" } else { "hover:bg-[#121212]" })} title="Double-cliquer pour ouvrir" onClick={move |_| { card = at.clone(); }} onDoubleClick={move |_| {
        path = into.clone();
        card = String::new();
        selected = String::new();
        if !has(&opened, &key) {
            opened = toggled(&opened, &key);
        }
        ask_list(&find(&machines(&me, &devices), &current), &into);
    }}>
        <FolderArt label={label} className="h-[130px] w-[156px]" />
        <span className="mt-[30px] block w-full truncate px-3 text-center text-[15px] font-medium text-[#f2f2f2]">{e.name.clone()}</span>
        <span className="mt-[6px] text-[15px] text-[#8a8a8a]">{kinds_label(e.kinds)}</span>
    </button>;
}

fn Table(title: String, rows: Vec<Entry>, empty: String) -> Element {
    if rows.is_empty() && empty.is_empty() {
        return <span className="hidden"></span>;
    }
    return <section className="mb-[30px]">
        <h2 className="text-[25px] font-normal tracking-[-0.015em] text-[#f2f2f2]">{title}</h2>
        <div className="mt-[20px] overflow-hidden rounded-[13px] border border-rule bg-[#161616]">
            <div className={format!("grid h-[57px] {} items-center bg-[#101010] px-[20px] text-[15px] text-[#8a8a8a]", columns(info_open))}>
                <span>Fichier</span>
                <span className="pl-[18px]">Utilisateur</span>
                <span>Taille</span>
                {if info_open { <span className="hidden"></span> } else { <span>Modifié</span> }}
                <span></span>
            </div>
            {if rows.is_empty() {
                <p className="px-[20px] py-[18px] text-[14px] text-muted">{empty.clone()}</p>
            } else {
                <div>
                    {rows.iter().map(|e| Row(e.clone())).collect::<Vec<_>>()}
                </div>
            }}
        </div>
    </section>;
}

/// A file: who put it there, how big, when. Double-click: download it,
/// or open it when it is on this machine.
fn Row(e: Entry) -> Element {
    let all = machines(&me, &devices);
    let here = find(&all, &current);
    let local = current == all[0].addr;
    let who = if e.by.is_empty() { if here.email.is_empty() { here.name.clone() } else { here.email.clone() } } else { e.by.clone() };
    let on = selected == e.path;
    let loading = has(&loading_files, &e.name);
    let at = e.path.clone();
    let got = e.clone();
    let got2 = e.clone();
    let got3 = e.clone();
    let from = here.clone();
    let from2 = here.clone();
    let me_now = me.clone();
    let me_now2 = me.clone();
    let me_now3 = me.clone();
    let pressed = e.path.clone();
    let dragged = e.clone();
    return <div className={format!("group px-[20px] {}", if on { "bg-[#1f1f1f]" } else { "hover:bg-[#1a1a1a]" })} onClick={move |_| { selected = at.clone(); }} onMouseDown={move |event| {
        if local && event.button == 0 {
            grab = (event.x, event.y, pressed.clone());
        }
    }} onMouseMove={move |event| {
        if grab.2 == dragged.path && (event.x - grab.0).abs() + (event.y - grab.1).abs() > 6.0 {
            grab.2 = String::new();
            if let Err(problem) = drag_local(&me_now3, &dragged) {
                toast = problem;
                toast_tick = 0;
            }
        }
    }} onMouseUp={move |_| grab.2 = String::new()} onMouseLeave={move |_| grab.2 = String::new()} onDoubleClick={move |_| {
        if local {
            if let Err(problem) = open_local(&me_now, &got) {
                toast = problem;
                toast_tick = 0;
            }
        } else {
            loading_files = toggled(&loading_files, &got.name);
            fetch(&from, &got);
        }
    }}>
        <div className={format!("grid h-[55px] {} items-center border-t border-rule", columns(info_open))}>
        <span className="flex min-w-0 items-center gap-[12px]">
            {logo_of(&e, 20, "shrink-0")}
            <span className="truncate text-[15px] text-[#ececec]">{e.name.clone()}</span>
        </span>
        <span className="flex min-w-0 items-center gap-[10px] pl-[18px]">
            <span className="flex h-[25px] w-[25px] shrink-0 items-center justify-center rounded-full border border-[#555] text-[12px] text-[#bdbdbd]">{initial(&who)}</span>
            <span className="truncate text-[15px] text-[#ececec]">{who.clone()}</span>
        </span>
        <span className="text-[14px] text-[#8a8a8a]">{size_label(e.size)}</span>
        {if info_open { <span className="hidden"></span> } else { <span className="text-[14px] text-[#8a8a8a]">{date_label(e.modified)}</span> }}
        <span className="flex items-center justify-end gap-1 text-[#8a8a8a]">
            {if loading {
                {icon("IconRefresh", 16, 2.0, "animate-spin")}
            } else if local {
                <button className="rounded-md p-1.5 opacity-0 hover:bg-chip hover:text-text group-hover:opacity-100" title="Ouvrir" onClick={move |_| {
                    if let Err(problem) = open_local(&me_now2, &got2) {
                        toast = problem;
                        toast_tick = 0;
                    }
                }}>{icon("IconOpen", 16, 2.0, "")}</button>
            } else {
                <button className="rounded-md p-1.5 opacity-0 hover:bg-chip hover:text-text group-hover:opacity-100" title="Télécharger dans Téléchargements" onClick={move |_| {
                    loading_files = toggled(&loading_files, &got2.name);
                    fetch(&from2, &got2);
                }}>{icon("IconDownload", 16, 2.0, "")}</button>
            }}
            <button className="rounded-md p-1.5 opacity-0 hover:bg-chip hover:text-text group-hover:opacity-100" title="Envoyer vers d'autres machines" onClick={move |_| {
                send_files = Vec::new();
                send_entry = got3.path.clone();
                selected = got3.path.clone();
                send_targets = Vec::new();
                send_open = true;
            }}>{icon("IconShare", 16, 2.0, "")}</button>
        </span>
        </div>
    </div>;
}

/// The panel of the chosen file: what it is, its tags, what to do with it.
fn Info() -> Element {
    let all = machines(&me, &devices);
    let here = find(&all, &current);
    let local = current == all[0].addr;
    let picked = entry_at(&tree, &recent, &results, &current, &selected);
    let Some(e) = picked else {
        return <aside className="flex w-[300px] shrink-0 flex-col border-l border-rule bg-pane px-5 py-6">
            <p className="text-[15px] text-text">Aucun fichier choisi</p>
            <p className="mt-2 text-[13px] leading-relaxed text-muted">Cliquez sur un fichier pour voir ses détails, ses tags, et l’envoyer.</p>
        </aside>;
    };
    let words = tags_of(&tags, &here.name, &e.path);
    let machine = here.name.clone();
    let at = e.path.clone();
    let got = e.clone();
    let got2 = e.clone();
    let from = here.clone();
    let me_now = me.clone();
    let where_ = if parent_of(&e.path).is_empty() { "Ordinateur".to_string() } else { parent_of(&e.path) };
    let by = if e.by.is_empty() { "—".to_string() } else { e.by.clone() };
    let loading = has(&loading_files, &e.name);
    return <aside className="thin-scroll flex w-[300px] shrink-0 flex-col overflow-y-auto border-l border-rule bg-pane px-5 py-6">
        <div className="flex items-start justify-between gap-3">
            <div className="flex h-[52px] w-[52px] items-center justify-center rounded-xl bg-well">{logo_of(&e, 28, "")}</div>
            <button className="text-muted hover:text-text" title="Fermer" onClick={move |_| { info_open = false; }}>{icon("IconClose", 17, 2.0, "")}</button>
        </div>
        <p className="mt-4 break-all text-[16px] font-medium text-text">{e.name.clone()}</p>
        <dl className="mt-4 grid grid-cols-[84px_1fr] gap-y-2 text-[13px]">
            <dt className="text-faint">Machine</dt><dd className="truncate text-text">{here.name.clone()}</dd>
            <dt className="text-faint">Dossier</dt><dd className="truncate text-text">{where_}</dd>
            <dt className="text-faint">Taille</dt><dd className="text-text">{size_label(e.size)}</dd>
            <dt className="text-faint">Modifié</dt><dd className="text-text">{date_label(e.modified)}</dd>
            <dt className="text-faint">Envoyé par</dt><dd className="truncate text-text">{by}</dd>
            <dt className="text-faint">Type</dt><dd className="text-text">{kind_label(&e.name)}</dd>
        </dl>
        <p className="mt-6 text-[12px] font-medium uppercase tracking-wide text-faint">Tags</p>
        <div className="mt-2 flex flex-wrap gap-1.5">
            {words.iter().map(|w| TagChip(machine.clone(), at.clone(), w.clone())).collect::<Vec<_>>()}
            <input className="h-7 w-[110px] rounded-md bg-well px-2 text-[12px]" placeholder="Ajouter…" value={new_tag.clone()} onInput={move |event| new_tag = event.value} onKeyDown={move |event| {
                let word = new_tag.trim().to_lowercase();
                if event.key == "Enter" && !word.is_empty() {
                    let mut all_tags = tags.clone();
                    if !all_tags.iter().any(|t| t.0 == machine && t.1 == at && t.2 == word) {
                        all_tags.push((machine.clone(), at.clone(), word));
                    }
                    if let Some(problem) = save_tags(&all_tags) {
                        toast = format!("Tag non enregistré : {problem}");
                        toast_tick = 0;
                    } else {
                        tags = all_tags;
                    }
                    new_tag = String::new();
                }
            }} />
        </div>
        <div className="mt-8 flex flex-col gap-2">
            {if local {
                <Button variant="secondary" className="h-10 justify-start gap-2 rounded-lg text-[13px]" onClick={move |_| {
                    if let Err(problem) = open_local(&me_now, &got) {
                        toast = problem;
                        toast_tick = 0;
                    }
                }}>{icon("IconOpen", 16, 2.0, "")}Ouvrir</Button>
            } else {
                <Button variant="secondary" className="h-10 justify-start gap-2 rounded-lg text-[13px]" disabled={loading} onClick={move |_| {
                    loading_files = toggled(&loading_files, &got.name);
                    fetch(&from, &got);
                }}>{icon("IconDownload", 16, 2.0, "")}{if loading { "Téléchargement…" } else { "Télécharger" }}</Button>
            }}
            <Button variant="secondary" className="h-10 justify-start gap-2 rounded-lg text-[13px]" onClick={move |_| {
                send_files = Vec::new();
                send_entry = got2.path.clone();
                send_targets = Vec::new();
                send_open = true;
            }}>{icon("IconShare", 16, 2.0, "")}Envoyer vers…</Button>
        </div>
        <p className="mt-6 text-[11px] leading-relaxed text-faint">{format!("Les téléchargements vont dans {}.", downloads_label())}</p>
    </aside>;
}

fn TagChip(machine: String, at: String, word: String) -> Element {
    let w = word.clone();
    return <span className="flex h-7 items-center gap-1 rounded-md bg-chip pl-2 pr-1 text-[12px] text-text">
        {word.clone()}
        <button className="rounded p-0.5 text-muted hover:text-text" title="Retirer" onClick={move |_| {
            let rest: Vec<(String, String, String)> = tags.iter().filter(|t| !(t.0 == machine && t.1 == at && t.2 == w)).cloned().collect();
            if save_tags(&rest).is_none() {
                tags = rest;
            }
        }}>{icon("IconClose", 12, 2.0, "")}</button>
    </span>;
}

// ---- machines, storage, activity ----------------------------------------------------

fn Screen(title: String, about: String, body: Element) -> Element {
    return <main className="thin-scroll min-w-0 flex-1 overflow-y-auto bg-stage px-[36px] pb-10 pt-[30px]">
        <h1 className="text-[25px] font-normal tracking-[-0.015em] text-[#f2f2f2]">{title}</h1>
        <p className="mt-1.5 max-w-[640px] text-[14px] text-muted">{about}</p>
        <div className="mt-7">{body}</div>
    </main>;
}

fn Machines() -> Element {
    let ip_note = match lan_address() {
        Some(addr) => format!("Les autres machines vous joignent à l'adresse {addr}."),
        None => format!("Les autres machines vous joignent à l'adresse IP de cet ordinateur, port {}.", port()),
    };
    let body = <div className="flex max-w-[900px] flex-col gap-8">
        <section className="rounded-[13px] border border-rule bg-[#161616] p-6">
            <h2 className="text-[17px] text-text">Cet ordinateur</h2>
            <p className="mt-1 text-[13px] text-muted">{ip_note}</p>
            <div className="mt-5 grid grid-cols-2 gap-4">
                <label className="flex flex-col gap-1.5 text-[12px] text-faint">Nom sur le réseau
                    <input className="h-10 rounded-lg bg-well px-3 text-[14px] text-text" value={me.name.clone()} onInput={move |event| { me.name = event.value; }} onBlur={move |_| { keep_me(); }} />
                </label>
                <label className="flex flex-col gap-1.5 text-[12px] text-faint">Votre adresse e-mail
                    <input className="h-10 rounded-lg bg-well px-3 text-[14px] text-text" placeholder="vous@exemple.fr" value={me.email.clone()} onInput={move |event| { me.email = event.value; }} onBlur={move |_| { keep_me(); }} />
                </label>
            </div>
            <p className="mt-4 text-[13px] text-muted">Tous les fichiers et dossiers de cet ordinateur sont visibles et téléchargeables par les machines qui ont son code, sauf les noms cachés (commençant par un point) et les dossiers du système (/proc, /sys, /dev, /run).</p>
            <div className="mt-4 flex items-end gap-3">
                <div className="flex flex-col gap-1.5 text-[12px] text-faint">Code d’association
                    <span className="flex h-10 items-center rounded-lg bg-well px-4 font-medium tracking-[0.3em] text-[18px] text-text">{me.code.clone()}</span>
                </div>
                <Button variant="secondary" className="h-10 rounded-lg text-[13px]" onClick={move |_| {
                    me.code = new_code();
                    keep_me();
                    toast = "Nouveau code : les machines associées devront le saisir à nouveau.".to_string();
                    toast_tick = 0;
                }}>{icon("IconRefresh", 15, 2.0, "")}Changer</Button>
            </div>
        </section>
        <section>
            <div className="flex items-center justify-between">
                <h2 className="text-[17px] text-text">Machines associées</h2>
                <Button className="h-9 rounded-lg text-[13px]" onClick={move |_| {
                    pair_addr = String::new();
                    pair_code = String::new();
                    pair_error = String::new();
                    pair_open = true;
                }}>{icon("IconPlus", 15, 2.0, "")}Associer</Button>
            </div>
            {if devices.is_empty() {
                <p className="mt-3 text-[13px] text-muted">Aucune machine associée. Lancez l’explorateur sur un autre ordinateur, puis associez-le avec son adresse et son code.</p>
            } else {
                <div className="mt-3 overflow-hidden rounded-[13px] border border-rule bg-[#161616]">
                    {devices.iter().map(|d| Paired(d.clone())).collect::<Vec<_>>()}
                </div>
            }}
        </section>
        <section>
            <h2 className="text-[17px] text-text">Sur le réseau local</h2>
            {Heard()}
        </section>
    </div>;
    return Screen("Machines".to_string(), "Cet ordinateur ouvre tous ses fichiers aux machines qui ont son code ; chacune vous ouvre les siens.".to_string(), body);
}

fn Heard() -> Element {
    if heard.is_empty() {
        return <p className="mt-3 text-[13px] text-muted">Aucune autre machine entendue pour l’instant. Lancez l’explorateur sur un autre ordinateur du même réseau (Wi-Fi ou câble) : il apparaît ici en une seconde.</p>;
    }
    return <div className="mt-3 overflow-hidden rounded-[13px] border border-rule bg-[#161616]">
        {heard.iter().map(|p| HeardRow(p.clone())).collect::<Vec<_>>()}
    </div>;
}

fn HeardRow(p: Peer) -> Element {
    let a = p.addr.clone();
    let b = p.addr.clone();
    let paired = is_paired(&devices, &p.addr);
    let waiting = has(&inviting, &p.addr);
    let state = if p.online { "en ligne".to_string() } else { quiet_label(p.quiet) };
    let dot = if p.online { "text-[#3ecf6e]" } else { "text-[#5b5b5b]" };
    let actions = if paired {
        <span className="text-[12px] text-faint">Associée</span>
    } else {
        <div className="flex items-center gap-2">
            <Button variant="secondary" className="h-8 rounded-lg text-[12px]" title="Associer avec le code de l’autre machine" onClick={move |_| {
                pair_addr = a.clone();
                pair_code = String::new();
                pair_error = String::new();
                pair_open = true;
            }}>Code</Button>
            <Button className="h-8 rounded-lg text-[12px]" disabled={waiting || !p.online} title="L’autre machine reçoit une notification : si elle accepte, chacune garde le code de l’autre" onClick={move |_| {
                if !has(&inviting, &b) {
                    inviting = toggled(&inviting, &b);
                    ask_invite(&b);
                    toast = "Invitation envoyée : en attente de la réponse (une minute au plus).".to_string();
                    toast_tick = 0;
                }
            }}>{if waiting { "En attente…" } else { "Inviter" }}</Button>
        </div>
    };
    return <div className="flex h-[55px] items-center gap-3 border-t border-rule px-5 first:border-t-0">
        {icon("IconOnline", 17, 2.0, dot)}
        <span className="min-w-0 flex-1 truncate text-[14px] text-text">{p.name.clone()}</span>
        <span className="text-[12px] text-faint">{state}</span>
        <span className="text-[13px] text-muted">{p.addr.clone()}</span>
        {actions}
    </div>;
}

fn Paired(d: Device) -> Element {
    let addr = d.addr.clone();
    let addr2 = d.addr.clone();
    let down = unreachable.iter().find(|f| f.0 == d.addr).map(|f| f.1.clone());
    let picked = d.clone();
    return <div className="flex h-[55px] items-center gap-3 border-t border-rule px-5 first:border-t-0">
        {icon("IconMachine", 17, 2.0, "text-[#9a9a9a]")}
        <span className="min-w-0 flex-1">
            <span className="block truncate text-[14px] text-text">{d.name.clone()}</span>
            <span className="block truncate text-[12px] text-faint">{if d.email.is_empty() { d.addr.clone() } else { format!("{} · {}", d.email, d.addr) }}</span>
        </span>
        {match down {
            Some(problem) => <span className="max-w-[260px] truncate text-[12px] text-[#e5484d]" title={problem.clone()}>{problem.clone()}</span>,
            None => <span></span>,
        }}
        <Button variant="secondary" className="h-8 rounded-lg text-[12px]" onClick={move |_| {
            current = addr.clone();
            usage = Vec::new();
            path = String::new();
            recent = Vec::new();
            section = "files".to_string();
            ask_list(&picked, "");
            ask_recent(&picked);
        }}>Ouvrir</Button>
        <button className="rounded-md p-2 text-muted hover:bg-chip hover:text-[#e5484d]" title="Dissocier" onClick={move |_| {
            let rest: Vec<Device> = devices.iter().filter(|x| x.addr != addr2).cloned().collect();
            if save_devices(&rest).is_none() {
                devices = rest;
                if current == addr2 {
                    current = machines(&me, &devices)[0].addr.clone();
                    usage = Vec::new();
                    path = String::new();
                }
            }
        }}>{icon("IconTrash", 16, 2.0, "")}</button>
    </div>;
}

fn Storage() -> Element {
    let here = find(&machines(&me, &devices), &current);
    let total: u64 = usage.iter().map(|u| u.bytes).sum();
    let files: u32 = usage.iter().map(|u| u.files).sum();
    let body = if !usage_error.is_empty() {
        <p className="text-[14px] text-[#e5484d]">{usage_error.clone()}</p>
    } else if usage.is_empty() {
        <p className="text-[14px] text-muted">Lecture du disque…</p>
    } else {
        <div className="flex max-w-[900px] items-center gap-10 rounded-[13px] border border-rule bg-[#161616] p-6">
            <div className="relative w-[280px] shrink-0">
                <StoragePie data={slices(&usage)} />
                <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center">
                    <span className="text-[22px] text-text">{size_label(total)}</span>
                    <span className="text-[12px] text-muted">{format!("{files} fichiers")}</span>
                </div>
            </div>
            <div className="flex min-w-0 flex-1 flex-col">
                {usage.iter().map(|u| Legend(u.clone(), total)).collect::<Vec<_>>()}
            </div>
        </div>
    };
    return Screen("Stockage".to_string(), format!("Ce qu'occupent les fichiers de {}, par type.", here.name), body);
}

fn Legend(u: Usage, total: u64) -> Element {
    let dot = format!("background:{}", color_of(&u.kind));
    let share = (u.bytes * 100).checked_div(total).unwrap_or(0);
    return <div className="flex h-[44px] items-center gap-3 border-t border-rule first:border-t-0">
        <span className="h-[10px] w-[10px] rounded-full" style={dot}></span>
        <span className="flex-1 text-[14px] text-text">{u.kind.clone()}</span>
        <span className="w-[110px] whitespace-nowrap text-right text-[13px] text-muted">{format!("{} fichiers", u.files)}</span>
        <span className="w-[90px] text-right text-[13px] text-text">{size_label(u.bytes)}</span>
        <span className="w-[48px] text-right text-[13px] text-faint">{format!("{share} %")}</span>
    </div>;
}

fn Activity() -> Element {
    let latest: Vec<Transfer> = activity.iter().rev().take(50).cloned().collect();
    let body = <div className="flex max-w-[980px] flex-col gap-8">
        <div className="rounded-[13px] border border-rule bg-[#161616] p-6">
            <div className="mb-3 flex items-center gap-5 text-[12px] text-muted">
                <span className="flex items-center gap-2"><span className="h-[9px] w-[9px] rounded-sm bg-mark"></span>Envoyés</span>
                <span className="flex items-center gap-2"><span className="h-[9px] w-[9px] rounded-sm bg-[#d9d9d9]"></span>Reçus et téléchargés</span>
            </div>
            <ActivityBars data={per_day(&activity, 14)} />
        </div>
        {if latest.is_empty() {
            <p className="text-[14px] text-muted">Aucun transfert pour l’instant.</p>
        } else {
            <div className="overflow-hidden rounded-[13px] border border-rule bg-[#161616]">
                <div className="grid h-[57px] grid-cols-[120px_minmax(0,1fr)_minmax(0,1fr)_100px_170px] items-center bg-[#101010] px-[20px] text-[15px] text-[#8a8a8a]">
                    <span>Sens</span><span>Fichier</span><span>Machine</span><span>Taille</span><span>Date</span>
                </div>
                {latest.iter().map(|t| Moved(t.clone())).collect::<Vec<_>>()}
            </div>
        }}
    </div>;
    return Screen("Activité".to_string(), "Les fichiers envoyés, reçus et téléchargés ces quatorze derniers jours.".to_string(), body);
}

fn Moved(t: Transfer) -> Element {
    let tone = if t.kind == "envoyé" { "text-[#ff8a8e]" } else { "text-[#d9d9d9]" };
    return <div className="mx-[20px] grid h-[50px] grid-cols-[120px_minmax(0,1fr)_minmax(0,1fr)_100px_170px] items-center border-t border-rule text-[14px]">
        <span className={tone}>{t.kind.clone()}</span>
        <span className="truncate text-text">{t.name.clone()}</span>
        <span className="truncate text-muted">{t.peer.clone()}</span>
        <span className="text-muted">{size_label(t.bytes)}</span>
        <span className="text-muted">{date_label(t.at)}</span>
    </div>;
}

// ---- dialogs and messages --------------------------------------------------------

fn keep_me() {
    if let Some(problem) = save_me(&me) {
        toast = format!("Non enregistré : {problem}");
        toast_tick = 0;
    }
    share(&me);
}

fn Pair() -> Element {
    return <Dialog open={pair_open} onOpenChange={move |given: rustx::Value| { pair_open = given.as_bool().unwrap_or(false); }}>
        <DialogContent className="left-[calc(50%-210px)] top-[calc(50%-190px)] w-[420px] max-w-[calc(100vw-2rem)] translate-x-0 translate-y-0 gap-0 rounded-2xl border border-rule bg-raise p-6 text-text sm:max-w-[420px]">
            <DialogTitle className="text-[19px] font-medium">Associer une machine</DialogTitle>
            <DialogDescription className="mt-1 text-[13px] text-muted">Sur l’autre ordinateur, ouvrez Machines : son adresse et son code y sont affichés.</DialogDescription>
            <label className="mt-5 flex flex-col gap-1.5 text-[12px] text-faint">Adresse
                <input className="h-10 rounded-lg bg-well px-3 text-[14px] text-text" placeholder="192.168.1.20:7878" value={pair_addr.clone()} onInput={move |event| pair_addr = event.value} />
            </label>
            <label className="mt-3 flex flex-col gap-1.5 text-[12px] text-faint">Code d’association
                <input className="h-10 rounded-lg bg-well px-3 text-[14px] tracking-[0.3em] text-text" placeholder="000000" value={pair_code.clone()} onInput={move |event| pair_code = event.value} />
            </label>
            {if pair_error.is_empty() {
                <span className="hidden"></span>
            } else {
                <p className="mt-3 text-[13px] text-[#e5484d]">{pair_error.clone()}</p>
            }}
            <div className="mt-6 flex justify-end gap-2">
                <Button variant="secondary" className="h-10 rounded-lg text-[13px]" onClick={move |_| { pair_open = false; }}>Annuler</Button>
                <Button className="h-10 rounded-lg text-[13px]" onClick={move |_| {
                    let mut addr = pair_addr.trim().to_string();
                    if !addr.is_empty() && !addr.contains(':') {
                        addr = format!("{addr}:7878");
                    }
                    if addr.is_empty() || pair_code.trim().len() != 6 {
                        pair_error = "Saisissez l'adresse et le code à six chiffres.".to_string();
                    } else {
                        pair_error = "Connexion…".to_string();
                        pair_addr = addr.clone();
                        ask_hello(&addr);
                    }
                }}>Associer</Button>
            </div>
        </DialogContent>
    </Dialog>;
}

/// Une invitation reçue : accepter ouvre nos fichiers à l'autre machine et
/// nous ouvre les siens ; la notification du système pose la même question.
fn InviteAsk() -> Element {
    let who = if invite_name.is_empty() { invite_addr.clone() } else { invite_name.clone() };
    return <Dialog open={invite_open} onOpenChange={move |given: rustx::Value| {
        if !given.as_bool().unwrap_or(false) && invite_open {
            answer_invite(invite_id, false);
            invite_open = false;
        }
    }}>
        <DialogContent className="left-[calc(50%-210px)] top-[calc(50%-120px)] w-[420px] max-w-[calc(100vw-2rem)] translate-x-0 translate-y-0 gap-0 rounded-2xl border border-rule bg-raise p-6 text-text sm:max-w-[420px]">
            <DialogTitle className="text-[19px] font-medium">{format!("{who} vous invite")}</DialogTitle>
            <DialogDescription className="mt-1 text-[13px] text-muted">{format!("{} ({}) veut s'associer à cet ordinateur. Accepter lui ouvre vos fichiers et vous ouvre les siens ; aucun code à saisir. Sans réponse en une minute, l'invitation tombe.", who, invite_addr)}</DialogDescription>
            <div className="mt-6 flex justify-end gap-2">
                <Button variant="secondary" className="h-10 rounded-lg text-[13px]" onClick={move |_| {
                    answer_invite(invite_id, false);
                    invite_open = false;
                }}>Refuser</Button>
                <Button className="h-10 rounded-lg text-[13px]" onClick={move |_| {
                    answer_invite(invite_id, true);
                    invite_open = false;
                }}>Accepter</Button>
            </div>
        </DialogContent>
    </Dialog>;
}

/// Send files to one or several machines: files picked on this one, or
/// the chosen file of the machine shown.
fn Send() -> Element {
    let all = machines(&me, &devices);
    let from = find(&all, &current);
    let entry = entry_at(&tree, &recent, &results, &current, &send_entry);
    let what = match &entry {
        Some(e) => format!("{} · depuis {}", e.name, from.name),
        None => if send_files.is_empty() { "Aucun fichier choisi".to_string() } else { format!("{} fichier(s) de cet ordinateur", send_files.len()) },
    };
    let relaying = entry.is_some();
    let kind = entry.as_ref().map_or("file", |e| if e.dir { FOLDER } else { file_icon(&e.name) });
    let targets: Vec<Device> = all.iter().filter(|d| !(relaying && d.addr == current)).cloned().collect();
    let ready = (relaying || !send_files.is_empty()) && !send_targets.is_empty();
    let into = if path.is_empty() { "Téléchargements".to_string() } else { format!("« {} »", name_of(&path)) };
    let where_note = format!("Sur {}, les fichiers vont dans {} ; ailleurs, dans Téléchargements.", from.name, into);
    return <Dialog open={send_open} onOpenChange={move |given: rustx::Value| { send_open = given.as_bool().unwrap_or(false); }}>
        <DialogContent className="left-[calc(50%-230px)] top-[calc(50%-240px)] w-[460px] max-w-[calc(100vw-2rem)] translate-x-0 translate-y-0 gap-0 rounded-2xl border border-rule bg-raise p-6 text-text sm:max-w-[460px]">
            <DialogTitle className="text-[19px] font-medium">Envoyer</DialogTitle>
            <DialogDescription className="mt-1 text-[13px] text-muted">{where_note}</DialogDescription>
            <div className="mt-5 flex items-center gap-3 rounded-xl bg-well px-4 py-3">
                {file_logo(kind, 20, "")}
                <span className="min-w-0 flex-1 truncate text-[13px]">{what}</span>
                {if relaying {
                    <span></span>
                } else {
                    <Button variant="secondary" className="h-8 rounded-lg text-[12px]" onClick={move |_| {
                        let picked = pick_files();
                        if !picked.is_empty() {
                            send_files = picked;
                        }
                    }}>{icon("IconUpload", 14, 2.0, "")}Choisir…</Button>
                }}
            </div>
            <p className="mt-5 text-[12px] font-medium uppercase tracking-wide text-faint">Vers</p>
            <div className="mt-2 flex flex-col gap-1">
                {targets.iter().map(|d| Target(d.clone())).collect::<Vec<_>>()}
            </div>
            <div className="mt-6 flex justify-end gap-2">
                <Button variant="secondary" className="h-10 rounded-lg text-[13px]" onClick={move |_| { send_open = false; }}>Annuler</Button>
                <Button className="h-10 rounded-lg text-[13px]" disabled={!ready} onClick={move |_| {
                    let all = machines(&me, &devices);
                    let source = find(&all, &current);
                    let picked = entry_at(&tree, &recent, &results, &current, &send_entry);
                    for addr in send_targets.iter() {
                        let to = find(&all, addr);
                        let dir = if *addr == current { path.clone() } else { String::new() };
                        match &picked {
                            Some(e) => {
                                loading_files = toggled(&loading_files, &e.name);
                                relay(&source, e, &to, &sender(&me));
                            }
                            None => send(&to, &dir, &send_files, &sender(&me)),
                        }
                    }
                    toast = "Envoi en cours…".to_string();
                    toast_tick = 0;
                    send_open = false;
                }}>{icon("IconShare", 15, 2.0, "")}Envoyer</Button>
            </div>
        </DialogContent>
    </Dialog>;
}

fn Target(d: Device) -> Element {
    let on = has(&send_targets, &d.addr);
    let addr = d.addr.clone();
    let local = d.addr == machines(&me, &devices)[0].addr;
    return <button className={format!("flex h-11 w-full items-center gap-3 rounded-lg px-3 text-left {}", if on { "bg-chip" } else { "hover:bg-well" })} onClick={move |_| { send_targets = toggled(&send_targets, &addr); }}>
        <span className={format!("flex h-[18px] w-[18px] items-center justify-center rounded-[5px] border {}", if on { "border-text bg-text text-[#000]" } else { "border-[#555]" })}>
            {if on { {icon("IconCheck", 13, 3.0, "")} } else { <span></span> }}
        </span>
        <span className="min-w-0 flex-1 truncate text-[14px]">{d.name.clone()}</span>
        <span className="text-[12px] text-faint">{if local { "cet ordinateur".to_string() } else { d.addr.clone() }}</span>
    </button>;
}

fn Toast() -> Element {
    if toast.is_empty() {
        return <span></span>;
    }
    return <div className="fixed bottom-6 left-1/2 z-50 max-w-[560px] -translate-x-1/2 rounded-xl bg-raise px-4 py-3 text-[13px] shadow-2xl ring-1 ring-rule">{toast.clone()}</div>;
}

// ---- icons -------------------------------------------------------------------
// lucide's (ISC), drawn as native SVG: as React components each one was a
// React render in the JavaScript engine (2 to 3 ms), a hundred ms for a
// folder's rows.

fn icon(name: &str, size: u32, stroke: f64, class: &str) -> Element {
    return icon_painted(name, size, stroke, class, "none", "currentColor");
}

fn icon_painted(name: &str, size: u32, stroke: f64, class: &str, fill: &str, color: &str) -> Element {
    let (class, fill, color) = (class.to_string(), fill.to_string(), color.to_string());
    return match name {
        "IconHome" => icon_house(size, stroke, class, fill, color),
        "IconFiles" => icon_database(size, stroke, class, fill, color),
        "IconStorage" => icon_chart_pie(size, stroke, class, fill, color),
        "IconActivity" => icon_chart_column(size, stroke, class, fill, color),
        "IconPlus" => icon_plus(size, stroke, class, fill, color),
        "IconSidebar" => icon_panel_left(size, stroke, class, fill, color),
        "IconPanel" => icon_panel_right(size, stroke, class, fill, color),
        "IconSearch" => icon_search(size, stroke, class, fill, color),
        "IconDown" => icon_chevron_down(size, stroke, class, fill, color),
        "IconFolder" => icon_folder(size, stroke, class, fill, color),
        "IconFile" => icon_file(size, stroke, class, fill, color),
        "IconDownload" => icon_download(size, stroke, class, fill, color),
        "IconShare" => icon_share_2(size, stroke, class, fill, color),
        "IconTag" => icon_tag(size, stroke, class, fill, color),
        "IconClose" => icon_x(size, stroke, class, fill, color),
        "IconCheck" => icon_check(size, stroke, class, fill, color),
        "IconMachine" => icon_monitor(size, stroke, class, fill, color),
        "IconRefresh" => icon_refresh_cw(size, stroke, class, fill, color),
        "IconCopy" => icon_copy(size, stroke, class, fill, color),
        "IconOpen" => icon_folder_open(size, stroke, class, fill, color),
        "IconUpload" => icon_upload(size, stroke, class, fill, color),
        "IconTrash" => icon_trash(size, stroke, class, fill, color),
        "IconOnline" => icon_wifi(size, stroke, class, fill, color),
        "IconOffline" => icon_wifi_off(size, stroke, class, fill, color),
        "IconBack" => icon_arrow_left(size, stroke, class, fill, color),
        _ => icon_file(size, stroke, class, fill, color),
    };
}

fn icon_house(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8" /><path d="M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" /></svg>;
}

fn icon_database(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><ellipse cx="12" cy="5" rx="9" ry="3" /><path d="M3 5v14a9 3 0 0 0 18 0V5" /><path d="M3 12a9 3 0 0 0 18 0" /></svg>;
}

fn icon_chart_pie(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M21 12c.552 0 1.005-.449.95-.998a10 10 0 0 0-8.953-8.951c-.55-.055-.998.398-.998.95v8a1 1 0 0 0 1 1z" /><path d="M21.21 15.89A10 10 0 1 1 8 2.83" /></svg>;
}

fn icon_chart_column(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M3 3v16a2 2 0 0 0 2 2h16" /><path d="M18 17V9" /><path d="M13 17V5" /><path d="M8 17v-3" /></svg>;
}

fn icon_plus(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M5 12h14" /><path d="M12 5v14" /></svg>;
}

fn icon_panel_left(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><rect width="18" height="18" x="3" y="3" rx="2" /><path d="M9 3v18" /></svg>;
}

fn icon_panel_right(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><rect width="18" height="18" x="3" y="3" rx="2" /><path d="M15 3v18" /></svg>;
}

fn icon_search(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="m21 21-4.34-4.34" /><circle cx="11" cy="11" r="8" /></svg>;
}

fn icon_chevron_down(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>;
}

fn icon_folder(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" /></svg>;
}

fn icon_file(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z" /><path d="M14 2v5a1 1 0 0 0 1 1h5" /></svg>;
}

fn icon_download(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M12 15V3" /><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" /><path d="m7 10 5 5 5-5" /></svg>;
}

fn icon_share_2(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><circle cx="18" cy="5" r="3" /><circle cx="6" cy="12" r="3" /><circle cx="18" cy="19" r="3" /><line x1="8.59" x2="15.42" y1="13.51" y2="17.49" /><line x1="15.41" x2="8.59" y1="6.51" y2="10.49" /></svg>;
}

fn icon_tag(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704 8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42z" /><circle cx="7.5" cy="7.5" r=".5" fill="currentColor" /></svg>;
}

fn icon_x(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M18 6 6 18" /><path d="m6 6 12 12" /></svg>;
}

fn icon_check(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M20 6 9 17l-5-5" /></svg>;
}

fn icon_monitor(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><rect width="20" height="14" x="2" y="3" rx="2" /><line x1="8" x2="16" y1="21" y2="21" /><line x1="12" x2="12" y1="17" y2="21" /></svg>;
}

fn icon_refresh_cw(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8" /><path d="M21 3v5h-5" /><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16" /><path d="M8 16H3v5" /></svg>;
}

fn icon_copy(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><rect width="14" height="14" x="8" y="8" rx="2" ry="2" /><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" /></svg>;
}

fn icon_folder_open(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2" /></svg>;
}

fn icon_upload(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M12 3v12" /><path d="m17 8-5-5-5 5" /><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" /></svg>;
}

fn icon_trash(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M10 11v6" /><path d="M14 11v6" /><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" /><path d="M3 6h18" /><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" /></svg>;
}

fn icon_wifi(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M12 20h.01" /><path d="M2 8.82a15 15 0 0 1 20 0" /><path d="M5 12.859a10 10 0 0 1 14 0" /><path d="M8.5 16.429a5 5 0 0 1 7 0" /></svg>;
}

fn icon_wifi_off(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="M12 20h.01" /><path d="M8.5 16.429a5 5 0 0 1 7 0" /><path d="M5 12.859a10 10 0 0 1 5.17-2.69" /><path d="M19 12.859a10 10 0 0 0-2.007-1.523" /><path d="M2 8.82a15 15 0 0 1 4.177-2.643" /><path d="M22 8.82a15 15 0 0 0-11.288-3.764" /><path d="m2 2 20 20" /></svg>;
}

fn icon_arrow_left(size: u32, stroke: f64, class: String, fill: String, color: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill={fill} stroke={color} strokeWidth={stroke.to_string()} strokeLinecap="round" strokeLinejoin="round" className={class} aria-hidden="true"><path d="m12 19-7-7 7-7" /><path d="M19 12H5" /></svg>;
}

// La marque de Remote Share (assets/logo.svg) : deux écrans et un échange.
fn app_logo(size: u32, class: &str) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" className={class.to_string()} aria-hidden="true"><rect x="2.75" y="3" width="9" height="6.5" rx="1.5" /><rect x="12.25" y="14.5" width="9" height="6.5" rx="1.5" /><path d="M14.5 6.25h3.25a2 2 0 0 1 2 2v3.25" /><path d="m17.5 9.5 2.25 2.25 2.25-2.25" /><path d="M9.5 17.75H6.25a2 2 0 0 1-2-2V12.5" /><path d="m2 14.75 2.25-2.25 2.25 2.25" /></svg>;
}

/// Le logo d'une entrée : un dossier, ou le type du fichier d'après son nom.
fn logo_of(e: &Entry, size: u32, class: &str) -> Element {
    return file_logo(if e.dir { FOLDER } else { file_icon(&e.name) }, size, class);
}

// ---- logos des types de fichiers -----------------------------------------------
// material-icon-theme 5.41.0 (MIT, voir assets/file-icons/LICENSE), en SVG natif
// comme les icônes lucide ci-dessus. Générés : `file_icon` (src/icons.rs) choisit
// le logo d'un nom, `file_logo` le dessine ; un nom inconnu reçoit `file`.

fn file_logo(kind: &str, size: u32, class: &str) -> Element {
    let class = class.to_string();
    return match kind {
        "adobe-illustrator" => logo_adobe_illustrator(size, class),
        "adobe-photoshop" => logo_adobe_photoshop(size, class),
        "android" => logo_android(size, class),
        "audio" => logo_audio(size, class),
        "blender" => logo_blender(size, class),
        "c" => logo_c(size, class),
        "console" => logo_console(size, class),
        "cpp" => logo_cpp(size, class),
        "csharp" => logo_csharp(size, class),
        "css" => logo_css(size, class),
        "dart" => logo_dart(size, class),
        "database" => logo_database(size, class),
        "disc" => logo_disc(size, class),
        "document" => logo_document(size, class),
        "epub" => logo_epub(size, class),
        "exe" => logo_exe(size, class),
        "figma" => logo_figma(size, class),
        "folder" => logo_folder(size, class),
        "font" => logo_font(size, class),
        "go" => logo_go(size, class),
        "h" => logo_h(size, class),
        "hpp" => logo_hpp(size, class),
        "html" => logo_html(size, class),
        "image" => logo_image(size, class),
        "jar" => logo_jar(size, class),
        "java" => logo_java(size, class),
        "javascript" => logo_javascript(size, class),
        "json" => logo_json(size, class),
        "jupyter" => logo_jupyter(size, class),
        "key" => logo_key(size, class),
        "kotlin" => logo_kotlin(size, class),
        "lock" => logo_lock(size, class),
        "log" => logo_log(size, class),
        "lua" => logo_lua(size, class),
        "markdown" => logo_markdown(size, class),
        "pdf" => logo_pdf(size, class),
        "php" => logo_php(size, class),
        "powerpoint" => logo_powerpoint(size, class),
        "powershell" => logo_powershell(size, class),
        "python" => logo_python(size, class),
        "r" => logo_r(size, class),
        "react" => logo_react(size, class),
        "react_ts" => logo_react_ts(size, class),
        "ruby" => logo_ruby(size, class),
        "rust" => logo_rust(size, class),
        "sass" => logo_sass(size, class),
        "settings" => logo_settings(size, class),
        "svelte" => logo_svelte(size, class),
        "svg" => logo_svg(size, class),
        "swift" => logo_swift(size, class),
        "table" => logo_table(size, class),
        "toml" => logo_toml(size, class),
        "tune" => logo_tune(size, class),
        "typescript" => logo_typescript(size, class),
        "video" => logo_video(size, class),
        "vue" => logo_vue(size, class),
        "word" => logo_word(size, class),
        "xml" => logo_xml(size, class),
        "yaml" => logo_yaml(size, class),
        "zip" => logo_zip(size, class),
        _ => logo_file(size, class),
    };
}

fn logo_adobe_illustrator(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><rect width="28" height="28" x="2" y="2" fill="#5d4037" rx="4" /><path fill="#ffb74d" d="M20.988 9.999a.96.96 0 0 1-.687-.269 1 1 0 0 1-.263-.704.9.9 0 0 1 .278-.681 1 1 0 0 1 .687-.268.93.93 0 0 1 .703.268 1.046 1.046 0 0 1-.015 1.385.9.9 0 0 1-.703.268M20 12h2v10h-2zm-5.63-1.98-.01-.02h-2.08a.12.12 0 0 0-.1.13 4.5 4.5 0 0 1-.06.74c-.05.13-.08.26-.12.37l-.27.78L8 22h2.14l.75-2h5.24l.79 2h2.16zM11.64 18l1.8-4.84.01.04.02.04L14.95 17l.39 1z" /></svg>;
}

fn logo_adobe_photoshop(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><rect width="28" height="28" x="2" y="2" fill="#37474f" rx="4" /><path fill="#64b5f6" d="M23.744 14.716a3.7 3.7 0 0 0-1.066-.408 5.4 5.4 0 0 0-1.245-.157 2.1 2.1 0 0 0-.666.085.57.57 0 0 0-.345.24.7.7 0 0 0-.089.324.56.56 0 0 0 .111.313 1.3 1.3 0 0 0 .378.324q.386.217.79.397a7.8 7.8 0 0 1 1.71.877 2.7 2.7 0 0 1 .878.998 2.8 2.8 0 0 1 .256 1.238 2.96 2.96 0 0 1-.434 1.599 2.83 2.83 0 0 1-1.244 1.07 4.75 4.75 0 0 1-2.011.384 7 7 0 0 1-1.511-.156 4.2 4.2 0 0 1-1.134-.385.24.24 0 0 1-.122-.228v-2.092a.14.14 0 0 1 .044-.108c.034-.024.067-.012.1.012a4.6 4.6 0 0 0 1.378.59 4.8 4.8 0 0 0 1.311.18 2 2 0 0 0 .923-.169.56.56 0 0 0 .3-.505.65.65 0 0 0-.267-.48 4.6 4.6 0 0 0-1.089-.565 6.6 6.6 0 0 1-1.578-.866 3 3 0 0 1-.844-1.021 2.76 2.76 0 0 1-.256-1.226 3 3 0 0 1 .378-1.455 2.8 2.8 0 0 1 1.167-1.105A4 4 0 0 1 21.533 12a9 9 0 0 1 1.378.108 3.7 3.7 0 0 1 .956.277.2.2 0 0 1 .11.108.7.7 0 0 1 .023.144v1.96a.15.15 0 0 1-.056.12.28.28 0 0 1-.2 0M12.38 10H9.99v-.03h-2v12h2V18h2.39A3.62 3.62 0 0 0 16 14.38v-.76A3.62 3.62 0 0 0 12.38 10M14 14.38A1.626 1.626 0 0 1 12.38 16H9.99v-4h2.39A1.626 1.626 0 0 1 14 13.62Z" /></svg>;
}

fn logo_android(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><rect width="4" height="10" x="2" y="12" fill="#8bc34a" rx="2" /><rect width="4" height="10" x="26" y="12" fill="#8bc34a" rx="2" /><path fill="#8bc34a" d="M8 12h16v12H8zm2 12h4v4a2 2 0 0 1-2 2 2 2 0 0 1-2-2zm8 0h4v4a2 2 0 0 1-2 2 2 2 0 0 1-2-2zm3.545-19.759 2.12-2.12A1 1 0 0 0 22.251.707l-2.326 2.326a7.97 7.97 0 0 0-7.85 0L9.75.707a1 1 0 1 0-1.414 1.414l2.12 2.12A7.97 7.97 0 0 0 8 10h16a7.97 7.97 0 0 0-2.455-5.759M14 8h-2V6h2Zm6 0h-2V6h2Z" /></svg>;
}

fn logo_audio(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#ef5350" d="M16 2a14 14 0 1 0 14 14A14 14 0 0 0 16 2m6 10h-4v8a4 4 0 1 1-4-4 3.96 3.96 0 0 1 2 .555V8h6Z" /></svg>;
}

fn logo_blender(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#ff9800" d="m26.726 12.017.013-.016-9.773-7.584a1.987 1.987 0 0 0-2.788.352l-.016.02a1.987 1.987 0 0 0 .352 2.788l3.02 2.344q-.168.037-.334.079H8.013a2 2 0 1 0 0 4h3.493l-.067.101-8.64 6.595a2 2 0 1 0 2.427 3.18l4.902-3.742C10.827 24.58 14.98 28 20.013 28c5.522 0 10-4.114 10-9.188a8.84 8.84 0 0 0-3.287-6.795M20.013 24a6 6 0 1 1 6-6 6 6 0 0 1-6 6" /><circle cx="20.012" cy="18" r="4" fill="#ff9800" /></svg>;
}

fn logo_c(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#0288d1" d="M19.563 22A5.57 5.57 0 0 1 14 16.437v-2.873A5.57 5.57 0 0 1 19.563 8H24V2h-4.437A11.563 11.563 0 0 0 8 13.563v2.873A11.564 11.564 0 0 0 19.563 28H24v-6Z" /></svg>;
}

fn logo_console(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 16 16" className={class} aria-hidden="true"><path fill="#ff7043" d="M2 2a1 1 0 0 0-1 1v10c0 .554.446 1 1 1h12c.554 0 1-.446 1-1V3a1 1 0 0 0-1-1zm0 3h12v8H2zm1 2 2 2-2 2 1 1 3-3-3-3zm5 3.5V12h5v-1.5z" /></svg>;
}

fn logo_cpp(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#0288d1" d="M28 14v-4h-2v4h-6v-4h-2v4h-4v2h4v4h2v-4h6v4h2v-4h4v-2z" /><path fill="#0288d1" d="M13.563 22A5.57 5.57 0 0 1 8 16.437v-2.873A5.57 5.57 0 0 1 13.563 8H18V2h-4.437A11.563 11.563 0 0 0 2 13.563v2.873A11.564 11.564 0 0 0 13.563 28H18v-6Z" /></svg>;
}

fn logo_csharp(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#0288d1" d="M30 14v-2h-2V8h-2v4h-2V8h-2v4h-2v2h2v2h-2v2h2v4h2v-4h2v4h2v-4h2v-2h-2v-2Zm-4 2h-2v-2h2Zm-12.437 6A5.57 5.57 0 0 1 8 16.437v-2.873A5.57 5.57 0 0 1 13.563 8H18V2h-4.437A11.563 11.563 0 0 0 2 13.563v2.873A11.564 11.564 0 0 0 13.563 28H18v-6Z" /></svg>;
}

fn logo_css(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#7e57c2" d="M20 18h-2v-2h-2v2c0 .193 0 .703 1.254 1.033A3.345 3.345 0 0 1 20 22h2v2h2v-2c0-.388-.562-.851-1.254-1.034C20.356 20.34 20 18.84 20 18m-3.254 2.966C14.356 20.34 14 18.84 14 18h-2v-2h-2v8h2v-2h4v2h2v-2c0-.388-.562-.851-1.254-1.034" /><path fill="#7e57c2" d="M24 4H4v20a4 4 0 0 0 4 4h16.16A3.84 3.84 0 0 0 28 24.16V8a4 4 0 0 0-4-4m2 14h-2v-2h-2v2c0 .193 0 .703 1.254 1.033A3.345 3.345 0 0 1 26 22v2a2 2 0 0 1-2 2h-2a2 2 0 0 1-2-2 2 2 0 0 1-2 2h-2a2 2 0 0 1-2-2 2 2 0 0 1-2 2h-2a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2 2 2 0 0 1 2-2h2a2 2 0 0 1 2 2 2 2 0 0 1 2-2h2a2 2 0 0 1 2 2Z" /></svg>;
}

fn logo_dart(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#4fc3f7" d="M16.83 2a1.3 1.3 0 0 0-.916.377l-.013.01L7.323 7.34l8.556 8.55v.005l10.283 10.277 1.96-3.529-7.068-16.96-3.299-3.297A1.3 1.3 0 0 0 16.828 2Z" /><path fill="#01579b" d="m7.343 7.32-4.955 8.565-.01.013a1.297 1.297 0 0 0 .004 1.835l.005.005 4.106 4.107 16.064 6.314 3.632-2.015-.098-.098-.025.002L15.995 15.97h-.012z" /><path fill="#01579b" d="m7.321 7.324 8.753 8.755h.013L26.16 26.156l3.835-.73L30 14.089l-4.049-3.965a6.5 6.5 0 0 0-3.618-1.612l.002-.043L7.323 7.325Z" /><path fill="#64b5f6" d="m7.332 7.335 8.758 8.75v.013l10.079 10.071L25.436 30H14.09l-3.967-4.048a6.5 6.5 0 0 1-1.611-3.618l-.045.004Z" /></svg>;
}

fn logo_database(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#ffca28" d="M16 24c-5.525 0-10-.9-10-2v4c0 1.1 4.475 2 10 2s10-.9 10-2v-4c0 1.1-4.475 2-10 2m0-8c-5.525 0-10-.9-10-2v4c0 1.1 4.475 2 10 2s10-.9 10-2v-4c0 1.1-4.475 2-10 2m0-12C10.477 4 6 4.895 6 6v4c0 1.1 4.475 2 10 2s10-.9 10-2V6c0-1.105-4.477-2-10-2" /></svg>;
}

fn logo_disc(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#b0bec5" d="M16 12a4 4 0 1 1-4 4 4.005 4.005 0 0 1 4-4m0-10a14 14 0 1 0 14 14A14 14 0 0 0 16 2" /></svg>;
}

fn logo_document(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path d="M0 0h24v24H0z" /><path fill="#42a5f5" d="M8 16h8v2H8zm0-4h8v2H8zm6-10H6c-1.1 0-2 .9-2 2v16c0 1.1.89 2 1.99 2H18c1.1 0 2-.9 2-2V8zm4 18H6V4h7v5h5z" /></svg>;
}

fn logo_epub(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 16 16" className={class} aria-hidden="true"><path fill="#8bc34a" d="M8 12.401 3.601 8 8 3.601l1.468 1.466L6.534 8 8 9.467l4.4-4.4-3.833-3.832a.8.8 0 0 0-1.133 0L1.235 7.434a.8.8 0 0 0 0 1.133l6.199 6.199a.8.8 0 0 0 1.133 0l6.199-6.199a.803.803 0 0 0 0-1.133l-.9-.899z" /></svg>;
}

fn logo_exe(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#e64a19" d="M28 4H4a2 2 0 0 0-2 2v20a2 2 0 0 0 2 2h24a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2m0 22H4V10h24Z" /></svg>;
}

fn logo_figma(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#f4511e" d="M12 4h4v8h-4a4 4 0 0 1-4-4 4 4 0 0 1 4-4" /><path fill="#ff8a65" d="M20 12h-4V4h4a4 4 0 0 1 4 4 4 4 0 0 1-4 4" /><rect width="8" height="8" x="16" y="12" fill="#29b6f6" rx="4" transform="rotate(180 20 16)" /><path fill="#7c4dff" d="M12 12h4v8h-4a4 4 0 0 1-4-4 4 4 0 0 1 4-4" /><path fill="#00e676" d="M12 20h4v4a4 4 0 0 1-4 4 4 4 0 0 1-4-4 4 4 0 0 1 4-4" /></svg>;
}

fn logo_file(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 16 16" className={class} aria-hidden="true"><path d="m8.668 6h3.6641l-3.6641-3.668v3.668m-4.668-4.668h5.332l4 4v8c0 0.73828-0.59375 1.3359-1.332 1.3359h-8c-0.73828 0-1.332-0.59766-1.332-1.3359v-10.664c0-0.74219 0.59375-1.3359 1.332-1.3359m3.332 1.3359h-3.332v10.664h8v-6h-4.668z" fill="#90a4ae" /></svg>;
}

fn logo_folder(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 16 16" className={class} aria-hidden="true"><path d="m6.922 3.768-.644-.536A1 1 0 0 0 5.638 3H2a1 1 0 0 0-1 1v8a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V5a1 1 0 0 0-1-1H7.562a1 1 0 0 1-.64-.232" fill="#90a4ae" /></svg>;
}

fn logo_font(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#f44336" d="M24 28h4L18 4h-4L4 28h4l8-19.422" /><path fill="#f44336" d="M8 20h16v4H8z" /></svg>;
}

fn logo_go(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#00acc1" d="M2 12h4v2H2zm-2 4h6v2H0zm4 4h2v2H4zm16.954-5H14v3h3.239a4.42 4.42 0 0 1-3.531 2 2.65 2.65 0 0 1-2.053-.858 2.86 2.86 0 0 1-.628-2.28A4.515 4.515 0 0 1 15.292 13a2.73 2.73 0 0 1 1.749.584l2.962-1.185A5.6 5.6 0 0 0 15.292 10a7.526 7.526 0 0 0-7.243 6.5 5.614 5.614 0 0 0 5.659 6.5 7.526 7.526 0 0 0 7.243-6.5 6.4 6.4 0 0 0 .003-1.5" /><path fill="#00acc1" d="M26.292 10a7.526 7.526 0 0 0-7.243 6.5 5.614 5.614 0 0 0 5.659 6.5 7.526 7.526 0 0 0 7.243-6.5 5.614 5.614 0 0 0-5.659-6.5m2.681 6.137A4.515 4.515 0 0 1 24.708 20a2.65 2.65 0 0 1-2.053-.858 2.86 2.86 0 0 1-.628-2.28A4.515 4.515 0 0 1 26.292 13a2.65 2.65 0 0 1 2.053.858 2.86 2.86 0 0 1 .628 2.28Z" /></svg>;
}

fn logo_h(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#0288d1" d="M18.5 11a5.49 5.49 0 0 0-4.5 2.344V4H8v24h6V17a2 2 0 0 1 4 0v11h6V16.5a5.5 5.5 0 0 0-5.5-5.5" /></svg>;
}

fn logo_hpp(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#0288d1" d="M28 6V2h-2v4h-6V2h-2v4h-4v2h4v4h2V8h6v4h2V8h4V6zm-15.5 5A5.49 5.49 0 0 0 8 13.344V4H2v24h6V17a2 2 0 0 1 4 0v11h6V16.5a5.5 5.5 0 0 0-5.5-5.5" /></svg>;
}

fn logo_html(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#e65100" d="m4 4 2 22 10 2 10-2 2-22Zm19.72 7H11.28l.29 3h11.86l-.802 9.335L15.99 25l-6.635-1.646L8.93 19h3.02l.19 2 3.86.77 3.84-.77.29-4H8.84L8 8h16Z" /></svg>;
}

fn logo_image(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 16 16" className={class} aria-hidden="true"><path fill="#26a69a" d="M8.5 6h4l-4-4zM3.875 1H9.5l4 4v8.6c0 .773-.616 1.4-1.375 1.4h-8.25c-.76 0-1.375-.627-1.375-1.4V2.4c0-.777.612-1.4 1.375-1.4M4 13.6h8V8l-2.625 2.8L8 9.4zm1.25-7.7c-.76 0-1.375.627-1.375 1.4s.616 1.4 1.375 1.4c.76 0 1.375-.627 1.375-1.4S6.009 5.9 5.25 5.9" /></svg>;
}

fn logo_jar(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#f44336" d="M22 10h2v4h-2z" /><path fill="#f44336" d="M28 2H4a2 2 0 0 0-2 2v24a2 2 0 0 0 2 2h24a2 2 0 0 0 2-2V4a2 2 0 0 0-2-2m-2 12a2 2 0 0 1-2 2h-2v4a4 4 0 0 1-4 4h-8a4 4 0 0 1-4-4V8h18a2 2 0 0 1 2 2Z" /></svg>;
}

fn logo_java(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#f44336" d="M4 26h24v2H4zM28 4H7a1 1 0 0 0-1 1v13a4 4 0 0 0 4 4h10a4 4 0 0 0 4-4v-4h4a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2m0 8h-4V6h4Z" /></svg>;
}

fn logo_javascript(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 16 16" className={class} aria-hidden="true"><path fill="#ffca28" d="M2 2v12h12V2zm6 6h1v4a1.003 1.003 0 0 1-1 1H7a1.003 1.003 0 0 1-1-1v-1h1v1h1zm3 0h2v1h-2v1h1a1.003 1.003 0 0 1 1 1v1a1.003 1.003 0 0 1-1 1h-2v-1h2v-1h-1a1.003 1.003 0 0 1-1-1V9a1.003 1.003 0 0 1 1-1" /></svg>;
}

fn logo_json(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 -960 960 960" className={class} aria-hidden="true"><path fill="#f9a825" d="M560-160v-80h120q17 0 28.5-11.5T720-280v-80q0-38 22-69t58-44v-14q-36-13-58-44t-22-69v-80q0-17-11.5-28.5T680-720H560v-80h120q50 0 85 35t35 85v80q0 17 11.5 28.5T840-560h40v160h-40q-17 0-28.5 11.5T800-360v80q0 50-35 85t-85 35zm-280 0q-50 0-85-35t-35-85v-80q0-17-11.5-28.5T120-400H80v-160h40q17 0 28.5-11.5T160-600v-80q0-50 35-85t85-35h120v80H280q-17 0-28.5 11.5T240-680v80q0 38-22 69t-58 44v14q36 13 58 44t22 69v80q0 17 11.5 28.5T280-240h120v80z" /></svg>;
}

fn logo_jupyter(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#f57c00" d="M6.2 18a22.7 22.7 0 0 0 9.8 2 22.7 22.7 0 0 0 9.8-2 10.002 10.002 0 0 1-19.6 0m19.6-4a22.7 22.7 0 0 0-9.8-2 22.7 22.7 0 0 0-9.8 2 10.002 10.002 0 0 1 19.6 0" /><circle cx="27" cy="5" r="3" fill="#757575" /><circle cx="5" cy="27" r="3" fill="#9e9e9e" /><circle cx="5" cy="5" r="3" fill="#616161" /></svg>;
}

fn logo_key(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#26a69a" d="M30 14H17.738a8 8 0 1 0 0 4H24v4h4v-4h2Zm-20 5a3 3 0 1 1 3-3 3.003 3.003 0 0 1-3 3" /></svg>;
}

fn logo_kotlin(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path fill="#d500f9" d="M2.975 2.976v18.048h18.05v-.03l-4.478-4.511-4.48-4.515 4.48-4.515 4.443-4.477z" /></svg>;
}

fn logo_lock(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#ffd54f" d="M25 12h-3V8a6 6 0 0 0-12 0v4H7a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h18a1 1 0 0 0 1-1V13a1 1 0 0 0-1-1M14 8a2 2 0 0 1 4 0v4h-4Zm2 17a4 4 0 1 1 4-4 4 4 0 0 1-4 4" /></svg>;
}

fn logo_log(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path d="M0 0h24v24H0z" /><path fill="#afb42b" d="M19 5v9h-5v5H5V5zm0-2H5c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h10l6-6V5c0-1.1-.9-2-2-2m-7 11H7v-2h5zm5-4H7V8h10z" /></svg>;
}

fn logo_lua(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#42a5f5" d="M30 6a3.86 3.86 0 0 1-1.167 2.833 4.024 4.024 0 0 1-5.666 0A3.86 3.86 0 0 1 22 6a3.86 3.86 0 0 1 1.167-2.833 4.024 4.024 0 0 1 5.666 0A3.86 3.86 0 0 1 30 6m-9.208 5.208A10.6 10.6 0 0 0 13 8a10.6 10.6 0 0 0-7.792 3.208A10.6 10.6 0 0 0 2 19a10.6 10.6 0 0 0 3.208 7.792A10.6 10.6 0 0 0 13 30a10.6 10.6 0 0 0 7.792-3.208A10.6 10.6 0 0 0 24 19a10.6 10.6 0 0 0-3.208-7.792m-1.959 7.625a4.024 4.024 0 0 1-5.666 0 4.024 4.024 0 0 1 0-5.666 4.024 4.024 0 0 1 5.666 0 4.024 4.024 0 0 1 0 5.666" /></svg>;
}

fn logo_markdown(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#42a5f5" d="m14 10-4 3.5L6 10H4v12h4v-6l2 2 2-2v6h4V10zm12 6v-6h-4v6h-4l6 8 6-8z" /></svg>;
}

fn logo_pdf(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path fill="#ef5350" d="M13 9h5.5L13 3.5zM6 2h8l6 6v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2m4.93 10.44c.41.9.93 1.64 1.53 2.15l.41.32c-.87.16-2.07.44-3.34.93l-.11.04.5-1.04c.45-.87.78-1.66 1.01-2.4m6.48 3.81c.18-.18.27-.41.28-.66.03-.2-.02-.39-.12-.55-.29-.47-1.04-.69-2.28-.69l-1.29.07-.87-.58c-.63-.52-1.2-1.43-1.6-2.56l.04-.14c.33-1.33.64-2.94-.02-3.6a.85.85 0 0 0-.61-.24h-.24c-.37 0-.7.39-.79.77-.37 1.33-.15 2.06.22 3.27v.01c-.25.88-.57 1.9-1.08 2.93l-.96 1.8-.89.49c-1.2.75-1.77 1.59-1.88 2.12-.04.19-.02.36.05.54l.03.05.48.31.44.11c.81 0 1.73-.95 2.97-3.07l.18-.07c1.03-.33 2.31-.56 4.03-.75 1.03.51 2.24.74 3 .74.44 0 .74-.11.91-.3m-.41-.71.09.11c-.01.1-.04.11-.09.13h-.04l-.19.02c-.46 0-1.17-.19-1.9-.51.09-.1.13-.1.23-.1 1.4 0 1.8.25 1.9.35M7.83 17c-.65 1.19-1.24 1.85-1.69 2 .05-.38.5-1.04 1.21-1.69zm3.02-6.91c-.23-.9-.24-1.63-.07-2.05l.07-.12.15.05c.17.24.19.56.09 1.1l-.03.16-.16.82z" /></svg>;
}

fn logo_php(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path fill="#1e88e5" d="M12 18.08c-6.63 0-12-2.72-12-6.08s5.37-6.08 12-6.08S24 8.64 24 12s-5.37 6.08-12 6.08m-5.19-7.95c.54 0 .91.1 1.09.31.18.2.22.56.13 1.03-.1.53-.29.87-.58 1.09q-.42.33-1.29.33h-.87l.53-2.76zm-3.5 5.55h1.44l.34-1.75h1.23c.54 0 .98-.06 1.33-.17.35-.12.67-.31.96-.58.24-.22.43-.46.58-.73.15-.26.26-.56.31-.88.16-.78.05-1.39-.33-1.82-.39-.44-.99-.65-1.82-.65H4.59zm7.25-8.33-1.28 6.58h1.42l.74-3.77h1.14c.36 0 .6.06.71.18s.13.34.07.66l-.57 2.93h1.45l.59-3.07c.13-.62.03-1.07-.27-1.36-.3-.27-.85-.4-1.65-.4h-1.27L12 7.35zM18 10.13c.55 0 .91.1 1.09.31.18.2.22.56.13 1.03-.1.53-.29.87-.57 1.09-.29.22-.72.33-1.3.33h-.85l.5-2.76zm-3.5 5.55h1.44l.34-1.75h1.22c.55 0 1-.06 1.35-.17.35-.12.65-.31.95-.58.24-.22.44-.46.58-.73.15-.26.26-.56.32-.88.15-.78.04-1.39-.34-1.82-.36-.44-.99-.65-1.82-.65h-2.75z" /></svg>;
}

fn logo_powerpoint(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path fill="#e64a19" d="M6 2h8l6 6v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2m7 1.5V9h5.5zM8 11v2h1v6H8v1h4v-1h-1v-2h2a3 3 0 0 0 3-3 3 3 0 0 0-3-3zm5 2a1 1 0 0 1 1 1 1 1 0 0 1-1 1h-2v-2z" /></svg>;
}

fn logo_powershell(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#03a9f4" d="M29.07 6H7.677A1.535 1.535 0 0 0 6.24 7.113l-4.2 17.774A.852.852 0 0 0 2.93 26h21.393a1.535 1.535 0 0 0 1.436-1.113L29.96 7.112A.852.852 0 0 0 29.07 6M8.626 23.797a1.4 1.4 0 0 1-1.814-.31l-.007-.009a1.075 1.075 0 0 1 .315-1.599l9.6-6.061-6.102-5.852-.01-.01a1.068 1.068 0 0 1 .084-1.625l.037-.03a1.38 1.38 0 0 1 1.8.07l7.233 6.957a1.1 1.1 0 0 1 .236.739 1.08 1.08 0 0 1-.412.79c-.074.04-.146.119-10.951 6.935ZM24 22.94A1.135 1.135 0 0 1 22.803 24h-5.634a1.061 1.061 0 1 1 .001-2.112h5.633A1.134 1.134 0 0 1 24 22.938Z" /></svg>;
}

fn logo_python(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path fill="#0288d1" d="M9.86 2A2.86 2.86 0 0 0 7 4.86v1.68h4.29c.39 0 .71.57.71.96H4.86A2.86 2.86 0 0 0 2 10.36v3.781a2.86 2.86 0 0 0 2.86 2.86h1.18v-2.68a2.85 2.85 0 0 1 2.85-2.86h5.25c1.58 0 2.86-1.271 2.86-2.851V4.86A2.86 2.86 0 0 0 14.14 2zm-.72 1.61c.4 0 .72.12.72.71s-.32.891-.72.891c-.39 0-.71-.3-.71-.89s.32-.711.71-.711" /><path fill="#fdd835" d="M17.959 7v2.68a2.85 2.85 0 0 1-2.85 2.859H9.86A2.85 2.85 0 0 0 7 15.389v3.75a2.86 2.86 0 0 0 2.86 2.86h4.28A2.86 2.86 0 0 0 17 19.14v-1.68h-4.291c-.39 0-.709-.57-.709-.96h7.14A2.86 2.86 0 0 0 22 13.64V9.86A2.86 2.86 0 0 0 19.14 7zM8.32 11.513l-.004.004.038-.004zm6.54 7.276c.39 0 .71.3.71.89a.71.71 0 0 1-.71.71c-.4 0-.72-.12-.72-.71s.32-.89.72-.89" /></svg>;
}

fn logo_r(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path fill="#1976d2" d="M11.956 4.05c-5.694 0-10.354 3.106-10.354 6.947 0 3.396 3.686 6.212 8.531 6.813v2.205h3.53V17.82c.88-.093 1.699-.259 2.475-.497l1.43 2.692h3.996l-2.402-4.048c1.936-1.263 3.147-3.034 3.147-4.97 0-3.841-4.659-6.947-10.354-6.947m1.584 2.712c4.349 0 7.558 1.45 7.558 4.753 0 1.77-.952 3.013-2.505 3.779a1 1 0 0 1-.228-.156c-.373-.165-.994-.352-.994-.352s3.085-.227 3.085-3.302-3.23-3.127-3.23-3.127h-7.092v7.413c-2.64-.766-4.462-2.392-4.462-4.255 0-2.63 3.52-4.753 7.868-4.753m.156 4.12h2.143s.983-.05.983.974c0 1.004-.983 1.004-.983 1.004h-2.143v-1.977m-.031 4.566h.952c.186 0 .28.052.445.207.135.103.28.3.404.476-.57.073-1.17.104-1.801.104z" /></svg>;
}

fn logo_react(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#00bcd4" d="M16 12c7.444 0 12 2.59 12 4s-4.556 4-12 4-12-2.59-12-4 4.556-4 12-4m0-2c-7.732 0-14 2.686-14 6s6.268 6 14 6 14-2.686 14-6-6.268-6-14-6" /><path fill="#00bcd4" d="M16 14a2 2 0 1 0 2 2 2 2 0 0 0-2-2" /><path fill="#00bcd4" d="M10.458 5.507c2.017 0 5.937 3.177 9.006 8.493 3.722 6.447 3.757 11.687 2.536 12.392a.9.9 0 0 1-.457.1c-2.017 0-5.938-3.176-9.007-8.492C8.814 11.553 8.779 6.313 10 5.608a.9.9 0 0 1 .458-.1m-.001-2A2.87 2.87 0 0 0 9 3.875C6.13 5.532 6.938 12.304 10.804 19c3.284 5.69 7.72 9.493 10.74 9.493A2.87 2.87 0 0 0 23 28.124c2.87-1.656 2.062-8.428-1.804-15.124-3.284-5.69-7.72-9.493-10.74-9.493Z" /><path fill="#00bcd4" d="M21.543 5.507a.9.9 0 0 1 .457.1c1.221.706 1.186 5.946-2.536 12.393-3.07 5.316-6.99 8.493-9.007 8.493a.9.9 0 0 1-.457-.1C8.779 25.686 8.814 20.446 12.536 14c3.07-5.316 6.99-8.493 9.007-8.493m0-2c-3.02 0-7.455 3.804-10.74 9.493C6.939 19.696 6.13 26.468 9 28.124a2.87 2.87 0 0 0 1.457.369c3.02 0 7.455-3.804 10.74-9.493C25.061 12.304 25.87 5.532 23 3.876a2.87 2.87 0 0 0-1.457-.369" /></svg>;
}

fn logo_react_ts(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#0288d1" d="M16 12c7.444 0 12 2.59 12 4s-4.556 4-12 4-12-2.59-12-4 4.556-4 12-4m0-2c-7.732 0-14 2.686-14 6s6.268 6 14 6 14-2.686 14-6-6.268-6-14-6" /><path fill="#0288d1" d="M16 14a2 2 0 1 0 2 2 2 2 0 0 0-2-2" /><path fill="#0288d1" d="M10.458 5.507c2.017 0 5.937 3.177 9.006 8.493 3.722 6.447 3.757 11.687 2.536 12.392a.9.9 0 0 1-.457.1c-2.017 0-5.938-3.176-9.007-8.492C8.814 11.553 8.779 6.313 10 5.608a.9.9 0 0 1 .458-.1m-.001-2A2.87 2.87 0 0 0 9 3.875C6.13 5.532 6.938 12.304 10.804 19c3.284 5.69 7.72 9.493 10.74 9.493A2.87 2.87 0 0 0 23 28.124c2.87-1.656 2.062-8.428-1.804-15.124-3.284-5.69-7.72-9.493-10.74-9.493Z" /><path fill="#0288d1" d="M21.543 5.507a.9.9 0 0 1 .457.1c1.221.706 1.186 5.946-2.536 12.393-3.07 5.316-6.99 8.493-9.007 8.493a.9.9 0 0 1-.457-.1C8.779 25.686 8.814 20.446 12.536 14c3.07-5.316 6.99-8.493 9.007-8.493m0-2c-3.02 0-7.455 3.804-10.74 9.493C6.939 19.696 6.13 26.468 9 28.124a2.87 2.87 0 0 0 1.457.369c3.02 0 7.455-3.804 10.74-9.493C25.061 12.304 25.87 5.532 23 3.876a2.87 2.87 0 0 0-1.457-.369" /></svg>;
}

fn logo_ruby(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path fill="#f44336" d="M18.041 3.177c2.24.382 2.879 1.919 2.843 3.527V6.67l-1.013 13.266-13.132.897h.008c-1.093-.044-3.518-.151-3.634-3.545l1.217-2.222 2.462 5.74 2.097-6.77-.045.009.018-.018 6.85 2.186L13.945 9.3l6.53-.409-5.144-4.212 2.71-1.51v.009M3.113 17.252v.017zM6.916 6.874c2.63-2.622 6.033-4.168 7.34-2.844 1.297 1.306-.072 4.523-2.702 7.135-2.666 2.613-6.015 4.248-7.322 2.933-1.306-1.324.036-4.612 2.675-7.224z" /></svg>;
}

fn logo_rust(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#ff7043" d="m30 12-4-2V6h-4l-2-4-4 2-4-2-2 4H6v4l-4 2 2 4-2 4 4 2v4h4l2 4 4-2 4 2 2-4h4v-4l4-2-2-4ZM6 16a9.9 9.9 0 0 1 .842-4H10v8H6.842A9.9 9.9 0 0 1 6 16m10 10a9.98 9.98 0 0 1-7.978-4H16v-2h-2v-2h4c.819.819.297 2.308 1.179 3.37a1.89 1.89 0 0 0 1.46.63h3.34A9.98 9.98 0 0 1 16 26m-2-12v-2h4a1 1 0 0 1 0 2Zm11.158 6H24a2.006 2.006 0 0 1-2-2 2 2 0 0 0-2-2 3 3 0 0 0 3-3q0-.08-.004-.161A3.115 3.115 0 0 0 19.83 10H8.022a9.986 9.986 0 0 1 17.136 10" /></svg>;
}

fn logo_sass(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#ec407a" d="M27.837 5.673a4.33 4.33 0 0 0-2.293-2.701c-2.362-1.261-6.11-1.298-9.548-.092a26.3 26.3 0 0 0-8.76 4.966c-2.752 2.542-3.438 4.925-3.189 6.194.523 2.668 3.274 4.539 5.485 6.042.418.284.822.559 1.175.816-1.429.76-4.261 2.444-5.088 4.248a3.88 3.88 0 0 0-.118 3.332A2.37 2.37 0 0 0 6.869 29.8a5.6 5.6 0 0 0 1.49.2 6.35 6.35 0 0 0 5.19-2.856 6.74 6.74 0 0 0 .864-5.382 7.3 7.3 0 0 1 2.044-.03 3.92 3.92 0 0 1 2.816 1.311 1.82 1.82 0 0 1 .423 1.262 1.55 1.55 0 0 1-.772 1.05c-.234.14-.586.355-.504.803.036.194.198.633.894.512a2.93 2.93 0 0 0 2.145-2.651 4 4 0 0 0-1.197-2.904 5.94 5.94 0 0 0-4.396-1.626 10.6 10.6 0 0 0-2.672.304 20 20 0 0 0-2.203-1.846c-1.712-1.3-3.33-2.529-3.235-4.26.125-2.263 2.468-4.532 6.964-6.744 4.016-1.976 7.254-2.037 8.944-1.438a2 2 0 0 1 1.204.883 2.77 2.77 0 0 1-.36 2.47 9.71 9.71 0 0 1-7.425 4.304 3.86 3.86 0 0 1-3.238-.757c-.278-.302-.593-.645-1.074-.383q-.565.31-.225 1.189a3.9 3.9 0 0 0 2.407 1.92 11.7 11.7 0 0 0 7.128-.671c3.527-1.35 6.681-5.202 5.756-8.787M11.895 24.475a4 4 0 0 1-.192.468 4.5 4.5 0 0 1-.753 1.081 2.83 2.83 0 0 1-2.533 1.107c-.056-.032-.078-.146-.085-.193a3.28 3.28 0 0 1 1.076-2.284 11.3 11.3 0 0 1 2.644-1.933 3.85 3.85 0 0 1-.157 1.754" /></svg>;
}

fn logo_settings(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path d="M0 0h24v24H0z" /><path fill="#42a5f5" d="M19.43 12.98c.04-.32.07-.64.07-.98s-.03-.66-.07-.98l2.11-1.65c.19-.15.24-.42.12-.64l-2-3.46a.5.5 0 0 0-.61-.22l-2.49 1c-.52-.4-1.08-.73-1.69-.98l-.38-2.65A.49.49 0 0 0 14 2h-4c-.25 0-.46.18-.49.42l-.38 2.65c-.61.25-1.17.59-1.69.98l-2.49-1a.6.6 0 0 0-.18-.03c-.17 0-.34.09-.43.25l-2 3.46c-.13.22-.07.49.12.64l2.11 1.65c-.04.32-.07.65-.07.98s.03.66.07.98l-2.11 1.65c-.19.15-.24.42-.12.64l2 3.46a.5.5 0 0 0 .61.22l2.49-1c.52.4 1.08.73 1.69.98l.38 2.65c.03.24.24.42.49.42h4c.25 0 .46-.18.49-.42l.38-2.65c.61-.25 1.17-.59 1.69-.98l2.49 1q.09.03.18.03c.17 0 .34-.09.43-.25l2-3.46c.12-.22.07-.49-.12-.64zm-1.98-1.71c.04.31.05.52.05.73s-.02.43-.05.73l-.14 1.13.89.7 1.08.84-.7 1.21-1.27-.51-1.04-.42-.9.68c-.43.32-.84.56-1.25.73l-1.06.43-.16 1.13-.2 1.35h-1.4l-.19-1.35-.16-1.13-1.06-.43c-.43-.18-.83-.41-1.23-.71l-.91-.7-1.06.43-1.27.51-.7-1.21 1.08-.84.89-.7-.14-1.13c-.03-.31-.05-.54-.05-.74s.02-.43.05-.73l.14-1.13-.89-.7-1.08-.84.7-1.21 1.27.51 1.04.42.9-.68c.43-.32.84-.56 1.25-.73l1.06-.43.16-1.13.2-1.35h1.39l.19 1.35.16 1.13 1.06.43c.43.18.83.41 1.23.71l.91.7 1.06-.43 1.27-.51.7 1.21-1.07.85-.89.7zM12 8c-2.21 0-4 1.79-4 4s1.79 4 4 4 4-1.79 4-4-1.79-4-4-4m0 6c-1.1 0-2-.9-2-2s.9-2 2-2 2 .9 2 2-.9 2-2 2" /></svg>;
}

fn logo_svelte(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 300 300" className={class} aria-hidden="true"><path fill="#ff5722" d="M175.94 24.328c-13.037.252-26.009 3.872-37.471 11.174L79.912 72.818a67.13 67.13 0 0 0-30.355 44.906 70.8 70.8 0 0 0 6.959 45.445 67.2 67.2 0 0 0-10.035 25.102 71.54 71.54 0 0 0 12.236 54.156c23.351 33.41 69.468 43.311 102.81 22.07l58.559-37.158a67.36 67.36 0 0 0 30.355-44.906 70.77 70.77 0 0 0-6.982-45.422 67.65 67.65 0 0 0 10.059-25.102 71.63 71.63 0 0 0-12.236-54.156v-.18c-15.324-21.925-40.453-33.727-65.342-33.246zm5.137 28.68a46.5 46.5 0 0 1 36.09 19.969 42.98 42.98 0 0 1 7.365 32.557 45 45 0 0 1-1.393 5.455l-1.123 3.37-2.986-2.247a75.9 75.9 0 0 0-22.902-11.45l-2.244-.651.201-2.246a13.16 13.16 0 0 0-2.379-8.711 13.99 13.99 0 0 0-14.953-5.412 12.8 12.8 0 0 0-3.594 1.572l-58.578 37.25a12.24 12.24 0 0 0-5.502 8.15 13.1 13.1 0 0 0 2.246 9.834 14.03 14.03 0 0 0 14.93 5.569 13.5 13.5 0 0 0 3.594-1.573l22.453-14.234a41.8 41.8 0 0 1 11.898-5.232 46.48 46.48 0 0 1 49.914 18.502 43.02 43.02 0 0 1 7.363 32.557 40.42 40.42 0 0 1-18.254 27.078l-58.58 37.316a43 43 0 0 1-11.898 5.23A46.545 46.545 0 0 1 82.81 227.14a42.98 42.98 0 0 1-7.341-32.557 38 38 0 0 1 1.39-5.41l1.102-3.37 3.008 2.246a75.9 75.9 0 0 0 22.836 11.361l2.244.65-.201 2.247a13.25 13.25 0 0 0 2.447 8.644 14.03 14.03 0 0 0 15.043 5.569 13.1 13.1 0 0 0 3.592-1.573l58.467-37.316a12.17 12.17 0 0 0 5.502-8.173 12.96 12.96 0 0 0-2.246-9.811 14.03 14.03 0 0 0-15.043-5.568 12.8 12.8 0 0 0-3.592 1.57l-22.453 14.258a42.9 42.9 0 0 1-11.877 5.209 46.52 46.52 0 0 1-49.846-18.5 43.02 43.02 0 0 1-7.297-32.557A40.42 40.42 0 0 1 96.798 96.98l58.646-37.316a42.8 42.8 0 0 1 11.811-5.21 46.5 46.5 0 0 1 13.822-1.444z" /></svg>;
}

fn logo_svg(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#ffb300" d="M29.168 14.03a2.7 2.7 0 0 0-1.968-.83 2.51 2.51 0 0 0-1.929.8h-4.443l3.078-3.078a2.835 2.835 0 0 0 2.857-2.842 2.6 2.6 0 0 0-.831-1.969 2.82 2.82 0 0 0-2.014-.788 2.67 2.67 0 0 0-1.968.788 2.36 2.36 0 0 0-.812 1.922L18 11.17V6.726a2.51 2.51 0 0 0 .8-1.929 2.7 2.7 0 0 0-.832-1.968 2.745 2.745 0 0 0-3.936 0 2.7 2.7 0 0 0-.832 1.968 2.51 2.51 0 0 0 .8 1.93v4.443l-3.138-3.138a2.36 2.36 0 0 0-.812-1.922 2.66 2.66 0 0 0-1.968-.788 2.83 2.83 0 0 0-2.014.788 2.6 2.6 0 0 0-.831 1.969 2.74 2.74 0 0 0 .831 2.013 2.8 2.8 0 0 0 2.026.829l3.078 3.078H6.729a2.51 2.51 0 0 0-1.929-.8 2.7 2.7 0 0 0-1.968.831 2.745 2.745 0 0 0 0 3.937 2.7 2.7 0 0 0 1.968.832 2.51 2.51 0 0 0 1.929-.8h4.443l-3.078 3.077a2.835 2.835 0 0 0-2.857 2.842 2.6 2.6 0 0 0 .831 1.969 2.82 2.82 0 0 0 2.014.788 2.67 2.67 0 0 0 1.968-.788 2.36 2.36 0 0 0 .812-1.922L14 20.827v4.444a2.51 2.51 0 0 0-.8 1.929 2.784 2.784 0 0 0 4.768 1.968A2.7 2.7 0 0 0 18.8 27.2a2.51 2.51 0 0 0-.8-1.929v-4.444l3.138 3.138a2.36 2.36 0 0 0 .812 1.922 2.66 2.66 0 0 0 1.968.788 2.83 2.83 0 0 0 2.014-.788 2.6 2.6 0 0 0 .831-1.969 2.74 2.74 0 0 0-.831-2.013 2.8 2.8 0 0 0-2.026-.829L20.828 18h4.443a2.51 2.51 0 0 0 1.93.8 2.784 2.784 0 0 0 1.967-4.769Z" /></svg>;
}

fn logo_swift(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path fill="#ff6e40" d="M17.087 19.721c-2.36 1.36-5.59 1.5-8.86.1a13.8 13.8 0 0 1-6.23-5.32c.67.55 1.46 1 2.3 1.4 3.37 1.57 6.73 1.46 9.1 0-3.37-2.59-6.24-5.96-8.37-8.71-.45-.45-.78-1.01-1.12-1.51 8.28 6.05 7.92 7.59 2.41-1.01 4.89 4.94 9.43 7.74 9.43 7.74.16.09.25.16.36.22.1-.25.19-.51.26-.78.79-2.85-.11-6.12-2.08-8.81 4.55 2.75 7.25 7.91 6.12 12.24-.03.11-.06.22-.05.39 2.24 2.83 1.64 5.78 1.35 5.22-1.21-2.39-3.48-1.65-4.62-1.17" /></svg>;
}

fn logo_table(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path fill="#8bc34a" d="M6 2h8l6 6v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2m7 1.5V9h5.5zm4 7.5h-4v2h1l-2 1.67L10 13h1v-2H7v2h1l3 2.5L8 18H7v2h4v-2h-1l2-1.67L14 18h-1v2h4v-2h-1l-3-2.5 3-2.5h1z" /></svg>;
}

fn logo_toml(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 16 16" className={class} aria-hidden="true"><path fill="#cfd8dc" d="M4 6V4h8v2H9v7H7V6z" /><path fill="#ef5350" d="M4 1v1H2v12h2v1H1V1zm8 0v1h2v12h-2v1h3V1z" /></svg>;
}

fn logo_tune(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#fbc02d" d="M12 10h10v2H12z" /><path fill="#fbc02d" d="M16 4h2v8h-2zm4 18h10v2H20zm4 2h2v4h-2zm0-20h2v14h-2zM2 18h10v2H2z" /><path fill="#fbc02d" d="M6 18h2v10H6zM6 4h2v10H6zm10 12h2v12h-2z" /></svg>;
}

fn logo_typescript(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 16 16" className={class} aria-hidden="true"><path fill="#0288d1" d="M2 2v12h12V2zm4 6h3v1H8v4H7V9H6zm5 0h2v1h-2v1h1a1.003 1.003 0 0 1 1 1v1a1.003 1.003 0 0 1-1 1h-2v-1h2v-1h-1a1.003 1.003 0 0 1-1-1V9a1.003 1.003 0 0 1 1-1" /></svg>;
}

fn logo_video(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 32 32" className={class} aria-hidden="true"><path fill="#ff9800" d="m24 6 2 6h-4l-2-6h-3l2 6h-4l-2-6h-3l2 6H8L6 6H5a3 3 0 0 0-3 3v14a3 3 0 0 0 3 3h22a3 3 0 0 0 3-3V6Z" /></svg>;
}

fn logo_vue(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path fill="#41b883" d="M1.791 3.851 12 21.471 22.209 3.936V3.85H18.24l-6.18 10.616L5.906 3.851z" /><path fill="#35495e" d="m5.907 3.851 6.152 10.617L18.24 3.851h-3.723L12.084 8.03 9.66 3.85z" /></svg>;
}

fn logo_word(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path fill="#01579b" d="M6 2h8l6 6v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2m7 1.5V9h5.5zM7 13l1.5 7h2l1.5-3 1.5 3h2l1.5-7h1v-2h-4v2h1l-.9 4.2L13 15h-2l-1.1 2.2L9 13h1v-2H6v2z" /></svg>;
}

fn logo_xml(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path fill="#8bc34a" d="M13 9h5.5L13 3.5zM6 2h8l6 6v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4c0-1.11.89-2 2-2m.12 13.5 3.74 3.74 1.42-1.41-2.33-2.33 2.33-2.33-1.42-1.41zm11.16 0-3.74-3.74-1.42 1.41 2.33 2.33-2.33 2.33 1.42 1.41z" /></svg>;
}

fn logo_yaml(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path fill="#ff5252" d="M13 9h5.5L13 3.5zM6 2h8l6 6v12c0 1.1-.9 2-2 2H6c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2m12 16v-2H9v2zm-4-4v-2H6v2z" /></svg>;
}

fn logo_zip(size: u32, class: String) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" className={class} aria-hidden="true"><path fill="#afb42b" d="M14 17h-2v-2h-2v-2h2v2h2m0-6h-2v2h2v2h-2v-2h-2V9h2V7h-2V5h2v2h2m5-4H5c-1.11 0-2 .89-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V5a2 2 0 0 0-2-2" /></svg>;
}
