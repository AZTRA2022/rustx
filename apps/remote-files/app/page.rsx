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
let mut found: Vec<Entry> = Vec::new();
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
let mut heard: Vec<(String, String)> = Vec::new();
let mut failed: Vec<(String, String)> = Vec::new();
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
let mut busy: Vec<String> = Vec::new();
let mut toast: String = String::new();
let mut toast_tick: u32 = 0;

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
            for done in take_done() {
                match done {
                    Done::Listed { device, path: at, entries } => match entries {
                        Ok(list) => {
                            tree = with_listing(&tree, &device, &at, list);
                            failed = failed.iter().filter(|f| f.0 != device).cloned().collect();
                        }
                        Err(problem) => {
                            if at.is_empty() {
                                failed = failed.iter().filter(|f| f.0 != device).cloned().chain([(device.clone(), problem)]).collect();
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
                            found = entries.unwrap_or_default();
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
                        busy = busy.iter().filter(|b| **b != name).cloned().collect();
                        toast = match result {
                            Ok(at) => format!("{name} est dans {}", at.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()),
                            Err(problem) => format!("{name} : {problem}"),
                        };
                        toast_tick = 0;
                        activity = load_activity();
                    }
                    Done::Sent { name, to, result } => {
                        busy = busy.iter().filter(|b| **b != name).cloned().collect();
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
                heard = discovered();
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
            <LogoMark className="h-[26px] w-[26px] text-[#e8e8e8]" />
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
                    found = Vec::new();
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
                    found = Vec::new();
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
    let down = failed.iter().any(|f| f.0 == d.addr);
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
        found = Vec::new();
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
    let down = failed.iter().find(|f| f.0 == current).map(|f| f.1.clone()).unwrap_or_default();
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
    let line_x = format!("left: {}px", depth * 29 - 14);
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
    if found.is_empty() {
        return <p className="px-3 py-6 text-[13px] text-muted">{format!("Rien ne s'appelle « {} » ici.", searched)}</p>;
    }
    return <div className="flex flex-col">
        <p className="px-2 pb-2 text-[12px] text-faint">{format!("{} résultat(s)", found.len())}</p>
        {found.iter().map(|e| FoundRow(e.clone())).collect::<Vec<_>>()}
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
        {icon(if e.dir { "IconFolder" } else { "IconFile" }, 17, 1.5, "shrink-0 text-[#8f8f8f]")}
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
    let tagged_list: Vec<Entry> = tagged(&tags, &tag_pick).iter().filter(|(m, _)| *m == here.name).map(|(_, p)| entry_at(&tree, &recent, &found, &current, p).unwrap_or(Entry { name: name_of(p), path: p.clone(), ..Entry::default() })).collect();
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
    let loading = has(&busy, &e.name);
    let at = e.path.clone();
    let got = e.clone();
    let got2 = e.clone();
    let got3 = e.clone();
    let from = here.clone();
    let from2 = here.clone();
    let me_now = me.clone();
    let me_now2 = me.clone();
    return <div className={format!("group px-[20px] {}", if on { "bg-[#1f1f1f]" } else { "hover:bg-[#1a1a1a]" })} onClick={move |_| { selected = at.clone(); }} onDoubleClick={move |_| {
        if local {
            if let Err(problem) = open_local(&me_now, &got) {
                toast = problem;
                toast_tick = 0;
            }
        } else {
            busy = toggled(&busy, &got.name);
            fetch(&from, &got);
        }
    }}>
        <div className={format!("grid h-[55px] {} items-center border-t border-rule", columns(info_open))}>
        <span className="flex min-w-0 items-center gap-[12px]">
            {icon("IconFile", 19, 1.4, "shrink-0 text-[#9a9a9a]")}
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
                    busy = toggled(&busy, &got2.name);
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
    let picked = entry_at(&tree, &recent, &found, &current, &selected);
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
    let loading = has(&busy, &e.name);
    return <aside className="thin-scroll flex w-[300px] shrink-0 flex-col overflow-y-auto border-l border-rule bg-pane px-5 py-6">
        <div className="flex items-start justify-between gap-3">
            <div className="flex h-[52px] w-[52px] items-center justify-center rounded-xl bg-well text-[#9a9a9a]">{icon("IconFile", 24, 1.3, "")}</div>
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
                    busy = toggled(&busy, &got.name);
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
    let own = format!(":{}", port());
    let others: Vec<(String, String)> = heard.iter().filter(|h| !h.0.ends_with(&own) && !devices.iter().any(|d| d.addr == h.0)).cloned().collect();
    if others.is_empty() {
        return <p className="mt-3 text-[13px] text-muted">Aucune autre machine entendue pour l’instant. Elles s’annoncent toutes les trois secondes.</p>;
    }
    return <div className="mt-3 overflow-hidden rounded-[13px] border border-rule bg-[#161616]">
        {others.iter().map(|(a, n)| HeardRow(a.clone(), n.clone())).collect::<Vec<_>>()}
    </div>;
}

fn HeardRow(addr: String, name: String) -> Element {
    let a = addr.clone();
    return <div className="flex h-[55px] items-center gap-3 border-t border-rule px-5 first:border-t-0">
        {icon("IconOnline", 17, 2.0, "text-[#3ecf6e]")}
        <span className="min-w-0 flex-1 truncate text-[14px] text-text">{name.clone()}</span>
        <span className="text-[13px] text-muted">{addr.clone()}</span>
        <Button variant="secondary" className="h-8 rounded-lg text-[12px]" onClick={move |_| {
            pair_addr = a.clone();
            pair_code = String::new();
            pair_error = String::new();
            pair_open = true;
        }}>Associer</Button>
    </div>;
}

fn Paired(d: Device) -> Element {
    let addr = d.addr.clone();
    let addr2 = d.addr.clone();
    let down = failed.iter().find(|f| f.0 == d.addr).map(|f| f.1.clone());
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
    let share = if total == 0 { 0 } else { u.bytes * 100 / total };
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

/// Send files to one or several machines: files picked on this one, or
/// the chosen file of the machine shown.
fn Send() -> Element {
    let all = machines(&me, &devices);
    let from = find(&all, &current);
    let entry = entry_at(&tree, &recent, &found, &current, &send_entry);
    let what = match &entry {
        Some(e) => format!("{} · depuis {}", e.name, from.name),
        None => if send_files.is_empty() { "Aucun fichier choisi".to_string() } else { format!("{} fichier(s) de cet ordinateur", send_files.len()) },
    };
    let relaying = entry.is_some();
    let targets: Vec<Device> = all.iter().filter(|d| !(relaying && d.addr == current)).cloned().collect();
    let ready = (relaying || !send_files.is_empty()) && !send_targets.is_empty();
    let into = if path.is_empty() { "Téléchargements".to_string() } else { format!("« {} »", name_of(&path)) };
    let where_note = format!("Sur {}, les fichiers vont dans {} ; ailleurs, dans Téléchargements.", from.name, into);
    return <Dialog open={send_open} onOpenChange={move |given: rustx::Value| { send_open = given.as_bool().unwrap_or(false); }}>
        <DialogContent className="left-[calc(50%-230px)] top-[calc(50%-240px)] w-[460px] max-w-[calc(100vw-2rem)] translate-x-0 translate-y-0 gap-0 rounded-2xl border border-rule bg-raise p-6 text-text sm:max-w-[460px]">
            <DialogTitle className="text-[19px] font-medium">Envoyer</DialogTitle>
            <DialogDescription className="mt-1 text-[13px] text-muted">{where_note}</DialogDescription>
            <div className="mt-5 flex items-center gap-3 rounded-xl bg-well px-4 py-3">
                {icon("IconFile", 18, 1.4, "text-[#9a9a9a]")}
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
                    let picked = entry_at(&tree, &recent, &found, &current, &send_entry);
                    for addr in send_targets.iter() {
                        let to = find(&all, addr);
                        let dir = if *addr == current { path.clone() } else { String::new() };
                        match &picked {
                            Some(e) => {
                                busy = toggled(&busy, &e.name);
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

