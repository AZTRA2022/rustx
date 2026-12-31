//! Dragging out of a native Wayland window, on the connection winit opened.
//!
//! A Wayland drag is started on a seat, from the window's own surface, with
//! the serial of the button press that began it, and all three belong to the
//! connection of the program that made the window. winit hands out neither
//! its seat nor its serials, but it does hand out that connection and the
//! surface (raw-window-handle). So the engine gives them to [`attach`], and
//! this module makes its own objects on the same connection: the seat, a
//! pointer (which hears the same presses as winit's, with the same serials)
//! and the data device. They live on a queue of their own, read by a thread
//! of their own; libwayland lets two readers share a connection.
//!
//! What a drop target asks for is written by that thread (`send`), from
//! [`Drag::offers`], as the X11 side does.

use std::ffi::c_void;
use std::io::Write as _;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};

use wayland_backend::client::{Backend, ObjectId};
use wayland_client::protocol::wl_data_device_manager::DndAction;
use wayland_client::protocol::{
    wl_data_device, wl_data_device_manager, wl_data_offer, wl_data_source, wl_pointer, wl_registry,
    wl_seat, wl_surface,
};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};

use crate::OsError;
use crate::drag::{Drag, Dragging, Outcome};

/// What the reading thread and [`start`] share.
#[derive(Default)]
struct Shared {
    /// The serial of the last press, while a button is held.
    pressed: Option<u32>,
    held: u32,
    device: Option<wl_data_device::WlDataDevice>,
}

struct State {
    shared: Arc<Mutex<Shared>>,
    seat: Option<wl_seat::WlSeat>,
    manager: Option<wl_data_device_manager::WlDataDeviceManager>,
    pointer: Option<wl_pointer::WlPointer>,
}

impl State {
    /// The data device, once both the seat and the manager are known.
    fn device(&mut self, qh: &QueueHandle<State>) {
        let mut shared = self.shared.lock().unwrap_or_else(|p| p.into_inner());
        if shared.device.is_none()
            && let (Some(seat), Some(manager)) = (&self.seat, &self.manager)
        {
            shared.device = Some(manager.get_data_device(seat, qh, ()));
        }
    }
}

struct Link {
    connection: Connection,
    queue: QueueHandle<State>,
    surface: wl_surface::WlSurface,
    shared: Arc<Mutex<Shared>>,
}

static LINK: OnceLock<Link> = OnceLock::new();

fn failed(what: &str, error: impl std::fmt::Display) -> OsError {
    OsError::Platform(format!("Wayland, {what}: {error}"))
}

/// The engine's Wayland connection and its window's surface: from then on,
/// [`start`] drags out of that window.
///
/// # Safety
///
/// `display` is a live `wl_display` and `surface` a live `wl_surface` of it
/// (raw-window-handle's), and both stay alive as long as the program runs:
/// the application's window.
pub unsafe fn attach(display: *mut c_void, surface: *mut c_void) -> Result<(), OsError> {
    if LINK.get().is_some() {
        return Ok(());
    }
    // SAFETY: the caller's promise.
    let backend = unsafe { Backend::from_foreign_display(display.cast()) };
    let connection = Connection::from_backend(backend);
    // SAFETY: the caller's promise.
    let id = unsafe { ObjectId::from_ptr(wl_surface::WlSurface::interface(), surface.cast()) }
        .map_err(|e| failed("the window's surface", e))?;
    let surface = wl_surface::WlSurface::from_id(&connection, id)
        .map_err(|e| failed("the window's surface", e))?;
    let mut queue: EventQueue<State> = connection.new_event_queue();
    let qh = queue.handle();
    let shared = Arc::new(Mutex::new(Shared::default()));
    let mut state = State {
        shared: shared.clone(),
        seat: None,
        manager: None,
        pointer: None,
    };
    connection.display().get_registry(&qh, ());
    // The globals, then the seat's capabilities (its pointer).
    for _ in 0..2 {
        queue
            .roundtrip(&mut state)
            .map_err(|e| failed("the first exchange", e))?;
    }
    if state.manager.is_none() {
        return Err(OsError::Unsupported(
            "dragging out of the window: this compositor has no wl_data_device_manager",
        ));
    }
    let _ = LINK.set(Link {
        connection,
        queue: qh,
        surface,
        shared,
    });
    std::thread::Builder::new()
        .name("rustx wayland drag".into())
        .spawn(move || while queue.blocking_dispatch(&mut state).is_ok() {})
        .map_err(|e| failed("its thread", e))?;
    Ok(())
}

