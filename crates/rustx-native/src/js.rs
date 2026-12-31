//! The JavaScript side of a native window: QuickJS-NG, started the first
//! time the runtime hands a node to React (`fm`), with `js/dom.js` as the
//! DOM `react-dom` writes to, then the page's own scripts (the React bundle
//! and `window.__rustx_react`).
//!
//! Everything runs on the window's thread. The host functions JS calls
//! (`__host.*`) reach the document through [`with_doc`], which holds it only
//! while Rust is inside a call into JS.

use std::cell::Cell;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use blitz_dom::Document as _;
use blitz_dom::{ScrollBehavior, ScrollLogicalPosition};
use rquickjs::{CatchResultExt, Context, Ctx, Function, Object, Runtime};
use serde_json::Value as Json;

use crate::apply::NativeDoc;

const DOM_JS: &str = include_str!("../js/dom.js");
/// WebGL's objects and state over `host.gl` (`src/webgl.rs`).
#[cfg(feature = "webgl")]
const WEBGL_JS: &str = include_str!("../js/webgl.js");
/// The Web Audio API's classes over `host.audio` (`src/audio.rs`).
#[cfg(feature = "audio")]
const AUDIO_JS: &str = include_str!("../js/audio.js");
/// `navigator.mediaDevices`, `MediaStream`, `MediaRecorder`,
/// `captureStream` (`src/usermedia.rs`, and `src/audio.rs` for sound).
const STREAMS_JS: &str = include_str!("../js/streams.js");

thread_local! {
    static DOC: Cell<*mut NativeDoc> = const { Cell::new(std::ptr::null_mut()) };
}

/// The document, for a host function, while Rust is in a call into JS.
/// [`with_doc`], for the other host modules (WebGL).
#[allow(dead_code)]
pub(crate) fn with_doc_pub<R>(f: impl FnOnce(&mut NativeDoc) -> R) -> Option<R> {
    with_doc(f)
}

/// Where `localStorage` lives in the application's data folder.
const STORAGE_FILE: &str = "local-storage.json";

static APP: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The application's name, for its data folder (the window's title, as the
/// window's remembered place uses).
pub(crate) fn set_app(name: &str) {
    let _ = APP.set(name.to_string());
}

fn app() -> String {
    APP.get().cloned().unwrap_or_else(|| "rustx".into())
}

/// Whether the page is dark, as its CSS sees it: the window's colour scheme
/// (which follows the system's theme changes), or the desktop's when no
/// document is at hand. It was read once, from `gsettings`, and stayed:
/// after a theme switch `matchMedia` and the CSS disagreed.
fn prefers_dark() -> bool {
    with_doc(|doc| {
        doc.html.inner().viewport().color_scheme == blitz_traits::shell::ColorScheme::Dark
    })
    .unwrap_or_else(crate::host::desktop_prefers_dark)
}

fn with_doc<R>(f: impl FnOnce(&mut NativeDoc) -> R) -> Option<R> {
    // Taken out for the length of `f`: a host function that `f` reaches
    // again finds no document instead of a second `&mut` to the same one.
    let ptr = DOC.with(|d| d.replace(std::ptr::null_mut()));
    if ptr.is_null() {
        return None;
    }
    /// Puts the pointer back, also when `f` panics.
    struct Back(*mut NativeDoc);
    impl Drop for Back {
        fn drop(&mut self) {
            DOC.with(|d| d.set(self.0));
        }
    }
    let _back = Back(ptr);
    // SAFETY: set by `Js::call` to a `&mut NativeDoc` it holds, and only
    // for the length of the call; on this thread, and not reachable again
    // while `f` runs (taken out above).
    Some(f(unsafe { &mut *ptr }))
}

fn start_time() -> Instant {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *START.get_or_init(Instant::now)
}

fn now_ms() -> f64 {
    start_time().elapsed().as_secs_f64() * 1000.0
}

thread_local! {
    /// Layouts a script forced by reading geometry or computed style, and
    /// their time, for `RUSTX_JS_PROFILE`.
    static FORCED: Cell<(u32, Duration)> = const { Cell::new((0, Duration::ZERO)) };
}

thread_local! {
    /// Whether the layout is up to date for this JavaScript entry: set by a
    /// forced resolve, cleared by every host function that may change the
    /// document and at the start of each entry (events, timers and time came
    /// in between). floating-ui reads geometry a hundred and fifty times to
    /// place one tooltip; each read resolved again, with nothing changed.
    static CLEAN: Cell<bool> = const { Cell::new(false) };
}

fn forced(resolve: impl FnOnce()) {
    if CLEAN.with(|c| c.replace(true)) {
        return;
    }
    let started = Instant::now();
    resolve();
    FORCED.with(|f| {
        let (n, t) = f.get();
        f.set((n + 1, t + started.elapsed()));
    });
}

/// A frame `ms` from now, asked by a timer or an animation frame.
///
/// One sleeping thread for the process, told the earliest deadline. It
/// used to be one new thread per new earliest deadline: about sixty a
/// second for a page that animates.
fn wake_in(ms: f64) {
    let at = Instant::now() + Duration::from_secs_f64(ms.max(0.0) / 1000.0);
    let timer = timer();
    let mut next = timer.next.lock().unwrap_or_else(|p| p.into_inner());
    if next.is_some_and(|n| n <= at) {
        return;
    }
    *next = Some(at);
    timer.changed.notify_one();
}

struct Timer {
    next: Mutex<Option<Instant>>,
    changed: std::sync::Condvar,
}

fn timer() -> &'static Timer {
    static TIMER: std::sync::OnceLock<&'static Timer> = std::sync::OnceLock::new();
    TIMER.get_or_init(|| {
        let timer: &'static Timer = Box::leak(Box::new(Timer {
            next: Mutex::new(None),
            changed: std::sync::Condvar::new(),
        }));
        let _ = std::thread::Builder::new()
            .name("rustx-js-timer".into())
            .spawn(move || sleep_until_due(timer, rustx_runtime::host::wake));
        timer
    })
}

/// The timer thread: wait for the earliest deadline, then `wake`.
fn sleep_until_due(timer: &Timer, wake: fn()) {
    let mut next = timer.next.lock().unwrap_or_else(|p| p.into_inner());
    loop {
        match *next {
            None => {
                next = timer.changed.wait(next).unwrap_or_else(|p| p.into_inner());
            }
            Some(at) => {
                let now = Instant::now();
                if at <= now {
                    *next = None;
                    drop(next);
                    wake();
                    next = timer.next.lock().unwrap_or_else(|p| p.into_inner());
                } else {
                    next = timer
                        .changed
                        .wait_timeout(next, at - now)
                        .unwrap_or_else(|p| p.into_inner())
                        .0;
                }
            }
        }
    }
}

/// Scripts for the page from any thread (`rustx_runtime::host::script`):
/// run at the next frame.
static SCRIPTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A script for the page, run at the next frame (the headless `js` probe).
pub(crate) fn queue(code: String) {
    SCRIPTS.lock().unwrap_or_else(|p| p.into_inner()).push(code);
}

pub(crate) fn install() {
    rustx_runtime::engine::set_script_handler(|code| {
        SCRIPTS.lock().unwrap_or_else(|p| p.into_inner()).push(code);
        rustx_runtime::host::wake();
    });
    probe();
}

/// The ms due timers may take in one frame (`tick` in js/dom.js).
const TIMER_BUDGET_MS: f64 = 8.0;

/// How long an event handler or a timer may run without returning to the
/// window before it is stopped (10 s, as browsers wait before calling a
/// page unresponsive; 60 s in a debug build, whose JavaScript engine runs
/// several times slower: nemo-design's first model takes 8.5 s there on a
/// loaded machine; `RUSTX_LONG_TASK_MS` to change it). Stopping one
/// can leave the page's state half-updated, so the limit is for scripts
/// that would otherwise freeze the window for good, not for slow ones.
fn long_task_ms() -> f64 {
    static MS: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *MS.get_or_init(|| {
        std::env::var("RUSTX_LONG_TASK_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(if cfg!(debug_assertions) {
                60_000.0
            } else {
                10_000.0
            })
    })
}

