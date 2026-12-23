//! The window's controls (`rustx::window::*`) on the winit window.

use std::sync::Mutex;

use rustx_os::window::{Dressing, Order, Spread, Switchable};
use rustx_runtime::window::WindowOp;
use winit::dpi::{LogicalPosition, LogicalSize};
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

/// Carry out what was asked. Returns whether the window was told to close.
pub(crate) fn drain(w: &dyn Window) -> bool {
    let ops = std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|p| p.into_inner()));
    let mut close = false;
    for op in ops {
        close |= apply(w, op);
    }
    close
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
        // shortcut: the compositor places new windows; centering by hand waits for a monitor API pass.
        WindowOp::Center => {}
        WindowOp::Focus => w.focus_window(),
        WindowOp::Visible(v) => w.set_visible(v),
        // shortcut: no portable winit call for these yet.
        WindowOp::SkipTaskbar(_) => {}
        WindowOp::ClickThrough(through) => {
            let _ = w.set_cursor_hittest(!through);
        }
        WindowOp::Print => {}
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
