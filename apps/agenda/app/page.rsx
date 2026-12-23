// The agenda: the left bar, the calendar in the middle, the small
// calendar and the coming days on the right. Every screen of the left
// bar is here, as `section`. Nothing is made up: the agenda starts
// empty, and every name, picture and event is the user's.
//
// The parts are shadcn/ui (Dialog, Select, Popover, Button), Magic UI
// (AvatarCircles) and lucide (the `Icon…` tags), on Tailwind.
//
// Keys, wherever the focus is: Ctrl+N makes an event; PageUp and
// PageDown move the calendar by its period; Ctrl+T comes back to today;
// Ctrl+1, 2, 3 pick month, week or day. Escape closes a dialog.

let mut events: Vec<Event> = Vec::new();
let mut loaded: bool = false;
let mut anchor: i64 = 0;
let mut picked: i64 = 0;
let mut mini: i64 = 0;
let mut mode: String = "month".to_string();
let mut section: String = "home".to_string();
let mut query: String = String::new();
let mut side_query: String = String::new();
let mut opened: u64 = 0;
let mut draft: Draft = Draft::default();
let mut form_open: bool = false;
let mut form_error: String = String::new();
let mut bell_open: bool = false;
let mut bell_seen: usize = 0;
let mut profile_open: bool = false;
let mut settings: Settings = Settings::default();
let mut photos: Vec<(String, String)> = Vec::new();
let mut pictures: Vec<(String, String)> = Vec::new();
let mut now_day: i64 = 0;
let mut now_min: u32 = 0;
let mut toast: String = String::new();
let mut toast_tick: u32 = 0;
let mut deleted: Vec<Event> = Vec::new();
let mut people_query: String = String::new();

fn Page() -> Element {
    effect((), || {
        if !loaded {
            events = load();
            settings = load_settings();
            photos = load_photos();
            let mut cache = with_picture(&[], &settings.photo);
            for (_, path) in photos.iter() {
                cache = with_picture(&cache, path);
            }
            for e in events.iter() {
                cache = with_picture(&cache, &e.cover);
            }
            pictures = cache;
            let (day, minute) = now();
            now_day = day;
            now_min = minute;
            anchor = day;
            picked = day;
            mini = month_start(day);
            loaded = true;
            if settings.me.is_empty() {
                profile_open = true;
            }
        }
    });

    // The clock, for the line across today and the bell.
    async move {
        loop {
            rustx::time::sleep(std::time::Duration::from_secs(20)).await;
            let (day, minute) = now();
            now_day = day;
            now_min = minute;
        }
    };

    // A message stays six seconds: long enough to undo a delete.
    async move {
        loop {
            rustx::time::sleep(std::time::Duration::from_secs(1)).await;
            if !toast.is_empty() {
                toast_tick += 1;
                if toast_tick >= 6 {
                    toast = String::new();
                    toast_tick = 0;
                }
            }
        }
    };

    let middle = match section.as_str() {
        "home" => Calendar(),
        "watch" => Listing("Watch".to_string(), "Every live on the agenda from now on, the next one first.".to_string(), "Live".to_string()),
        "academy" => Subjects("Academy".to_string(), "Your classes by subject. Open a subject to see its sessions.".to_string(), "Class".to_string()),
        "live" => LiveNow(),
        "community" => Community(),
        "pro" => ProAccess(),
        "experts" => Experts(),
        "courses" => Subjects("Explore Courses".to_string(), "Every subject on the agenda, the busiest first.".to_string(), String::new()),
        "help" => Help(),
        "privacy" => Privacy(),
        _ => Terms(),
    };

    return <div className="flex h-screen w-screen select-none overflow-hidden bg-ink font-sans text-text" tabindex="-1" autofocus="" onKeyDown={move |event| {
        let key = event.key.to_lowercase();
        if event.control && key == "n" {
            draft = Draft::on(picked, 9 * 60, &settings.me);
            form_error = String::new();
            form_open = true;
        } else if event.control && key == "t" {
            anchor = now_day;
            picked = now_day;
            mini = month_start(now_day);
        } else if event.control && (key == "1" || key == "2" || key == "3") {
            mode = match key.as_str() { "1" => "month", "2" => "week", _ => "day" }.to_string();
            section = "home".to_string();
        } else if key == "pageup" || key == "pagedown" {
            let by = if key == "pageup" { -1 } else { 1 };
            anchor = step(anchor, &mode, by);
            mini = month_start(anchor);
        }
    }}>
        {Side()}
        <main className="flex min-w-0 flex-1 flex-col px-6 pb-6 pt-5">
            {middle}
        </main>
        {Right()}
        {Detail()}
        {Form()}
        {Toast()}
    </div>;
}

// ---- small pieces -------------------------------------------------------

/// A person's circle: their picture, or their initials on their colour.
fn Face(name: String, size: String) -> Element {
    let path = photo_of(&name, &settings, &photos);
    let url = pictures.iter().find(|(p, _)| *p == path).map(|(_, u)| u.clone()).unwrap_or_default();
    let look = format!("background:{}", avatar_color(&name));
    if !url.is_empty() {
        return <img src={url} className={format!("{size} shrink-0 rounded-full object-cover")} alt={name.clone()} />;
    }
    return <div className={format!("{size} flex shrink-0 items-center justify-center rounded-full text-[10px] font-semibold text-white")} style={look}>
        {initials(&name)}
    </div>;
}

/// Magic UI's stack, for the people of an event or of the agenda.
fn Stack(names: Vec<String>, show: usize, size: String) -> Element {
    let shown: Vec<Circle> = names.iter().take(show).map(|n| {
        let path = photo_of(n, &settings, &photos);
        let url = pictures.iter().find(|(p, _)| *p == path).map(|(_, u)| u.clone()).unwrap_or_default();
        circle(n, url)
    }).collect();
    let more = names.len().saturating_sub(show);
    return <AvatarCircles avatarUrls={shown} numPeople={more} className="-space-x-2" circleClassName={size} />;
}

fn Toast() -> Element {
    if toast.is_empty() {
        return <span></span>;
    }
    let can_undo = !deleted.is_empty();
    return <div className="fixed bottom-6 left-1/2 z-50 flex -translate-x-1/2 items-center gap-4 rounded-xl bg-raise px-4 py-3 text-[13px] shadow-2xl ring-1 ring-line">
        <span>{toast.clone()}</span>
        {if can_undo {
            <button className="font-semibold text-violet" onClick={move |_| {
                let mut all = events.clone();
                all.extend(deleted.clone());
                if let Some(problem) = save(&all) {
                    toast = format!("Could not save: {problem}");
                } else {
                    toast = "Restored.".to_string();
                }
                events = all;
                deleted = Vec::new();
                toast_tick = 0;
            }}>Undo</button>
        } else {
            <span></span>
        }}
    </div>;
}

// ---- the left bar --------------------------------------------------------

