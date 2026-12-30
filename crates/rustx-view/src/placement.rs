//! How the window opens: the facade's `Config` (`min_size`, `max_size`,
//! `resizable`, `centered`, `position`, `always_on_top`, `remember_window`,
//! `transparent`, `blur`), said before the loop starts, and the window's
//! logo. The same rules as rustx-native's `host.rs` and `window.rs`; it
//! needs nothing of Blitz (the shared crate is V10).

use rustx_runtime::host::Config;
use rustx_runtime::window::Plan;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::window::{Window, WindowAttributes, WindowLevel};

/// Where the size and position the user left are kept (as the other engine).
const STATE_FILE: &str = "window-state.json";

/// What the user left last time: x, y, width, height, maximized.
pub(crate) type Saved = (i32, i32, u32, u32, bool);

pub(crate) struct Placement {
    pub plan: Plan,
    /// Logical pixels.
    pub size: (u32, u32),
    pub saved: Option<Saved>,
}

impl Placement {
    pub fn new(config: &Config, plan: Plan) -> Placement {
        let saved = if plan.remember {
            remembered(&config.title)
        } else {
            None
        };
        let size = saved.map_or(config.size, |s| (s.2, s.3));
        Placement { plan, size, saved }
    }

    /// The window to make: hidden, shown once placed (`place`), so it does
    /// not jump on the screen.
    pub fn attributes(&self, config: &Config) -> WindowAttributes {
        let plan = &self.plan;
        let mut a = WindowAttributes::default()
            .with_title(config.title.clone())
            .with_surface_size(LogicalSize::new(self.size.0 as f64, self.size.1 as f64))
            .with_decorations(config.decorations)
            .with_resizable(plan.resizable)
            .with_visible(false)
            .with_transparent(plan.transparent)
            .with_window_icon(icon(&config.root));
        if let Some((w, h)) = plan.min_size {
            a = a.with_min_surface_size(LogicalSize::new(w as f64, h as f64));
        }
        if let Some((w, h)) = plan.max_size {
            a = a.with_max_surface_size(LogicalSize::new(w as f64, h as f64));
        }
        if plan.always_on_top {
            a = a.with_window_level(WindowLevel::AlwaysOnTop);
        }
        a
    }
}

fn remembered(title: &str) -> Option<Saved> {
    let text = rustx_os::data::read_text(title, STATE_FILE).ok()??;
    let saved: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some((
        saved["x"].as_i64()? as i32,
        saved["y"].as_i64()? as i32,
        (saved["w"].as_u64()? as u32).max(200),
        (saved["h"].as_u64()? as u32).max(150),
        saved["maximized"].as_bool().unwrap_or(false),
    ))
}

/// Keep where the window is and its size, for the next start.
pub(crate) fn remember_now(title: &str, window: &dyn Window) {
    if window.is_minimized() == Some(true) || window.fullscreen().is_some() {
        return;
    }
    let k = window.scale_factor();
    let Ok(at) = window.outer_position() else {
        return;
    };
    let size = window.surface_size();
    let saved = serde_json::json!({
        "x": (at.x as f64 / k).round() as i64, "y": (at.y as f64 / k).round() as i64,
        "w": (size.width as f64 / k).round() as u64, "h": (size.height as f64 / k).round() as u64,
        "maximized": window.is_maximized(),
    });
    let _ = rustx_os::data::write_text(title, STATE_FILE, &saved.to_string());
}

/// Where the window goes and its size, in logical pixels, on a screen at
/// `screen` (x, y, width, height): a size that does not fit is shrunk and
/// the window centred, as a person would do. `None` leaves the position to
/// the system.
pub(crate) fn spot(
    p: &Placement,
    screen: Option<(f64, f64, f64, f64)>,
) -> (Option<(f64, f64)>, (f64, f64), bool) {
    let (mut w, mut h) = (p.size.0 as f64, p.size.1 as f64);
    let mut shrunk = false;
    if let Some((_, _, sw, sh)) = screen {
        // Room for a panel and the window's frame.
        let (fw, fh) = (sw.min(w), (sh - 40.0).max(sh * 0.8).min(h));
        if fw < w || fh < h {
            shrunk = true;
            (w, h) = (fw, fh);
        }
    }
    let at = match (p.saved, p.plan.position) {
        (Some((x, y, ..)), _) if !shrunk => Some((x as f64, y as f64)),
        (None, Some((x, y))) if !shrunk => Some((x as f64, y as f64)),
        _ if p.plan.centered || shrunk || p.saved.is_some() => screen.map(|(sx, sy, sw, sh)| {
            (
                sx + ((sw - w) / 2.0).max(0.0),
                sy + ((sh - h) / 2.0).max(0.0),
            )
        }),
        _ => None,
    };
    (at, (w, h), shrunk)
}

/// Put the new window where it was asked to be, never larger than its
/// screen. Then show it.
pub(crate) fn place(window: &dyn Window, p: &Placement) {
    let k = window.scale_factor();
    let screen = window
        .current_monitor()
        .or_else(|| window.primary_monitor())
        .and_then(|m| {
            let at = m.position().unwrap_or_default();
            let size = m.current_video_mode()?.size();
            Some((
                at.x as f64 / k,
                at.y as f64 / k,
                size.width as f64 / k,
                size.height as f64 / k,
            ))
        });
    let (at, (w, h), shrunk) = spot(p, screen);
    if shrunk {
        let _ = window.request_surface_size(LogicalSize::new(w, h).into());
    }
    if let Some((x, y)) = at {
        window.set_outer_position(LogicalPosition::new(x, y).into());
    }
    if matches!(p.saved, Some((.., true))) {
        window.set_maximized(true);
    }
    if p.plan.blur {
        blur(window);
    }
    attach_drag(window);
    window.set_visible(true);
}

