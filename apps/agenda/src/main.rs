//! Agenda: a professional calendar.
//!
//! The left bar navigates the application; the middle shows the month,
//! a week or a day; the right panel holds a small calendar and the
//! agenda of the coming days. Every event is a real record kept in this
//! application's data folder (`events.tsv`), created, edited, moved and
//! deleted from the window.
//!
//! The page is `app/page.rsx`. This file holds what the page computes
//! with: dates, events and their storage.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use rustx::{App, Config, ToValue};

/// One event of the agenda.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Event {
    pub id: u64,
    pub title: String,
    /// Who leads it: the name shown beside the avatar.
    pub host: String,
    /// `Call`, `Class`, `Live` or `Meeting`.
    pub kind: String,
    /// The subject, as the pill on its card says it: `Stocks`, `Crypto`.
    pub tag: String,
    /// Days since 1970-01-01.
    pub day: i64,
    /// Minutes after midnight.
    pub start: u32,
    pub minutes: u32,
    /// `green`, `red`, `orange`, `purple` or `blue`.
    pub color: String,
    pub guests: Vec<String>,
    pub notes: String,
    /// An image chosen on this machine for the event's card; empty for none.
    pub cover: String,
}

impl Event {
    /// Whether the event matches a search: title, host, tag, kind, guests.
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        q.is_empty()
            || [&self.title, &self.host, &self.tag, &self.kind, &self.notes]
                .iter()
                .any(|f| f.to_lowercase().contains(&q))
            || self.guests.iter().any(|g| g.to_lowercase().contains(&q))
    }

    pub fn end(&self) -> u32 {
        self.start + self.minutes
    }
}

// ---- dates ----------------------------------------------------------

