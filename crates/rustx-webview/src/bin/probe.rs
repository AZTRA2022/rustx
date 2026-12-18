//! A window for the tests to drive from outside.
//!
//! Serves a folder, prints what the host sees as `REPORT key=value` lines
//! on stdout, and closes itself after `--seconds`. A test cannot run tao's
//! loop in its own thread, since on Windows and macOS it has to be the main
//! thread, so the loop lives in this process and the test reads its report.
//!
//! `--root DIR` (required), `--seconds N` (default 6), `--allow ORIGIN`
//! (repeatable), `--data-dir DIR`, `--scenario NAME`. External links are not
//! opened: they are reported as `opened=<url>`.
//!
//! A scenario mounts a component of the application under `#app`, once the
//! page says it is ready: `counter`, `echo` (a controlled field) or `keyed`
//! (a keyed list that rotates).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::time::Duration;

/// One line on stderr, written in one piece. `eprintln!` writes the text, the arguments and the newline as separate
/// system calls, so two processes sharing a stderr (the two windows of `twowindows`, whose parent and child are the
/// same binary) split each other's lines: `PARENT sent=` then the other's line, then `true`. The test reads these
/// lines by their start, so a split line failed it on a busy runner.
fn say(line: String) {
    use std::io::Write;
    let _ = std::io::stderr().write_all(format!("{line}\n").as_bytes());
}

use rustx_dom::state::{Slot, State, cell};
use rustx_dom::{AttributeValue, Element, Handler};
use rustx_webview::host::{Config, Hooks, run};

/// Natives that start streams of bytes to the page, for `tests/transfer.rs`.
mod streams {
    use rustx_webview::stream::{Sender, TrySend, open, open_with};
    use rustx_webview::{NativeError, Value, register_native};
    use std::sync::{Condvar, Mutex};
    use std::time::{Duration, Instant};

    /// Whether the thread of `stream_start` has said how its stream ended.
    static SAID: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

    unsafe extern "C" {
        fn atexit(callback: extern "C" fn()) -> i32;
    }

    /// A closed window ends the process in a few milliseconds, and the sending
    /// thread learns of it only at its next `send`, up to a pace's interval
    /// later: left alone, the process is gone before the thread has said so
    /// and the report is lost. The process waits, at its exit, for that one
    /// line (and no longer than a few seconds).
    extern "C" fn wait_for_the_sender() {
        let (said, changed) = &SAID;
        let held = said.lock().unwrap_or_else(|p| p.into_inner());
        let _ = changed.wait_timeout_while(held, Duration::from_secs(5), |said| !*said);
    }

    fn said(how: &str) {
        super::report("stream_ended", how);
        *SAID.0.lock().unwrap_or_else(|p| p.into_inner()) = true;
        SAID.1.notify_all();
    }

    /// The sender `stream_fill` keeps, so the stream stays open.
    static HELD: Mutex<Option<Sender>> = Mutex::new(None);

    /// A chunk: its number in the first four bytes, then a pattern.
    fn chunk(number: u32, size: usize) -> Vec<u8> {
        let mut bytes = vec![(number % 251) as u8; size];
        bytes[..4].copy_from_slice(&number.to_le_bytes());
        bytes
    }

