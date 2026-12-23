// The agenda: the left bar, the calendar in the middle, the small
// calendar and the coming days on the right. Every screen of the left
// bar is here, as `section`.
//
// Keys, wherever the focus is: Escape closes what is open; Ctrl+N
// makes an event; PageUp and PageDown move the calendar by its period;
// Ctrl+T comes back to today; Ctrl+1, 2, 3 pick month, week or day.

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
let mut bell_seen: bool = false;
let mut profile_open: bool = false;
let mut settings: Settings = Settings { me: String::new(), pro: false, h24: false };
let mut now_day: i64 = 0;
let mut now_min: u32 = 0;
let mut toast: String = String::new();
let mut toast_tick: u32 = 0;
let mut deleted: Vec<Event> = Vec::new();
let mut expert_query: String = String::new();

fn Page() -> Element {
    effect((), || {
        if !loaded {
            events = load();
            settings = load_settings();
            let (day, minute) = now();
            now_day = day;
            now_min = minute;
            anchor = day;
            picked = day;
            mini = month_start(day);
            loaded = true;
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
        "watch" => Listing("Watch".to_string(), "Upcoming lives, the next one first.".to_string(), "Live".to_string()),
        "academy" => Courses("Academy".to_string(), "Classes by subject. Open one to see who leads it.".to_string()),
        "live" => LiveNow(),
        "community" => Community(),
        "pro" => ProAccess(),
        "experts" => Experts(),
        "courses" => Courses("Explore Courses".to_string(), "Every subject on the agenda, the busiest first.".to_string()),
        "help" => Help(),
        "privacy" => Privacy(),
        _ => Terms(),
    };

    return <div className="shell" tabindex="-1" autofocus="" onKeyDown={move |event| {
        let key = event.key.to_lowercase();
        if key == "escape" {
            if form_open {
                form_open = false;
            } else if opened != 0 {
                opened = 0;
            } else {
                bell_open = false;
                profile_open = false;
                side_query = String::new();
            }
        } else if event.control && key == "n" {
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
        <div className="main">
            {middle}
        </div>
        {Right()}
        {Detail()}
        {Form()}
        {Bell()}
        {Profile()}
        {Toast()}
    </div>;
}

// ---- small pieces -------------------------------------------------------

fn Icon(path: String, size: u32) -> Element {
    return <svg width={size.to_string()} height={size.to_string()} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
        <path d={path} />
    </svg>;
}

fn Avatar(name: String, size: u32) -> Element {
    let look = format!("width:{size}px;height:{size}px;font-size:{}px;background:{}", size * 2 / 5, avatar_color(&name));
    return <div className="avatar" style={look}>{initials(&name)}</div>;
}

const ICON_BELL: &str = "M18 8a6 6 0 0 0-12 0c0 7-3 9-3 9h18s-3-2-3-9 M13.7 21a2 2 0 0 1-3.4 0";
const ICON_SEARCH: &str = "M11 4a7 7 0 1 0 0 14a7 7 0 1 0 0-14 M21 21l-4.3-4.3";
const ICON_HOME: &str = "M3 10l9-7 9 7v10a2 2 0 0 1-2 2h-4v-7h-6v7H5a2 2 0 0 1-2-2z";
const ICON_PLAY: &str = "M4 5h16v14H4z M10 9l5 3-5 3z";
const ICON_USERS: &str = "M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2 M9 3a4 4 0 1 0 0 8a4 4 0 1 0 0-8 M23 21v-2a4 4 0 0 0-3-3.9 M16 3.1a4 4 0 0 1 0 7.8";
const ICON_CAP: &str = "M22 10L12 5 2 10l10 5 10-5z M6 12v5c3 3 9 3 12 0v-5";
const ICON_LIVE: &str = "M12 10a2 2 0 1 0 0 4a2 2 0 1 0 0-4 M16.2 7.8a6 6 0 0 1 0 8.4 M7.8 16.2a6 6 0 0 1 0-8.4 M19 5a10 10 0 0 1 0 14 M5 19a10 10 0 0 1 0-14";
const ICON_STAR: &str = "M12 2l3.1 6.3 6.9 1-5 4.9 1.2 6.8-6.2-3.2-6.2 3.2 1.2-6.8-5-4.9 6.9-1z";
const ICON_COMPASS: &str = "M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20 M16.2 7.8l-2.1 6.3-6.3 2.1 2.1-6.3z";
const ICON_BOOK: &str = "M4 19.5A2.5 2.5 0 0 1 6.5 17H20 M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z";
const ICON_PLUS: &str = "M12 5v14 M5 12h14";
const ICON_LEFT: &str = "M15 18l-6-6 6-6";
const ICON_RIGHT: &str = "M9 18l6-6-6-6";
const ICON_X: &str = "M18 6L6 18 M6 6l12 12";
const ICON_CLOCK: &str = "M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20 M12 6v6l4 2";
const ICON_CAL: &str = "M3 4h18v18H3z M16 2v4 M8 2v4 M3 10h18";

fn Toast() -> Element {
    if toast.is_empty() {
        return <span></span>;
    }
    let undo = !deleted.is_empty() && toast.starts_with("Deleted");
    return <div className="toast" style="display:flex;align-items:center;gap:12px">
        <span>{toast.clone()}</span>
        {if undo {
            <button className="btn" style="height:26px" onClick={move |_| {
                let mut all = events.clone();
                all.extend(deleted.clone());
                events = all;
                deleted = Vec::new();
                save(&events);
                toast = "Restored.".to_string();
                toast_tick = 0;
            }}>Undo</button>
        } else {
            <span></span>
        }}
    </div>;
}

// ---- the left bar ---------------------------------------------------------

fn Nav(id: String, label: String, icon: String, extra: Element) -> Element {
    let classes = if section == id { "nav on" } else { "nav" };
    let target = id.clone();
    return <button key={id.clone()} className={classes} onClick={move |_| {
        section = target.clone();
        side_query = String::new();
    }}>
        {Icon(icon, 18)}
        <span className="nav-label">{label}</span>
        {extra}
    </button>;
}

fn FootLink(id: String, label: String) -> Element {
    let classes = if section == id { "foot-link on" } else { "foot-link" };
    let target = id.clone();
    return <button key={id.clone()} className={classes} onClick={move |_| section = target.clone()}>{label}</button>;
}

fn Side() -> Element {
    let lives = upcoming(&events, now_day, now_min, "Live", 99).iter().filter(|e| e.day < now_day + 7).count();
    let watch_badge = if lives > 0 { <span className="badge">{lives.to_string()}</span> } else { <span></span> };
    let faces: Vec<Element> = people(&events).iter().take(3).map(|p| Avatar(p.0.clone(), 20)).collect();
    let community_stack = <span className="stack">{faces}</span>;
    let soon = upcoming(&events, now_day, now_min, "", 99).iter().filter(|e| e.day == now_day || (e.day == now_day + 1 && e.start < now_min)).count();
    let ring = if soon > 0 && !bell_seen { <span className="dot"></span> } else { <span></span> };

    let mut found: Vec<Event> = events.iter().filter(|e| !side_query.trim().is_empty() && e.matches(&side_query)).cloned().collect();
    found.sort_by_key(|e| (e.day, e.start));
    found.truncate(6);
    let results: Vec<Element> = found.iter().map(|e| SearchResult(e.clone())).collect();
    let nothing = !side_query.trim().is_empty() && found.is_empty();

    return <aside className="side">
        <div className="brand">
            <div className="logo"><div className="logo-eye"></div></div>
            <span className="brand-name">eyeball</span>
            <button className="icon-btn" aria-label="Notifications" onClick={move |_| {
                bell_open = !bell_open;
                bell_seen = true;
                profile_open = false;
            }}>
                {Icon(ICON_BELL.to_string(), 18)}
                {ring}
            </button>
            <button aria-label="Profile" onClick={move |_| {
                profile_open = !profile_open;
                bell_open = false;
            }}>{Avatar(settings.me.clone(), 28)}</button>
        </div>
        <label className="search">
            {Icon(ICON_SEARCH.to_string(), 16)}
            <input placeholder="Search on Eyeball" value={side_query.clone()} onInput={move |event| side_query = event.value} />
        </label>
        {if results.is_empty() && !nothing {
            <span></span>
        } else if nothing {
            <div className="results"><div className="result"><span className="result-sub">Nothing matches.</span></div></div>
        } else {
            <div className="results">{results}</div>
        }}

        <div className="group-label">MAIN</div>
        {Nav("home".to_string(), "Home".to_string(), ICON_HOME.to_string(), <span></span>)}
        {Nav("watch".to_string(), "Watch".to_string(), ICON_PLAY.to_string(), watch_badge)}
        {Nav("community".to_string(), "Community".to_string(), ICON_USERS.to_string(), community_stack)}
        {Nav("academy".to_string(), "Academy".to_string(), ICON_CAP.to_string(), <span></span>)}

        <button className="create" onClick={move |_| {
            draft = Draft::on(picked, 9 * 60, &settings.me);
            form_error = String::new();
            form_open = true;
        }}>
            {Icon(ICON_PLUS.to_string(), 16)}
            Create
        </button>

        <div className="group-label">MORE</div>
        {Nav("live".to_string(), "Live".to_string(), ICON_LIVE.to_string(), <span></span>)}
        {Nav("pro".to_string(), "Pro Access".to_string(), ICON_STAR.to_string(), <span></span>)}
        {Nav("experts".to_string(), "Find Experts".to_string(), ICON_COMPASS.to_string(), <span></span>)}
        {Nav("courses".to_string(), "Explore Courses".to_string(), ICON_BOOK.to_string(), <span></span>)}

        <div className="side-foot">
            {FootLink("help".to_string(), "Help".to_string())}
            {FootLink("privacy".to_string(), "Privacy & Policy".to_string())}
            {FootLink("terms".to_string(), "Terms & Conditions".to_string())}
        </div>
    </aside>;
}

fn SearchResult(e: Event) -> Element {
    let (id, day) = (e.id, e.day);
    let sub = format!("{} · {} · {}", short_date(e.day), time_label(e.start, settings.h24), e.host);
    return <button key={e.id.to_string()} className="result" onClick={move |_| {
        anchor = day;
        picked = day;
        mini = month_start(day);
        section = "home".to_string();
        opened = id;
        side_query = String::new();
    }}>
        <span>{e.title.clone()}</span>
        <span className="result-sub">{sub}</span>
    </button>;
}

// ---- the calendar ---------------------------------------------------------

fn Calendar() -> Element {
    let body = if mode == "month" {
        Month()
    } else if mode == "week" {
        Timeline((0..7).map(|i| week_start(anchor) + i).collect())
    } else {
        Timeline(vec![anchor])
    };
    return <div style="display:flex;flex-direction:column;flex:1;min-height:0">
        {Top()}
        {body}
    </div>;
}

fn ModeButton(id: String, label: String) -> Element {
    let classes = if mode == id { "on" } else { "" };
    let target = id.clone();
    return <button key={id.clone()} className={classes} onClick={move |_| mode = target.clone()}>{label}</button>;
}

fn Top() -> Element {
    let title = period_title(anchor, &mode);
    let clear = if query.is_empty() {
        <span></span>
    } else {
        <button className="clear" aria-label="Clear the search" onClick={move |_| query = String::new()}>{Icon(ICON_X.to_string(), 12)}</button>
    };
    return <div className="top">
        <div className="period">
            <button className="arrow" aria-label="Before" onClick={move |_| {
                anchor = step(anchor, &mode, -1);
                mini = month_start(anchor);
            }}>{Icon(ICON_LEFT.to_string(), 18)}</button>
            <span className="period-title">{title}</span>
            <button className="arrow" aria-label="After" onClick={move |_| {
                anchor = step(anchor, &mode, 1);
                mini = month_start(anchor);
            }}>{Icon(ICON_RIGHT.to_string(), 18)}</button>
        </div>
        <button className="today" onClick={move |_| {
            anchor = now_day;
            picked = now_day;
            mini = month_start(now_day);
        }}>Today</button>
        <div className="toggle">
            {ModeButton("day".to_string(), "Day".to_string())}
            {ModeButton("week".to_string(), "Week".to_string())}
            {ModeButton("month".to_string(), "Month".to_string())}
        </div>
        <label className="search top-search">
            {Icon(ICON_SEARCH.to_string(), 16)}
            <input placeholder="Search" value={query.clone()} onInput={move |event| query = event.value} />
            {clear}
        </label>
    </div>;
}

fn Month() -> Element {
    let heads: Vec<Element> = SHORT_DAYS.iter().map(|d| <div key={d.to_string()} className="head">{d.to_string()}</div>).collect();
    let cells: Vec<Element> = month_grid(anchor).into_iter().map(Cell).collect();
    return <div className="grid">
        {heads}
        {cells}
    </div>;
}

fn Cell(day: i64) -> Element {
    let list = of_day(&events, day, &query);
    let (_, month, _) = date_of(anchor);
    let (_, m, d) = date_of(day);
    let mut classes = "cell".to_string();
    if m != month {
        classes.push_str(" other");
    }
    if day == picked {
        classes.push_str(" picked");
    }
    let num = if day == now_day { "num now" } else { "num" };
    let chips: Vec<Element> = list.iter().take(2).map(|e| Chip(e.clone())).collect();
    let more = list.len().saturating_sub(2);
    return <div key={day.to_string()} className={classes} onClick={move |_| picked = day} onDoubleClick={move |_| {
        if opened == 0 {
            draft = Draft::on(day, 9 * 60, &settings.me);
            form_error = String::new();
            form_open = true;
        }
    }}>
        <div className={num}>{d.to_string()}</div>
        {chips}
        {if more > 0 {
            <button className="more" onClick={move |_| {
                anchor = day;
                mode = "day".to_string();
            }}>{format!("+{more} more")}</button>
        } else {
            <span></span>
        }}
    </div>;
}

fn Chip(e: Event) -> Element {
    let id = e.id;
    let look = format!("border-left-color:{}", accent(&e.color));
    return <button key={e.id.to_string()} className="chip" style={look} onClick={move |_| opened = id}>
        {Avatar(e.host.clone(), 18)}
        <span className="chip-text">
            <span className="chip-title">{e.title.clone()}</span>
            <span className="chip-name">{format!("{} · {}", time_label(e.start, settings.h24), e.host)}</span>
        </span>
    </button>;
}

/// The hours a timeline shows: 6:00 to midnight.
const FIRST_HOUR: u32 = 6;
const HOUR_PX: u32 = 56;

fn Timeline(days: Vec<i64>) -> Element {
    let heads: Vec<Element> = days.iter().map(|&day| DayHead(day)).collect();
    let labels: Vec<Element> = (FIRST_HOUR..24).map(|h| <div key={h.to_string()} className="hour-label">{time_label(h * 60, settings.h24)}</div>).collect();
    let columns: Vec<Element> = days.iter().map(|&day| Column(day)).collect();
    return <div className="timeline">
        <div className="days-head">
            <div className="gutter"></div>
            {heads}
        </div>
        <div className="hours">
            <div className="hours-inner">
                <div className="hour-labels">{labels}</div>
                {columns}
            </div>
        </div>
    </div>;
}

fn DayHead(day: i64) -> Element {
    let (_, _, d) = date_of(day);
    let num = if day == now_day { "num now" } else { "num" };
    return <button key={day.to_string()} className="day-head" onClick={move |_| {
        anchor = day;
        picked = day;
        mode = "day".to_string();
    }}>
        <span>{SHORT_DAYS[weekday(day) as usize].to_string()}</span>
        <span className={num}>{d.to_string()}</span>
    </button>;
}

fn Column(day: i64) -> Element {
    let list = of_day(&events, day, &query);
    let places = columns(&list);
    let slots: Vec<Element> = (FIRST_HOUR..24).map(|h| Slot(day, h)).collect();
    let blocks: Vec<Element> = list.iter().zip(places.iter()).map(|(e, place)| Block(e.clone(), place.0, place.1)).collect();
    let top = now_min.saturating_sub(FIRST_HOUR * 60) * HOUR_PX / 60;
    let line = if day == now_day && now_min >= FIRST_HOUR * 60 {
        <div className="now-line" style={format!("top:{top}px")}></div>
    } else {
        <span></span>
    };
    return <div key={day.to_string()} className="col">
        {slots}
        {blocks}
        {line}
    </div>;
}

fn Slot(day: i64, hour: u32) -> Element {
    let start = hour * 60;
    return <div key={hour.to_string()} className="slot" onClick={move |_| picked = day} onDoubleClick={move |_| {
        if opened == 0 {
            draft = Draft::on(day, start, &settings.me);
            form_error = String::new();
            form_open = true;
        }
    }}></div>;
}

fn Block(e: Event, column: usize, of: usize) -> Element {
    let id = e.id;
    let first = FIRST_HOUR * 60;
    let top = e.start.saturating_sub(first) * HOUR_PX / 60;
    let height = (e.end().saturating_sub(first.max(e.start)) * HOUR_PX / 60).max(24);
    let width = 100.0 / of as f64;
    let look = format!(
        "top:{top}px;height:{height}px;left:{:.2}%;width:{:.2}%;border-left-color:{}",
        width * column as f64,
        width - 0.8,
        accent(&e.color)
    );
    let when = format!("{} – {}", time_label(e.start, settings.h24), time_label(e.end(), settings.h24));
    return <button key={e.id.to_string()} className="block" style={look} onClick={move |_| opened = id}>
        <span className="chip-title">{e.title.clone()}</span>
        <span className="chip-name">{when}</span>
        <span className="chip-name">{e.host.clone()}</span>
    </button>;
}

// ---- the right panel -------------------------------------------------------

fn Right() -> Element {
    let names: Vec<Element> = SHORT_DAYS.iter().map(|d| <div key={d.to_string()} className="mini-day-name">{d[..1].to_string()}</div>).collect();
    let days: Vec<Element> = month_grid(mini).into_iter().map(MiniDay).collect();
    let mut groups: Vec<Element> = Vec::new();
    let mut shown = 0;
    for day in picked..picked + 14 {
        let list = of_day(&events, day, &query);
        if list.is_empty() {
            continue;
        }
        let cards: Vec<Element> = list.iter().map(|e| Card(e.clone())).collect();
        groups.push(<div key={day.to_string()} className="agenda">
            <div className="agenda-day">{long_day(day)}</div>
            {cards}
        </div>);
        shown += 1;
        if shown == 4 {
            break;
        }
    }
    let empty = groups.is_empty();
    return <aside className="right">
        <div className="mini-head">
            <span className="mini-title">{format!("{} {}", MONTHS[date_of(mini).1 as usize - 1], date_of(mini).0)}</span>
            <div style="display:flex;gap:8px">
                <button className="round" aria-label="Previous month" onClick={move |_| mini = add_months(mini, -1)}>{Icon(ICON_LEFT.to_string(), 14)}</button>
                <button className="round" aria-label="Next month" onClick={move |_| mini = add_months(mini, 1)}>{Icon(ICON_RIGHT.to_string(), 14)}</button>
            </div>
        </div>
        <div className="mini">
            {names}
            {days}
        </div>
        {if empty {
            <div className="empty">Nothing in the next two weeks. Double-click a day to plan something.</div>
        } else {
            <div className="agenda">{groups}</div>
        }}
    </aside>;
}

fn MiniDay(day: i64) -> Element {
    let (_, m, d) = date_of(day);
    let mut classes = "mini-day".to_string();
    if m != date_of(mini).1 {
        classes.push_str(" other");
    }
    if day == now_day {
        classes.push_str(" now");
    }
    if day == picked {
        classes.push_str(" on");
    }
    let dot = if events.iter().any(|e| e.day == day) { "mini-dot" } else { "mini-dot none" };
    return <button key={day.to_string()} className={classes} onClick={move |_| {
        picked = day;
        anchor = day;
        mini = month_start(day);
    }}>
        <span>{d.to_string()}</span>
        <span className={dot}></span>
    </button>;
}

fn Card(e: Event) -> Element {
    let id = e.id;
    let look = format!("border-left-color:{}", accent(&e.color));
    let pill = format!("color:{}", accent(&e.color));
    return <button key={e.id.to_string()} className="card" style={look} onClick={move |_| opened = id}>
        <div className="card-row">
            {Avatar(e.host.clone(), 24)}
            <span className="card-host">{e.host.clone()}</span>
            <span className="pill" style={pill}>{e.kind.clone()}</span>
        </div>
        <div className="card-title">{e.title.clone()}</div>
        <div className="card-meta">
            {Icon(ICON_CLOCK.to_string(), 14)}
            <span>{time_label(e.start, settings.h24)}</span>
            <span>{duration(e.minutes)}</span>
        </div>
    </button>;
}

// ---- the event, opened -------------------------------------------------------

fn Detail() -> Element {
    let Some(e) = events.iter().find(|e| e.id == opened).cloned() else {
        return <span></span>;
    };
    let id = e.id;
    let art = format!("background:linear-gradient(135deg, {} 0%, #1b1035 100%)", accent(&e.color));
    let faces: Vec<Element> = std::iter::once(e.host.clone()).chain(e.guests.iter().cloned()).take(3).map(|n| Avatar(n, 30)).collect();
    let extra = (e.guests.len() + 1).saturating_sub(3);
    let tag = if e.tag.is_empty() { "General".to_string() } else { e.tag.clone() };
    let copy = e.clone();
    let editing = e.clone();
    let guests = if e.guests.is_empty() { "Nobody else yet.".to_string() } else { format!("With {}.", e.guests.join(", ")) };
    return <div className="veil" style="background:transparent">
        <div style="position:absolute;left:0;top:0;right:0;bottom:0;background:rgba(5,5,8,0.6)" onClick={move |_| opened = 0}></div>
        <div className="modal" style="position:relative" role="dialog">
            <div className="modal-head">
                <span className="modal-kind">{e.kind.clone()}</span>
                <button className="round" aria-label="Close" onClick={move |_| opened = 0}>{Icon(ICON_X.to_string(), 14)}</button>
            </div>
            <div className="modal-art" style={art}>
                <div className="art-ring" style="left:-30px;top:40px;width:140px;height:140px"></div>
                <div className="art-ring" style="right:-20px;top:-40px;width:160px;height:160px"></div>
                <div className="art-ring" style="right:60px;bottom:-50px;width:90px;height:90px"></div>
                <div style="position:absolute;left:18px;bottom:16px;display:flex;align-items:center;gap:8px;color:#ffffff">
                    {Icon(ICON_LIVE.to_string(), 22)}
                    <span style="font-weight:700;font-size:15px">{e.host.clone()}</span>
                </div>
            </div>
            <div className="modal-body">
                <div style="display:flex;align-items:center;justify-content:space-between">
                    <div className="stack" style="padding-left:6px">
                        {faces}
                        {if extra > 0 {
                            <div className="avatar" style="width:30px;height:30px;font-size:11px;background:#2a2a33;margin-left:-6px;border:2px solid var(--panel)">{format!("+{extra}")}</div>
                        } else {
                            <span></span>
                        }}
                    </div>
                    <span className="pill" style="background:rgba(255,138,61,0.16);color:#ff8a3d">{tag}</span>
                </div>
                <div className="modal-title">{e.title.clone()}</div>
                <div className="chips">
                    <span className="meta-chip">{Icon(ICON_CAL.to_string(), 14)}{short_date(e.day)}</span>
                    <span className="meta-chip purple">{Icon(ICON_CLOCK.to_string(), 14)}{time_label(e.start, settings.h24)}</span>
                    <span className="meta-chip">{duration(e.minutes)}</span>
                </div>
                <div className="notes">{guests}</div>
                {if e.notes.is_empty() { <span></span> } else { <div className="notes">{e.notes.clone()}</div> }}
                <div className="actions">
                    <button className="btn danger" onClick={move |_| {
                        let gone: Vec<Event> = events.iter().filter(|x| x.id == id).cloned().collect();
                        events = events.iter().filter(|x| x.id != id).cloned().collect();
                        deleted = gone;
                        opened = 0;
                        toast = match save(&events) { None => "Deleted.".to_string(), Some(err) => format!("Deleted, but not saved: {err}") };
                        toast_tick = 0;
                    }}>Delete</button>
                    <button className="btn" onClick={move |_| {
                        let mut twin = Draft::of(&copy);
                        twin.id = 0;
                        twin.title = format!("{} (copy)", copy.title);
                        draft = twin;
                        form_error = String::new();
                        opened = 0;
                        form_open = true;
                    }}>Duplicate</button>
                    <button className="btn primary" onClick={move |_| {
                        draft = Draft::of(&editing);
                        form_error = String::new();
                        opened = 0;
                        form_open = true;
                    }}>Edit</button>
                </div>
            </div>
        </div>
    </div>;
}

// ---- the form ------------------------------------------------------------------

fn Swatch(color: String) -> Element {
    let classes = if draft.color == color { "swatch on" } else { "swatch" };
    let look = format!("background:{}", accent(&color));
    let picked_color = color.clone();
    return <button key={color.clone()} className={classes} style={look} aria-label={color.clone()} onClick={move |_| {
        let mut d = draft.clone();
        d.color = picked_color.clone();
        draft = d;
    }}></button>;
}

fn Form() -> Element {
    if !form_open {
        return <span></span>;
    }
    let heading = if draft.id == 0 { "New event" } else { "Edit event" };
    let swatches: Vec<Element> = ["purple", "green", "red", "orange", "blue"].iter().map(|c| Swatch(c.to_string())).collect();
    let kinds: Vec<Element> = ["Call", "Class", "Live", "Meeting"].iter().map(|k| <option key={k.to_string()} value={k.to_string()}>{k.to_string()}</option>).collect();
    let lengths: Vec<Element> = ["15", "20", "30", "45", "60", "90", "120", "180"]
        .iter()
        .map(|m| <option key={m.to_string()} value={m.to_string()}>{duration(m.parse().unwrap_or(30))}</option>)
        .collect();
    return <div className="veil" style="background:transparent">
        <div style="position:absolute;left:0;top:0;right:0;bottom:0;background:rgba(5,5,8,0.6)" onClick={move |_| form_open = false}></div>
        <form className="modal form" style="position:relative" onSubmit={move |_| {
            match put(&events, &draft) {
                Ok((all, saved)) => {
                    events = all;
                    anchor = saved.day;
                    picked = saved.day;
                    mini = month_start(saved.day);
                    form_open = false;
                    toast = match save(&events) { None => "Saved.".to_string(), Some(err) => format!("Not saved to disk: {err}") };
                    toast_tick = 0;
                }
                Err(why) => form_error = why,
            }
        }}>
            <div className="modal-head">
                <span className="modal-kind">{heading}</span>
                <button type="button" className="round" aria-label="Close" onClick={move |_| form_open = false}>{Icon(ICON_X.to_string(), 14)}</button>
            </div>
            <div className="fields">
                <label className="field">
                    <span className="field-label">Title</span>
                    <input className="input" autofocus="" placeholder="What is the blockchain?" value={draft.title.clone()} onInput={move |event| {
                        let mut d = draft.clone();
                        d.title = event.value;
                        draft = d;
                    }} />
                </label>
                <div className="row">
                    <label className="field">
                        <span className="field-label">Host</span>
                        <input className="input" value={draft.host.clone()} onInput={move |event| {
                            let mut d = draft.clone();
                            d.host = event.value;
                            draft = d;
                        }} />
                    </label>
                    <label className="field">
                        <span className="field-label">Type</span>
                        <select className="input" value={draft.kind.clone()} onChange={move |event| {
                            let mut d = draft.clone();
                            d.kind = event.value;
                            draft = d;
                        }}>{kinds}</select>
                    </label>
                </div>
                <div className="row">
                    <label className="field">
                        <span className="field-label">Date</span>
                        <input className="input" placeholder="2023-04-07" value={draft.date.clone()} onInput={move |event| {
                            let mut d = draft.clone();
                            d.date = event.value;
                            draft = d;
                        }} />
                    </label>
                    <label className="field">
                        <span className="field-label">Time</span>
                        <input className="input" placeholder="8:30 am" value={draft.time.clone()} onInput={move |event| {
                            let mut d = draft.clone();
                            d.time = event.value;
                            draft = d;
                        }} />
                    </label>
                    <label className="field">
                        <span className="field-label">Duration</span>
                        <select className="input" value={draft.minutes.clone()} onChange={move |event| {
                            let mut d = draft.clone();
                            d.minutes = event.value;
                            draft = d;
                        }}>{lengths}</select>
                    </label>
                </div>
                <div className="row">
                    <label className="field">
                        <span className="field-label">Subject</span>
                        <input className="input" placeholder="Stocks" value={draft.tag.clone()} onInput={move |event| {
                            let mut d = draft.clone();
                            d.tag = event.value;
                            draft = d;
                        }} />
                    </label>
                    <div className="field">
                        <span className="field-label">Color</span>
                        <div className="swatches">{swatches}</div>
                    </div>
                </div>
                <label className="field">
                    <span className="field-label">Guests, separated by commas</span>
                    <input className="input" placeholder="Marc Bell, William Perry" value={draft.guests.clone()} onInput={move |event| {
                        let mut d = draft.clone();
                        d.guests = event.value;
                        draft = d;
                    }} />
                </label>
                <label className="field">
                    <span className="field-label">Notes</span>
                    <textarea className="input" value={draft.notes.clone()} onInput={move |event| {
                        let mut d = draft.clone();
                        d.notes = event.value;
                        draft = d;
                    }}></textarea>
                </label>
                {if form_error.is_empty() { <span></span> } else { <div className="error">{form_error.clone()}</div> }}
                <div className="actions">
                    <button type="button" className="btn" onClick={move |_| form_open = false}>Cancel</button>
                    <button type="submit" className="btn primary">Save</button>
                </div>
            </div>
        </form>
    </div>;
}

// ---- the bell and the profile ------------------------------------------------------

fn Bell() -> Element {
    if !bell_open {
        return <span></span>;
    }
    let soon: Vec<Event> = upcoming(&events, now_day, now_min, "", 8);
    let rows: Vec<Element> = soon.iter().map(|e| SearchResult(e.clone())).collect();
    return <div className="popover" style="left:120px;top:56px">
        <div className="pop-title">Coming up</div>
        {if rows.is_empty() { <div className="empty" style="padding:6px 8px">Nothing planned.</div> } else { <div>{rows}</div> }}
    </div>;
}

fn Profile() -> Element {
    if !profile_open {
        return <span></span>;
    }
    let plan = if settings.pro { "Pro plan" } else { "Free plan" };
    return <div className="popover" style="left:150px;top:56px;padding:12px;gap:10px">
        <div style="display:flex;align-items:center;gap:10px">
            {Avatar(settings.me.clone(), 36)}
            <div style="display:flex;flex-direction:column">
                <span style="font-weight:700">{settings.me.clone()}</span>
                <span className="result-sub">{plan}</span>
            </div>
        </div>
        <label className="field">
            <span className="field-label">Your name, as new events are hosted by</span>
            <input className="input" value={settings.me.clone()} onInput={move |event| {
                let mut s = settings.clone();
                s.me = event.value;
                settings = s;
                save_settings(&settings);
            }} />
        </label>
        <button className="btn" onClick={move |_| {
            section = "pro".to_string();
            profile_open = false;
        }}>Settings and plan</button>
    </div>;
}

// ---- the other screens ------------------------------------------------------------

fn Tile(e: Event) -> Element {
    let (id, day) = (e.id, e.day);
    let look = format!("border-left:3px solid {}", accent(&e.color));
    let when = format!("{} · {} · {}", long_day(e.day), time_label(e.start, settings.h24), duration(e.minutes));
    return <button key={e.id.to_string()} className="tile" style={look} onClick={move |_| {
        anchor = day;
        picked = day;
        mini = month_start(day);
        opened = id;
    }}>
        <div className="card-row">
            {Avatar(e.host.clone(), 24)}
            <span className="card-host">{e.host.clone()}</span>
            <span className="pill">{if e.tag.is_empty() { "General".to_string() } else { e.tag.clone() }}</span>
        </div>
        <div className="tile-title">{e.title.clone()}</div>
        <div className="result-sub">{when}</div>
    </button>;
}

fn Listing(title: String, sub: String, kind: String) -> Element {
    let list: Vec<Element> = upcoming(&events, now_day, now_min, &kind, 60).iter().map(|e| Tile(e.clone())).collect();
    let empty = list.is_empty();
    return <div className="page">
        <div className="page-title">{title}</div>
        <div className="page-sub">{sub}</div>
        {if empty { <div className="empty">Nothing planned. Create one from the left bar.</div> } else { <div className="tiles">{list}</div> }}
    </div>;
}

fn LiveNow() -> Element {
    let on_air: Vec<Element> = events
        .iter()
        .filter(|e| e.kind == "Live" && e.day == now_day && e.start <= now_min && now_min < e.end())
        .map(|e| Tile(e.clone()))
        .collect();
    let today: Vec<Element> = events
        .iter()
        .filter(|e| e.kind == "Live" && e.day == now_day && e.start > now_min)
        .map(|e| Tile(e.clone()))
        .collect();
    let (a, b) = (on_air.is_empty(), today.is_empty());
    return <div className="page">
        <div className="page-title">Live</div>
        <div className="page-sub">On air right now, then the rest of today.</div>
        {if a { <div className="empty">Nothing on air.</div> } else { <div className="tiles">{on_air}</div> }}
        <div className="agenda-day">Later today</div>
        {if b { <div className="empty">No more lives today.</div> } else { <div className="tiles">{today}</div> }}
    </div>;
}

fn Person(name: String, leads: usize, joins: usize) -> Element {
    let who = name.clone();
    let line = format!("Leads {leads} · joins {joins}");
    return <button key={name.clone()} className="tile" onClick={move |_| {
        query = who.clone();
        section = "home".to_string();
    }}>
        <div className="card-row">
            {Avatar(name.clone(), 36)}
            <div style="display:flex;flex-direction:column">
                <span className="tile-title">{name.clone()}</span>
                <span className="result-sub">{line}</span>
            </div>
        </div>
    </button>;
}

fn Community() -> Element {
    let all: Vec<Element> = people(&events).into_iter().map(|(n, l, j)| Person(n, l, j)).collect();
    return <div className="page">
        <div className="page-title">Community</div>
        <div className="page-sub">Everyone on the agenda. Open a person to see their events on the calendar.</div>
        <div className="tiles">{all}</div>
    </div>;
}

fn Experts() -> Element {
    let all: Vec<Element> = people(&events)
        .into_iter()
        .filter(|p| p.1 > 0 && (expert_query.trim().is_empty() || p.0.to_lowercase().contains(&expert_query.trim().to_lowercase())))
        .map(|(n, l, j)| Person(n, l, j))
        .collect();
    let empty = all.is_empty();
    return <div className="page">
        <div className="page-title">Find Experts</div>
        <div className="page-sub">The people who lead events.</div>
        <label className="search" style="max-width:360px">
            {Icon(ICON_SEARCH.to_string(), 16)}
            <input placeholder="A name" value={expert_query.clone()} onInput={move |event| expert_query = event.value} />
        </label>
        {if empty { <div className="empty">No expert by that name.</div> } else { <div className="tiles">{all}</div> }}
    </div>;
}

fn Subject(tag: String, count: usize) -> Element {
    let looking = tag.clone();
    return <button key={tag.clone()} className="tile" onClick={move |_| {
        query = looking.clone();
        section = "home".to_string();
    }}>
        <span className="tile-title">{tag.clone()}</span>
        <span className="result-sub">{format!("{count} event{}", if count == 1 { "" } else { "s" })}</span>
    </button>;
}

fn Courses(title: String, sub: String) -> Element {
    let kind = if title == "Academy" { "Class" } else { "" };
    let all: Vec<Element> = tags(&events, kind).into_iter().map(|(t, n)| Subject(t, n)).collect();
    let classes: Vec<Element> = upcoming(&events, now_day, now_min, "Class", 30).iter().map(|e| Tile(e.clone())).collect();
    return <div className="page">
        <div className="page-title">{title}</div>
        <div className="page-sub">{sub}</div>
        <div className="tiles">{all}</div>
        <div className="agenda-day">Next classes</div>
        <div className="tiles">{classes}</div>
    </div>;
}

fn ProAccess() -> Element {
    let pro_switch = if settings.pro { "switch on" } else { "switch" };
    let clock_switch = if settings.h24 { "switch on" } else { "switch" };
    return <div className="page">
        <div className="page-title">Pro Access</div>
        <div className="page-sub">Your plan and how the agenda shows time. Kept on this machine.</div>
        <div className="tile" style="max-width:520px">
            <div className="card-row">
                <span className="tile-title" style="flex:1">Pro plan</span>
                <button className={pro_switch} aria-label="Pro plan" onClick={move |_| {
                    let mut s = settings.clone();
                    s.pro = !s.pro;
                    settings = s;
                    save_settings(&settings);
                }}><span className="knob"></span></button>
            </div>
            <span className="result-sub">Unlimited events, every screen of the left bar, and the 24-hour clock.</span>
        </div>
        <div className="tile" style="max-width:520px">
            <div className="card-row">
                <span className="tile-title" style="flex:1">24-hour clock</span>
                <button className={clock_switch} aria-label="24-hour clock" onClick={move |_| {
                    let mut s = settings.clone();
                    s.h24 = !s.h24;
                    settings = s;
                    save_settings(&settings);
                }}><span className="knob"></span></button>
            </div>
            <span className="result-sub">{format!("Times read {} instead of {}.", if settings.h24 { clock(510) } else { hhmm(510) }, time_label(510, settings.h24))}</span>
        </div>
        <div className="tile" style="max-width:520px">
            <span className="tile-title">Your data</span>
            <span className="result-sub">{format!("{} events, saved in this application's folder.", events.len())}</span>
        </div>
    </div>;
}

fn Help() -> Element {
    return <div className="page">
        <div className="page-title">Help</div>
        <div className="prose">Click a day to see its events on the right; double-click it, or press Create, to plan one. Click an event to open it, then edit, duplicate or delete it. Deleting can be undone from the message at the bottom.</div>
        <div className="keys">
            <kbd>Ctrl+N</kbd><span>A new event on the selected day</span>
            <kbd>PageUp / PageDown</kbd><span>The month, week or day before or after</span>
            <kbd>Ctrl+T</kbd><span>Back to today</span>
            <kbd>Ctrl+1 / 2 / 3</kbd><span>Month, week, day</span>
            <kbd>Escape</kbd><span>Close what is open</span>
            <kbd>Tab</kbd><span>Move through the buttons and fields</span>
        </div>
    </div>;
}

fn Privacy() -> Element {
    return <div className="page">
        <div className="page-title">{"Privacy & Policy"}</div>
        <div className="prose">The agenda keeps everything on this machine: your events and your settings are two files in the application's data folder. Nothing is sent anywhere, there is no account and no tracking.</div>
    </div>;
}

fn Terms() -> Element {
    return <div className="page">
        <div className="page-title">{"Terms & Conditions"}</div>
        <div className="prose">This agenda is provided as it is, without warranty. You own what you write in it. Removing the application's data folder removes every event.</div>
    </div>;
}
