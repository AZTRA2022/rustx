//! Dragging out of the window, on macOS: an `NSDraggingSession`.
//!
//! # Type-checked, never run
//!
//! Written from Apple's `AppKit` documentation and type-checked with
//! `cargo check --target x86_64-apple-darwin`. It has never run on a
//! Mac. The places most likely to be wrong: whether the current event
//! at the time a handler runs is still the mouse event that started the
//! drag, and the drag image's frame.
//!
//! # How
//!
//! `[view beginDraggingSessionWithItems:event:source:]` on winit's
//! `NSView` (the [`Pane`]), with one `NSDraggingItem` per file (a file
//! `NSURL`), or one for the link (`NSURL`) or the text (`NSString`) —
//! each is an `NSPasteboardWriting` already. The event is
//! `[NSApp currentEvent]`: the native engine runs handlers on the main
//! thread while it handles the mouse event, so that is the press (or
//! the drag) that begins this drag. The source is an object of a class
//! made here (`RustxDragSource`) that offers *copy* and hears the end
//! of the session.
//!
//! The call returns at once; the session runs in `AppKit`'s loop, and
//! its end is sent to the [`Dragging`].

use crate::drag::{Drag, Dragging};
use crate::error::OsError;
use crate::window::Pane;

pub const AVAILABLE: bool = true;

/// `NSDragOperationCopy`.
const COPY: usize = 1;
/// `NSEventTypeLeftMouseDown` … `NSEventTypeOtherMouseDragged`: the
/// event types a drag can start from.
const MOUSE_EVENTS: [usize; 6] = [1, 3, 6, 7, 25, 27];

pub fn start(pane: Pane, drag: &Drag) -> Result<Dragging, OsError> {
    real::start(pane, drag)
}

