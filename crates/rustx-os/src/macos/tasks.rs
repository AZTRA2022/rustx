//! The menu on the application's icon, under macOS: the Dock menu, by
//! `applicationDockMenu:` on the application delegate.
//!
//! The delegate is winit's, a class this crate does not own. The method
//! is added to that class at run time (`class_addMethod`), on the main
//! thread, the first time [`offer`] is called; winit does not implement
//! it, so nothing is replaced. AppKit asks for the menu each time the
//! user right-clicks the Dock icon, and it is built then from the last
//! list given.
//!
//! Each line runs its task's program with its arguments, as Windows'
//! jump list does: a running copy receives them through
//! [`crate::instance`].
//!
//! Type-checked (`cargo check --target x86_64-apple-darwin`); never run
//! on a Mac.

use crate::error::OsError;

pub const AVAILABLE: bool = cfg!(target_os = "macos");

/// No `AppUserModelID` outside Windows: nothing to declare.
pub fn app_id(_: &str) -> Result<(), OsError> {
    Ok(())
}

#[cfg(target_os = "macos")]
mod real {
    use std::sync::{Mutex, OnceLock};

    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, ClassBuilder, NSObject, Sel};
    use objc2::{ClassType, class, msg_send, sel};

    use super::super::appkit::{MainOnly, application, ns_string, on_main};
    use crate::error::OsError;
    use crate::tasks::Task;

    /// The list the next Dock menu is built from.
    static TASKS: Mutex<Vec<Task>> = Mutex::new(Vec::new());

    extern "C" fn run(_this: *mut AnyObject, _command: Sel, sender: *mut AnyObject) {
        if sender.is_null() {
            return;
        }
        // SAFETY: `sender` is the `NSMenuItem` chosen, which answers `tag`.
        let tag: isize = unsafe { msg_send![sender, tag] };
        let task = TASKS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(tag as usize)
            .cloned();
        if let Some(task) = task {
            let _ = std::process::Command::new(&task.program)
                .args(&task.arguments)
                .spawn();
        }
    }

    /// The object every line is aimed at, made once and kept:
    /// `NSMenuItem` does not retain its target.
    fn target() -> Result<&'static MainOnly<Retained<AnyObject>>, OsError> {
        static TARGET: OnceLock<Result<MainOnly<Retained<AnyObject>>, OsError>> = OnceLock::new();
        TARGET
            .get_or_init(|| {
                let mut builder = ClassBuilder::new(c"RustxDockTarget", NSObject::class())
                    .ok_or_else(|| {
                        OsError::Platform(
                            "an Objective-C class named RustxDockTarget already exists".to_string(),
                        )
                    })?;
                // SAFETY: `run:` takes one object and returns nothing.
                unsafe {
                    builder.add_method(
                        sel!(run:),
                        run as extern "C" fn(*mut AnyObject, Sel, *mut AnyObject),
                    );
                }
                let class = builder.register();
                // SAFETY: a class just registered, subclass of `NSObject`.
                let made: Option<Retained<AnyObject>> = unsafe { msg_send![class, new] };
                made.map(MainOnly).ok_or_else(|| {
                    OsError::Platform("the Dock menu's target could not be made".to_string())
                })
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    /// `applicationDockMenu:`: a fresh, autoreleased `NSMenu`, or nil.
    extern "C-unwind" fn dock_menu(
        _this: *mut AnyObject,
        _command: Sel,
        _sender: *mut AnyObject,
    ) -> *mut AnyObject {
        let tasks = TASKS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Ok(target) = target() else {
            return std::ptr::null_mut();
        };
        if tasks.is_empty() {
            return std::ptr::null_mut();
        }
        // SAFETY: documented `NSMenu` / `NSMenuItem` calls, on the main
        // thread (AppKit calls delegates there), with strings that live
        // across each call.
        unsafe {
            let menu: Option<Retained<AnyObject>> = msg_send![class!(NSMenu), new];
            let Some(menu) = menu else {
                return std::ptr::null_mut();
            };
            let _: () = msg_send![&*menu, setAutoenablesItems: false];
            for (index, task) in tasks.iter().enumerate() {
                let (Some(label), Some(empty)) = (ns_string(&task.label), ns_string("")) else {
                    continue;
                };
                let line: Option<Retained<AnyObject>> = msg_send![class!(NSMenuItem), new];
                let Some(line) = line else { continue };
                let _: () = msg_send![&*line, setTitle: &*label];
                let _: () = msg_send![&*line, setKeyEquivalent: &*empty];
                let _: () = msg_send![&*line, setAction: sel!(run:)];
                let _: () = msg_send![&*line, setTarget: &*target.0];
                let _: () = msg_send![&*line, setTag: index as isize];
                if !task.tooltip.is_empty()
                    && let Some(tip) = ns_string(&task.tooltip)
                {
                    let _: () = msg_send![&*line, setToolTip: &*tip];
                }
                let _: () = msg_send![&*menu, addItem: &*line];
            }
            Retained::autorelease_return(menu)
        }
    }

    /// Add `applicationDockMenu:` to the delegate's class, once.
    fn install() -> Result<(), OsError> {
        let app = application()
            .ok_or_else(|| OsError::Platform("there is no NSApplication yet".to_string()))?;
        // SAFETY: `delegate` on the shared application, main thread.
        let delegate: Option<Retained<AnyObject>> = unsafe { msg_send![&*app, delegate] };
        let delegate = delegate.ok_or_else(|| {
            OsError::Platform(
                "the application has no delegate yet: offer the Dock menu once the event loop \
                 has started"
                    .to_string(),
            )
        })?;
        // SAFETY: a live object; its class pointer is valid for the life
        // of the process. `class_addMethod` refuses (returns NO) when the
        // class already answers the selector, which is a second call here.
        unsafe {
            let class = objc2::ffi::object_getClass(&*delegate) as *mut AnyClass;
            let imp: objc2::runtime::Imp = std::mem::transmute(
                dock_menu
                    as extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> *mut AnyObject,
            );
            let _ = objc2::ffi::class_addMethod(
                class,
                sel!(applicationDockMenu:),
                imp,
                c"@@:@".as_ptr(),
            );
        }
        Ok(())
    }

    pub fn offer(tasks: &[Task]) -> Result<(), OsError> {
        *TASKS.lock().unwrap_or_else(|e| e.into_inner()) = tasks.to_vec();
        on_main("the Dock menu", || {
            target()?;
            install()
        })?
    }

    pub fn clear() -> Result<(), OsError> {
        TASKS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        Ok(())
    }
}

#[cfg(target_os = "macos")]
pub use real::{clear, offer};

/// The same names, so that this file is checked on a machine that is not
/// a Mac — see `lib.rs`. Never the platform chosen anywhere else.
#[cfg(not(target_os = "macos"))]
pub fn offer(_: &[crate::tasks::Task]) -> Result<(), OsError> {
    unreachable!("macos/tasks.rs is never the platform module outside macOS")
}

#[cfg(not(target_os = "macos"))]
pub fn clear() -> Result<(), OsError> {
    unreachable!("macos/tasks.rs is never the platform module outside macOS")
}