// Per thread: QuickJS calls the interrupt handler on the thread that runs
// the script, and each window's engine has its own.
thread_local! {
    /// When the running entry into the engine began (`now_ms`), or 0 when
    /// none runs or it may take as long as it needs (the page's own scripts
    /// at start-up, which a big application needs a while to evaluate).
    static ENTERED: Cell<f64> = const { Cell::new(0.0) };
}

pub struct Js {
    // Field order: the context goes before its runtime.
    ctx: Context,
    rt: Runtime,
}

impl Js {
    /// Start the engine: the DOM, then `scripts` in order.
    pub(crate) fn start(doc: &mut NativeDoc, scripts: &[String]) -> Option<Js> {
        crate::mark("js: before engine");
        let rt = Runtime::new().ok()?;
        // 4 MB of the 8 MB the main thread is given everywhere (Windows: by
        // .cargo/config.toml): React with Radix needs more than 1 MB in a
        // debug build on Windows, whose frames are larger.
        rt.set_max_stack_size(4 * 1024 * 1024);
        rt.set_interrupt_handler(Some(Box::new(|| {
            let at = ENTERED.with(Cell::get);
            at > 0.0 && now_ms() - at > long_task_ms()
        })));
        let ctx = Context::full(&rt).ok()?;
        let js = Js { ctx, rt };
        let ok = js.call(doc, "page scripts", |ctx| {
            install_host(&ctx)?;
            #[cfg(feature = "webgl")]
            eval_stripped(&ctx, WEBGL_JS)?;
            if std::env::var_os("RUSTX_JS_PROFILE").is_some() {
                ctx.globals().set("__rustx_profile", true)?;
            }
            eval_stripped(&ctx, DOM_JS)?;
            // A second window carries its route in its URL, as in the
            // webview (`#/pause`): the page reads it from `location`.
            if let Some(at) = rustx_runtime::window::page_asked_for() {
                let at = serde_json::to_string(&format!("#{at}")).unwrap_or_default();
                eval_stripped(
                    &ctx,
                    &format!("location.hash = {at}; location.href = \"rustx://app/\" + {at};"),
                )?;
            }
            #[cfg(feature = "audio")]
            eval_stripped(&ctx, AUDIO_JS)?;
            eval_stripped(&ctx, STREAMS_JS)?;
            for script in scripts {
                if let Err(e) = eval_stripped(&ctx, script).catch(&ctx) {
                    crate::headless::failed(format_args!("a page script failed: {e}"));
                }
            }
            Ok(())
        });
        crate::mark("js: page scripts run");
        ok.map(|_| js)
    }