fn Side() -> Element {
    let watch = upcoming(&events, now_day, now_min, "Live", 99).len();
    let crowd: Vec<String> = people(&events).iter().map(|p| p.0.clone()).collect();
    let searching = !side_query.trim().is_empty();
    let found: Vec<Event> = if searching {
        let mut all: Vec<Event> = events.iter().filter(|e| e.matches(side_query.trim())).cloned().collect();
        all.sort_by_key(|e| (e.day, e.start));
        all.truncate(8);
        all
    } else {
        Vec::new()
    };
    let empty_search = side_query.is_empty();
    let nothing_found = searching && found.is_empty();
    let missing = format!("Nothing matches “{}”.", side_query.trim());

    return <aside className="flex w-[268px] shrink-0 flex-col border-r border-line px-5 pb-5 pt-6">
        <div className="flex h-10 items-center">
            <button className="flex items-center gap-2" onClick={move |_| { section = "home".to_string(); }}>
                <span className="relative flex h-[18px] w-[26px] items-center justify-center rounded-full bg-white">
                    <span className="ml-[5px] h-[10px] w-[10px] rounded-full bg-black"></span>
                </span>
                <span className="text-[21px] font-bold tracking-[-0.04em]">eyeball</span>
            </button>
            <div className="ml-auto flex items-center gap-3">
                {Bell()}
                {Profile()}
            </div>
        </div>

        <div className="relative mt-6 h-12 shrink-0 rounded-full border border-line bg-[#070707]">
            {if empty_search {
                <div className="pointer-events-none absolute inset-0 flex items-center justify-center gap-2 text-[13px] text-muted">
                    <IconSearch size={16} />
                    <span>Search on <b className="font-semibold text-text">Eyeball</b></span>
                </div>
            } else {
                <span></span>
            }}
            <input className="absolute inset-0 h-full w-full rounded-full bg-transparent px-5 text-center text-[13px]" value={side_query.clone()} onInput={move |event| side_query = event.value} />
        </div>

        {if searching {
            <div className="thin-scroll mt-3 flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto">
                {if nothing_found {
                    <p className="px-2 py-3 text-[12px] text-muted">{missing.clone()}</p>
                } else {
                    <span></span>
                }}
                {found.iter().map(|e| SearchResult(e.clone())).collect::<Vec<_>>()}
            </div>
        } else {
            <nav className="mt-7 flex min-h-0 flex-1 flex-col [@media(max-height:820px)]:mt-4">
                <p className="mb-2 text-[10px] font-medium uppercase tracking-wider text-faint">Main</p>
                {Nav("home".to_string(), "Home".to_string(), 0, Vec::new())}
                {Nav("watch".to_string(), "Watch".to_string(), watch, Vec::new())}
                {Nav("community".to_string(), "Community".to_string(), 0, crowd.clone())}
                {Nav("academy".to_string(), "Academy".to_string(), 0, Vec::new())}
                <button className="mt-5 flex h-11 shrink-0 items-center justify-center gap-2 rounded-full [@media(max-height:820px)]:mt-3 [@media(max-height:820px)]:h-10 bg-[#1f1f1f] text-[13px] font-semibold transition-colors hover:bg-[#2a2a2a]" onClick={move |_| {
                    draft = Draft::on(picked, 9 * 60, &settings.me);
                    form_error = String::new();
                    form_open = true;
                }}>
                    <IconPlus size={16} strokeWidth={2.5} />
                    Create
                </button>
                <p className="mb-2 mt-7 text-[10px] font-medium uppercase tracking-wider text-faint [@media(max-height:820px)]:mt-4">More</p>
                {Nav("live".to_string(), "Live".to_string(), 0, Vec::new())}
                {Nav("pro".to_string(), "Pro Access".to_string(), 0, Vec::new())}
                {Nav("experts".to_string(), "Find Experts".to_string(), 0, Vec::new())}
                {Nav("courses".to_string(), "Explore Courses".to_string(), 0, Vec::new())}
                <div className="flex-1"></div>
                {Nav("help".to_string(), "Help".to_string(), 0, Vec::new())}
                <div className="mt-3 flex justify-between text-[10px] text-faint">
                    <button className="hover:text-text" onClick={move |_| { section = "privacy".to_string(); }}>{"Privacy & Policy"}</button>
                    <button className="hover:text-text" onClick={move |_| { section = "terms".to_string(); }}>{"Terms & Conditions"}</button>
                </div>
            </nav>
        }}
    </aside>;
}

fn NavIcon(id: String) -> Element {
    return match id.as_str() {
        "home" => <IconHome size={19} strokeWidth={1.6} />,
        "watch" => <IconWatch size={19} strokeWidth={1.6} />,
        "community" => <IconCommunity size={19} strokeWidth={1.6} />,
        "academy" => <IconAcademy size={19} strokeWidth={1.6} />,
        "live" => <IconLive size={19} strokeWidth={1.6} />,
        "pro" => <IconPro size={19} strokeWidth={1.6} />,
        "experts" => <IconExperts size={19} strokeWidth={1.6} />,
        "courses" => <IconCourses size={19} strokeWidth={1.6} />,
        _ => <IconHelp size={19} strokeWidth={1.6} />,
    };
}

fn Nav(id: String, label: String, badge: usize, crowd: Vec<String>) -> Element {
    let active = section == id;
    let tone = if active { "bg-[#141414] text-white" } else { "text-[#e5e5e5] hover:bg-[#0d0d0d]" };
    let icon_tone = if active { "text-white" } else { "text-[#a3a3a3]" };
    let target = id.clone();
    let has_crowd = !crowd.is_empty();
    let has_badge = badge > 0;
    return <button className={format!("flex h-11 shrink-0 items-center gap-3 whitespace-nowrap rounded-xl px-2 [@media(max-height:820px)]:h-9 text-[14px] font-semibold transition-colors {tone}")} onClick={move |_| {
        section = target.clone();
        side_query = String::new();
    }}>
        <span className={icon_tone}>{NavIcon(id.clone())}</span>
        <span>{label.clone()}</span>
        <span className="ml-auto"></span>
        {if has_badge {
            <span className="flex h-5 min-w-5 items-center justify-center rounded-md bg-orange px-1 text-[11px] font-bold text-white">{badge.min(99).to_string()}</span>
        } else {
            <span></span>
        }}
        {if has_crowd {
            Stack(crowd.clone(), 3, "h-6 w-6 border-2 border-black".to_string())
        } else {
            <span></span>
        }}
    </button>;
}

fn SearchResult(e: Event) -> Element {
    let id = e.id;
    let day = e.day;
    let bar = format!("background:{}", accent(&e.color));
    let when = format!("{} · {}", short_date(e.day), time_label(e.start, settings.h24));
    return <button className="flex items-center gap-3 rounded-xl px-2 py-2 text-left hover:bg-[#111]" onClick={move |_| {
        section = "home".to_string();
        anchor = day;
        picked = day;
        mini = month_start(day);
        opened = id;
    }}>
        <span className="h-8 w-[3px] shrink-0 rounded-full" style={bar}></span>
        <span className="min-w-0">
            <span className="block truncate text-[13px] font-semibold">{e.title.clone()}</span>
            <span className="block text-[11px] text-muted">{when}</span>
        </span>
    </button>;
}

/// The bell: what starts in the next day, with a dot until it is read.
fn Bell() -> Element {
    let soon: Vec<Event> = upcoming(&events, now_day, now_min, "", 50).into_iter().filter(|e| e.day <= now_day + 1).collect();
    let fresh = soon.len() > bell_seen;
    let count = soon.len();
    let quiet = soon.is_empty();
    return <Popover open={bell_open} onOpenChange={move |given: rustx::Value| {
        bell_open = given.as_bool().unwrap_or(false);
        if bell_open {
            bell_seen = count;
        }
    }}>
        <PopoverTrigger asChild={true}>
            <button className="relative flex h-9 w-9 items-center justify-center rounded-full border border-line bg-[#0b0b0b] text-[#d4d4d4] hover:text-white" aria-label="Notifications">
                <IconBell size={16} strokeWidth={1.8} />
                {if fresh {
                    <span className="absolute right-[7px] top-[6px] h-[7px] w-[7px] rounded-full bg-[#ff4d4d] ring-2 ring-black"></span>
                } else {
                    <span></span>
                }}
            </button>
        </PopoverTrigger>
        <PopoverContent align="start" className="w-80 rounded-2xl border-line bg-raise p-0 text-text">
            <div className="border-b border-line px-4 py-3 text-[13px] font-semibold">Coming up</div>
            <div className="thin-scroll max-h-80 overflow-y-auto p-2">
                {if quiet {
                    <p className="px-2 py-6 text-center text-[12px] text-muted">Nothing in the next day.</p>
                } else {
                    <span></span>
                }}
                {soon.iter().map(|e| Reminder(e.clone())).collect::<Vec<_>>()}
            </div>
        </PopoverContent>
    </Popover>;
}

fn Reminder(e: Event) -> Element {
    let id = e.id;
    let day = e.day;
    let when = if day == now_day { "Today" } else { "Tomorrow" };
    let line = format!("{when}, {} · {}", time_label(e.start, settings.h24), e.kind);
    return <button className="flex w-full items-center gap-3 rounded-xl px-2 py-2 text-left hover:bg-[#262626]" onClick={move |_| {
        bell_open = false;
        section = "home".to_string();
        anchor = day;
        picked = day;
        mini = month_start(day);
        opened = id;
    }}>
        {Face(e.host.clone(), "h-8 w-8".to_string())}
        <span className="min-w-0 flex-1">
            <span className="block truncate text-[13px] font-semibold">{e.title.clone()}</span>
            <span className="block text-[11px] text-muted">{line}</span>
        </span>
    </button>;
}