/// Whether [`attach`] was given a connection.
pub fn attached() -> bool {
    LINK.get().is_some()
}

/// What a drag's source needs on the reading thread.
struct Source {
    offers: Vec<(&'static str, Vec<u8>)>,
    say: Mutex<Option<Sender<Result<Outcome, OsError>>>>,
    dropped: Mutex<bool>,
}

impl Source {
    fn end(&self, outcome: Outcome) {
        if let Some(say) = self.say.lock().unwrap_or_else(|p| p.into_inner()).take() {
            let _ = say.send(Ok(outcome));
        }
    }
}

pub fn start(drag: &Drag) -> Result<Dragging, OsError> {
    let link = LINK.get().ok_or(OsError::Unsupported(
        "dragging out of a native Wayland window the engine did not hand over",
    ))?;
    // The press reaches winit's queue and this module's at once, read by
    // two threads: a handler of the press can run before the press is read
    // here. Wait a little for it (a held button sends no more).
    for _ in 0..20 {
        if link
            .shared
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .pressed
            .is_some()
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let (serial, device) = {
        let shared = link.shared.lock().unwrap_or_else(|p| p.into_inner());
        let serial = shared.pressed.ok_or_else(|| {
            OsError::Failed(
                "a drag starts while a mouse button is held: call drag::start from a \
                 pointer-down or pointer-move handler"
                    .to_string(),
            )
        })?;
        let device = shared.device.clone().ok_or(OsError::Unsupported(
            "dragging out of the window: this seat has no data device",
        ))?;
        (serial, device)
    };
    let manager = MANAGER.get().ok_or(OsError::Unsupported(
        "dragging out of the window: this compositor has no wl_data_device_manager",
    ))?;
    let (say, dragging) = Dragging::new();
    let offers = drag.offers();
    let mimes: Vec<&'static str> = offers.iter().map(|(mime, _)| *mime).collect();
    let source = manager.create_data_source(
        &link.queue,
        Source {
            offers,
            say: Mutex::new(Some(say)),
            dropped: Mutex::new(false),
        },
    );
    for mime in mimes {
        source.offer(mime.to_string());
    }
    if source.version() >= 3 {
        source.set_actions(DndAction::Copy);
    }
    device.start_drag(Some(&source), &link.surface, None, serial);
    link.connection
        .flush()
        .map_err(|e| failed("starting the drag", e))?;
    Ok(dragging)
}

/// The manager, bound on the reading thread, for [`start`] to make sources.
static MANAGER: OnceLock<wl_data_device_manager::WlDataDeviceManager> = OnceLock::new();

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        else {
            return;
        };
        match interface.as_str() {
            "wl_seat" if state.seat.is_none() => {
                state.seat = Some(registry.bind(name, version.min(5), qh, ()));
                state.device(qh);
            }
            "wl_data_device_manager" if state.manager.is_none() => {
                let manager: wl_data_device_manager::WlDataDeviceManager =
                    registry.bind(name, version.min(3), qh, ());
                let _ = MANAGER.set(manager.clone());
                state.manager = Some(manager);
                state.device(qh);
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = event
            && caps.contains(wl_seat::Capability::Pointer)
            && state.pointer.is_none()
        {
            state.pointer = Some(seat.get_pointer(qh, ()));
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut shared = state.shared.lock().unwrap_or_else(|p| p.into_inner());
        match event {
            wl_pointer::Event::Button {
                serial,
                state: WEnum::Value(pressed),
                ..
            } => held(
                &mut shared,
                serial,
                pressed == wl_pointer::ButtonState::Pressed,
            ),
            // A release away from the window is not heard: the one that
            // ends a drag goes to the drag. What is held starts again from
            // nothing each time the pointer comes or goes.
            wl_pointer::Event::Enter { .. } | wl_pointer::Event::Leave { .. } => left(&mut shared),
            _ => {}
        }
    }
}

/// The pointer came in or went out: no button of this window is held.
fn left(shared: &mut Shared) {
    shared.held = 0;
    shared.pressed = None;
}

/// A press or a release: the serial is kept while any button is held.
fn held(shared: &mut Shared, serial: u32, pressed: bool) {
    if pressed {
        shared.held += 1;
        shared.pressed = Some(serial);
    } else {
        shared.held = shared.held.saturating_sub(1);
        if shared.held == 0 {
            shared.pressed = None;
        }
    }
}

impl Dispatch<wl_data_source::WlDataSource, Source> for State {
    fn event(
        _: &mut Self,
        source: &wl_data_source::WlDataSource,
        event: wl_data_source::Event,
        data: &Source,
        connection: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Send { mime_type, fd } => {
                if let Some((_, bytes)) = data.offers.iter().find(|(m, _)| *m == mime_type) {
                    let _ = std::fs::File::from(fd).write_all(bytes);
                }
            }
            wl_data_source::Event::DndDropPerformed => {
                *data.dropped.lock().unwrap_or_else(|p| p.into_inner()) = true;
            }
            wl_data_source::Event::DndFinished => {
                data.end(Outcome::Dropped);
                source.destroy();
            }
            wl_data_source::Event::Cancelled => {
                // A version 1 or 2 source hears no `dnd_finished`: a drop
                // it was told of, then `cancelled`, is still a drop.
                let dropped = *data.dropped.lock().unwrap_or_else(|p| p.into_inner());
                data.end(if dropped && source.version() < 3 {
                    Outcome::Dropped
                } else {
                    Outcome::Cancelled
                });
                source.destroy();
            }
            _ => {}
        }
        let _ = connection.flush();
    }
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_data_device::WlDataDevice,
        _: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // Offers made to this window are winit's to read (its own device).
    }

    wayland_client::event_created_child!(State, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
    ]);
}