    /// Run `f` in the engine with `doc` reachable from the host functions;
    /// then the promise jobs it queued, then what the DOM still holds.
    pub(crate) fn call<R>(
        &self,
        doc: &mut NativeDoc,
        what: &str,
        f: impl FnOnce(Ctx<'_>) -> rquickjs::Result<R>,
    ) -> Option<R> {
        let previous = DOC.with(|d| d.replace(doc as *mut NativeDoc));
        // Event handlers and timers; not the page's start-up nor the first
        // render of a component, which a big application needs a while for.
        let timed = what == "tick" || what.starts_with("event ");
        let entered = ENTERED.with(|e| {
            e.replace(if timed {
                now_ms().max(f64::MIN_POSITIVE)
            } else {
                0.0
            })
        });
        // Read once: this runs on every call into the page's script.
        static PROFILE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let profile = *PROFILE.get_or_init(|| std::env::var_os("RUSTX_JS_PROFILE").is_some());
        let started = std::time::Instant::now();
        FORCED.with(|f| f.set((0, Duration::ZERO)));
        CLEAN.with(|c| c.set(false));
        let out = self.ctx.with(|ctx| {
            let out = match f(ctx.clone()).catch(&ctx) {
                Ok(v) => Some(v),
                Err(e) => {
                    let long = timed && now_ms() - ENTERED.with(Cell::get) > long_task_ms();
                    // What runs after it (promise jobs, the DOM's flush) is
                    // not stopped in turn.
                    ENTERED.with(|e| e.set(0.0));
                    if long {
                        crate::headless::failed(format_args!(
                            "JavaScript: a long task ({what}) ran more than {} ms without returning to the window and was stopped",
                            long_task_ms()
                        ));
                    } else {
                        crate::headless::failed(format_args!("JavaScript: {e}"));
                    }
                    None
                }
            };
            let called = started.elapsed();
            if let Err(e) = ctx.drain_jobs() {
                // The exception itself, with its stack, not the token's id.
                let what = e
                    .into_value(&ctx)
                    .ok()
                    .map(|v| match v.as_object() {
                        Some(o) => format!(
                            "{} {}",
                            o.get::<_, String>("message").unwrap_or_default(),
                            o.get::<_, String>("stack").unwrap_or_default()
                        ),
                        None => format!("{v:?}"),
                    })
                    .unwrap_or_else(|| format!("{e:?}"));
                crate::headless::failed(format_args!("a promise job failed: {what}"));
            }
            let drained = started.elapsed();
            let _ = bridge(&ctx)
                .and_then(|b| b.get::<_, Function>("flush"))
                .and_then(|f| f.call::<_, ()>(()));
            if profile && started.elapsed().as_millis() > 2 {
                let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
                eprintln!(
                    "rustx-native profile: JS entry {what} {:.1} ms (call {:.1}, promise jobs {:.1}, flush {:.1}); {} layouts forced, {:.1} ms",
                    ms(started.elapsed()),
                    ms(called),
                    ms(drained - called),
                    ms(started.elapsed() - drained),
                    FORCED.with(|f| f.get().0),
                    ms(FORCED.with(|f| f.get().1))
                );
            }
            out
        });
        DOC.with(|d| d.set(previous));
        ENTERED.with(|e| e.set(entered));
        out
    }

    pub(crate) fn mount(
        &self,
        doc: &mut NativeDoc,
        id: u64,
        name: &str,
        props: &Json,
        children: &Json,
    ) {
        let (props, children) = (props.to_string(), children.to_string());
        self.call(
            doc,
            &format!("mount {name} ({} bytes of props)", props.len()),
            |ctx| {
                bridge(&ctx)?
                    .get::<_, Function>("mount")?
                    .call::<_, ()>((id as f64, name, props, children))
            },
        );
    }

    pub(crate) fn unmount(&self, doc: &mut NativeDoc, id: u64) {
        self.call(doc, "unmount", |ctx| {
            bridge(&ctx)?
                .get::<_, Function>("unmount")?
                .call::<_, ()>((id as f64,))
        });
    }

    pub(crate) fn event(&self, doc: &mut NativeDoc, target: u64, kind: &str, record: &Json) {
        let record = record.to_string();
        self.call(doc, &format!("event {kind}"), |ctx| {
            bridge(&ctx)?
                .get::<_, Function>("event")?
                .call::<_, ()>((target as f64, kind, record))
        });
    }

    /// Timers and animation frames that are due, and scripts sent from
    /// other threads; asks for the next frame.
    pub(crate) fn tick(&self, doc: &mut NativeDoc) {
        let queued = std::mem::take(&mut *SCRIPTS.lock().unwrap_or_else(|p| p.into_inner()));
        if !queued.is_empty() {
            let what = format!(
                "{} queued script(s), first: {:.80}",
                queued.len(),
                queued[0]
            );
            self.call(doc, &what, |ctx| {
                for code in queued {
                    ctx.eval::<(), _>(code)?;
                }
                Ok(())
            });
        }
        let next = self.call(doc, "tick", |ctx| {
            bridge(&ctx)?
                .get::<_, Function>("tick")?
                .call::<_, f64>((now_ms(), TIMER_BUDGET_MS))
        });
        if let Some(ms) = next.filter(|ms| *ms >= 0.0) {
            wake_in(ms);
        }
        self.collect_when_quiet(doc, next);
    }

    /// Runs the collector when nothing is due for a while and Blitz holds
    /// 500 nodes more than after the last run (or 30 s went by): the page's
    /// detached nodes are cycles (parent and children point at each other)
    /// that only the collector frees, and their finalizers free the Blitz
    /// nodes behind them (`reaper` in dom.js). A run costs tens of
    /// milliseconds on a big page: rare, never while timers or frames are
    /// due, and decided on a count read for free (QuickJS's own heap size
    /// walks every object).
    fn collect_when_quiet(&self, doc: &mut NativeDoc, next: Option<f64>) {
        thread_local! {
            static LAST: Cell<Option<(Instant, usize)>> = const { Cell::new(None) };
        }
        let quiet = next.is_none_or(|ms| ms < 0.0 || ms > 50.0);
        if !quiet {
            return;
        }
        let held = || doc.html.inner().tree().len();
        let now = held();
        let due = LAST.with(|l| {
            l.get().is_none_or(|(at, after)| {
                now > after + 500 || at.elapsed() >= Duration::from_secs(30)
            })
        });
        if due {
            self.collect(doc);
            let after = doc.html.inner().tree().len();
            LAST.with(|l| l.set(Some((Instant::now(), after))));
        }
    }

    /// Runs the collector now, and the finalizers it queued.
    pub(crate) fn collect(&self, doc: &mut NativeDoc) {
        let started = Instant::now();
        self.rt.run_gc();
        // The finalizers are jobs: run them, and send what they emitted.
        self.call(doc, "collect", |_| Ok(()));
        if crate::render::frame_log() {
            eprintln!(
                "rustx-native gc: {:.2} ms",
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
    }

    /// Bytes the engine holds.
    pub(crate) fn memory(&self) -> i64 {
        self.rt.memory_usage().memory_used_size
    }
}

/// Where compiled scripts are kept between runs: the user's cache.
fn cache_file(code: &str) -> Option<std::path::PathBuf> {
    if code.len() < 64 * 1024 || std::env::var_os("RUSTX_JS_NO_CACHE").is_some() {
        return None; // small scripts compile faster than a file is read
    }
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))?;
    // FNV-1a over the text, with its length and the engine's version.
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in code.bytes().chain(env!("CARGO_PKG_VERSION").bytes()) {
        hash = (hash ^ b as u64).wrapping_mul(0x100000001b3);
    }
    Some(
        base.join("rustx/js")
            .join(format!("{hash:016x}-{}.qjsbc", code.len())),
    )
}

/// The cache file's header: a mark, the bytecode's length, and its FNV-1a.
const SEAL: &[u8; 8] = b"RXQJSBC1";

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |hash, b| {
        (hash ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}

/// Bytecode as it is written to the cache: header, then the bytecode.
fn seal(bytecode: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(24 + bytecode.len());
    out.extend_from_slice(SEAL);
    out.extend_from_slice(&(bytecode.len() as u64).to_le_bytes());
    out.extend_from_slice(&fnv(bytecode).to_le_bytes());
    out.extend_from_slice(bytecode);
    out
}

/// The bytecode of a cache file, if the file is whole and undamaged.
fn unseal(file: &[u8]) -> Option<&[u8]> {
    let rest = file.strip_prefix(SEAL.as_slice())?;
    let (length, rest) = rest.split_first_chunk::<8>()?;
    let (hash, body) = rest.split_first_chunk::<8>()?;
    (u64::from_le_bytes(*length) == body.len() as u64 && u64::from_le_bytes(*hash) == fnv(body))
        .then_some(body)
}

/// Run a classic script, keeping only its stripped bytecode: compiled (or
/// read from the cache of a previous run), written without source text or
/// debug information, read back and run. QuickJS would otherwise hold the
/// whole text of every function (for `Function.prototype.toString`), several
/// MB for an application bundle.
fn eval_stripped(ctx: &Ctx<'_>, code: &str) -> rquickjs::Result<()> {
    eval_stripped_with(ctx, code, true)
}

/// [`eval_stripped`], reading the cache or not. A cache file QuickJS will
/// not read (written by another build of the engine with another bytecode
/// version, same rustx version: "invalid version (82 expected=29)") is
/// removed and the script compiled again, never reported as the page's
/// error.
fn eval_stripped_with(ctx: &Ctx<'_>, code: &str, use_cache: bool) -> rquickjs::Result<()> {
    use rquickjs::qjs;
    // `RUSTX_JS_DEBUG=1`: plain source, so an error has its file, line and
    // column (stripped bytecode keeps neither).
    if std::env::var_os("RUSTX_JS_DEBUG").is_some() {
        // `RUSTX_JS_DUMP=<folder>`: each script also written there, numbered
        // in the order run, to read an error's `eval_script:line:column`.
        if let Some(dir) = std::env::var_os("RUSTX_JS_DUMP") {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static N: AtomicUsize = AtomicUsize::new(0);
            let _ = std::fs::create_dir_all(&dir);
            let file = std::path::Path::new(&dir)
                .join(format!("script-{}.js", N.fetch_add(1, Ordering::Relaxed)));
            let _ = std::fs::write(file, code);
        }
        return ctx.eval::<(), _>(code);
    }
    let raw = ctx.as_raw().as_ptr();
    let cached = cache_file(code);
    let from_cache = cached.as_ref().filter(|_| use_cache).and_then(|file| {
        let sealed = std::fs::read(file).ok()?;
        let body = unseal(&sealed).map(<[u8]>::to_vec);
        if body.is_none() {
            // Truncated, damaged or from another format: never handed to
            // `JS_ReadObject`, which trusts what it reads. Compiled again.
            let _ = std::fs::remove_file(file);
        }
        body
    });
    let was_cached = from_cache.is_some();
    let bytes: Vec<u8> = match from_cache {
        Some(bytes) => bytes,
        None => {
            let source = std::ffi::CString::new(code)
                .map_err(|_| rquickjs::Error::new_from_js("script", "text without NUL"))?;
            // SAFETY: plain QuickJS C API on this context; every value made
            // here is freed here, and `js_free` releases what
            // `JS_WriteObject` allocated.
            let bytes = unsafe {
                let compiled = qjs::JS_Eval(
                    raw,
                    source.as_ptr(),
                    code.len() as _,
                    c"page".as_ptr(),
                    (qjs::JS_EVAL_TYPE_GLOBAL | qjs::JS_EVAL_FLAG_COMPILE_ONLY) as i32,
                );
                if qjs::JS_IsException(compiled) {
                    return Err(rquickjs::Error::Exception);
                }
                let mut size = 0;
                let written = qjs::JS_WriteObject(
                    raw,
                    &mut size,
                    compiled,
                    (qjs::JS_WRITE_OBJ_BYTECODE
                        | qjs::JS_WRITE_OBJ_STRIP_SOURCE
                        | qjs::JS_WRITE_OBJ_STRIP_DEBUG) as i32,
                );
                qjs::JS_FreeValue(raw, compiled);
                if written.is_null() {
                    return Err(rquickjs::Error::Exception);
                }
                let copy = std::slice::from_raw_parts(written, size as usize).to_vec();
                qjs::js_free(raw, written.cast());
                copy
            };
            if let Some(file) = &cached {
                let _ = std::fs::create_dir_all(file.parent().unwrap_or(std::path::Path::new(".")));
                // Whole or not at all: a crash or a second instance writing
                // the same file leaves either nothing or the old file.
                let partial = file.with_extension(format!("part-{}", std::process::id()));
                if std::fs::write(&partial, seal(&bytes)).is_ok() {
                    let _ = std::fs::rename(&partial, file);
                }
                let _ = std::fs::remove_file(&partial);
            }
            bytes
        }
    };
    // SAFETY: as above; `bytes` outlives the read.
    unsafe {
        let function = qjs::JS_ReadObject(
            raw,
            bytes.as_ptr(),
            bytes.len() as _,
            qjs::JS_READ_OBJ_BYTECODE as i32,
        );
        drop(bytes);
        if qjs::JS_IsException(function) {
            if was_cached {
                qjs::JS_FreeValue(raw, qjs::JS_GetException(raw));
                if let Some(file) = &cached {
                    let _ = std::fs::remove_file(file);
                }
                return eval_stripped_with(ctx, code, false);
            }
            return Err(rquickjs::Error::Exception);
        }
        let result = qjs::JS_EvalFunction(raw, function);
        let failed = qjs::JS_IsException(result);
        qjs::JS_FreeValue(raw, result);
        if failed {
            Err(rquickjs::Error::Exception)
        } else {
            Ok(())
        }
    }
}

fn fetch_file<'js>(ctx: Ctx<'js>, url: String) -> rquickjs::Result<rquickjs::Object<'js>> {
    let out = rquickjs::Object::new(ctx.clone())?;
    let (status, mime, body): (u16, String, Vec<u8>) = if let Some(data) = url.strip_prefix("data:")
    {
        let head = data.split(',').next().unwrap_or("");
        let mime = head
            .split(';')
            .next()
            .filter(|m| !m.is_empty())
            .unwrap_or("text/plain")
            .to_string();
        (200, mime, crate::net::data_url(&url).unwrap_or_default())
    } else if url.starts_with("http://") || url.starts_with("https://") {
        (0, String::new(), Vec::new())
    } else {
        let root = with_doc(|doc| doc.root.clone()).unwrap_or_default();
        let path = url
            .split("://")
            .last()
            .unwrap_or(&url)
            .trim_start_matches("app")
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .to_string();
        let path = if path.starts_with('/') {
            path
        } else {
            format!("/{path}")
        };
        match path.strip_prefix(rustx_runtime::files::PATH) {
            Some(rest) => {
                let answer = rustx_runtime::files::serve(rest, None, false);
                (answer.status, answer.mime.to_string(), answer.body)
            }
            None => {
                let served = rustx_runtime::assets::serve(&root, &path);
                (served.status, served.mime.to_string(), served.body)
            }
        }
    };
    out.set("status", status)?;
    out.set("mime", mime)?;
    out.set("body", rquickjs::ArrayBuffer::new(ctx.clone(), body)?)?;
    Ok(out)
}