/// The user: their name, address and picture, and the clock format.
fn Profile() -> Element {
    let me = settings.me.clone();
    let shown = if me.is_empty() { "?".to_string() } else { me.clone() };
    let heading = if me.is_empty() { "Who are you?".to_string() } else { me.clone() };
    let sub = if settings.email.is_empty() { "Your name is the host of what you create.".to_string() } else { settings.email.clone() };
    let clock_label = if settings.h24 { "24-hour clock" } else { "12-hour clock" };
    return <Popover open={profile_open} onOpenChange={move |given: rustx::Value| { profile_open = given.as_bool().unwrap_or(false); }}>
        <PopoverTrigger asChild={true}>
            <button className="rounded-full" aria-label="Profile">
                {Face(shown.clone(), "h-9 w-9".to_string())}
            </button>
        </PopoverTrigger>
        <PopoverContent align="end" className="w-80 rounded-2xl border-line bg-raise p-5 text-text">
            <div className="flex items-center gap-3">
                {Face(shown.clone(), "h-12 w-12".to_string())}
                <div className="min-w-0">
                    <p className="truncate text-[15px] font-semibold">{heading}</p>
                    <p className="truncate text-[12px] text-muted">{sub}</p>
                </div>
            </div>
            <label className="mt-5 block text-[11px] font-medium text-muted">Name</label>
            <input className="mt-1.5 h-10 w-full rounded-lg bg-chip px-3 text-[13px]" placeholder="Your full name" value={settings.me.clone()} onInput={move |event| {
                let mut s = settings.clone();
                s.me = event.value;
                settings = s;
            }} />
            <label className="mt-3 block text-[11px] font-medium text-muted">Email</label>
            <input className="mt-1.5 h-10 w-full rounded-lg bg-chip px-3 text-[13px]" placeholder="you@example.com" value={settings.email.clone()} onInput={move |event| {
                let mut s = settings.clone();
                s.email = event.value;
                settings = s;
            }} />
            <div className="mt-4 flex gap-2">
                <button className="flex h-9 flex-1 items-center justify-center gap-2 rounded-lg bg-chip text-[12px] font-semibold hover:bg-[#333]" onClick={move |_| {
                    if let Some(path) = pick_picture("Choose your picture") {
                        pictures = with_picture(&pictures, &path);
                        let mut s = settings.clone();
                        s.photo = path;
                        settings = s;
                    }
                }}>
                    <IconImage size={14} />
                    Picture
                </button>
                <button className="flex h-9 flex-1 items-center justify-center gap-2 rounded-lg bg-chip text-[12px] font-semibold hover:bg-[#333]" onClick={move |_| {
                    let mut s = settings.clone();
                    s.h24 = !s.h24;
                    settings = s;
                }}>
                    <IconClock size={14} />
                    {clock_label}
                </button>
            </div>
            <Button className="mt-4 h-10 w-full rounded-lg text-[13px] font-semibold" onClick={move |_| {
                profile_open = false;
                if let Some(p) = save_settings(&settings) {
                    toast = format!("Could not save: {p}");
                    toast_tick = 0;
                }
            }}>Save</Button>
        </PopoverContent>
    </Popover>;
}

// ---- the calendar -------------------------------------------------------

fn Calendar() -> Element {
    let view = match mode.as_str() {
        "month" => Month(),
        "week" => Timeline((0..7).map(|i| week_start(anchor) + i).collect()),
        _ => Timeline(vec![anchor]),
    };
    return <div className="flex min-h-0 flex-1 flex-col">
        {Top()}
        {view}
    </div>;
}

fn ModeTab(id: String, label: String) -> Element {
    let active = mode == id;
    let target = id.clone();
    let look = if active { "border-white text-white" } else { "border-transparent text-[#6b6b6b] hover:text-[#bdbdbd]" };
    return <button className={format!("border-b-2 pb-1 text-[13px] font-medium transition-colors {look}")} onClick={move |_| { mode = target.clone(); }}>
        {label.clone()}
    </button>;
}

fn Top() -> Element {
    let title = period_title(anchor, &mode);
    let (head, tail) = match title.rsplit_once(' ') {
        Some((a, b)) => (a.to_string(), format!(" {b}")),
        None => (title.clone(), String::new()),
    };
    return <header className="flex h-10 shrink-0 items-center">
        <button className="flex h-8 w-8 items-center justify-center rounded-full text-[#d4d4d4] hover:bg-[#141414] hover:text-white" aria-label="Previous" onClick={move |_| {
            anchor = step(anchor, &mode, -1);
            mini = month_start(anchor);
        }}><IconLeft size={17} strokeWidth={2.2} /></button>
        <button className="px-1 text-[17px] tracking-[-0.01em]" title="Back to today (Ctrl+T)" onClick={move |_| {
            anchor = now_day;
            picked = now_day;
            mini = month_start(now_day);
        }}>
            <span className="font-bold">{head.clone()}</span>
            <span className="font-normal text-[#a3a3a3]">{tail.clone()}</span>
        </button>
        <button className="flex h-8 w-8 items-center justify-center rounded-full text-[#d4d4d4] hover:bg-[#141414] hover:text-white" aria-label="Next" onClick={move |_| {
            anchor = step(anchor, &mode, 1);
            mini = month_start(anchor);
        }}><IconRight size={17} strokeWidth={2.2} /></button>
        <div className="h-full flex-1 self-stretch" onMouseDown={move |_| { rustx::window::drag(); }}></div>
        <div className="flex items-center gap-8 pr-1">
            {ModeTab("day".to_string(), "Day".to_string())}
            {ModeTab("week".to_string(), "Week".to_string())}
            {ModeTab("month".to_string(), "Month".to_string())}
        </div>
        <div className="ml-4">{WindowButtons()}</div>
    </header>;
}

/// The window has no system frame (`Config::frameless`): these three give
/// back what its buttons did.
fn WindowButtons() -> Element {
    let k = "flex h-7 w-7 items-center justify-center rounded-md text-[#8a8a8a] hover:bg-[#1f1f1f] hover:text-white";
    return <div className="flex shrink-0 items-center gap-0.5">
        <button className={k} aria-label="Minimize" onClick={move |_| { rustx::window::minimize(); }}>
            <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.3" aria-hidden="true"><line x1="2" y1="6" x2="10" y2="6"></line></svg>
        </button>
        <button className={k} aria-label="Maximize" onClick={move |_| { rustx::window::toggle_maximize(); }}>
            <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.3" aria-hidden="true"><rect x="2" y="2" width="8" height="8" rx="1"></rect></svg>
        </button>
        <button className="flex h-7 w-7 items-center justify-center rounded-md text-[#8a8a8a] hover:bg-[#e5484d] hover:text-white" aria-label="Close" onClick={move |_| { rustx::window::shut(); }}>
            <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.3" aria-hidden="true"><line x1="2.5" y1="2.5" x2="9.5" y2="9.5"></line><line x1="9.5" y1="2.5" x2="2.5" y2="9.5"></line></svg>
        </button>
    </div>;
}


fn Month() -> Element {
    let days = month_weeks(anchor);
    let rows = days.len() / 7;
    let look = format!("grid-template-rows: repeat({rows}, minmax(0, 1fr))");
    return <div className="mt-4 grid min-h-0 flex-1 grid-cols-7 overflow-hidden rounded-2xl bg-cell" style={look}>
        {days.iter().enumerate().map(|(i, d)| Cell(*d, i)).collect::<Vec<_>>()}
    </div>;
}