impl Dispatch<wl_data_offer::WlDataOffer, ()> for State {
    fn event(
        _: &mut Self,
        offer: &wl_data_offer::WlDataOffer,
        _: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // Not read here; destroyed with the drag that brought it.
        let _ = offer;
    }
}

impl Dispatch<wl_data_device_manager::WlDataDeviceManager, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_data_device_manager::WlDataDeviceManager,
        _: wl_data_device_manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_serial_is_the_last_press_while_a_button_is_held() {
        let mut s = Shared::default();
        held(&mut s, 10, true);
        held(&mut s, 11, true);
        assert_eq!(s.pressed, Some(11));
        held(&mut s, 12, false);
        assert_eq!(s.pressed, Some(11), "one button is still held");
        held(&mut s, 13, false);
        assert_eq!(s.pressed, None);
        held(&mut s, 14, false);
        assert_eq!((s.pressed, s.held), (None, 0));
    }

    #[test]
    fn a_release_the_window_never_heard_is_forgotten_when_the_pointer_comes_back() {
        // The press that starts a drag is released into the drag: run under
        // weston, the count stayed up, one more after every drag.
        let mut s = Shared::default();
        held(&mut s, 10, true);
        left(&mut s);
        assert_eq!((s.pressed, s.held), (None, 0));
        held(&mut s, 11, true);
        held(&mut s, 12, false);
        assert_eq!((s.pressed, s.held), (None, 0));
    }

    #[test]
    fn without_a_connection_a_drag_says_so() {
        let got = start(&Drag::text("x"));
        assert!(matches!(got, Err(OsError::Unsupported(_))), "{got:?}");
    }
}