/// `getImageData`: what the canvas shows now, straight-alpha RGBA.
fn canvas_read<'js>(
    ctx: Ctx<'js>,
    id: f64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> rquickjs::Result<rquickjs::ArrayBuffer<'js>> {
    let (w, h) = (w.max(0.0) as u32, h.max(0.0) as u32);
    let pixels = with_doc(|doc| {
        node_of(doc, id)
            .map(|n| crate::canvas::read(&doc.html.inner(), n, x as i64, y as i64, w, h))
    })
    .flatten()
    .unwrap_or_else(|| vec![0; (w as usize) * (h as usize) * 4]);
    rquickjs::ArrayBuffer::new(ctx, pixels)
}

/// The canvas's pixels as a PNG file (`toDataURL`, `toBlob`).
/// A canvas with nothing drawn yet is `width` × `height` transparent pixels.
fn canvas_png<'js>(
    ctx: Ctx<'js>,
    id: f64,
    width: f64,
    height: f64,
) -> rquickjs::Result<rquickjs::ArrayBuffer<'js>> {
    let (bw, bh) = (
        width.clamp(1.0, 4096.0) as u32,
        height.clamp(1.0, 4096.0) as u32,
    );
    let file = with_doc(|doc| {
        let inner = doc.html.inner();
        let drawn = node_of(doc, id).and_then(|node| {
            let (w, h) = crate::canvas::size_of(&inner, node)?;
            Some((w, h, crate::canvas::read(&inner, node, 0, 0, w, h)))
        });
        let (w, h, pixels) = drawn.unwrap_or((bw, bh, vec![0; (bw * bh * 4) as usize]));
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .ok()?
            .write_image_data(&pixels)
            .ok()?;
        Some(file)
    })
    .flatten()
    .unwrap_or_default();
    rquickjs::ArrayBuffer::new(ctx, file)
}

fn bridge<'js>(ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
    ctx.globals().get("__rustx_js")
}

fn read_dropped<'js>(
    ctx: Ctx<'js>,
    path: String,
) -> rquickjs::Result<Option<rquickjs::ArrayBuffer<'js>>> {
    crate::events::read_dropped(&path)
        .map(|b| rquickjs::ArrayBuffer::new(ctx, b))
        .transpose()
}

pub(crate) fn node_of(doc: &NativeDoc, id: f64) -> Option<blitz_dom::NodeId> {
    doc.ids.get(&(id as u64)).copied()
}

/// The byte of a text node's content at a UTF-16 offset (what JavaScript
/// counts in); 0 for a node that is not text.
fn byte_in(doc: &blitz_dom::BaseDocument, node: blitz_dom::NodeId, units: f64) -> usize {
    let Some(text) = doc.get_node(node).and_then(|n| n.text_data()) else {
        return 0;
    };
    let mut left = units.max(0.0) as usize;
    text.content
        .char_indices()
        .find(|(_, c)| {
            let here = left == 0;
            left = left.saturating_sub(c.len_utf16());
            here
        })
        .map_or(text.content.len(), |(at, _)| at)
}

/// The UTF-16 offset of a byte of a text node's content.
fn units_in(doc: &blitz_dom::BaseDocument, node: blitz_dom::NodeId, byte: usize) -> Option<f64> {
    let content = &doc.get_node(node)?.text_data()?.content;
    Some(content.get(..byte)?.encode_utf16().count() as f64)
}