    pub fn register() {
        // `stream_start(chunks, size, per_second)`: a thread sends that many
        // chunks at that pace, and says how it ended (REPORT stream_ended).
        register_native("stream_start", |args| {
            let [
                Value::Number(chunks),
                Value::Number(size),
                Value::Number(rate),
            ] = args
            else {
                return Err(NativeError::new(
                    "stream_start takes chunks, size, per_second",
                ));
            };
            let (chunks, size, rate) = (*chunks as u32, *size as usize, *rate);
            let (id, sender) = open();
            // SAFETY: `atexit` takes a plain function that touches only statics.
            unsafe { atexit(wait_for_the_sender) };
            std::thread::spawn(move || {
                let started = Instant::now();
                let mut sent = 0;
                for number in 0..chunks {
                    if sender.send(chunk(number, size)).is_err() {
                        said(&format!("closed after {sent}"));
                        return;
                    }
                    sent += 1;
                    let due = started + Duration::from_secs_f64(f64::from(number + 1) / rate);
                    std::thread::sleep(due.saturating_duration_since(Instant::now()));
                }
                said(&format!("sent {sent}"));
            });
            Ok(id.value())
        });
        // `stream_fill(capacity)`: chunks until the queue says it is full; `[id, accepted]`.
        register_native("stream_fill", |args| {
            let [Value::Number(capacity)] = args else {
                return Err(NativeError::new("stream_fill takes a capacity"));
            };
            let (id, sender) = open_with(*capacity as usize);
            let mut accepted = 0;
            while sender.try_send(chunk(accepted, 1 << 20)).is_ok() {
                accepted += 1;
            }
            *HELD.lock().unwrap_or_else(|p| p.into_inner()) = Some(sender);
            Ok(Value::List(vec![
                id.value(),
                Value::Number(f64::from(accepted)),
            ]))
        });
        // One more chunk into the stream `stream_fill` kept: whether it fit.
        register_native("stream_more", |_| {
            let held = HELD.lock().unwrap_or_else(|p| p.into_inner());
            let fit = held.as_ref().is_some_and(|sender| {
                !matches!(sender.try_send(chunk(99, 1 << 20)), Err(TrySend::Full(_)))
            });
            Ok(Value::Bool(fit))
        });
        // Let the kept stream end.
        register_native("stream_finish", |_| {
            *HELD.lock().unwrap_or_else(|p| p.into_inner()) = None;
            Ok(Value::Null)
        });
    }
}

/// The peak resident memory, in KiB, of this process and of the web
/// process it started (Linux: `/proc`; elsewhere nothing is measured: `reset` says
/// `false` and `read` is empty, and the page says `n/a`, never a number).
mod peak_rss {
    #[cfg(target_os = "linux")]
    fn children() -> Vec<u32> {
        let me = std::process::id();
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
            .filter(|pid| {
                std::fs::read_to_string(format!("/proc/{pid}/stat"))
                    .ok()
                    .and_then(|stat| {
                        // The fourth field, after the command in parentheses.
                        let after = stat.rsplit_once(')')?.1.to_string();
                        after.split_whitespace().nth(1)?.parse::<u32>().ok()
                    })
                    == Some(me)
            })
            .collect()
    }

    /// Start counting the peak again from what is resident now.
    pub fn reset() -> bool {
        #[cfg(target_os = "linux")]
        {
            let mut all = children();
            all.push(std::process::id());
            all.iter()
                .all(|pid| std::fs::write(format!("/proc/{pid}/clear_refs"), "5").is_ok())
        }
        #[cfg(not(target_os = "linux"))]
        false
    }

    /// `[this process, the largest child]`, peak KiB.
    pub fn read() -> Vec<f64> {
        #[cfg(target_os = "linux")]
        {
            let hwm = |pid: u32| -> f64 {
                std::fs::read_to_string(format!("/proc/{pid}/status"))
                    .ok()
                    .and_then(|status| {
                        status
                            .lines()
                            .find_map(|line| line.strip_prefix("VmHWM:"))
                            .and_then(|rest| rest.split_whitespace().next()?.parse().ok())
                    })
                    .unwrap_or(0.0)
            };
            let web = children().into_iter().map(hwm).fold(0.0, f64::max);
            vec![hwm(std::process::id()), web]
        }
        #[cfg(not(target_os = "linux"))]
        Vec::new()
    }
}

fn report(key: &str, value: &str) {
    println!("REPORT {key}={}", value.replace(['\n', '\r'], " "));
}

fn attr(name: &str, value: &str) -> (String, AttributeValue) {
    (name.to_string(), AttributeValue::Text(value.to_string()))
}

macro_rules! slot {
    () => {
        Slot {
            file: file!(),
            line: line!(),
            column: column!(),
        }
    };
}