fn Cell(day: i64, index: usize) -> Element {
    let (_, month, number) = date_of(day);
    let (_, shown_month, _) = date_of(anchor);
    let inside = month == shown_month;
    let list = of_day(&events, day, query.trim());
    let first_row = index < 7;
    let left = if index.is_multiple_of(7) { "" } else { "border-l" };
    let top = if first_row { "" } else { "border-t" };
    let number_look = if day == now_day {
        "bg-violet text-white"
    } else if day == picked {
        "bg-[#262626] text-white"
    } else if inside {
        "text-white"
    } else {
        "text-[#6b6b6b]"
    };
    let one = list.len() == 1;
    let shown: Vec<Event> = list.iter().take(if one { 1 } else { 2 }).cloned().collect();
    let more = list.len().saturating_sub(shown.len());
    let has_more = more > 0;
    let more_label = format!("+{more} more");
    let head = SHORT_DAYS[index % 7].to_string();
    return <div className={format!("flex min-h-0 flex-col items-center border-line px-1.5 pb-1.5 {left} {top} hover:bg-[#141414]")} onClick={move |_| {
        picked = day;
        mini = month_start(day);
    }} onDoubleClick={move |_| {
        draft = Draft::on(day, 9 * 60, &settings.me);
        form_error = String::new();
        form_open = true;
    }}>
        {if first_row {
            <span className="pt-2.5 text-[9px] font-semibold uppercase tracking-wide text-[#bdbdbd]">{head.clone()}</span>
        } else {
            <span className="pt-2.5"></span>
        }}
        <span className={format!("mt-0.5 flex h-7 min-w-7 items-center justify-center rounded-full px-1 text-[16px] font-medium {number_look}")}>{number.to_string()}</span>
        <div className="mt-1 flex min-h-0 w-full flex-col gap-1 overflow-hidden">
            {shown.iter().map(|e| if one { Chip(e.clone()) } else { Line(e.clone()) }).collect::<Vec<_>>()}
            {if has_more {
                <button className="rounded px-1 text-left text-[10px] font-semibold text-muted hover:text-white" onClick={move |_| {
                    picked = day;
                    anchor = day;
                    mode = "day".to_string();
                }}>{more_label.clone()}</button>
            } else {
                <span></span>
            }}
        </div>
    </div>;
}

/// An event alone in its day: the card of the reference, small.
fn Chip(e: Event) -> Element {
    let id = e.id;
    let bar = format!("background:{}", accent(&e.color));
    let rest = format!(" · {}", duration(e.minutes));
    return <button className="flex w-full min-w-0 gap-1.5 rounded-md bg-[#1a1a1a] py-1 pl-1 pr-1.5 text-left hover:bg-[#222]" onClick={move |_| { opened = id; }}>
        <span className="w-[2px] shrink-0 self-stretch rounded-full" style={bar}></span>
        <span className="min-w-0 leading-tight">
            <span className="block truncate text-[8px] text-muted">{e.kind.clone()}</span>
            <span className="block truncate text-[9px] text-[#a3a3a3]">{e.host.clone()}</span>
            <span className="block truncate text-[10px] font-semibold text-white">{e.title.clone()}</span>
            <span className="block truncate text-[9px] text-[#a3a3a3]"><b className="font-semibold text-white">{time_label(e.start, settings.h24)}</b>{rest}</span>
        </span>
    </button>;
}

/// An event among others in its day: one line.
fn Line(e: Event) -> Element {
    let id = e.id;
    let bar = format!("background:{}", accent(&e.color));
    return <button className="flex w-full min-w-0 items-center gap-1.5 rounded-md bg-[#1a1a1a] px-1 py-[3px] text-left hover:bg-[#222]" onClick={move |_| { opened = id; }}>
        <span className="h-3 w-[2px] shrink-0 rounded-full" style={bar}></span>
        <span className="shrink-0 text-[9px] font-semibold text-white">{time_label(e.start, settings.h24)}</span>
        <span className="truncate text-[9px] text-[#bdbdbd]">{e.title.clone()}</span>
    </button>;
}

/// The week and day views: a grid of quarter hours. Events are grid
/// items, not absolute boxes, so the scroller clips them (BOUNTY B-066).
fn Timeline(days: Vec<i64>) -> Element {
    let count = days.len();
    let cols = format!("grid-template-columns: 56px repeat({count}, minmax(0, 1fr))");
    let rows = format!("{cols};grid-template-rows: repeat(96, {}px)", HOUR_PX / 4);
    let hours: Vec<u32> = (1..24).collect();
    return <div className="mt-4 flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl bg-cell">
        <div className="grid shrink-0 border-b border-line" style={cols.clone()}>
            <span></span>
            {days.iter().map(|d| DayHead(*d)).collect::<Vec<_>>()}
        </div>
        <div className="thin-scroll min-h-0 flex-1 overflow-y-auto">
            <div className="grid" style={rows}>
                {hours.iter().map(|h| HourLabel(*h)).collect::<Vec<_>>()}
                {days.iter().enumerate().map(|(i, d)| Column(*d, i)).collect::<Vec<_>>()}
            </div>
        </div>
    </div>;
}

fn HourLabel(hour: u32) -> Element {
    let at = format!("grid-column: 1; grid-row: {} / span 1", hour * 4 + 1);
    return <span className="-translate-y-1/2 pr-2 text-right text-[10px] leading-none text-faint" style={at}>{time_label(hour * 60, settings.h24)}</span>;
}

fn DayHead(day: i64) -> Element {
    let (_, _, number) = date_of(day);
    let look = if day == now_day { "bg-violet text-white" } else if day == picked { "bg-[#262626] text-white" } else { "text-white" };
    let head = SHORT_DAYS[weekday(day) as usize].to_string();
    return <button className="flex flex-col items-center gap-0.5 border-l border-line py-2.5" onClick={move |_| {
        picked = day;
        mini = month_start(day);
    }}>
        <span className="text-[9px] font-semibold uppercase tracking-wide text-[#bdbdbd]">{head}</span>
        <span className={format!("flex h-7 min-w-7 items-center justify-center rounded-full px-1 text-[16px] font-medium {look}")}>{number.to_string()}</span>
    </button>;
}

/// One day: its hour lines, its events, the line of now. A double click
/// on a free hour makes an event there.
fn Column(day: i64, index: usize) -> Element {
    let list = of_day(&events, day, query.trim());
    let cols = columns(&list);
    let lines = format!("grid-column: {}; grid-row: 1 / span 96; background-image: repeating-linear-gradient(to bottom, transparent 0, transparent {}px, #1a1a1a {}px, #1a1a1a {}px)", index + 2, HOUR_PX - 1, HOUR_PX - 1, HOUR_PX);
    let inner = "display:grid;grid-template-columns:repeat(12,minmax(0,1fr));grid-template-rows:repeat(96,minmax(0,1fr));height:100%".to_string();
    let now_line = day == now_day;
    let now_at = format!("grid-column: 1 / span 12; grid-row: {} / span 1; margin-top: {}px", now_min / 15 + 1, (now_min % 15) * HOUR_PX / 60);
    return <div className="border-l border-line hover:bg-[#121212]" style={lines} title="Double-click to add an event" onClick={move |_| {
        picked = day;
        mini = month_start(day);
    }} onDoubleClick={move |event| {
        let hour = ((event.local_y.max(0.0) as u32) / HOUR_PX).min(23);
        draft = Draft::on(day, hour * 60, &settings.me);
        form_error = String::new();
        form_open = true;
    }}>
        <div style={inner}>
            {list.iter().zip(cols.iter()).map(|(e, c)| Block(e.clone(), c.0, c.1)).collect::<Vec<_>>()}
            {if now_line {
                <div className="pointer-events-none z-10 h-[2px] self-start bg-[#ff4d4d]" style={now_at}></div>
            } else {
                <span className="hidden"></span>
            }}
        </div>
    </div>;
}

fn Block(e: Event, col: usize, of: usize) -> Element {
    let id = e.id;
    let span = 12 / of.clamp(1, 12);
    let rows = (e.minutes / 15).max(1);
    let at = format!("grid-column: {} / span {span}; grid-row: {} / span {rows}", col * span + 1, e.start / 15 + 1);
    let bar = format!("background:{}", accent(&e.color));
    let tall = e.minutes >= 45;
    let line = format!("{} – {} · {}", time_label(e.start, settings.h24), time_label(e.end(), settings.h24), e.host);
    return <button className="z-[5] m-[2px] flex min-h-0 gap-1.5 overflow-hidden rounded-md bg-[#1c1c1c] py-1 pl-1 pr-1.5 text-left hover:bg-[#242424]" style={at} onClick={move |_| { opened = id; }}>
        <span className="w-[2px] shrink-0 self-stretch rounded-full" style={bar}></span>
        <span className="min-w-0 leading-tight">
            <span className="block truncate text-[11px] font-semibold text-white">{e.title.clone()}</span>
            {if tall {
                <span className="block truncate text-[10px] text-[#a3a3a3]">{line.clone()}</span>
            } else {
                <span></span>
            }}
        </span>
    </button>;
}