fn install_host(ctx: &Ctx<'_>) -> rquickjs::Result<()> {
    let host = Object::new(ctx.clone())?;
    host.set(
        "apply",
        Function::new(ctx.clone(), |batch: String| {
            if let Ok(Json::Array(ops)) = serde_json::from_str::<Json>(&batch) {
                with_doc(|doc| doc.apply(&ops));
            }
        })?,
    )?;
    host.set(
        "rect",
        Function::new(ctx.clone(), |id: f64| -> String {
            with_doc(|doc| {
                let node = node_of(doc, id)?;
                let mut inner = doc.html.inner_mut();
                forced(|| inner.resolve_at_frame_time());
                let r = inner.get_client_bounding_rect(node)?;
                Some(format!("[{},{},{},{}]", r.x, r.y, r.width, r.height))
            })
            .flatten()
            .unwrap_or_else(|| "[0,0,0,0]".into())
        })?,
    )?;
    // CSSOM's `offsetLeft`/`offsetTop`/`offsetWidth`/`offsetHeight`, against
    // the `offsetParent`, and that parent's id (-1: none). Radix's Select
    // lines its list up from them.
    host.set(
        "offset",
        Function::new(ctx.clone(), |id: f64| -> Vec<f64> {
            with_doc(|doc| {
                let node = node_of(doc, id)?;
                let parent = {
                    let mut inner = doc.html.inner_mut();
                    forced(|| inner.resolve_at_frame_time());
                    let r = inner.offset_rect(node)?;
                    let parent = inner.get_node(node)?.offset_parent().map(|p| p.id);
                    (r, parent)
                };
                let (r, parent) = parent;
                let parent = parent.map_or(-1.0, |p| doc.adopt_node(p) as f64);
                Some(vec![r.x, r.y, r.width, r.height, parent])
            })
            .flatten()
            .unwrap_or_else(|| vec![0.0, 0.0, 0.0, 0.0, -1.0])
        })?,
    )?;
    // Many boxes with one layout: `[x, y, w, h, ...]` for each id, in order
    // (what observers read each frame).
    host.set(
        "rects",
        Function::new(ctx.clone(), |ids: Vec<f64>| -> Vec<f64> {
            with_doc(|doc| {
                let nodes: Vec<_> = ids.iter().map(|id| node_of(doc, *id)).collect();
                let mut inner = doc.html.inner_mut();
                forced(|| inner.resolve_at_frame_time());
                let mut out = Vec::with_capacity(ids.len() * 4);
                for node in nodes {
                    match node.and_then(|n| inner.get_client_bounding_rect(n)) {
                        Some(r) => out.extend([r.x, r.y, r.width, r.height]),
                        None => out.extend([0.0; 4]),
                    }
                }
                out
            })
            .unwrap_or_default()
        })?,
    )?;
    // Scrolling: `id < 0` is the viewport (`window.scrollX`, `scrollTo`).
    host.set(
        "metrics",
        Function::new(ctx.clone(), |id: f64| -> String {
            with_doc(|doc| {
                let mut inner = doc.html.inner_mut();
                forced(|| inner.resolve_at_frame_time());
                let root = inner.try_root_element().map(|r| r.id);
                let node = if id < 0.0 {
                    root?
                } else {
                    doc.ids.get(&(id as u64)).copied()?
                };
                let n = inner.get_node(node)?;
                let offset = if Some(node) == root {
                    inner.viewport_scroll()
                } else {
                    *n.scroll_offset()
                };
                Some(format!(
                    "[{},{},{},{},{},{}]",
                    offset.x,
                    offset.y,
                    n.scroll_width(),
                    n.scroll_height(),
                    n.client_width(),
                    n.client_height()
                ))
            })
            .flatten()
            .unwrap_or_else(|| "[0,0,0,0,0,0]".into())
        })?,
    )?;
    host.set(
        "scroll",
        Function::new(
            ctx.clone(),
            |id: f64, x: f64, y: f64, by: bool, smooth: bool| {
                with_doc(|doc| {
                    let mut inner = doc.html.inner_mut();
                    let node = if id < 0.0 {
                        inner.try_root_element().map(|r| r.id)
                    } else {
                        doc.ids.get(&(id as u64)).copied()
                    };
                    let Some(node) = node else { return };
                    let behavior = if smooth {
                        ScrollBehavior::Smooth
                    } else {
                        ScrollBehavior::Auto
                    };
                    if by {
                        inner.scroll_by(node, x, y, behavior);
                    } else {
                        inner.scroll_to(node, x, y, behavior);
                    }
                });
            },
        )?,
    )?;
    host.set(
        "scrollIntoView",
        Function::new(
            ctx.clone(),
            |id: f64, block: String, inline: String, smooth: bool| {
                let position = |p: &str, default| match p {
                    "start" => ScrollLogicalPosition::Start,
                    "center" => ScrollLogicalPosition::Center,
                    "end" => ScrollLogicalPosition::End,
                    "nearest" => ScrollLogicalPosition::Nearest,
                    _ => default,
                };
                with_doc(|doc| {
                    let Some(node) = doc.ids.get(&(id as u64)).copied() else {
                        return;
                    };
                    let mut inner = doc.html.inner_mut();
                    forced(|| inner.resolve_at_frame_time());
                    let behavior = if smooth {
                        ScrollBehavior::Smooth
                    } else {
                        ScrollBehavior::Auto
                    };
                    inner.scroll_into_view(
                        node,
                        behavior,
                        position(&block, ScrollLogicalPosition::Start),
                        position(&inline, ScrollLogicalPosition::Nearest),
                    );
                });
            },
        )?,
    )?;
    // A canvas's drawing since it was last cleared whole: painted, then shown.
    host.set(
        "canvas",
        Function::new(
            ctx.clone(),
            |id: f64,
             width: f64,
             height: f64,
             ops: String,
             sources: rquickjs::prelude::Opt<rquickjs::Array<'_>>| {
                let Ok(Json::Array(ops)) = serde_json::from_str::<Json>(&ops) else {
                    return;
                };
                let (w, h) = (width.max(1.0) as u32, height.max(1.0) as u32);
                // Each source: a node id (an <img> or canvas) or {w, h, data}.
                let mut list: Vec<Option<crate::canvas::Source>> = Vec::new();
                if let Some(sources) = sources.0 {
                    for item in sources.iter::<rquickjs::Value<'_>>().flatten() {
                        if let Some(node) = item.as_number() {
                            list.push(
                                with_doc(|doc| {
                                    node_of(doc, node).and_then(|n| {
                                        crate::canvas::source_of(&doc.html.inner(), n)
                                    })
                                })
                                .flatten(),
                            );
                        } else if let Some(obj) = item.as_object() {
                            let sw: u32 = obj.get("w").unwrap_or(0);
                            let sh: u32 = obj.get("h").unwrap_or(0);
                            let data = obj
                                .get::<_, rquickjs::Object<'_>>("data")
                                .ok()
                                .and_then(rquickjs::ArrayBuffer::from_object)
                                .and_then(|b| {
                                    // SAFETY: copied at once on the thread that owns the buffer, before any JavaScript runs.
                                    unsafe { b.as_bytes() }.map(<[u8]>::to_vec)
                                });
                            list.push(
                                data.filter(|d| {
                                    d.len() >= (sw as usize) * (sh as usize) * 4 && sw > 0 && sh > 0
                                })
                                .map(|d| crate::canvas::Source {
                                    width: sw,
                                    height: sh,
                                    rgba: std::sync::Arc::new(d),
                                }),
                            );
                        } else {
                            list.push(None);
                        }
                    }
                }
                let pixels = crate::canvas::paint(w, h, &ops, &list);
                with_doc(|doc| {
                    if let Some(node) = doc.ids.get(&(id as u64)).copied() {
                        crate::canvas::show(&mut doc.html.inner_mut(), node, w, h, pixels);
                    }
                });
            },
        )?,
    )?;
    host.set(
        "imageSize",
        Function::new(ctx.clone(), |id: f64| -> Vec<u32> {
            with_doc(|doc| {
                node_of(doc, id).and_then(|n| crate::canvas::size_of(&doc.html.inner(), n))
            })
            .flatten()
            .map(|(w, h)| vec![w, h])
            .unwrap_or_default()
        })?,
    )?;
    host.set("canvasRead", Function::new(ctx.clone(), canvas_read)?)?;
    host.set("canvasPng", Function::new(ctx.clone(), canvas_png)?)?;
    host.set(
        "focus",
        Function::new(ctx.clone(), |id: f64| {
            with_doc(|doc| {
                if let Some(node) = node_of(doc, id) {
                    doc.html.inner_mut().set_focus_to(node);
                }
            });
        })?,
    )?;
    host.set(
        "blur",
        Function::new(ctx.clone(), |id: f64| {
            with_doc(|doc| {
                let node = node_of(doc, id);
                let mut inner = doc.html.inner_mut();
                if node.is_some() && inner.get_focussed_node_id() == node {
                    inner.clear_focus();
                }
            });
        })?,
    )?;
    host.set(
        "computed",
        Function::new(ctx.clone(), |id: f64, property: String| -> String {
            with_doc(|doc| {
                let node = node_of(doc, id)?;
                let mut inner = doc.html.inner_mut();
                forced(|| inner.resolve_at_frame_time());
                Some(inner.resolved_style_value(node, &property))
            })
            .flatten()
            .unwrap_or_default()
        })?,
    )?;
    host.set(
        "supports",
        Function::new(ctx.clone(), |condition: String| -> bool {
            with_doc(|doc| doc.html.inner().css_supports_condition(&condition)).unwrap_or(false)
        })?,
    )?;
    host.set("now", Function::new(ctx.clone(), now_ms)?)?;
    host.set("wake", Function::new(ctx.clone(), wake_in)?)?;
    host.set(
        "log",
        Function::new(ctx.clone(), |level: String, text: String| {
            if level == "error" {
                crate::headless::failed(format_args!("console.error: {text}"));
            } else if level != "log" && level != "info"
                || std::env::var_os("RUSTX_JS_LOG").is_some()
            {
                eprintln!("js {level}: {text}");
            }
        })?,
    )?;
    host.set(
        "callback",
        Function::new(ctx.clone(), |id: f64, args: String| -> String {
            let args = serde_json::from_str(&args).unwrap_or(Json::Null);
            rustx_runtime::engine::callback(id as u64, &args);
            "null".into()
        })?,
    )?;
    host.set(
        "listen",
        Function::new(ctx.clone(), |kind: String| {
            with_doc(|doc| doc.js_types.insert(kind));
        })?,
    )?;
    host.set(
        "text",
        Function::new(ctx.clone(), |id: f64| -> String {
            with_doc(|doc| {
                let node = node_of(doc, id)?;
                let inner = doc.html.inner();
                Some(inner.get_node(node)?.text_content())
            })
            .flatten()
            .unwrap_or_default()
        })?,
    )?;
    host.set(
        "tag",
        Function::new(ctx.clone(), |id: f64| -> String {
            with_doc(|doc| {
                let node = node_of(doc, id)?;
                let inner = doc.html.inner();
                Some(inner.get_node(node)?.element_data()?.name.local.to_string())
            })
            .flatten()
            .unwrap_or_default()
        })?,
    )?;
    host.set(
        "find",
        Function::new(ctx.clone(), |tag: String| -> f64 {
            with_doc(|doc| doc.adopt_tag(&tag))
                .flatten()
                .map_or(-1.0, |id| id as f64)
        })?,
    )?;
    host.set(
        "load",
        Function::new(ctx.clone(), |src: String| -> Option<String> {
            let root = with_doc(|doc| doc.root.clone())?;
            let path = src
                .split("://")
                .last()
                .unwrap_or(&src)
                .trim_start_matches("app")
                .to_string();
            let served = rustx_runtime::assets::serve(&root, &path);
            (served.status == 200).then(|| String::from_utf8_lossy(&served.body).into_owned())
        })?,
    )?;
    host.set(
        "viewport",
        Function::new(ctx.clone(), || -> Vec<f64> {
            with_doc(|doc| {
                let inner = doc.html.inner();
                let v = inner.viewport();
                let scale = (v.hidpi_scale * v.zoom).max(0.01) as f64;
                vec![
                    v.window_size.0 as f64 / scale,
                    v.window_size.1 as f64 / scale,
                ]
            })
            .unwrap_or_else(|| vec![1024.0, 768.0])
        })?,
    )?;
    // `fetch` of the application's own files and of `data:` URLs.
    host.set("fetch", Function::new(ctx.clone(), fetch_file)?)?;
    // The document as Blitz holds it, `.rsx` nodes included: matches of a
    // selector (in the document, or under a node), null when Stylo cannot
    // parse it.
    host.set(
        "queryAll",
        Function::new(
            ctx.clone(),
            |root: f64, selector: String| -> Option<Vec<f64>> {
                with_doc(|doc| {
                    let found: Vec<blitz_dom::NodeId> = {
                        let inner = doc.html.inner();
                        let r = if root < 0.0 {
                            inner.query_selector_all(&selector)
                        } else {
                            inner.query_selector_all_in(node_of(doc, root)?, &selector)
                        };
                        r.ok()?.to_vec()
                    };
                    Some(
                        found
                            .into_iter()
                            .map(|n| doc.adopt_node(n) as f64)
                            .collect(),
                    )
                })
                .flatten()
            },
        )?,
    )?;
    host.set(
        "attr",
        Function::new(ctx.clone(), |id: f64, name: String| -> Option<String> {
            with_doc(|doc| {
                let node = node_of(doc, id)?;
                let inner = doc.html.inner();
                let el = inner.get_node(node)?.element_data()?;
                el.attrs()
                    .iter()
                    .find(|a| &*a.name.local == name.as_str())
                    .map(|a| a.value.to_string())
            })
            .flatten()
        })?,
    )?;
    host.set(
        "attrNames",
        Function::new(ctx.clone(), |id: f64| -> Vec<String> {
            with_doc(|doc| {
                let node = node_of(doc, id)?;
                let inner = doc.html.inner();
                Some(
                    inner
                        .get_node(node)?
                        .element_data()?
                        .attrs()
                        .iter()
                        .map(|a| a.name.local.to_string())
                        .collect(),
                )
            })
            .flatten()
            .unwrap_or_default()
        })?,
    )?;
    // A node's parent (-1 for none), its element children.
    host.set(
        "parentOf",
        Function::new(ctx.clone(), |id: f64| -> f64 {
            with_doc(|doc| {
                let node = node_of(doc, id)?;
                let parent = doc.html.inner().get_node(node)?.parent?;
                let is_element = doc.html.inner().get_node(parent)?.element_data().is_some();
                is_element.then(|| doc.adopt_node(parent) as f64)
            })
            .flatten()
            .unwrap_or(-1.0)
        })?,
    )?;
    host.set(
        "childrenOf",
        Function::new(ctx.clone(), |id: f64| -> Vec<f64> {
            with_doc(|doc| {
                let node = node_of(doc, id)?;
                let kids: Vec<blitz_dom::NodeId> = {
                    let inner = doc.html.inner();
                    let n = inner.get_node(node)?;
                    n.children
                        .iter()
                        .copied()
                        .filter(|c| {
                            inner
                                .get_node(*c)
                                .is_some_and(|c| c.element_data().is_some())
                        })
                        .collect()
                };
                Some(kids.into_iter().map(|c| doc.adopt_node(c) as f64).collect())
            })
            .flatten()
            .unwrap_or_default()
        })?,
    )?;
    host.set(
        "familyOf",
        // Every child of a node, in order, as JSON: the number the page
        // knows an element by, or `[number, text]` for a text node.
        Function::new(ctx.clone(), |id: f64| -> String {
            with_doc(|doc| {
                let node = node_of(doc, id)?;
                let kids: Vec<(blitz_dom::NodeId, bool, Option<String>)> = {
                    let inner = doc.html.inner();
                    inner
                        .get_node(node)?
                        .children
                        .iter()
                        .filter_map(|c| {
                            let n = inner.get_node(*c)?;
                            if n.element_data().is_some() {
                                Some((*c, true, None))
                            } else if n.is_text_node() {
                                Some((*c, false, Some(n.text_content())))
                            } else {
                                None
                            }
                        })
                        .collect()
                };
                let out: Vec<serde_json::Value> = kids
                    .into_iter()
                    .map(|(c, element, text)| match element {
                        true => serde_json::json!(doc.adopt_node(c)),
                        false => serde_json::json!([doc.adopt_node(c), text.unwrap_or_default()]),
                    })
                    .collect();
                Some(serde_json::Value::Array(out).to_string())
            })
            .flatten()
            .unwrap_or_else(|| "[]".into())
        })?,
    )?;
    host.set(
        "fieldValue",
        Function::new(ctx.clone(), |id: f64| -> Option<String> {
            with_doc(|doc| {
                let node = node_of(doc, id)?;
                crate::apply::field_value(&doc.html.inner(), node)
            })
            .flatten()
        })?,
    )?;
    // A script dispatched an event on a node of the `.rsx`: its handlers
    // run (`NativeDoc::fire_from_script`).
    host.set(
        "fireRust",
        Function::new(
            ctx.clone(),
            |id: f64, kind: String, bubbles: bool, record: String| {
                // Run now, as a browser runs every listener inside
                // `dispatchEvent`: a click dispatched next must find what this
                // handler wrote.
                let fired = with_doc(|doc| {
                    let node = node_of(doc, id)?;
                    let record = serde_json::from_str::<Json>(&record)
                        .unwrap_or_else(|_| serde_json::json!({}));
                    doc.fire_from_script(node, &kind, bubbles, record);
                    let fired = std::mem::take(&mut doc.fired);
                    Some(crate::events::route(doc, fired))
                })
                .flatten()
                .unwrap_or_default();
                crate::events::send(fired);
            },
        )?,
    )?;
    // `elementFromPoint` and drag targets: the nodes the page knows, from
    // the one under the point to the root.
    host.set(
        "hit",
        Function::new(ctx.clone(), |x: f64, y: f64| -> Vec<f64> {
            with_doc(|doc| {
                forced(|| doc.html.inner_mut().resolve_at_frame_time());
                let inner = doc.html.inner();
                let mut out = Vec::new();
                let mut node = inner.hit(x as f32, y as f32).map(|h| h.node_id);
                while let Some(id) = node {
                    if let Some(rid) = doc.rids.get(&id) {
                        out.push(*rid as f64);
                    }
                    node = inner.get_node(id).and_then(|n| n.parent);
                }
                out
            })
            .unwrap_or_default()
        })?,
    )?;
    // Editing a `contenteditable`: the text position under a point,
    // `[text node, UTF-16 offset]`, and the caret before a position,
    // `[x, y, height]` in client coordinates. Empty when there is none.
    host.set(
        "caretAt",
        Function::new(ctx.clone(), |x: f64, y: f64| -> Vec<f64> {
            with_doc(|doc| {
                forced(|| doc.html.inner_mut().resolve_at_frame_time());
                let inner = doc.html.inner();
                let (text, byte) = inner.caret_position_from_point(x as f32, y as f32)?;
                Some(vec![
                    *doc.rids.get(&text)? as f64,
                    units_in(&inner, text, byte)?,
                ])
            })
            .flatten()
            .unwrap_or_default()
        })?,
    )?;
    host.set(
        "caretRect",
        Function::new(ctx.clone(), |id: f64, units: f64| -> Vec<f64> {
            with_doc(|doc| {
                let node = node_of(doc, id)?;
                forced(|| doc.html.inner_mut().resolve_at_frame_time());
                let inner = doc.html.inner();
                let byte = byte_in(&inner, node, units);
                let (x, y, height) = inner.caret_rect(node, byte)?;
                Some(vec![x, y, height])
            })
            .flatten()
            .unwrap_or_default()
        })?,
    )?;
    // The drawn selection, as `[anchor, offset, focus, offset]` (text nodes,
    // UTF-16 offsets): what a drag of the mouse selected. Empty when none.
    host.set(
        "textSelection",
        Function::new(ctx.clone(), || -> Vec<f64> {
            with_doc(|doc| {
                let inner = doc.html.inner();
                let ((a, ab), (f, fb)) = inner.text_selection_positions()?;
                Some(vec![
                    *doc.rids.get(&a)? as f64,
                    units_in(&inner, a, ab)?,
                    *doc.rids.get(&f)? as f64,
                    units_in(&inner, f, fb)?,
                ])
            })
            .flatten()
            .unwrap_or_default()
        })?,
    )?;
    // Draw the page's selection: `select(anchor, offset, focus, offset)`, or
    // `select()` to draw none.
    host.set(
        "select",
        Function::new(ctx.clone(), |ends: rquickjs::function::Rest<f64>| {
            with_doc(|doc| {
                let ends = match ends.0.as_slice() {
                    [a, ab, f, fb] => {
                        node_of(doc, *a)
                            .zip(node_of(doc, *f))
                            .map(|(a_node, f_node)| {
                                forced(|| doc.html.inner_mut().resolve_at_frame_time());
                                let inner = doc.html.inner();
                                (
                                    (a_node, byte_in(&inner, a_node, *ab)),
                                    (f_node, byte_in(&inner, f_node, *fb)),
                                )
                            })
                    }
                    _ => None,
                };
                doc.html.inner_mut().select_text_nodes(ends);
            });
        })?,
    )?;
    // A dropped file's bytes (`File.arrayBuffer()` ...): only files the
    // person dropped on the window.
    host.set("readDropped", Function::new(ctx.clone(), read_dropped)?)?;
    // `crypto.getRandomValues`: bytes from the system's random source.
    host.set(
        "randomBytes",
        Function::new(ctx.clone(), |n: usize| -> Option<Vec<u8>> {
            let mut bytes = vec![0u8; n.min(65536)];
            getrandom::fill(&mut bytes).ok()?;
            Some(bytes)
        })?,
    )?;
    // `<input type=file>`: the system's file dialog, while the page waits,
    // as a browser's. The files chosen become readable (`readDropped`).
    host.set(
        "pickFiles",
        Function::new(ctx.clone(), |many: bool, accept: String| -> String {
            let extensions = crate::events::accepted_extensions(&accept);
            let mut ask = rustx_os::dialog::Ask::new("");
            if !extensions.is_empty() {
                ask = ask.filter("Files", extensions);
            }
            if many {
                ask = ask.many();
            }
            let chosen = rustx_os::dialog::open(ask).unwrap_or_default();
            let files: Vec<_> = chosen
                .iter()
                .map(|p| crate::events::given_file(p))
                .collect();
            serde_json::Value::from(files).to_string()
        })?,
    )?;
    // `navigator.clipboard`: the system's clipboard (rustx-os).
    host.set(
        "clipboardText",
        Function::new(ctx.clone(), || -> Option<String> {
            rustx_os::clipboard::text().ok()
        })?,
    )?;
    host.set(
        "setClipboardText",
        Function::new(ctx.clone(), |text: String| -> bool {
            rustx_os::clipboard::set_text(&text).is_ok()
        })?,
    )?;
    // `localStorage`: one JSON file in the application's data folder, read
    // once, and written a moment after a burst of changes (and at exit).
    host.set(
        "storageLoad",
        Function::new(ctx.clone(), || -> String {
            rustx_os::data::read_text(&app(), STORAGE_FILE)
                .ok()
                .flatten()
                .unwrap_or_else(|| "{}".into())
        })?,
    )?;
    host.set(
        "storageSave",
        Function::new(ctx.clone(), |text: String| storage().save(text))?,
    )?;
    // Canvas `measureText`: width, ascent, descent of the text in a CSS font.
    host.set(
        "measureText",
        Function::new(ctx.clone(), |font: String, text: String| -> Vec<f64> {
            let layout = crate::text::layout(&text, &crate::text::Font::parse(&font), 1.0, None);
            let (ascent, descent, _) = crate::text::metrics(&layout);
            vec![layout.width() as f64, ascent as f64, descent as f64]
        })?,
    )?;
    // `prefers-color-scheme`: the desktop's (the freedesktop portal's
    // `color-scheme`, else GTK's theme name), read once.
    host.set("prefersDark", Function::new(ctx.clone(), prefers_dark)?)?;
    host.set(
        "native",
        Function::new(ctx.clone(), |name: String, args: String| -> String {
            let args = serde_json::from_str(&args).unwrap_or(Json::Null);
            rustx_runtime::engine::call_native(&name, &args).to_string()
        })?,
    )?;
    host.set(
        "run",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'_>, code: String| -> rquickjs::Result<()> { eval_stripped(&ctx, &code) },
        )?,
    )?;
    host.set(
        "ipc",
        Function::new(ctx.clone(), |message: String| {
            rustx_runtime::engine::page_message(&message)
        })?,
    )?;
    #[cfg(feature = "webgl")]
    crate::webgl::install(ctx, &host)?;
    #[cfg(feature = "audio")]
    crate::audio::install(ctx, &host)?;
    crate::usermedia::install(ctx, &host)?;
    #[cfg(all(feature = "media", not(windows)))]
    crate::media::install(ctx, &host)?;
    // Every host function but the reads below may change the document: it
    // marks the layout stale, so the next read resolves again (`forced`).
    let stale = Function::new(ctx.clone(), || CLEAN.with(|c| c.set(false)))?;
    let wrap: Function = ctx.eval(
        r#"(host, stale) => {
            const reads = new Set(["rect", "offset", "rects", "metrics", "computed", "supports", "now", "wake", "log", "text", "tag", "find", "viewport", "queryAll", "attr", "attrNames", "parentOf", "childrenOf", "familyOf", "fieldValue", "hit", "caretAt", "caretRect", "textSelection", "imageSize", "canvasRead", "canvasPng", "measureText", "prefersDark", "clipboardText", "storageLoad", "readDropped", "randomBytes"]);
            for (const name of Object.keys(host)) {
                const f = host[name];
                if (typeof f !== "function" || reads.has(name)) continue;
                host[name] = function (...args) { stale(); try { return f.apply(this, args); } finally { stale(); } };
            }
        }"#,
    )?;
    wrap.call::<_, ()>((host.clone(), stale))?;
    ctx.globals().set("__host", host)?;
    Ok(())
}