fn counter() -> Element {
    let clicks: State<u64> = cell(slot!(), || 0);
    let clicked = clicks.clone();
    Element::tag("div")
        .child(
            Element::tag("button")
                .attribute("id", attr("id", "inc").1)
                .handler(
                    "onClick",
                    Handler::new(move |_| clicked.update(|n| *n += 1)),
                )
                .child(Element::Text(clicks.get().to_string()))
                .build(),
        )
        .child(
            Element::tag("span")
                .attribute("id", attr("id", "fixed").1)
                .child(Element::Text("fixed".to_string()))
                .build(),
        )
        .build()
}

fn echo() -> Element {
    let text: State<String> = cell(slot!(), String::new);
    let typed = text.clone();
    // A slow handler, so the page has typed more by the time the host
    // answers: what makes a stale value possible.
    let delay: u64 = std::env::var("PROBE_INPUT_DELAY_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .unwrap_or(0);
    Element::tag("div")
        .child(
            Element::tag("input")
                .attribute("id", attr("id", "field").1)
                .attribute("value", attr("value", &text.get()).1)
                .handler(
                    "onInput",
                    Handler::new(move |event| {
                        std::thread::sleep(Duration::from_millis(delay));
                        typed.set(event.value)
                    }),
                )
                .build(),
        )
        .child(
            Element::tag("span")
                .attribute("id", attr("id", "echo").1)
                .child(Element::Text(text.get()))
                .build(),
        )
        .build()
}

/// A box whose handlers say what the host was told about each event, so a
/// test can check the whole payload with no application in the way.
fn events() -> Element {
    let said = |kind: &'static str| {
        Handler::new(move |event| {
            report(
                &format!("event_{kind}"),
                &format!(
                    "x={} y={} local={},{} size={}x{} button={} wheel={},{} current={} target={} key={} value={}",
                    event.x,
                    event.y,
                    event.local_x,
                    event.local_y,
                    event.width,
                    event.height,
                    event.button,
                    event.delta_x,
                    event.delta_y,
                    event.current_id,
                    event.id,
                    event.key,
                    event.value
                ),
            )
        })
    };
    Element::tag("div")
        .attribute("id", attr("id", "box").1)
        .attribute(
            "style",
            attr(
                "style",
                "position:absolute;left:100px;top:50px;width:200px;height:80px",
            )
            .1,
        )
        .handler("onMouseDown", said("mousedown"))
        .handler("onWheel", said("wheel"))
        .handler("onContextMenu", said("contextmenu"))
        .handler("onKeyDown", said("keydown"))
        .child(
            Element::tag("span")
                .attribute("id", attr("id", "inner").1)
                .child(Element::Text("inner".to_string()))
                .build(),
        )
        .build()
}

/// Every kind of field, controlled from Rust, with `value` written before the
/// attributes and children it depends on, as a developer writes it.
fn fields() -> Element {
    let select: State<String> = cell(slot!(), || "b".to_string());
    let (chose, shown) = (select.clone(), select.get());
    let number: State<String> = cell(slot!(), || "1.5".to_string());
    let typed = number.clone();
    let range: State<String> = cell(slot!(), || "150".to_string());
    let dragged = range.clone();
    let option = |name: &str| {
        Element::tag("option")
            .attribute("value", attr("value", name).1)
            .child(Element::Text(name.to_string()))
            .build()
    };
    let on = |state: State<String>, kind: &'static str| {
        Handler::new(move |event| {
            report(&format!("changed_{kind}"), &event.value);
            state.set(event.value)
        })
    };
    Element::tag("div")
        .child(
            Element::tag("select")
                .attribute("id", attr("id", "sel").1)
                .attribute("value", attr("value", &shown).1)
                .handler("onChange", on(chose, "sel"))
                .child(option("a"))
                .child(option("b"))
                .child(option("c"))
                .build(),
        )
        .child(
            Element::tag("input")
                .attribute("id", attr("id", "rng").1)
                .attribute("value", attr("value", &range.get()).1)
                .attribute("type", attr("type", "range").1)
                .attribute("min", attr("min", "0").1)
                .attribute("max", attr("max", "200").1)
                .handler("onInput", on(dragged, "rng"))
                .build(),
        )
        .child(
            Element::tag("input")
                .attribute("id", attr("id", "num").1)
                .attribute("type", attr("type", "number").1)
                .attribute("value", attr("value", &number.get()).1)
                .handler("onInput", on(typed, "num"))
                .build(),
        )
        .child(
            Element::tag("input")
                .attribute("id", attr("id", "chk").1)
                .attribute("type", attr("type", "checkbox").1)
                .attribute("checked", AttributeValue::Flag(true))
                .build(),
        )
        .child(
            Element::tag("textarea")
                .attribute("id", attr("id", "ta").1)
                .attribute("value", attr("value", "one\r\ntwo").1)
                .build(),
        )
        .child(
            Element::tag("input")
                .attribute("id", attr("id", "col").1)
                .attribute("type", attr("type", "color").1)
                .attribute("value", attr("value", "#ff8800").1)
                .build(),
        )
        .build()
}