/// Days since 1970-01-01 of a calendar date (proleptic Gregorian).
pub fn days_from(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = month as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The calendar date of a day number: (year, month 1-12, day 1-31).
pub fn date_of(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

/// 0 for Sunday … 6 for Saturday.
pub fn weekday(days: i64) -> u32 {
    (days + 4).rem_euclid(7) as u32
}

pub fn days_in_month(year: i64, month: u32) -> u32 {
    let next = if month == 12 {
        days_from(year + 1, 1, 1)
    } else {
        days_from(year, month + 1, 1)
    };
    (next - days_from(year, month, 1)) as u32
}

/// The first day of the month `day` is in.
pub fn month_start(day: i64) -> i64 {
    let (y, m, _) = date_of(day);
    days_from(y, m, 1)
}

/// The same day of the month `by` months away, kept inside the month.
pub fn add_months(day: i64, by: i32) -> i64 {
    let (y, m, d) = date_of(day);
    let total = y * 12 + (m as i64 - 1) + by as i64;
    let (ny, nm) = (total.div_euclid(12), (total.rem_euclid(12) + 1) as u32);
    days_from(ny, nm, d.min(days_in_month(ny, nm)))
}

/// The Sunday on or before `day`.
pub fn week_start(day: i64) -> i64 {
    day - weekday(day) as i64
}

/// The 42 days a month grid shows: six weeks from the Sunday on or
/// before the first.
pub fn month_grid(day: i64) -> Vec<i64> {
    let first = week_start(month_start(day));
    (0..42).map(|i| first + i).collect()
}

pub const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
pub const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
pub const SHORT_DAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

/// `April, 2023`.
pub fn month_title(day: i64) -> String {
    let (y, m, _) = date_of(day);
    format!("{}, {y}", MONTHS[m as usize - 1])
}

/// `Thursday, April 7`.
pub fn long_day(day: i64) -> String {
    let (_, m, d) = date_of(day);
    format!(
        "{}, {} {d}",
        WEEKDAYS[weekday(day) as usize],
        MONTHS[m as usize - 1]
    )
}

/// `Sep 12, 2023`.
pub fn short_date(day: i64) -> String {
    let (y, m, d) = date_of(day);
    format!("{} {d}, {y}", &MONTHS[m as usize - 1][..3])
}

/// `2023-04-07`, as the date field of the form reads and writes it.
pub fn iso(day: i64) -> String {
    let (y, m, d) = date_of(day);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn parse_iso(text: &str) -> Option<i64> {
    let mut parts = text.trim().split('-');
    let y = parts.next()?.parse::<i64>().ok()?;
    let m = parts.next()?.parse::<u32>().ok()?;
    let d = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&m) || d == 0 || d > days_in_month(y, m) {
        return None;
    }
    Some(days_from(y, m, d))
}

/// `8:30 am`.
pub fn clock(minutes: u32) -> String {
    let (h, m) = ((minutes / 60) % 24, minutes % 60);
    let (shown, half) = match h {
        0 => (12, "am"),
        1..=11 => (h, "am"),
        12 => (12, "pm"),
        _ => (h - 12, "pm"),
    };
    format!("{shown}:{m:02} {half}")
}

/// `08:30`, as the time field reads and writes it.
pub fn hhmm(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// `8:30`, `08:30`, `8:30 pm`, `20h30`.
pub fn parse_time(text: &str) -> Option<u32> {
    let t = text.trim().to_lowercase();
    let (t, pm, am) = match (t.strip_suffix("pm"), t.strip_suffix("am")) {
        (Some(rest), _) => (rest.trim().to_string(), true, false),
        (_, Some(rest)) => (rest.trim().to_string(), false, true),
        _ => (t, false, false),
    };
    let (h, m) = t.split_once([':', 'h']).unwrap_or((t.as_str(), "0"));
    let (mut h, m) = (
        h.trim().parse::<u32>().ok()?,
        if m.trim().is_empty() {
            0
        } else {
            m.trim().parse::<u32>().ok()?
        },
    );
    if m > 59 || h > 23 || ((pm || am) && (h == 0 || h > 12)) {
        return None;
    }
    if pm && h != 12 {
        h += 12;
    }
    if am && h == 12 {
        h = 0;
    }
    Some(h * 60 + m)
}

/// `20 min`, `1 h`, `1 h 30`.
pub fn duration(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m:02}"),
    }
}

/// Today and the minute of the day, on this machine's clock.
///
/// The local wall clock: the zone comes from the system.
pub fn now() -> (i64, u32) {
    let utc = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let secs = utc + rustx::system::utc_offset_at(utc);
    (
        secs.div_euclid(86_400),
        (secs.rem_euclid(86_400) / 60) as u32,
    )
}

// ---- people ---------------------------------------------------------

/// `MB` for Marc Bell.
pub fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

/// A color of its own for each name, the same every time.
pub fn avatar_color(name: &str) -> &'static str {
    const COLORS: [&str; 8] = [
        "#7c5cff", "#ff8a3d", "#22c55e", "#ef4444", "#0ea5e9", "#eab308", "#ec4899", "#14b8a6",
    ];
    let hash = name
        .bytes()
        .fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
    COLORS[hash as usize % COLORS.len()]
}

/// The accent of an event color, as CSS.
pub fn accent(color: &str) -> &'static str {
    match color {
        "green" => "#22c55e",
        "red" => "#ef4444",
        "orange" => "#ff8a3d",
        "blue" => "#0ea5e9",
        _ => "#7c5cff",
    }
}

// ---- storage ----------------------------------------------------------

fn escape(field: &str) -> String {
    field
        .replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
}

