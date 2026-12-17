//! `RUSTX_LATENCY_LOG=1`: one line per input that reached the screen, with
//! where its milliseconds went: the frame that ran its handlers, how long
//! the pacing held the paint, the raster, the present.
//!
//! The window's whole life is on one thread, so the record is a
//! thread-local; with the variable unset, an input costs one load of a
//! `OnceLock`.

use std::cell::RefCell;
use std::sync::OnceLock;
use std::time::Instant;

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("RUSTX_LATENCY_LOG").is_some())
}

/// The oldest input not yet on screen.
struct Pending {
    at: Instant,
    kind: &'static str,
    /// The rustx frame that ran after it (its handlers' writes applied).
    frame: Option<Instant>,
    /// When the pacing first held a paint back, and when the paint was taken.
    held: Option<Instant>,
    paint: Option<Instant>,
}

thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

/// A person did something (pointer, wheel, key).
pub(crate) fn input(kind: &'static str) {
    if !on() {
        return;
    }
    PENDING.with(|p| {
        let mut p = p.borrow_mut();
        // A press whose paint changed nothing is followed by its release,
        // which the line is for.
        if kind == "click" && p.as_ref().is_some_and(|p| p.kind == "press") {
            *p = None;
        }
        p.get_or_insert(Pending {
            at: Instant::now(),
            kind,
            frame: None,
            held: None,
            paint: None,
        });
    });
}

/// A rustx frame ran (`host::Shell::run_frame`).
pub(crate) fn frame_ran() {
    if !on() {
        return;
    }
    PENDING.with(|p| {
        if let Some(p) = p.borrow_mut().as_mut()
            && p.frame.is_none()
        {
            p.frame = Some(Instant::now());
        }
    });
}

/// A redraw was asked for and the pacing held it.
pub(crate) fn held() {
    if !on() {
        return;
    }
    PENDING.with(|p| {
        if let Some(p) = p.borrow_mut().as_mut()
            && p.paint.is_none()
            && p.held.is_none()
        {
            p.held = Some(Instant::now());
        }
    });
}

/// A paint begins (the latest one before the line is printed counts).
pub(crate) fn paint_begun() {
    if !on() {
        return;
    }
    PENDING.with(|p| {
        if let Some(p) = p.borrow_mut().as_mut() {
            p.paint = Some(Instant::now());
        }
    });
}

/// The paint is on its way to the screen: print the line, forget the input.
/// `raster_done` is when the pixels were ready, before `present`.
pub(crate) fn presented(raster_done: Instant, changed: bool) {
    if !on() {
        return;
    }
    let now = Instant::now();
    // A paint that changed nothing (Blitz repaints on a button's release,
    // before the handlers have run) does not end the wait: the line is for
    // the paint that showed the input's effect, or for none after 100 ms.
    let Some(p) = PENDING.with(|p| {
        let mut p = p.borrow_mut();
        let waited = p.as_ref()?.at.elapsed();
        if !changed && waited < std::time::Duration::from_millis(100) {
            return None;
        }
        p.take()
    }) else {
        return;
    };
    let ms = |from: Instant, to: Instant| to.saturating_duration_since(from).as_secs_f64() * 1000.0;
    let paint = p.paint.unwrap_or(raster_done);
    eprintln!(
        "rustx-native latency: {} {:.1} ms to the screen: frame {:.1} ms, held {:.1} ms, paint taken {:.1} ms, raster {:.1} ms, present {:.1} ms{}",
        p.kind,
        ms(p.at, now),
        p.frame.map_or(0.0, |f| ms(p.at, f)),
        p.held.map_or(0.0, |h| ms(h, paint)),
        ms(p.at, paint),
        ms(paint, raster_done),
        ms(raster_done, now),
        if changed { "" } else { " (no pixel changed)" }
    );
}