/// Text a person or a file wrote, put in places that are not addresses: a
/// path in it must not become readable by the page.
fn texts() -> Element {
    let path = std::env::var("PROBE_SECRET").unwrap_or_default();
    let address = format!(
        "file:///{}",
        path.replace('\\', "/").trim_start_matches('/')
    );
    Element::tag("div")
        .attribute("title", attr("title", &address).1)
        .attribute("data-note", attr("data-note", &address).1)
        .child(
            Element::tag("input")
                .attribute("id", attr("id", "typed").1)
                .attribute("value", attr("value", &address).1)
                .build(),
        )
        .child(Element::Text(address))
        .build()
}

/// A component that owns something with a `Drop`, as one that holds a file or
/// a device does: closing the window must run it.
struct Owned;

impl Drop for Owned {
    fn drop(&mut self) {
        if let Ok(path) = std::env::var("PROBE_DROP_FILE") {
            let _ = std::fs::write(path, "dropped");
        }
    }
}

fn owner() -> Element {
    let _held: State<Option<std::rc::Rc<Owned>>> = cell(slot!(), || Some(std::rc::Rc::new(Owned)));
    Element::tag("div")
        .attribute("id", attr("id", "owner").1)
        .build()
}

/// The old engine's parity checks that need no page: a thousand rows with one
/// changing, ten thousand posted updates, and a component that is released.
/// Everything is reported as `engine_*`, then `engine_done`.
fn engine() {
    use rustx_webview::render::{last_render, mount_app, renders, unmount};
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicU64, Ordering};

    thread_local! {
        static ROWS: RefCell<Option<State<Vec<u32>>>> = const { RefCell::new(None) };
        static COUNT: RefCell<Option<State<u64>>> = const { RefCell::new(None) };
    }
    static DROPS: AtomicU64 = AtomicU64::new(0);
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            DROPS.fetch_add(1, Ordering::SeqCst);
        }
    }

    let heavy = || {
        let rows: State<Vec<u32>> = cell(slot!(), || (0..1000).collect());
        ROWS.with(|held| *held.borrow_mut() = Some(rows.clone()));
        let mut list = Element::tag("ul").attribute("id", attr("id", "rows").1);
        for (at, value) in rows.get().into_iter().enumerate() {
            list = list.child(
                Element::tag("li")
                    .key(at.to_string())
                    .child(Element::Text(format!("row {value}")))
                    .build(),
            );
        }
        list.build()
    };
    let counter = || {
        let count: State<u64> = cell(slot!(), || 0);
        COUNT.with(|held| *held.borrow_mut() = Some(count.clone()));
        Element::tag("span")
            .attribute("id", attr("id", "n").1)
            .child(Element::Text(count.get().to_string()))
            .build()
    };
    let owned = || {
        let _guard: State<Option<Rc<Guard>>> = cell(slot!(), || Some(Rc::new(Guard)));
        Element::tag("i").build()
    };

    let step = std::cell::Cell::new(0u32);
    rustx_webview::on_frame(move || {
        if rustx_webview::Document::current().is_none() {
            return;
        }
        match step.get() {
            0 => {
                let started = std::time::Instant::now();
                mount_app(heavy, "app").expect("mounts");
                report(
                    "engine_first_render_ms",
                    &started.elapsed().as_millis().to_string(),
                );
                step.set(1);
            }
            1 => {
                // One row of a thousand changes.
                ROWS.with(|held| {
                    held.borrow()
                        .as_ref()
                        .expect("mounted")
                        .update(|rows| rows[500] = 9999)
                });
                step.set(2);
            }
            2 => {
                let (micros, patches) = last_render();
                report("engine_one_row_patches", &patches.to_string());
                report("engine_one_row_micros", &micros.to_string());
                step.set(3);
            }
            3 => {
                let _ = unmount("app");
                mount_app(counter, "app").expect("mounts");
                let before = renders();
                report("engine_renders_before_posts", &before.to_string());
                // Ten thousand increments from four threads, handed to the loop.
                let poster = rustx_webview::poster();
                let done = Arc::new(AtomicU64::new(0));
                for _ in 0..4 {
                    let (poster, done) = (poster.clone(), Arc::clone(&done));
                    std::thread::spawn(move || {
                        for _ in 0..2500 {
                            let _ = poster.post(|| {
                                COUNT.with(|held| {
                                    held.borrow().as_ref().expect("mounted").update(|n| *n += 1)
                                })
                            });
                        }
                        done.fetch_add(1, Ordering::SeqCst);
                    });
                }
                DONE.with(|held| *held.borrow_mut() = Some(done));
                step.set(4);
            }
            4 => {
                let finished = DONE.with(|held| {
                    held.borrow()
                        .as_ref()
                        .is_some_and(|d| d.load(Ordering::SeqCst) == 4)
                });
                let count = COUNT.with(|held| held.borrow().as_ref().map(|c| c.get()).unwrap_or(0));
                if finished && count == 10_000 {
                    report("engine_posted_total", &count.to_string());
                    report("engine_renders_for_posts", &renders().to_string());
                    step.set(5);
                }
            }
            5 => {
                let _ = unmount("app");
                mount_app(owned, "app").expect("mounts");
                step.set(6);
            }
            6 => {
                let _ = unmount("app");
                report(
                    "engine_drops_after_unmount",
                    &DROPS.load(Ordering::SeqCst).to_string(),
                );
                report("engine_done", "1");
                step.set(7);
            }
            _ => {}
        }
    });
}