fn unescape(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Events as lines of tab-separated fields.
pub fn to_tsv(events: &[Event]) -> String {
    let mut out = String::from("# agenda v1\n");
    for e in events {
        let fields = [
            e.id.to_string(),
            escape(&e.title),
            escape(&e.host),
            escape(&e.kind),
            escape(&e.tag),
            iso(e.day),
            e.start.to_string(),
            e.minutes.to_string(),
            escape(&e.color),
            escape(&e.guests.join(",")),
            escape(&e.notes),
            escape(&e.cover),
        ];
        out.push_str(&fields.join("\t"));
        out.push('\n');
    }
    out
}

/// The events of a file; a line that cannot be read is skipped, not fatal.
pub fn from_tsv(text: &str) -> Vec<Event> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|line| {
            let f: Vec<String> = line.split('\t').map(unescape).collect();
            if f.len() < 11 {
                return None;
            }
            Some(Event {
                id: f[0].parse().ok()?,
                title: f[1].clone(),
                host: f[2].clone(),
                kind: f[3].clone(),
                tag: f[4].clone(),
                day: parse_iso(&f[5])?,
                start: f[6].parse().ok()?,
                minutes: f[7].parse().ok().filter(|m| *m > 0)?,
                color: f[8].clone(),
                guests: f[9]
                    .split(',')
                    .map(str::trim)
                    .filter(|g| !g.is_empty())
                    .map(str::to_string)
                    .collect(),
                notes: f[10].clone(),
                cover: f.get(11).cloned().unwrap_or_default(),
            })
        })
        .collect()
}

const FILE: &str = "events.tsv";

/// The agenda on disk; empty the first time, for the user to fill.
pub fn load() -> Vec<Event> {
    match rustx::data::read_text(FILE) {
        Ok(Some(text)) => from_tsv(&text),
        _ => Vec::new(),
    }
}

/// Write the agenda; returns what went wrong, for the page to show.
pub fn save(events: &[Event]) -> Option<String> {
    rustx::data::write_text(FILE, &to_tsv(events))
        .err()
        .map(|e| e.to_string())
}

pub fn next_id(events: &[Event]) -> u64 {
    events.iter().map(|e| e.id).max().unwrap_or(0) + 1
}

/// The events of one day, by start time.
pub fn of_day(events: &[Event], day: i64, query: &str) -> Vec<Event> {
    let mut out: Vec<Event> = events
        .iter()
        .filter(|e| e.day == day && e.matches(query))
        .cloned()
        .collect();
    out.sort_by_key(|e| (e.start, e.id));
    out
}

/// Side-by-side columns for events that overlap in a day: (column, of how many).
pub fn columns(day: &[Event]) -> Vec<(usize, usize)> {
    let mut out = vec![(0, 1); day.len()];
    let mut group: Vec<usize> = Vec::new();
    let mut group_end = 0;
    let mut ends: Vec<u32> = Vec::new();
    let flush = |group: &mut Vec<usize>, ends: &mut Vec<u32>, out: &mut Vec<(usize, usize)>| {
        let n = ends.len().max(1);
        for &i in group.iter() {
            out[i].1 = n;
        }
        group.clear();
        ends.clear();
    };
    for (i, e) in day.iter().enumerate() {
        if !group.is_empty() && e.start >= group_end {
            flush(&mut group, &mut ends, &mut out);
            group_end = 0;
        }
        let col = ends
            .iter()
            .position(|&end| end <= e.start)
            .unwrap_or(ends.len());
        if col == ends.len() {
            ends.push(e.end());
        } else {
            ends[col] = e.end();
        }
        out[i].0 = col;
        group.push(i);
        group_end = group_end.max(e.end());
    }
    flush(&mut group, &mut ends, &mut out);
    out
}

// ---- what the page computes ----------------------------------------------

/// The event form, as typed: text until it is saved.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Draft {
    /// 0 for a new event.
    pub id: u64,
    pub title: String,
    pub host: String,
    pub kind: String,
    pub tag: String,
    pub date: String,
    pub time: String,
    pub minutes: String,
    pub color: String,
    pub guests: String,
    pub notes: String,
    pub cover: String,
}