/// Which window `rustx::os::drag::start` drags out of, and on Wayland its
/// connection and surface.
fn attach_drag(window: &dyn Window) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let pane = match handle.as_raw() {
        RawWindowHandle::Xlib(h) => Some(h.window as isize),
        RawWindowHandle::Xcb(h) => Some(h.window.get() as isize),
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        RawWindowHandle::AppKit(h) => Some(h.ns_view.as_ptr() as isize),
        _ => None,
    };
    rustx_os::drag::attach(pane.map(rustx_os::window::Pane));
    #[cfg(target_os = "linux")]
    if let (Ok(display), RawWindowHandle::Wayland(w)) = (
        winit::raw_window_handle::HasDisplayHandle::display_handle(window),
        handle.as_raw(),
    ) && let winit::raw_window_handle::RawDisplayHandle::Wayland(d) = display.as_raw()
    {
        // SAFETY: winit's connection and the window's surface, which live as
        // long as the window, the application's.
        let attached =
            unsafe { rustx_os::drag::attach_wayland(d.display.as_ptr(), w.surface.as_ptr()) };
        if let Err(e) = attached {
            eprintln!("rustx: dragging out of the window: {e}");
        }
    }
}

/// Frost what is behind the window: X11 and Windows through `rustx_os`,
/// Wayland and macOS through winit.
fn blur(window: &dyn Window) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let pane = match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Wayland(_) | RawWindowHandle::AppKit(_)) => {
            window.set_blur(true);
            return;
        }
        Ok(RawWindowHandle::Xlib(h)) => h.window as isize,
        Ok(RawWindowHandle::Xcb(h)) => h.window.get() as isize,
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => return,
    };
    let _ = rustx_os::window::blur_behind(rustx_os::window::Pane(pane));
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
    let mut buf = vec![0; reader.output_buffer_size()?];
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
    use winit::dpi::Size;

    fn config() -> Config {
        let mut c = Config::new("t", ".");
        c.size = (800, 600);
        c
    }

    #[test]
    fn the_window_is_made_as_the_plan_says() {
        let plan = Plan {
            min_size: Some((300, 200)),
            max_size: Some((1000, 900)),
            resizable: false,
            always_on_top: true,
            transparent: true,
            ..Plan::default()
        };
        let p = Placement::new(&config(), plan);
        let a = p.attributes(&config());
        assert_eq!(
            a.min_surface_size,
            Some(Size::Logical(LogicalSize::new(300.0, 200.0)))
        );
        assert_eq!(
            a.max_surface_size,
            Some(Size::Logical(LogicalSize::new(1000.0, 900.0)))
        );
        assert_eq!(
            a.surface_size,
            Some(Size::Logical(LogicalSize::new(800.0, 600.0)))
        );
        assert!(!a.resizable && a.transparent && !a.visible);
        assert_eq!(a.window_level, WindowLevel::AlwaysOnTop);
        let a = Placement::new(&config(), Plan::default()).attributes(&config());
        assert!(a.resizable && !a.transparent && a.min_surface_size.is_none());
        assert_eq!(a.window_level, WindowLevel::Normal);
    }

    #[test]
    fn the_window_goes_where_it_was_asked_and_never_past_its_screen() {
        let screen = Some((0.0, 0.0, 1920.0, 1080.0));
        let at = |plan: Plan, saved: Option<Saved>| {
            let p = Placement {
                plan,
                size: saved.map_or((800, 600), |s| (s.2, s.3)),
                saved,
            };
            spot(&p, screen)
        };
        let placed = Plan {
            position: Some((10, 20)),
            ..Plan::default()
        };
        assert_eq!(at(placed, None).0, Some((10.0, 20.0)));
        let centred = Plan {
            centered: true,
            ..Plan::default()
        };
        assert_eq!(at(centred, None).0, Some((560.0, 240.0)));
        assert_eq!(at(Plan::default(), None).0, None);
        // What the user left wins over the plan.
        let saved = Some((5, 6, 700, 500, false));
        let placed = Plan {
            position: Some((10, 20)),
            ..Plan::default()
        };
        assert_eq!(at(placed, saved), (Some((5.0, 6.0)), (700.0, 500.0), false));
        // Too large: shrunk, centred.
        let (pos, size, shrunk) = at(Plan::default(), Some((5, 6, 4000, 3000, false)));
        assert!(shrunk);
        assert_eq!(size, (1920.0, 1040.0));
        assert_eq!(pos, Some((0.0, 20.0)));
    }

    #[test]
    fn the_logo_is_read_from_icon_png() {
        let dir = std::env::temp_dir().join(format!("rustx-view-icon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(icon(&dir).is_none());
        let file = std::fs::File::create(dir.join("icon.png")).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), 2, 2);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .unwrap()
            .write_image_data(&[255; 16])
            .unwrap();
        assert!(icon(&dir).is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
