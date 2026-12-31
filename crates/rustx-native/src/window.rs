//! The window's controls (`rustx::window::*`) on the winit window.

use std::sync::Mutex;

use rustx_os::window::{Dressing, Order, Spread, Switchable};
use rustx_runtime::window::WindowOp;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize};
use winit::monitor::Fullscreen;
use winit::window::{Window, WindowLevel};

/// Asked from any thread, carried out on the loop's.
static QUEUE: Mutex<Vec<WindowOp>> = Mutex::new(Vec::new());

pub(crate) fn install() {
    rustx_runtime::engine::set_window_handler(|op| {
        QUEUE.lock().unwrap_or_else(|p| p.into_inner()).push(op);
        rustx_runtime::host::wake();
    });
}

/// What was asked of the window that only its engine can do.
#[derive(Default)]
pub(crate) struct Asked {
    /// `window::shut()`.
    pub(crate) close: bool,
    /// `window::print()`: the page is the engine's to paint.
    pub(crate) print: bool,
}

/// Carry out what was asked, and say what is left to the engine.
pub(crate) fn drain(w: &dyn Window) -> Asked {
    let ops = std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|p| p.into_inner()));
    let mut asked = Asked::default();
    for op in ops {
        if matches!(op, WindowOp::Print) {
            asked.print = true;
            continue;
        }
        asked.close |= apply(w, op);
    }
    asked
}

fn apply(w: &dyn Window, op: WindowOp) -> bool {
    let fullscreen = |on: bool| w.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
    let spread = |how: Spread| match how {
        Spread::Minimized => w.set_minimized(true),
        Spread::Maximized => {
            fullscreen(false);
            w.set_maximized(true)
        }
        Spread::Normal => {
            fullscreen(false);
            w.set_minimized(false);
            w.set_maximized(false)
        }
        Spread::Fullscreen => fullscreen(true),
    };
    match op {
        WindowOp::Title(t) => w.set_title(&t),
        WindowOp::Size(a, b) => {
            let _ = w.request_surface_size(LogicalSize::new(a, b).into());
        }
        WindowOp::Position(x, y) => w.set_outer_position(LogicalPosition::new(x, y).into()),
        WindowOp::MinSize(s) => {
            w.set_min_surface_size(s.map(|(a, b)| LogicalSize::new(a, b).into()))
        }
        WindowOp::MaxSize(s) => {
            w.set_max_surface_size(s.map(|(a, b)| LogicalSize::new(a, b).into()))
        }
        WindowOp::Resizable(r) => w.set_resizable(r),
        // Wayland gives no monitor position and places windows itself:
        // nothing to do there, as for `Position`.
        WindowOp::Center => {
            if let Some(monitor) = w.current_monitor()
                && let (Some(at), Some(mode)) = (monitor.position(), monitor.current_video_mode())
            {
                w.set_outer_position(centered(at, mode.size(), w.outer_size()).into());
            }
        }
        WindowOp::Focus => w.focus_window(),
        WindowOp::Visible(v) => w.set_visible(v),
        WindowOp::SkipTaskbar(skip) => {
            // Wayland has no protocol for it, and no handle to give.
            if let Some(pane) = crate::host::pane_of(w)
                && let Err(why) = rustx_os::window::skip_taskbar(pane, skip)
            {
                eprintln!("rustx: skip_taskbar: {why}");
            }
        }
        WindowOp::ClickThrough(through) => {
            let _ = w.set_cursor_hittest(!through);
        }
        WindowOp::Print => {} // painted by the engine: see `drain`
        WindowOp::Order(order) => match order {
            Order::Dress(d) => w.set_decorations(d == Dressing::System),
            Order::Spread(how) => spread(how),
            Order::Switch(Switchable::Maximized) => spread(if w.is_maximized() {
                Spread::Normal
            } else {
                Spread::Maximized
            }),
            Order::Switch(Switchable::Fullscreen) => fullscreen(w.fullscreen().is_none()),
            Order::OnTop(above) => w.set_window_level(if above {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            }),
            Order::Drag => {
                let _ = w.drag_window();
            }
            Order::Close => return true,
        },
    }
    false
}

/// Where a window of `outer` size sits in the middle of a monitor at `at`
/// of `size`, every number physical.
fn centered(
    at: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    outer: PhysicalSize<u32>,
) -> PhysicalPosition<i32> {
    let half = |whole: u32, part: u32| (i64::from(whole) - i64::from(part)) / 2;
    PhysicalPosition::new(
        at.x + half(size.width, outer.width) as i32,
        at.y + half(size.height, outer.height) as i32,
    )
}

/// The window's logo: `icon.png` at the top of the application's files, if
/// there is one (taskbar, Alt+Tab, title bar).
pub(crate) fn icon(root: &std::path::Path) -> Option<winit::icon::Icon> {
    let file = std::fs::File::open(root.join("icon.png")).ok()?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::GrayscaleAlpha => buf
            .chunks(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        _ => return None,
    };
    winit::icon::RgbaIcon::new(rgba, info.width, info.height)
        .ok()
        .map(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_centred_on_its_monitor_and_may_overhang_a_small_one() {
        let second = PhysicalPosition::new(1920, 0);
        assert_eq!(
            centered(
                second,
                PhysicalSize::new(2560, 1440),
                PhysicalSize::new(800, 600)
            ),
            PhysicalPosition::new(1920 + 880, 420)
        );
        assert_eq!(
            centered(
                PhysicalPosition::new(0, 0),
                PhysicalSize::new(800, 600),
                PhysicalSize::new(1000, 700)
            ),
            PhysicalPosition::new(-100, -50)
        );
    }
}