impl Draft {
    /// A new event on `day` at `start`, led by `host`.
    pub fn on(day: i64, start: u32, host: &str) -> Self {
        Draft {
            id: 0,
            title: String::new(),
            host: host.to_string(),
            kind: "Call".to_string(),
            tag: String::new(),
            date: iso(day),
            time: hhmm(start),
            minutes: "30".to_string(),
            color: "purple".to_string(),
            guests: String::new(),
            notes: String::new(),
            cover: String::new(),
        }
    }

    pub fn of(e: &Event) -> Self {
        Draft {
            id: e.id,
            title: e.title.clone(),
            host: e.host.clone(),
            kind: e.kind.clone(),
            tag: e.tag.clone(),
            date: iso(e.day),
            time: hhmm(e.start),
            minutes: e.minutes.to_string(),
            color: e.color.clone(),
            guests: e.guests.join(", "),
            notes: e.notes.clone(),
            cover: e.cover.clone(),
        }
    }

    /// The event the form describes, or what is wrong with it.
    pub fn to_event(&self, id: u64) -> Result<Event, String> {
        let title = self.title.trim();
        if title.is_empty() {
            return Err("Give the event a title.".into());
        }
        let day =
            parse_iso(&self.date).ok_or("The date reads as YYYY-MM-DD, for example 2023-04-07.")?;
        let start = parse_time(&self.time).ok_or("The time reads as 8:30, 08:30 or 8:30 pm.")?;
        let minutes = self
            .minutes
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|m| (5..=24 * 60).contains(m))
            .ok_or("The duration is between 5 minutes and 24 hours.")?;
        if start + minutes > 24 * 60 {
            return Err("The event must end before midnight.".into());
        }
        Ok(Event {
            id,
            title: title.to_string(),
            host: self.host.trim().to_string(),
            kind: self.kind.clone(),
            tag: self.tag.trim().to_string(),
            day,
            start,
            minutes,
            color: self.color.clone(),
            guests: self
                .guests
                .split(',')
                .map(str::trim)
                .filter(|g| !g.is_empty())
                .map(str::to_string)
                .collect(),
            notes: self.notes.trim().to_string(),
            cover: self.cover.clone(),
        })
    }
}

/// Save the draft into the agenda: a new event, or the one it edits.
pub fn put(events: &[Event], draft: &Draft) -> Result<(Vec<Event>, Event), String> {
    let id = if draft.id == 0 {
        next_id(events)
    } else {
        draft.id
    };
    let event = draft.to_event(id)?;
    let mut out: Vec<Event> = events.iter().filter(|e| e.id != id).cloned().collect();
    out.push(event.clone());
    Ok((out, event))
}

/// Save the draft and write the agenda: the new agenda and the saved
/// event, or what to tell the user.
pub fn commit(events: &[Event], draft: &Draft) -> Result<(Vec<Event>, Event), String> {
    let (all, saved) = put(events, draft)?;
    match save(&all) {
        Some(problem) => Err(format!("Could not save: {problem}")),
        None => Ok((all, saved)),
    }
}

/// The day the main view moves to: a month, a week or a day away.
pub fn step(anchor: i64, mode: &str, by: i32) -> i64 {
    match mode {
        "month" => add_months(anchor, by),
        "week" => anchor + 7 * by as i64,
        _ => anchor + by as i64,
    }
}

/// The title of the period on screen: `April, 2023`, `Apr 2 – 8, 2023`, `Friday, April 7`.
pub fn period_title(anchor: i64, mode: &str) -> String {
    match mode {
        "month" => month_title(anchor),
        "week" => {
            let (a, b) = (week_start(anchor), week_start(anchor) + 6);
            let ((ya, ma, da), (yb, mb, db)) = (date_of(a), date_of(b));
            let short = |m: u32| &MONTHS[m as usize - 1][..3];
            if ma == mb {
                format!("{} {da} – {db}, {ya}", short(ma))
            } else if ya == yb {
                format!("{} {da} – {} {db}, {ya}", short(ma), short(mb))
            } else {
                format!("{} {da}, {ya} – {} {db}, {yb}", short(ma), short(mb))
            }
        }
        _ => long_day(anchor),
    }
}