/// A console for a running window, for whoever develops it: with
/// `RUSTX_PROBE_DIR=<folder>`, a file `in.js` written there is taken (and
/// removed), its expression evaluated in the page, and the answer printed on
/// stderr as `js warn: = …`. Looked at three times a second by a thread of its
/// own, and only when the variable is set: nothing otherwise.
fn probe() {
    let Some(dir) = std::env::var_os("RUSTX_PROBE_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    let _ = std::thread::Builder::new().name("rustx-probe".into()).spawn(move || {
        let file = dir.join("in.js");
        loop {
            std::thread::sleep(std::time::Duration::from_millis(300));
            let Ok(code) = std::fs::read_to_string(&file) else { continue };
            let _ = std::fs::remove_file(&file);
            let code = serde_json::to_string(code.trim()).unwrap_or_default();
            queue(format!(
                "try {{ console.warn('= ' + String((0, eval)({code}))) }} catch (e) {{ console.warn('= threw ' + e) }}"
            ));
            rustx_runtime::host::wake();
        }
    });
}

/// Writes that may wait a moment: the last of a burst is the one written,
/// by a thread of its own, and whatever waits is written at exit.
///
/// `setItem` wrote the whole `localStorage` file on the window's thread at
/// every call: a loop of a thousand `setItem`s was a thousand file writes.
pub(crate) struct Debounced {
    pending: Mutex<Option<String>>,
    changed: std::sync::Condvar,
    /// Held across a take and its write, so an older text never lands
    /// after a newer one.
    writing: Mutex<()>,
    write: fn(&str),
    delay: Duration,
}