// ---- the right column ---------------------------------------------------

fn Right() -> Element {
    let has_query = !query.is_empty();
    let agenda: Vec<Event> = upcoming(&events, picked, 0, "", 40).into_iter().filter(|e| e.matches(query.trim())).collect();
    let mut days: Vec<i64> = agenda.iter().map(|e| e.day).collect();
    days.dedup();
    let nothing = agenda.is_empty();
    let empty_text = if has_query { "Nothing matches this search." } else { "Nothing planned from this day on. Double-click a day, or press Create." };
    return <aside className="flex w-[318px] shrink-0 flex-col pb-5 pr-6 pt-5">
        <div className="flex h-10 shrink-0 items-center gap-2.5 rounded-full bg-[#121212] px-4">
            <IconSearch size={17} strokeWidth={2} />
            <input className="min-w-0 flex-1 bg-transparent text-[13px]" placeholder="Search" value={query.clone()} onInput={move |event| query = event.value} />
            {if has_query {
                <button className="text-[#8a8a8a] hover:text-white" aria-label="Clear the search" onClick={move |_| { query = String::new(); }}><IconClear size={16} /></button>
            } else {
                <span></span>
            }}
        </div>
        {Mini()}
        <div className="thin-scroll mt-1 min-h-0 flex-1 overflow-y-auto pr-1">
            {if nothing {
                <p className="mt-8 px-4 text-center text-[12px] leading-relaxed text-muted">{empty_text}</p>
            } else {
                <span></span>
            }}
            {days.iter().map(|d| AgendaDay(*d, agenda.iter().filter(|e| e.day == *d).cloned().collect())).collect::<Vec<_>>()}
        </div>
    </aside>;
}

fn Mini() -> Element {
    let days = month_grid(mini);
    let (year, month, _) = date_of(mini);
    let name = MONTHS[month as usize - 1].to_string();
    let year_text = format!(" {year}");
    return <div className="mt-4 shrink-0 rounded-2xl bg-cell px-3 pb-3 pt-3.5">
        <div className="flex items-center justify-between">
            <button className="flex h-9 w-9 items-center justify-center rounded-full bg-white text-black hover:bg-[#e5e5e5]" aria-label="Previous month" onClick={move |_| { mini = add_months(mini, -1); }}><IconLeft size={17} strokeWidth={2.4} /></button>
            <span className="text-[16px]"><b className="font-bold">{name}</b><span className="text-[#a3a3a3]">{year_text}</span></span>
            <button className="flex h-9 w-9 items-center justify-center rounded-full bg-white text-black hover:bg-[#e5e5e5]" aria-label="Next month" onClick={move |_| { mini = add_months(mini, 1); }}><IconRight size={17} strokeWidth={2.4} /></button>
        </div>
        <div className="mt-3 grid grid-cols-7 text-center text-[9px] font-medium text-[#8a8a8a]">
            <span>Sun</span><span>Mon</span><span>Tue</span><span>Wed</span><span>Thu</span><span>Fri</span><span>Sat</span>
        </div>
        <div className="mt-1.5 grid grid-cols-7">
            {days.iter().map(|d| MiniDay(*d, month)).collect::<Vec<_>>()}
        </div>
    </div>;
}

fn MiniDay(day: i64, month: u32) -> Element {
    let (_, m, number) = date_of(day);
    let list = of_day(&events, day, "");
    let mark = list.first().map(|e| format!("background:{}", accent(&e.color))).unwrap_or_default();
    let has = !list.is_empty();
    let dot = if list.len() > 1 { "-mt-[3px] h-[2px] w-3 rounded-full" } else { "-mt-[3px] h-[3px] w-[3px] rounded-full" };
    let look = if day == picked {
        "bg-violet text-white"
    } else if day == now_day {
        "text-violet"
    } else if m == month {
        "text-white hover:bg-[#1f1f1f]"
    } else {
        "text-[#5a5a5a] hover:bg-[#1a1a1a]"
    };
    return <button className="flex h-[30px] flex-col items-center justify-center" onClick={move |_| {
        picked = day;
        anchor = day;
    }} onDoubleClick={move |_| {
        draft = Draft::on(day, 9 * 60, &settings.me);
        form_error = String::new();
        form_open = true;
    }}>
        <span className={format!("flex h-[26px] w-[26px] items-center justify-center rounded-full text-[11px] font-medium {look}")}>{number.to_string()}</span>
        {if has {
            <span className={dot} style={mark.clone()}></span>
        } else {
            <span className="-mt-[3px] h-[3px]"></span>
        }}
    </button>;
}

fn AgendaDay(day: i64, list: Vec<Event>) -> Element {
    let (_, month, number) = date_of(day);
    let title = format!("{}, {} {number}", WEEKDAYS[weekday(day) as usize], MONTHS[month as usize - 1]);
    return <section className="mt-5">
        <h3 className="mb-2.5 text-[13px] font-semibold text-[#8a8a8a]">{title}</h3>
        <div className="flex flex-col gap-2.5">
            {list.iter().map(|e| Card(e.clone())).collect::<Vec<_>>()}
        </div>
    </section>;
}

fn Card(e: Event) -> Element {
    let id = e.id;
    let bar = format!("background:{}", accent(&e.color));
    let host = if e.host.is_empty() { "No host".to_string() } else { e.host.clone() };
    return <button className="flex w-full gap-3 rounded-xl bg-cell py-3 pl-2.5 pr-3.5 text-left hover:bg-[#161616]" onClick={move |_| { opened = id; }}>
        <span className="w-[3px] shrink-0 self-stretch rounded-full" style={bar}></span>
        <span className="min-w-0 flex-1">
            <span className="flex items-center gap-2">
                {Face(e.host.clone(), "h-6 w-6".to_string())}
                <span className="truncate text-[11px] text-[#bdbdbd]">{host}</span>
                <span className="ml-auto text-[11px] text-[#bdbdbd]">{e.kind.clone()}</span>
            </span>
            <span className="mt-1.5 block truncate text-[17px] font-bold tracking-[-0.01em]">{e.title.clone()}</span>
            <span className="mt-2 flex items-center gap-3">
                <span className="whitespace-nowrap rounded-md bg-[#1f1f1f] px-2 py-[3px] text-[10px] font-semibold">{time_label(e.start, settings.h24)}</span>
                <span className="flex items-center gap-1 text-[10px] font-semibold text-[#d4d4d4]"><IconClock size={11} strokeWidth={2.2} />{duration(e.minutes)}</span>
            </span>
        </span>
    </button>;
}

// ---- the event, opened ----------------------------------------------------