#[cfg(target_os = "macos")]
mod real {
    use std::sync::{Mutex, OnceLock, mpsc};

    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, AnyProtocol, ClassBuilder, NSObject, Sel};
    use objc2::{ClassType, class, msg_send, sel};

    use super::super::appkit::{
        MainOnly, Point, Rect, Size, application, ns_string, on_main_thread,
    };
    use super::{COPY, MOUSE_EVENTS};
    use crate::drag::{Drag, Dragging, Outcome, What};
    use crate::error::OsError;
    use crate::window::Pane;

    type Said = mpsc::Sender<Result<Outcome, OsError>>;

    /// Where the end of the session goes: one session at a time, as
    /// there is one mouse.
    static ENDED: Mutex<Option<Said>> = Mutex::new(None);

    fn refused(what: &str) -> OsError {
        OsError::Platform(format!("dragging out of the window: {what}"))
    }

    /// `draggingSession:sourceOperationMaskForDraggingContext:`.
    extern "C" fn mask(
        _this: *mut AnyObject,
        _cmd: Sel,
        _session: *mut AnyObject,
        _context: isize,
    ) -> usize {
        COPY
    }

    /// `draggingSession:endedAtPoint:operation:`.
    extern "C" fn ended(
        _this: *mut AnyObject,
        _cmd: Sel,
        _session: *mut AnyObject,
        _at: Point,
        operation: usize,
    ) {
        let say = ENDED.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(say) = say {
            let _ = say.send(Ok(if operation == 0 {
                Outcome::Cancelled
            } else {
                Outcome::Dropped
            }));
        }
    }

    /// The source object, made once and kept: the session does not
    /// promise to keep it alive.
    fn source() -> Result<&'static MainOnly<Retained<AnyObject>>, OsError> {
        static SOURCE: OnceLock<Result<MainOnly<Retained<AnyObject>>, OsError>> = OnceLock::new();
        SOURCE
            .get_or_init(|| {
                let class = source_class()?;
                // SAFETY: a class registered just below, an `NSObject`.
                let made: Option<Retained<AnyObject>> = unsafe { msg_send![class, new] };
                made.map(MainOnly)
                    .ok_or_else(|| refused("the drag source could not be made"))
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    fn source_class() -> Result<&'static AnyClass, OsError> {
        let mut builder = ClassBuilder::new(c"RustxDragSource", NSObject::class())
            .ok_or_else(|| refused("an Objective-C class named RustxDragSource already exists"))?;
        if let Some(protocol) = AnyProtocol::get(c"NSDraggingSource") {
            builder.add_protocol(protocol);
        }
        // SAFETY: each function's signature is the selector's, as
        // `NSDraggingSource` declares it (`NSInteger` context,
        // `NSPoint` point, `NSUInteger` operations).
        unsafe {
            builder.add_method(
                sel!(draggingSession:sourceOperationMaskForDraggingContext:),
                mask as extern "C" fn(*mut AnyObject, Sel, *mut AnyObject, isize) -> usize,
            );
            builder.add_method(
                sel!(draggingSession:endedAtPoint:operation:),
                ended as extern "C" fn(*mut AnyObject, Sel, *mut AnyObject, Point, usize),
            );
        }
        Ok(builder.register())
    }

    /// One `NSDraggingItem` for this writer, with this image, at `at`.
    fn item(
        writer: &AnyObject,
        image: Option<&AnyObject>,
        at: Rect,
    ) -> Result<Retained<AnyObject>, OsError> {
        // SAFETY: `alloc` then the designated initialiser, with an
        // object that conforms to `NSPasteboardWriting`. `init…` hands
        // back a +1 reference, which `from_raw` takes without retaining.
        let item: Option<Retained<AnyObject>> = unsafe {
            let blank: *mut AnyObject = msg_send![class!(NSDraggingItem), alloc];
            let made: *mut AnyObject = msg_send![blank, initWithPasteboardWriter: writer];
            Retained::from_raw(made)
        };
        let item = item.ok_or_else(|| refused("NSDraggingItem refused the item"))?;
        let contents: *const AnyObject = image.map_or(std::ptr::null(), |i| i as *const _);
        // SAFETY: a frame and an image (or nil), on a live item.
        unsafe {
            let _: () = msg_send![&*item, setDraggingFrame: at, contents: contents];
        }
        Ok(item)
    }

    fn workspace() -> Option<Retained<AnyObject>> {
        // SAFETY: a class method with no argument.
        unsafe { msg_send![class!(NSWorkspace), sharedWorkspace] }
    }

    fn icon_for_file(path: &str) -> Option<Retained<AnyObject>> {
        let workspace = workspace()?;
        let path = ns_string(path)?;
        // SAFETY: a path string, on the shared workspace.
        unsafe { msg_send![&*workspace, iconForFile: &*path] }
    }

    fn icon_for_type(kind: &str) -> Option<Retained<AnyObject>> {
        let workspace = workspace()?;
        let kind = ns_string(kind)?;
        // SAFETY: a file type string, on the shared workspace
        // (deprecated in macOS 12, still answered).
        unsafe { msg_send![&*workspace, iconForFileType: &*kind] }
    }

    pub fn start(pane: Pane, drag: &Drag) -> Result<Dragging, OsError> {
        if !pane.exists() {
            return Err(refused(
                "no window to drag from (the engine has not made its window yet)",
            ));
        }
        if !on_main_thread() {
            return Err(refused(
                "on macOS a drag starts on the main thread, from the handler of the mouse \
                 event — this call came from another thread",
            ));
        }
        objc2::rc::autoreleasepool(|_| begin(pane, drag))
    }

    fn begin(pane: Pane, drag: &Drag) -> Result<Dragging, OsError> {
        let view = pane.0 as *mut AnyObject;
        let app = application().ok_or_else(|| refused("there is no NSApplication"))?;
        // SAFETY: a property read on the shared application, main thread.
        let event: Option<Retained<AnyObject>> = unsafe { msg_send![&*app, currentEvent] };
        let event = event.ok_or_else(|| {
            refused("there is no current event: call drag::start from a mouse handler")
        })?;
        // SAFETY: `type` on a live `NSEvent`.
        let kind: usize = unsafe { msg_send![&*event, type] };
        if !MOUSE_EVENTS.contains(&kind) {
            return Err(OsError::Failed(
                "a drag starts while a mouse button is held: call drag::start from a \
                 pointer-down or pointer-move handler"
                    .to_string(),
            ));
        }
        // Where the pointer is, in the view's coordinates: the image sits
        // under it.
        // SAFETY: reads on a live event and view; `nil` is the window's base.
        let at: Point = unsafe {
            let in_window: Point = msg_send![&*event, locationInWindow];
            msg_send![view, convertPoint: in_window, fromView: std::ptr::null::<AnyObject>()]
        };
        let frame = Rect {
            origin: Point {
                x: at.x - 16.0,
                y: at.y - 16.0,
            },
            size: Size {
                width: 32.0,
                height: 32.0,
            },
        };

        let mut items = Vec::new();
        match &drag.what {
            What::Files(paths) => {
                for path in paths {
                    let text = path.to_string_lossy();
                    let string =
                        ns_string(&text).ok_or_else(|| refused("a path AppKit cannot read"))?;
                    // SAFETY: a path string.
                    let url: Option<Retained<AnyObject>> =
                        unsafe { msg_send![class!(NSURL), fileURLWithPath: &*string] };
                    let url = url.ok_or_else(|| refused("NSURL refused a path"))?;
                    items.push(item(&url, icon_for_file(&text).as_deref(), frame)?);
                }
            }
            What::Url(link) => {
                let string = ns_string(link).ok_or_else(|| refused("a URL AppKit cannot read"))?;
                // SAFETY: a URL string.
                let url: Option<Retained<AnyObject>> =
                    unsafe { msg_send![class!(NSURL), URLWithString: &*string] };
                let url = url.ok_or_else(|| refused("NSURL refused the link"))?;
                items.push(item(&url, icon_for_type("webloc").as_deref(), frame)?);
            }
            What::Text(text) => {
                let string = ns_string(text).ok_or_else(|| refused("text AppKit cannot read"))?;
                items.push(item(&string, icon_for_type("txt").as_deref(), frame)?);
            }
        }

        // SAFETY: an empty mutable array, then `addObject:` with live items.
        let array: Retained<AnyObject> = unsafe {
            let array: Option<Retained<AnyObject>> = msg_send![class!(NSMutableArray), array];
            array.ok_or_else(|| refused("NSMutableArray"))?
        };
        for each in &items {
            // SAFETY: as above.
            unsafe {
                let _: () = msg_send![&*array, addObject: &**each];
            }
        }

        let source = source()?;
        let (say, dragging) = Dragging::new();
        *ENDED.lock().unwrap_or_else(|p| p.into_inner()) = Some(say);
        // SAFETY: the view the engine handed over (alive, see
        // `window.rs`), items, the current mouse event and a source that
        // answers `NSDraggingSource`, on the main thread.
        let session: Option<Retained<AnyObject>> = unsafe {
            msg_send![
                view,
                beginDraggingSessionWithItems: &*array,
                event: &*event,
                source: &*source.0
            ]
        };
        if session.is_none() {
            ENDED.lock().unwrap_or_else(|p| p.into_inner()).take();
            return Err(refused("AppKit did not begin the dragging session"));
        }
        Ok(dragging)
    }
}

#[cfg(not(target_os = "macos"))]
mod real {
    use crate::drag::{Drag, Dragging};
    use crate::error::OsError;
    use crate::window::Pane;

    pub fn start(_pane: Pane, _drag: &Drag) -> Result<Dragging, OsError> {
        unreachable!(
            "macos/drag.rs is compiled for its own sake on a machine that is not a Mac, \
             and is never the platform module chosen there"
        )
    }
}