thread_local! {
    static DONE: std::cell::RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicU64>>> = const { std::cell::RefCell::new(None) };
}
use std::sync::Arc;

fn drawing() -> Element {
    Element::tag("svg")
        .attribute("id", attr("id", "drawing").1)
        .attribute("width", attr("width", "100").1)
        .attribute("height", attr("height", "50").1)
        .child(
            Element::tag("rect")
                .attribute("id", attr("id", "box").1)
                .attribute("x", attr("x", "10").1)
                .attribute("y", attr("y", "10").1)
                .attribute("width", attr("width", "30").1)
                .attribute("height", attr("height", "20").1)
                .build(),
        )
        .build()
}

fn keyed() -> Element {
    let order: State<Vec<u32>> = cell(slot!(), || vec![1, 2, 3, 4]);
    let rotated = order.clone();
    let mut list = Element::tag("ul")
        .attribute("id", attr("id", "list").1)
        // Text before the keyed children, the way `<ul>Items:<li key=…>` is written.
        .child(Element::Text("Items:".to_string()));
    for n in order.get() {
        list = list.child(
            Element::tag("li")
                .key(format!("k{n}").as_str())
                .attribute("id", attr("id", &format!("row-{n}")).1)
                .child(Element::Text(n.to_string()))
                .build(),
        );
    }
    Element::tag("div")
        .child(
            Element::tag("button")
                .attribute("id", attr("id", "rotate").1)
                .handler(
                    "onClick",
                    Handler::new(move |_| {
                        rotated.update(|rows| rows.rotate_left(1));
                    }),
                )
                .child(Element::Text("rotate".to_string()))
                .build(),
        )
        .child(list.build())
        .build()
}