fn Detail() -> Element {
    let found = events.iter().find(|e| e.id == opened).cloned();
    let is_open = found.is_some();
    let e = found.unwrap_or_default();
    let id = e.id;
    let mut names: Vec<String> = Vec::new();
    if !e.host.is_empty() {
        names.push(e.host.clone());
    }
    names.extend(e.guests.iter().cloned());
    let cover = pictures.iter().find(|(p, _)| *p == e.cover).map(|(_, u)| u.clone()).unwrap_or_default();
    let has_cover = !cover.is_empty();
    let art = format!("background: linear-gradient(160deg, {} 0%, #141414 100%)", accent(&e.color));
    let has_tag = !e.tag.is_empty();
    let has_notes = !e.notes.is_empty();
    let has_people = !names.is_empty();
    let about = format!("{} on {}", e.title, short_date(e.day));
    return <Dialog open={is_open} onOpenChange={move |given: rustx::Value| {
        if !given.as_bool().unwrap_or(false) {
            opened = 0;
        }
    }}>
        <DialogContent className="left-[calc(50%-230px)] top-[calc(50%-220px)] w-[460px] max-w-[calc(100vw-2rem)] translate-x-0 translate-y-0 gap-0 rounded-2xl border-0 bg-raise p-7 text-text sm:max-w-[460px]">
            <DialogTitle className="text-center text-[26px] font-bold tracking-[-0.02em]">{e.kind.clone()}</DialogTitle>
            <DialogDescription className="sr-only">{about}</DialogDescription>
            <div className="mt-6 flex items-center gap-5">
                {if has_cover {
                    <img src={cover.clone()} className="h-[150px] w-[118px] shrink-0 rounded-xl object-cover" alt="" />
                } else {
                    Cover(id, initials(&e.host), art.clone())
                }}
                <div className="min-w-0 flex-1">
                    <div className="flex items-center justify-between gap-2">
                        {if has_people {
                            Stack(names.clone(), 2, "h-7 w-7 border-2 border-[#1c1c1c]".to_string())
                        } else {
                            <span></span>
                        }}
                        {if has_tag {
                            <span className="rounded-full bg-chip px-3 py-1 text-[11px] font-medium">{e.tag.clone()}</span>
                        } else {
                            <span></span>
                        }}
                    </div>
                    <p className="mt-3 text-[19px] font-semibold leading-snug tracking-[-0.01em]">{e.title.clone()}</p>
                    {if has_notes {
                        <p className="mt-2 line-clamp-3 text-[12px] leading-relaxed text-muted">{e.notes.clone()}</p>
                    } else {
                        <span></span>
                    }}
                </div>
            </div>
            <div className="my-6 h-px bg-[#2a2a2a]"></div>
            <div className="flex items-center gap-2">
                <span className="rounded-md bg-chip px-2.5 py-1.5 text-[12px] font-medium">{short_date(e.day)}</span>
                <span className="rounded-md bg-violet px-2.5 py-1.5 text-[12px] font-semibold text-white">{time_label(e.start, settings.h24)}</span>
                <span className="ml-auto flex items-center gap-2 text-[16px] font-semibold"><IconClock size={18} strokeWidth={2} />{duration(e.minutes)}</span>
            </div>
            <div className="mt-6 flex items-center justify-end gap-1 text-[12px] font-medium text-muted">
                <button className="flex items-center gap-1.5 rounded-lg px-3 py-2 hover:bg-chip hover:text-[#ff6b6b]" onClick={move |_| {
                    let gone: Vec<Event> = events.iter().filter(|x| x.id == id).cloned().collect();
                    let all: Vec<Event> = events.iter().filter(|x| x.id != id).cloned().collect();
                    if let Some(p) = save(&all) {
                        toast = format!("Could not save: {p}");
                    } else {
                        toast = "Event deleted.".to_string();
                        deleted = gone;
                        events = all;
                    }
                    toast_tick = 0;
                    opened = 0;
                }}><IconTrash size={14} />Delete</button>
                <button className="flex items-center gap-1.5 rounded-lg px-3 py-2 hover:bg-chip hover:text-white" onClick={move |_| {
                    let mut d = Draft::of(&events.iter().find(|x| x.id == id).cloned().unwrap_or_default());
                    d.id = 0;
                    draft = d;
                    form_error = String::new();
                    opened = 0;
                    form_open = true;
                }}><IconCopy size={14} />Duplicate</button>
                <button className="flex items-center gap-1.5 rounded-lg px-3 py-2 hover:bg-chip hover:text-white" onClick={move |_| {
                    draft = Draft::of(&events.iter().find(|x| x.id == id).cloned().unwrap_or_default());
                    form_error = String::new();
                    opened = 0;
                    form_open = true;
                }}><IconEdit size={14} />Edit</button>
            </div>
        </DialogContent>
    </Dialog>;
}

/// The place of an event's picture before it has one: a click chooses it.
fn Cover(id: u64, letters: String, art: String) -> Element {
    return <button className="flex h-[150px] w-[118px] shrink-0 flex-col items-center justify-center gap-2 rounded-xl text-[11px] text-white/80" style={art} title="Choose a picture for this event" onClick={move |_| {
        if let Some(path) = pick_picture("Choose a picture for the event") {
            pictures = with_picture(&pictures, &path);
            let all: Vec<Event> = events.iter().map(|x| if x.id == id { Event { cover: path.clone(), ..x.clone() } } else { x.clone() }).collect();
            if let Some(p) = save(&all) {
                toast = format!("Could not save: {p}");
                toast_tick = 0;
            }
            events = all;
        }
    }}>
        <span className="text-[28px] font-bold text-white">{letters.clone()}</span>
        <span className="flex items-center gap-1"><IconImage size={12} />Add a picture</span>
    </button>;
}

// ---- the form -------------------------------------------------------------

fn Field(label: String, value: String, hint: String, which: String) -> Element {
    return <label className="flex min-w-0 flex-col gap-1.5">
        <span className="text-[11px] font-medium text-muted">{label.clone()}</span>
        <input className="h-10 rounded-lg bg-chip px-3 text-[13px] focus:ring-1 focus:ring-violet" placeholder={hint.clone()} value={value.clone()} onInput={move |event| {
            let mut d = draft.clone();
            match which.as_str() {
                "title" => d.title = event.value,
                "host" => d.host = event.value,
                "date" => d.date = event.value,
                "time" => d.time = event.value,
                "tag" => d.tag = event.value,
                _ => d.guests = event.value,
            }
            draft = d;
        }} />
    </label>;
}

/// A pick among a few: shadcn's Select, styled as the other fields.
fn Choice(label: String, value: String, options: Vec<(String, String)>, which: String) -> Element {
    return <div className="flex min-w-0 flex-col gap-1.5">
        <span className="text-[11px] font-medium text-muted">{label.clone()}</span>
        <Select value={value.clone()} onValueChange={move |given: rustx::Value| {
            let picked = given.as_str().unwrap_or("").to_string();
            let mut d = draft.clone();
            if which == "kind" {
                d.kind = picked;
            } else {
                d.minutes = picked;
            }
            draft = d;
        }}>
            <SelectTrigger className="h-10 w-full rounded-lg border-0 bg-chip px-3 text-[13px] text-text hover:bg-[#2c2c2c]"><SelectValue /></SelectTrigger>
            <SelectContent className="rounded-xl border-[#333] bg-[#232323] text-[#d4d4d4]">
                {options.iter().map(|(v, l)| Option(v.clone(), l.clone())).collect::<Vec<_>>()}
            </SelectContent>
        </Select>
    </div>;
}

fn Option(value: String, label: String) -> Element {
    return <SelectItem value={value} className="h-9 rounded-lg px-2.5 text-[13px] focus:bg-[#2a2a2a] focus:text-white">{label}</SelectItem>;
}

fn Swatch(color: String) -> Element {
    let on = draft.color == color;
    let look = format!("background:{}", accent(&color));
    let ring = if on { "ring-2 ring-white ring-offset-2 ring-offset-[#1c1c1c]" } else { "" };
    let pick = color.clone();
    return <button type="button" className={format!("h-7 w-7 rounded-full {ring}")} style={look} aria-label={color.clone()} onClick={move |_| {
        let mut d = draft.clone();
        d.color = pick.clone();
        draft = d;
    }}></button>;
}