impl Debounced {
    pub(crate) fn new(write: fn(&str), delay: Duration) -> &'static Debounced {
        let me: &'static Debounced = Box::leak(Box::new(Debounced {
            pending: Mutex::new(None),
            changed: std::sync::Condvar::new(),
            writing: Mutex::new(()),
            write,
            delay,
        }));
        let _ = std::thread::Builder::new()
            .name("rustx-storage".into())
            .spawn(move || me.run());
        me
    }

    pub(crate) fn save(&self, text: String) {
        *self.pending.lock().unwrap_or_else(|p| p.into_inner()) = Some(text);
        self.changed.notify_one();
    }

    /// Write what waits, now.
    pub(crate) fn flush(&self) {
        let _writing = self.writing.lock().unwrap_or_else(|p| p.into_inner());
        let text = self
            .pending
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        if let Some(text) = text {
            (self.write)(&text);
        }
    }

    fn run(&self) {
        loop {
            {
                let mut pending = self.pending.lock().unwrap_or_else(|p| p.into_inner());
                while pending.is_none() {
                    pending = self
                        .changed
                        .wait(pending)
                        .unwrap_or_else(|p| p.into_inner());
                }
            }
            std::thread::sleep(self.delay);
            self.flush();
        }
    }
}

fn storage() -> &'static Debounced {
    static STORAGE: std::sync::OnceLock<&'static Debounced> = std::sync::OnceLock::new();
    STORAGE.get_or_init(|| {
        extern "C" fn at_exit() {
            if let Some(storage) = STORAGE.get() {
                storage.flush();
            }
        }
        // `std::process::exit` (and returning from `main`) runs these.
        unsafe { libc::atexit(at_exit) };
        Debounced::new(
            |text| {
                let _ = rustx_os::data::write_text(&app(), STORAGE_FILE, text);
            },
            Duration::from_millis(100),
        )
    })
}