fn main() {
    let mut root = None;
    let mut seconds = 6u64;
    let mut allow = Vec::new();
    let mut data_dir = None;
    let mut scenario = None;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut value = || arguments.next().unwrap_or_default();
        match argument.as_str() {
            "--root" => root = Some(PathBuf::from(value())),
            "--seconds" => seconds = value().parse().unwrap_or(seconds),
            "--allow" => allow.push(value()),
            "--data-dir" => data_dir = Some(PathBuf::from(value())),
            "--scenario" => scenario = Some(value()),
            "--files" => rustx_webview::files::allow(value()),
            // A second window is this program again, told what to be.
            other if other.starts_with("--rustx-window=") => {}
            other => {
                eprintln!("probe: unknown argument `{other}`");
                std::process::exit(2);
            }
        }
    }
    let Some(root) = root else {
        eprintln!("probe: --root is required");
        std::process::exit(2);
    };

    // A title of its own, and the window put back where it was left: for the
    // remembered-state test, which opens the probe twice.
    let title = std::env::var("PROBE_TITLE").unwrap_or_else(|_| "probe".to_string());
    if std::env::var_os("PROBE_REMEMBER").is_some() {
        rustx_webview::window::plan(rustx_webview::window::Plan {
            remember: true,
            ..Default::default()
        });
    }
    let mut config = Config::new(&title, root);
    config.allow = allow;
    if data_dir.is_some() {
        config.data_dir = data_dir;
    }
    config.devtools = false;

    // The thread that owns the window is the one that runs this, so the
    // frame callback and the loop share their state.
    if scenario.as_deref() == Some("controls") {
        use rustx_webview::{NativeError, Value, register_native};
        register_native("order", |args| match args {
            [Value::String(word)] => match rustx_os::window::Order::from_word(word) {
                Some(order) => {
                    rustx_webview::window::command(order);
                    Ok(Value::Null)
                }
                None => Err(NativeError::new("no such order")),
            },
            _ => Err(NativeError::new("order takes a word")),
        });
        // The typed window API: a setter by name, and the state it reports.
        register_native("win", |args| {
            use rustx_webview::window as w;
            let number = |at: usize| match args.get(at) {
                Some(Value::Number(n)) => *n as i32,
                _ => 0,
            };
            match args.first() {
                Some(Value::String(name)) => match name.as_str() {
                    "size" => w::set_size(number(1) as u32, number(2) as u32),
                    "position" => w::set_position(number(1), number(2)),
                    "min" => w::set_min_size(Some((number(1) as u32, number(2) as u32))),
                    "resizable" => w::set_resizable(number(1) != 0),
                    "title" => w::set_title("A new title"),
                    "hide" => w::hide(),
                    "show" => w::show(),
                    "center" => w::center(),
                    "keep_open" => w::confirm_close(|| false),
                    _ => return Err(NativeError::new("no such setter")),
                },
                _ => return Err(NativeError::new("win takes a name")),
            }
            Ok(Value::Null)
        });
        register_native("win_state", |_| {
            let s = rustx_webview::window::state();
            Ok(Value::String(format!(
                "{}x{} at {},{} scale={} visible={} focused={} outer={}x{}",
                s.width,
                s.height,
                s.x,
                s.y,
                s.scale,
                s.visible,
                s.focused,
                s.outer_width,
                s.outer_height
            )))
        });
        let moved = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let seen = std::sync::Arc::clone(&moved);
        rustx_webview::window::on_event(move |event| {
            if matches!(event, rustx_webview::window::Event::Resized { .. }) {
                seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        });
        register_native("win_resizes", move |_| {
            Ok(Value::Number(
                moved.load(std::sync::atomic::Ordering::SeqCst) as f64,
            ))
        });
        config.scripts = vec![rustx_webview::natives_script()];
    } else if scenario.as_deref() == Some("natives") {
        use rustx_webview::{NativeError, Value, register_native};
        register_native("add", |args| match args {
            [Value::Number(a), Value::Number(b)] => Ok(Value::Number(a + b)),
            _ => Err(NativeError::new("add takes two numbers")),
        });
        register_native("fails", |_| Err(NativeError::new("it failed")));
        register_native("panics", |_| panic!("on purpose"));
        rustx_webview::register_async_native("slow", |args| {
            let again = args.first().cloned().unwrap_or(Value::Null);
            async move {
                tokio::time::sleep(Duration::from_millis(1500)).await;
                Ok(again)
            }
        });
        rustx_webview::register_async_native("slow_fails", |_| async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            Err(NativeError::new("slow failure"))
        });
        rustx_webview::register_async_native("slow_panics", |_| async {
            if true {
                panic!("on purpose");
            }
            Ok(Value::Null)
        });
        config.scripts = vec![rustx_webview::natives_script()];
    } else if scenario.as_deref() == Some("transfer") {
        // What a page and the host move between them, for `tests/transfer.rs`.
        use rustx_webview::{NativeError, Value, register_native};
        register_native("echo_text", |args| match args {
            [Value::String(text)] => Ok(Value::String(text.clone())),
            _ => Err(NativeError::new("echo_text takes a string")),
        });
        register_native("echo_list", |args| match args {
            [Value::List(items)] => Ok(Value::List(items.clone())),
            _ => Err(NativeError::new("echo_list takes a list")),
        });
        register_native("text_of", |args| match args {
            [Value::Number(n)] => Ok(Value::String("a".repeat(*n as usize))),
            _ => Err(NativeError::new("text_of takes a number")),
        });
        register_native("echo_bytes", |args| match args {
            [Value::Bytes(bytes)] => Ok(Value::Bytes(bytes.clone())),
            _ => Err(NativeError::new("echo_bytes takes bytes")),
        });
        // Sums of the bytes held anywhere in the arguments, and a value
        // with bytes in a list and a record.
        register_native("describe", |args| {
            fn walk(value: &Value, into: &mut Vec<Value>) {
                match value {
                    Value::Bytes(b) => into.push(Value::Number(b.len() as f64)),
                    Value::List(items) => items.iter().for_each(|each| walk(each, into)),
                    Value::Record(fields) => fields.iter().for_each(|(_, each)| walk(each, into)),
                    _ => {}
                }
            }
            let mut lengths = Vec::new();
            args.iter().for_each(|each| walk(each, &mut lengths));
            Ok(Value::Record(vec![
                ("lengths".to_string(), Value::List(lengths)),
                ("bytes".to_string(), Value::Bytes(vec![1, 2, 3, 250])),
                ("text".to_string(), Value::String("é\u{1F980}".to_string())),
            ]))
        });
        rustx_webview::register_async_native("echo_bytes_async", |args| {
            let again = args.first().cloned().unwrap_or(Value::Null);
            async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                Ok(again)
            }
        });
        rustx_webview::register_async_native("echo_text_async", |args| {
            let again = args.first().cloned().unwrap_or(Value::Null);
            async move { Ok(again) }
        });
        register_native("order", |args| match args {
            [Value::String(word)] => match rustx_os::window::Order::from_word(word) {
                Some(order) => {
                    rustx_webview::window::command(order);
                    Ok(Value::Null)
                }
                None => Err(NativeError::new("no such order")),
            },
            _ => Err(NativeError::new("order takes a word")),
        });
        streams::register();
        register_native("peak_rss_reset", |_| Ok(Value::Bool(peak_rss::reset())));
        register_native("peak_rss", |_| {
            Ok(Value::List(
                peak_rss::read().into_iter().map(Value::Number).collect(),
            ))
        });
        config.scripts = vec![rustx_webview::natives_script()];
    } else if scenario.as_deref() == Some("twowindows") {
        if rustx_webview::window::page_asked_for().is_some() {
            // The second window: it says what the first one ordered.
            rustx_webview::window::on_event(|event| {
                if let rustx_webview::window::Event::Resized { width, height } = event {
                    say(format!("CHILD resized {width}x{height}"));
                }
            });
            // Its own size, long after the orders: a second window may start slowly, so there is
            // no "before" to compare with; what it was opened at is not what it reports.
            let born = std::time::Instant::now();
            let said = std::cell::Cell::new(false);
            rustx_webview::on_frame(move || {
                if !said.get() && born.elapsed() > Duration::from_millis(9500) {
                    said.set(true);
                    let size = rustx_webview::window::state();
                    say(format!("CHILD size after {}x{}", size.width, size.height));
                }
            });
        } else {
            let started = std::time::Instant::now();
            let opened = std::cell::RefCell::new(None);
            let ordered = std::cell::Cell::new(false);
            rustx_webview::on_frame(move || {
                if opened.borrow().is_none() && started.elapsed() > Duration::from_millis(500) {
                    let what = rustx_webview::window::What::new("child").size(400, 300);
                    *opened.borrow_mut() = rustx_webview::window::open(what).ok();
                }
                if !ordered.get()
                    && started.elapsed() > Duration::from_secs(3)
                    && let Some(child) = opened.borrow().as_ref()
                {
                    ordered.set(true);
                    let sent = child.set_size(520, 410) && child.set_title("Retitled");
                    say(format!("PARENT sent={sent}"));
                }
            });
        }
    } else if scenario.as_deref() == Some("engine") {
        engine();
    } else if let Some(name) = scenario {
        let component: fn() -> Element = match name.as_str() {
            "counter" => counter,
            "echo" => echo,
            "keyed" => keyed,
            "events" => events,
            "fields" => fields,
            "texts" => texts,
            "owner" => owner,
            "drawing" => drawing,
            other => {
                eprintln!("probe: no scenario `{other}`");
                std::process::exit(2);
            }
        };
        if name == "owner" {
            rustx_webview::register_native("order", |args| {
                if let [rustx_webview::Value::String(word)] = args
                    && let Some(order) = rustx_os::window::Order::from_word(word)
                {
                    rustx_webview::window::command(order);
                }
                Ok(rustx_webview::Value::Null)
            });
            config.scripts = vec![rustx_webview::natives_script()];
        }
        let mounted = std::cell::Cell::new(false);
        rustx_webview::on_frame(move || {
            if mounted.get() || rustx_webview::Document::current().is_none() {
                return;
            }
            match rustx_webview::render::mount_app(component, "app") {
                Ok(()) => mounted.set(true),
                Err(error) => eprintln!("probe: could not mount: {error}"),
            }
        });
    }

    // What every window of an application starts with (App::run adds it there).
    config.scripts.push(rustx_webview::base::script());
    let is_second_window = rustx_webview::window::page_asked_for().is_some();
    let hooks = Hooks {
        // The loop ends when a timer says so, through a proxy that may
        // cross threads.
        on_start: Box::new(move |control| {
            let control = control.clone();
            if is_second_window {
                // The first window's orders arrive on this pipe, one line each.
                std::thread::spawn(|| {
                    use std::io::BufRead;
                    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                        rustx_webview::window::obey(&line);
                    }
                });
            }
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(seconds));
                report("done", "1");
                control.exit();
            });
        }),
        on_message: Box::new(|message, _| report("message", message)),
        open_external: Box::new(|url| report("opened", url)),
        ..Hooks::default()
    };

    // `run` returns only an error: `Ok` holds an `Infallible`.
    let Err(error) = run(config, hooks);
    eprintln!("probe: {error}");
    std::process::exit(1);
}