fn Form() -> Element {
    let editing = draft.id != 0;
    let kinds: Vec<(String, String)> = ["Call", "Class", "Live", "Meeting"].iter().map(|k| (k.to_string(), k.to_string())).collect();
    let mut lengths: Vec<(String, String)> = [15u32, 20, 30, 45, 60, 90, 120, 180].iter().map(|m| (m.to_string(), duration(*m))).collect();
    if !lengths.iter().any(|(v, _)| *v == draft.minutes) {
        lengths.push((draft.minutes.clone(), format!("{} min", draft.minutes)));
    }
    let has_error = !form_error.is_empty();
    let cover = pictures.iter().find(|(p, _)| *p == draft.cover).map(|(_, u)| u.clone()).unwrap_or_default();
    let has_cover = !cover.is_empty();
    let heading = if editing { "Edit event" } else { "New event" };
    let picture_label = if has_cover { "Change picture" } else { "Add a picture" };
    return <Dialog open={form_open} onOpenChange={move |given: rustx::Value| { form_open = given.as_bool().unwrap_or(false); }}>
        <DialogContent className="thin-scroll left-[calc(50%-270px)] top-4 max-h-[calc(100vh-2rem)] w-[540px] max-w-[calc(100vw-2rem)] translate-x-0 translate-y-0 gap-0 overflow-y-auto rounded-2xl border-0 bg-raise p-6 text-text sm:max-w-[540px]">
            <DialogTitle className="text-[20px] font-bold">{heading}</DialogTitle>
            <DialogDescription className="mt-1 text-[12px] text-muted">Saved on this computer as soon as you press Save.</DialogDescription>
            <form className="mt-4 flex flex-col gap-3" onSubmit={move |_| {
                match commit(&events, &draft) {
                    Ok((all, saved)) => {
                        events = all;
                        form_open = false;
                        anchor = saved.day;
                        picked = saved.day;
                        mini = month_start(saved.day);
                        toast = if editing { "Event updated.".to_string() } else { "Event created.".to_string() };
                        deleted = Vec::new();
                        toast_tick = 0;
                    }
                    Err(problem) => form_error = problem,
                }
            }}>
                {Field("Title".to_string(), draft.title.clone(), "What is it about?".to_string(), "title".to_string())}
                <div className="grid grid-cols-2 gap-3">
                    {Field("Host".to_string(), draft.host.clone(), "Who leads it".to_string(), "host".to_string())}
                    {Choice("Type".to_string(), draft.kind.clone(), kinds, "kind".to_string())}
                </div>
                <div className="grid grid-cols-3 gap-3">
                    {Field("Date".to_string(), draft.date.clone(), "YYYY-MM-DD".to_string(), "date".to_string())}
                    {Field("Time".to_string(), draft.time.clone(), "08:30".to_string(), "time".to_string())}
                    {Choice("Duration".to_string(), draft.minutes.clone(), lengths, "minutes".to_string())}
                </div>
                <div className="grid grid-cols-2 gap-3">
                    {Field("Subject".to_string(), draft.tag.clone(), "Stocks, Design, Team…".to_string(), "tag".to_string())}
                    <div className="flex flex-col gap-1.5">
                        <span className="text-[11px] font-medium text-muted">Colour</span>
                        <div className="flex h-10 items-center gap-2.5">
                            {Swatch("purple".to_string())}
                            {Swatch("green".to_string())}
                            {Swatch("red".to_string())}
                            {Swatch("orange".to_string())}
                            {Swatch("blue".to_string())}
                        </div>
                    </div>
                </div>
                {Field("Guests".to_string(), draft.guests.clone(), "Names, separated by commas".to_string(), "guests".to_string())}
                <label className="flex flex-col gap-1.5">
                    <span className="text-[11px] font-medium text-muted">Notes</span>
                    <textarea className="h-14 resize-none rounded-lg bg-chip px-3 py-2 text-[13px] focus:ring-1 focus:ring-violet" value={draft.notes.clone()} onInput={move |event| {
                        let mut d = draft.clone();
                        d.notes = event.value;
                        draft = d;
                    }}></textarea>
                </label>
                {if has_error {
                    <p className="rounded-lg bg-[#3a1414] px-3 py-2 text-[12px] text-[#ff9b9b]">{form_error.clone()}</p>
                } else {
                    <span></span>
                }}
                <div className="mt-1 flex items-center justify-end gap-2">
                <div className="mr-auto flex items-center gap-3">
                    {if has_cover {
                        <img src={cover.clone()} className="h-10 w-10 rounded-lg object-cover" alt="" />
                    } else {
                        <span className="hidden"></span>
                    }}
                    <button type="button" className="flex h-9 items-center gap-2 rounded-lg bg-chip px-3 text-[12px] font-semibold hover:bg-[#333]" onClick={move |_| {
                        if let Some(path) = pick_picture("Choose a picture for the event") {
                            pictures = with_picture(&pictures, &path);
                            let mut d = draft.clone();
                            d.cover = path;
                            draft = d;
                        }
                    }}><IconImage size={14} />{picture_label}</button>
                    {if has_cover {
                        <button type="button" className="text-[12px] text-muted hover:text-white" onClick={move |_| {
                            let mut d = draft.clone();
                            d.cover = String::new();
                            draft = d;
                        }}>Remove</button>
                    } else {
                        <span></span>
                    }}
                </div>
                    <Button type="button" variant="secondary" className="h-10 rounded-lg px-5 text-[13px]" onClick={move |_| { form_open = false; }}>Cancel</Button>
                    <Button type="submit" className="h-10 rounded-lg px-6 text-[13px] font-semibold">Save</Button>
                </div>
            </form>
        </DialogContent>
    </Dialog>;
}

// ---- the other screens ---------------------------------------------------

fn Screen(title: String, lead: String, body: Element) -> Element {
    return <div className="flex min-h-0 flex-1 flex-col">
        <header className="flex h-10 shrink-0 items-center">
            <h1 className="text-[17px] font-bold">{title.clone()}</h1>
        </header>
        <p className="mt-1 text-[13px] text-muted">{lead.clone()}</p>
        <div className="thin-scroll mt-5 min-h-0 flex-1 overflow-y-auto rounded-2xl bg-cell p-5">
            {body}
        </div>
    </div>;
}

fn Empty(text: String) -> Element {
    return <div className="flex h-full min-h-40 flex-col items-center justify-center gap-3 text-center text-muted">
        <IconCalendar size={28} strokeWidth={1.5} />
        <p className="max-w-sm text-[13px] leading-relaxed">{text.clone()}</p>
    </div>;
}

fn Row(e: Event) -> Element {
    let id = e.id;
    let day = e.day;
    let bar = format!("background:{}", accent(&e.color));
    let host = if e.host.is_empty() { "No host".to_string() } else { e.host.clone() };
    let tag = if e.tag.is_empty() { "General".to_string() } else { e.tag.clone() };
    let about = format!("{host} · {} · {tag}", e.kind);
    let when = format!("{} · {}", time_label(e.start, settings.h24), duration(e.minutes));
    return <button className="flex w-full items-center gap-4 rounded-xl px-3 py-3 text-left hover:bg-[#161616]" onClick={move |_| {
        section = "home".to_string();
        anchor = day;
        picked = day;
        mini = month_start(day);
        opened = id;
    }}>
        <span className="h-10 w-[3px] shrink-0 rounded-full" style={bar}></span>
        {Face(e.host.clone(), "h-9 w-9".to_string())}
        <span className="min-w-0 flex-1">
            <span className="block truncate text-[14px] font-semibold">{e.title.clone()}</span>
            <span className="block truncate text-[12px] text-muted">{about}</span>
        </span>
        <span className="text-right">
            <span className="block text-[12px] font-semibold">{short_date(e.day)}</span>
            <span className="block text-[11px] text-muted">{when}</span>
        </span>
    </button>;
}

fn Listing(title: String, lead: String, kind: String) -> Element {
    let list = upcoming(&events, now_day, now_min, &kind, 200);
    let body = if list.is_empty() {
        Empty(format!("No {} planned. Create an event of type {kind} and it appears here.", kind.to_lowercase()))
    } else {
        <div className="flex flex-col gap-1">{list.iter().map(|e| Row(e.clone())).collect::<Vec<_>>()}</div>
    };
    return Screen(title, lead, body);
}

fn LiveNow() -> Element {
    let on_air: Vec<Event> = events.iter().filter(|e| e.kind == "Live" && e.day == now_day && e.start <= now_min && e.end() > now_min).cloned().collect();
    let next = upcoming(&events, now_day, now_min, "Live", 6);
    let live = !on_air.is_empty();
    let none_next = next.is_empty();
    let light = if live { "h-2 w-2 rounded-full bg-[#ff4d4d]" } else { "h-2 w-2 rounded-full bg-[#3f3f3f]" };
    let state = if live { "On air now" } else { "Nothing on air right now" };
    let body = <div className="flex flex-col gap-6">
        <section>
            <h2 className="mb-2 flex items-center gap-2 text-[13px] font-semibold text-muted">
                <span className={light}></span>
                {state}
            </h2>
            {on_air.iter().map(|e| Row(e.clone())).collect::<Vec<_>>()}
        </section>
        <section>
            <h2 className="mb-2 text-[13px] font-semibold text-muted">Next lives</h2>
            {if none_next { Empty("No live is planned. Create an event of type Live.".to_string()) } else { <span></span> }}
            {next.iter().map(|e| Row(e.clone())).collect::<Vec<_>>()}
        </section>
    </div>;
    return Screen("Live".to_string(), "What is streaming now, and what comes next.".to_string(), body);
}