/// A time as the settings want it: `8:30 am` or `08:30`.
pub fn time_label(minutes: u32, h24: bool) -> String {
    if h24 { hhmm(minutes) } else { clock(minutes) }
}

/// Events from `day` on, by date then time, at most `limit`.
pub fn upcoming(
    events: &[Event],
    from_day: i64,
    from_minute: u32,
    kind: &str,
    limit: usize,
) -> Vec<Event> {
    let mut out: Vec<Event> = events
        .iter()
        .filter(|e| {
            (kind.is_empty() || e.kind == kind)
                && (e.day > from_day || (e.day == from_day && e.end() > from_minute))
        })
        .cloned()
        .collect();
    out.sort_by_key(|e| (e.day, e.start, e.id));
    out.truncate(limit);
    out
}

/// Everyone the agenda names, with how many events each leads or joins.
pub fn people(events: &[Event]) -> Vec<(String, usize, usize)> {
    let mut seen: Vec<(String, usize, usize)> = Vec::new();
    let mut count = |name: &str, leads: bool| {
        if name.trim().is_empty() {
            return;
        }
        match seen.iter_mut().find(|p| p.0 == name) {
            Some(p) if leads => p.1 += 1,
            Some(p) => p.2 += 1,
            None => seen.push((name.to_string(), leads as usize, (!leads) as usize)),
        }
    };
    for e in events {
        count(&e.host, true);
        for g in &e.guests {
            count(g, false);
        }
    }
    seen.sort_by(|a, b| (b.1 + b.2).cmp(&(a.1 + a.2)).then(a.0.cmp(&b.0)));
    seen
}

/// Subjects with how many events carry them.
pub fn tags(events: &[Event], kind: &str) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for e in events.iter().filter(|e| kind.is_empty() || e.kind == kind) {
        let tag = if e.tag.is_empty() {
            "General".to_string()
        } else {
            e.tag.clone()
        };
        match out.iter_mut().find(|t| t.0 == tag) {
            Some(t) => t.1 += 1,
            None => out.push((tag, 1)),
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    out
}

/// The person using the agenda, the plan and the clock format, kept
/// between runs. Empty until the user fills them in.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Settings {
    pub me: String,
    pub email: String,
    /// A picture on this machine, for the avatar.
    pub photo: String,
    pub pro: bool,
    pub h24: bool,
}

fn read_pairs(file: &str) -> Vec<(String, String)> {
    let text = rustx::data::read_text(file)
        .ok()
        .flatten()
        .unwrap_or_default();
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(k, v)| (unescape(k), unescape(v)))
        .collect()
}

fn write_pairs(file: &str, pairs: &[(String, String)]) -> Option<String> {
    let text: String = pairs
        .iter()
        .map(|(k, v)| format!("{}\t{}\n", escape(k), escape(v)))
        .collect();
    rustx::data::write_text(file, &text)
        .err()
        .map(|e| e.to_string())
}

pub fn load_settings() -> Settings {
    let pairs = read_pairs("settings.tsv");
    let get = |key: &str| {
        pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    Settings {
        me: get("me"),
        email: get("email"),
        photo: get("photo"),
        pro: get("pro") == "1",
        h24: get("h24") == "1",
    }
}

pub fn save_settings(s: &Settings) -> Option<String> {
    let pairs = [
        ("me", s.me.clone()),
        ("email", s.email.clone()),
        ("photo", s.photo.clone()),
        ("pro", (s.pro as u8).to_string()),
        ("h24", (s.h24 as u8).to_string()),
    ];
    write_pairs("settings.tsv", &pairs.map(|(k, v)| (k.to_string(), v)))
}

/// The pictures the user gave to the people of the agenda: name, path.
pub fn load_photos() -> Vec<(String, String)> {
    read_pairs("photos.tsv")
}

pub fn save_photos(photos: &[(String, String)]) -> Option<String> {
    write_pairs("photos.tsv", photos)
}

/// The picture of `name`: the user's own for themself, or one given to a person.
pub fn photo_of(name: &str, me: &Settings, photos: &[(String, String)]) -> String {
    if !name.is_empty() && name == me.me {
        return me.photo.clone();
    }
    photos
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, p)| p.clone())
        .unwrap_or_default()
}