#[cfg(test)]
mod storage_tests {
    use super::Debounced;
    use std::sync::Mutex;
    use std::time::Duration;

    static WRITTEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
    fn write(text: &str) {
        WRITTEN.lock().unwrap().push(text.to_string());
    }

    #[test]
    fn a_burst_of_saves_is_one_write_of_the_last_and_flush_writes_what_waits() {
        let storage = Debounced::new(write, Duration::from_millis(50));
        for n in 0..1000 {
            storage.save(format!("{{\"n\":\"{n}\"}}"));
        }
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(*WRITTEN.lock().unwrap(), vec![r#"{"n":"999"}"#.to_string()]);
        storage.save("last".into());
        storage.flush();
        assert_eq!(
            WRITTEN.lock().unwrap().last().map(String::as_str),
            Some("last")
        );
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(
            WRITTEN.lock().unwrap().len(),
            2,
            "nothing left to write twice"
        );
    }
}

#[cfg(test)]
mod timer_tests {
    use super::{Timer, sleep_until_due};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, Instant};

    static WOKEN: AtomicU32 = AtomicU32::new(0);
    fn wake() {
        WOKEN.fetch_add(1, Ordering::SeqCst);
    }

    /// One thread serves every deadline, the earliest first, and wakes
    /// once per deadline that came due.
    #[test]
    fn one_thread_wakes_at_each_earliest_deadline() {
        let timer: &'static Timer = Box::leak(Box::new(Timer {
            next: std::sync::Mutex::new(None),
            changed: std::sync::Condvar::new(),
        }));
        std::thread::spawn(move || sleep_until_due(timer, wake));
        for _ in 0..3 {
            let before = WOKEN.load(Ordering::SeqCst);
            *timer.next.lock().unwrap() = Some(Instant::now() + Duration::from_millis(20));
            timer.changed.notify_one();
            let asked = Instant::now();
            while WOKEN.load(Ordering::SeqCst) == before {
                assert!(asked.elapsed() < Duration::from_secs(2), "never woke");
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(asked.elapsed() >= Duration::from_millis(15), "woke early");
        }
    }
}

#[cfg(test)]
mod cache_tests {
    use super::{seal, unseal};

    #[test]
    fn a_cache_file_from_another_engine_build_is_compiled_again() {
        use super::{cache_file, eval_stripped};
        let dir = std::env::temp_dir().join(format!("rustx-js-cache-{}", std::process::id()));
        // SAFETY: only this test reads XDG_CACHE_HOME in this binary.
        unsafe { std::env::set_var("XDG_CACHE_HOME", &dir) };
        let code = format!("globalThis.__ok = 1; /* {} */", "x".repeat(70 * 1024));
        let file = cache_file(&code).unwrap();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        // Sealed, so it reaches `JS_ReadObject`, but not bytecode this
        // engine reads: what another QuickJS version left.
        std::fs::write(&file, seal(b"\x52not bytecode of this version")).unwrap();
        let rt = rquickjs::Runtime::new().unwrap();
        let cx = rquickjs::Context::full(&rt).unwrap();
        cx.with(|ctx| {
            eval_stripped(&ctx, &code).unwrap();
            assert_eq!(ctx.globals().get::<_, i32>("__ok").unwrap(), 1);
        });
        let fresh = std::fs::read(&file).unwrap();
        assert!(
            unseal(&fresh).is_some_and(|b| !b.starts_with(b"\x52not")),
            "rewritten"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_whole_cache_file_gives_its_bytecode_back() {
        let bytecode = b"\x05some bytecode".to_vec();
        assert_eq!(unseal(&seal(&bytecode)), Some(bytecode.as_slice()));
    }

    /// A crash during the write, a flipped byte, a file of the old format:
    /// none of them reaches `JS_ReadObject`.
    #[test]
    fn a_truncated_damaged_or_old_cache_file_is_refused() {
        let sealed = seal(b"\x05some bytecode");
        assert_eq!(unseal(&sealed[..sealed.len() - 1]), None, "truncated");
        let mut flipped = sealed.clone();
        *flipped.last_mut().unwrap() ^= 1;
        assert_eq!(unseal(&flipped), None, "damaged");
        assert_eq!(unseal(b"\x05some bytecode"), None, "no header");
        assert_eq!(unseal(&[]), None, "empty");
    }
}