fn Person(name: String, leads: usize, joins: usize) -> Element {
    let who = name.clone();
    let for_photo = name.clone();
    let counts = format!("leads {leads} · joins {joins}");
    return <div className="flex items-center gap-4 rounded-xl px-3 py-3 hover:bg-[#161616]">
        {Face(name.clone(), "h-10 w-10".to_string())}
        <div className="min-w-0 flex-1">
            <p className="truncate text-[14px] font-semibold">{name.clone()}</p>
            <p className="text-[12px] text-muted">{counts}</p>
        </div>
        <button className="rounded-lg bg-chip px-3 py-1.5 text-[12px] font-medium hover:bg-[#333]" onClick={move |_| {
            if let Some(path) = pick_picture("Choose a picture") {
                pictures = with_picture(&pictures, &path);
                let mut all: Vec<(String, String)> = photos.iter().filter(|(n, _)| *n != for_photo).cloned().collect();
                all.push((for_photo.clone(), path));
                if let Some(p) = save_photos(&all) {
                    toast = format!("Could not save: {p}");
                    toast_tick = 0;
                }
                photos = all;
            }
        }}>Picture</button>
        <button className="rounded-lg bg-chip px-3 py-1.5 text-[12px] font-medium hover:bg-[#333]" onClick={move |_| {
            query = who.clone();
            section = "home".to_string();
        }}>Events</button>
    </div>;
}

fn Community() -> Element {
    let all = people(&events);
    let body = if all.is_empty() {
        Empty("The people of your events appear here: hosts and guests.".to_string())
    } else {
        <div className="flex flex-col gap-1">{all.iter().map(|p| Person(p.0.clone(), p.1, p.2)).collect::<Vec<_>>()}</div>
    };
    return Screen("Community".to_string(), "Everyone your agenda names, the most present first.".to_string(), body);
}

fn Experts() -> Element {
    let q = people_query.trim().to_lowercase();
    let found: Vec<(String, usize, usize)> = people(&events).into_iter().filter(|p| p.1 > 0).filter(|p| {
        q.is_empty() || p.0.to_lowercase().contains(&q) || events.iter().any(|e| e.host == p.0 && e.tag.to_lowercase().contains(&q))
    }).collect();
    let empty = found.is_empty();
    let body = <div className="flex flex-col gap-3">
        <div className="flex h-10 items-center gap-2.5 rounded-full bg-[#181818] px-4">
            <IconSearch size={16} />
            <input className="min-w-0 flex-1 bg-transparent text-[13px]" placeholder="A name or a subject" value={people_query.clone()} onInput={move |event| people_query = event.value} />
        </div>
        {if empty { Empty("No host matches. Hosts are the people who lead your events.".to_string()) } else { <span></span> }}
        {found.iter().map(|p| Person(p.0.clone(), p.1, p.2)).collect::<Vec<_>>()}
    </div>;
    return Screen("Find Experts".to_string(), "The people who lead your events, by name or by subject.".to_string(), body);
}

fn Subject(name: String, count: usize, kind: String) -> Element {
    let pick = if name == "General" { String::new() } else { name.clone() };
    let next = upcoming(&events, now_day, 0, &kind, 999).into_iter().find(|e| e.tag == pick);
    let when = next.map(|e| format!("Next: {} · {}", short_date(e.day), time_label(e.start, settings.h24))).unwrap_or_else(|| "Nothing coming".to_string());
    let search = name.clone();
    let counted = format!("{count} event{}", if count == 1 { "" } else { "s" });
    return <button className="flex flex-col items-start rounded-xl bg-[#161616] p-4 text-left hover:bg-[#1c1c1c]" onClick={move |_| {
        query = search.clone();
        section = "home".to_string();
    }}>
        <span className="rounded-full bg-chip px-2.5 py-0.5 text-[11px] font-medium">{counted}</span>
        <span className="mt-3 text-[16px] font-bold">{name.clone()}</span>
        <span className="mt-1 text-[12px] text-muted">{when}</span>
    </button>;
}

fn Subjects(title: String, lead: String, kind: String) -> Element {
    let all = tags(&events, &kind);
    let hint = if kind.is_empty() { "Subjects come from your events: give an event a subject and it appears here.".to_string() } else { format!("Create an event of type {kind} with a subject and it appears here.") };
    let body = if all.is_empty() {
        Empty(hint)
    } else {
        <div className="grid grid-cols-3 gap-3">{all.iter().map(|t| Subject(t.0.clone(), t.1, kind.clone())).collect::<Vec<_>>()}</div>
    };
    return Screen(title, lead, body);
}

fn Perk(text: String) -> Element {
    return <li className="flex items-center gap-2 text-[13px]"><IconCheck size={15} strokeWidth={2.5} />{text.clone()}</li>;
}

fn ProAccess() -> Element {
    let pro = settings.pro;
    let state = if pro { "Active" } else { "Not active" };
    let action = if pro { "Turn off" } else { "Turn on" };
    let body = <div className="flex flex-col items-start gap-5">
        <div className="w-full rounded-2xl bg-[#161616] p-6">
            <p className="text-[12px] font-semibold uppercase tracking-wider text-violet">{state}</p>
            <p className="mt-2 text-[22px] font-bold">Eyeball Pro</p>
            <ul className="mt-4 flex flex-col gap-2 text-muted">
                {Perk("Every view of the calendar, and the 24-hour clock".to_string())}
                {Perk("Pictures for every person and every event".to_string())}
                {Perk("Reminders for the next day under the bell".to_string())}
            </ul>
            <Button className="mt-6 h-10 rounded-full px-6 text-[13px] font-semibold" onClick={move |_| {
                let mut s = settings.clone();
                s.pro = !s.pro;
                settings = s;
                if let Some(p) = save_settings(&settings) {
                    toast = format!("Could not save: {p}");
                } else if settings.pro {
                    toast = "Pro Access is on.".to_string();
                } else {
                    toast = "Pro Access is off.".to_string();
                }
                toast_tick = 0;
            }}>{action}</Button>
        </div>
        <p className="text-[12px] text-muted">Everything runs on this computer; Pro is a preference stored with your agenda.</p>
    </div>;
    return Screen("Pro Access".to_string(), "What the Pro plan adds.".to_string(), body);
}

fn Key(keys: String, what: String) -> Element {
    return <div className="flex items-center justify-between border-b border-line py-2.5 text-[13px]">
        <span className="text-muted">{what.clone()}</span>
        <kbd className="rounded-md bg-chip px-2 py-0.5 text-[12px] font-semibold">{keys.clone()}</kbd>
    </div>;
}

fn Help() -> Element {
    let body = <div className="flex max-w-xl flex-col gap-6 text-[13px] leading-relaxed">
        <section>
            <h2 className="mb-2 text-[15px] font-bold">Getting started</h2>
            <p className="text-muted">Press Create, or double-click a day, to add an event. Click an event to open it; from there you can edit, duplicate or delete it, and a delete can be undone for six seconds.</p>
        </section>
        <section>
            <h2 className="mb-1 text-[15px] font-bold">Keyboard</h2>
            {Key("Ctrl N".to_string(), "New event".to_string())}
            {Key("Ctrl T".to_string(), "Today".to_string())}
            {Key("Ctrl 1 · 2 · 3".to_string(), "Month, week, day".to_string())}
            {Key("Page Up · Page Down".to_string(), "Previous, next period".to_string())}
            {Key("Esc".to_string(), "Close a dialog".to_string())}
        </section>
    </div>;
    return Screen("Help".to_string(), "How the agenda works.".to_string(), body);
}

fn Privacy() -> Element {
    let body = <div className="max-w-xl text-[13px] leading-relaxed text-muted">
        <p>Your agenda, your settings and the paths of the pictures you choose are written in this application's data folder on this computer. Nothing is sent anywhere: the agenda has no account and no server.</p>
        <p className="mt-3">To remove everything, delete the application's data folder.</p>
    </div>;
    return Screen("Privacy & Policy".to_string(), "Where your data lives.".to_string(), body);
}

fn Terms() -> Element {
    let body = <div className="max-w-xl text-[13px] leading-relaxed text-muted">
        <p>The agenda is provided as it is. You are responsible for the events and pictures you put in it, and for keeping a copy of its data folder.</p>
    </div>;
    return Screen("Terms & Conditions".to_string(), "The terms of use.".to_string(), body);
}