/// A picture on disk as a `data:` URL the page can show; empty when it
/// cannot be read. Read once per picture: the page keeps the result.
pub fn data_url(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let Ok(bytes) = std::fs::read(path) else {
        return String::new();
    };
    let kind = match path
        .rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        _ => "image/jpeg",
    };
    format!("data:{kind};base64,{}", base64(&bytes))
}

pub fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16
            | (*chunk.get(1).unwrap_or(&0) as u32) << 8
            | *chunk.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Ask for a picture on this machine; its path, or nothing if the user cancels.
pub fn pick_picture(title: &str) -> Option<String> {
    let ask =
        rustx::dialog::Ask::new(title).filter("Pictures", ["png", "jpg", "jpeg", "webp", "gif"]);
    rustx::dialog::open(ask)
        .ok()?
        .into_iter()
        .next()
        .map(|p| p.to_string_lossy().to_string())
}

/// The height of an hour in the week and day views, in pixels.
pub const HOUR_PX: u32 = 56;

/// One circle of a Magic UI avatar stack; the names are what it reads.
#[derive(ToValue, Clone)]
#[allow(non_snake_case)]
pub struct Circle {
    pub imageUrl: String,
    pub initials: String,
    pub color: String,
    pub alt: String,
}

pub fn circle(name: &str, url: String) -> Circle {
    Circle {
        imageUrl: url,
        initials: initials(name),
        color: avatar_color(name).to_string(),
        alt: name.to_string(),
    }
}

/// The picture cache with `path` read into it, if it was not already.
pub fn with_picture(cache: &[(String, String)], path: &str) -> Vec<(String, String)> {
    let mut out = cache.to_vec();
    if !path.is_empty() && !out.iter().any(|(p, _)| p == path) {
        out.push((path.to_string(), data_url(path)));
    }
    out
}

/// The days of the month view: whole weeks, without a last one that is
/// all next month.
pub fn month_weeks(anchor: i64) -> Vec<i64> {
    let (_, month, _) = date_of(anchor);
    let mut days = month_grid(anchor);
    while days.len() > 28
        && days[days.len() - 7..]
            .iter()
            .all(|d| date_of(*d).1 != month)
    {
        days.truncate(days.len() - 7);
    }
    days
}

#[rustx::main]
fn main() -> Result<(), rustx::Error> {
    let app = App::new(Config::new("Agenda").size(1440, 900).zoom(0.8).frameless())?;
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The agenda the tests read.
    #[allow(clippy::type_complexity)]
    fn sample(today: i64) -> Vec<Event> {
        let week = week_start(today);
        let rows: [(i64, &str, &str, &str, &str, u32, u32, &str, &str); 18] = [
            (
                4,
                "Cryptos to watch",
                "Marc Bell",
                "Call",
                "Crypto",
                510,
                20,
                "green",
                "William Perry, Ana Ruiz",
            ),
            (
                4,
                "Weekly market review",
                "William Perry",
                "Class",
                "Stocks",
                600,
                60,
                "red",
                "Marc Bell",
            ),
            (
                5,
                "Cryptos to watch",
                "William Perry",
                "Live",
                "Crypto",
                510,
                20,
                "orange",
                "Lena Park, Tom Hale",
            ),
            (
                5,
                "What is the blockchain?",
                "Lena Park",
                "Live",
                "Stocks",
                840,
                20,
                "purple",
                "Marc Bell, Ana Ruiz, Tom Hale, Sara Kim",
            ),
            (
                1,
                "Portfolio check-in",
                "Ana Ruiz",
                "Call",
                "Stocks",
                570,
                30,
                "green",
                "Marc Bell",
            ),
            (
                2,
                "Options 101",
                "Tom Hale",
                "Class",
                "Options",
                660,
                90,
                "blue",
                "Sara Kim, Lena Park",
            ),
            (
                2,
                "Team standup",
                "Sara Kim",
                "Meeting",
                "Team",
                540,
                15,
                "purple",
                "Marc Bell, Ana Ruiz",
            ),
            (
                3,
                "ETF strategies",
                "Marc Bell",
                "Live",
                "ETF",
                900,
                45,
                "orange",
                "William Perry",
            ),
            (
                3,
                "Client onboarding",
                "Ana Ruiz",
                "Call",
                "Clients",
                960,
                30,
                "green",
                "Tom Hale",
            ),
            (
                8,
                "Risk management",
                "William Perry",
                "Class",
                "Stocks",
                600,
                60,
                "red",
                "Lena Park",
            ),
            (
                9,
                "Bitcoin halving",
                "Lena Park",
                "Live",
                "Crypto",
                1020,
                30,
                "orange",
                "Marc Bell, Sara Kim",
            ),
            (
                10,
                "Quarterly planning",
                "Sara Kim",
                "Meeting",
                "Team",
                600,
                120,
                "purple",
                "Marc Bell, Ana Ruiz, Tom Hale",
            ),
            (
                11,
                "Dividend investing",
                "Tom Hale",
                "Class",
                "Stocks",
                840,
                60,
                "blue",
                "Ana Ruiz",
            ),
            (
                -3,
                "Market open recap",
                "Marc Bell",
                "Live",
                "Stocks",
                570,
                20,
                "orange",
                "William Perry",
            ),
            (
                -2,
                "Tax season tips",
                "Ana Ruiz",
                "Class",
                "Finance",
                780,
                45,
                "red",
                "Sara Kim",
            ),
            (
                15,
                "NFT deep dive",
                "Lena Park",
                "Live",
                "Crypto",
                1080,
                40,
                "orange",
                "Tom Hale",
            ),
            (
                17,
                "Budget review",
                "Sara Kim",
                "Call",
                "Finance",
                600,
                30,
                "green",
                "Marc Bell",
            ),
            (
                -6,
                "Forex basics",
                "Tom Hale",
                "Class",
                "Forex",
                660,
                60,
                "blue",
                "Lena Park",
            ),
        ];
        rows.iter()
            .enumerate()
            .map(
                |(i, (offset, title, host, kind, tag, start, minutes, color, guests))| Event {
                    id: i as u64 + 1,
                    title: title.to_string(),
                    host: host.to_string(),
                    kind: kind.to_string(),
                    tag: tag.to_string(),
                    day: week + offset,
                    start: *start,
                    minutes: *minutes,
                    color: color.to_string(),
                    guests: guests.split(", ").map(str::to_string).collect(),
                    notes: String::new(),
                    cover: String::new(),
                },
            )
            .collect()
    }

    #[test]
    fn dates_round_trip_and_know_their_weekday() {
        assert_eq!(days_from(1970, 1, 1), 0);
        assert_eq!(date_of(days_from(2023, 4, 7)), (2023, 4, 7));
        assert_eq!(date_of(days_from(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(weekday(days_from(2023, 4, 7)), 5); // a Friday
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2023, 2), 28);
        assert_eq!(
            date_of(add_months(days_from(2023, 1, 31), 1)),
            (2023, 2, 28)
        );
        assert_eq!(
            date_of(add_months(days_from(2023, 1, 15), -1)),
            (2022, 12, 15)
        );
        let grid = month_grid(days_from(2023, 4, 12));
        assert_eq!(weekday(grid[0]), 0);
        assert_eq!(date_of(grid[0]), (2023, 3, 26));
    }

    #[test]
    fn times_read_the_ways_people_type_them() {
        assert_eq!(parse_time("8:30"), Some(510));
        assert_eq!(parse_time("8:30 pm"), Some(1230));
        assert_eq!(parse_time("12:00 am"), Some(0));
        assert_eq!(parse_time("20h15"), Some(1215));
        assert_eq!(parse_time("25:00"), None);
        assert_eq!(clock(510), "8:30 am");
        assert_eq!(clock(720), "12:00 pm");
        assert_eq!(duration(90), "1 h 30");
        assert_eq!(parse_iso("2023-02-30"), None);
        assert_eq!(
            parse_iso("2023-04-07").map(iso),
            Some("2023-04-07".to_string())
        );
    }

    #[test]
    fn events_survive_the_file_even_with_tabs_and_lines_in_them() {
        let mut events = sample(days_from(2023, 4, 7));
        events[0].notes = "line one\nline\ttwo \\ end".to_string();
        let back = from_tsv(&to_tsv(&events));
        assert_eq!(back, events);
        assert_eq!(from_tsv("garbage\n1\tonly"), Vec::new());
    }

    #[test]
    fn overlapping_events_share_the_width() {
        let mk = |start, minutes| Event {
            start,
            minutes,
            ..sample(0)[0].clone()
        };
        let day = vec![mk(540, 60), mk(570, 60), mk(600, 30), mk(700, 30)];
        assert_eq!(columns(&day), vec![(0, 2), (1, 2), (0, 2), (0, 1)]);
    }

    #[test]
    fn a_draft_is_checked_before_it_becomes_an_event() {
        let day = days_from(2023, 4, 7);
        let mut d = Draft::on(day, 510, "Marc Bell");
        assert!(d.to_event(1).is_err());
        d.title = " Cryptos to watch ".into();
        d.guests = "Ana, , Tom".into();
        let e = d.to_event(9).unwrap();
        assert_eq!(
            (e.title.as_str(), e.day, e.start, e.minutes),
            ("Cryptos to watch", day, 510, 30)
        );
        assert_eq!(e.guests, ["Ana", "Tom"]);
        d.time = "23:50".into();
        assert!(d.to_event(1).is_err());
        let (all, saved) = put(&sample(day), &Draft::of(&sample(day)[0])).unwrap();
        assert_eq!(all.len(), sample(day).len());
        assert_eq!(saved.id, 1);
        assert_eq!(period_title(day, "week"), "Apr 2 – 8, 2023");
        assert_eq!(
            step(days_from(2023, 1, 31), "month", 1),
            days_from(2023, 2, 28)
        );
    }

    #[test]
    fn people_and_tags_are_counted() {
        let events = sample(days_from(2023, 4, 7));
        let p = people(&events);
        assert!(
            p.iter()
                .any(|(n, leads, _)| n == "Marc Bell" && *leads >= 3)
        );
        assert_eq!(
            tags(&events, "").first().map(|t| t.0.as_str()),
            Some("Stocks")
        );
    }

    #[test]
    fn a_month_shows_only_its_weeks() {
        // February 2015 starts on a Sunday and fills four weeks exactly.
        assert_eq!(month_weeks(days_from(2015, 2, 10)).len(), 28);
        assert_eq!(month_weeks(days_from(2023, 4, 7)).len(), 42);
        assert_eq!(month_weeks(days_from(2023, 3, 7)).len(), 35);
    }

    #[test]
    fn base64_pads_like_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn search_looks_at_guests_and_tags() {
        let e = &sample(0)[3];
        assert!(e.matches("blockchain"));
        assert!(e.matches("sara"));
        assert!(e.matches("STOCKS"));
        assert!(!e.matches("forex"));
    }
}
