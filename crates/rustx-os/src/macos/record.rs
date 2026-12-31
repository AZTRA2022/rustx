//! Recording the screen under macOS: a `CGDisplayStream` of the main
//! display, its frames copied out of their `IOSurface` as BGRA.
//!
//! `CGDisplayStream` is deprecated since macOS 14 in favour of
//! ScreenCaptureKit (`SCStream`), and still present. It was chosen
//! because it is plain C plus one block: ScreenCaptureKit needs an
//! Objective-C delegate class and `CMSampleBuffer` handling, a larger
//! amount of code nobody here can run. Moving to `SCStream` is the
//! follow-up once a Mac is at hand.
//!
//! The Screen Recording permission is asked by the system the first time
//! (`CGRequestScreenCaptureAccess`); until the user grants it in System
//! Settings, the frames show only the desktop wallpaper and this
//! program's own windows, or nothing.
//!
//! Type-checked (`cargo check --target x86_64-apple-darwin`); never run.

#[cfg(target_os = "macos")]
mod real {
    use std::ffi::{c_char, c_void};
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::Duration;

    use block2::RcBlock;
    use objc2::runtime::AnyObject;

    use crate::clipboard::Image;
    use crate::error::OsError;
    use crate::record::{Grab, crop};
    use crate::screen::Area;

    type IOSurfaceRef = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        width: f64,
        height: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    /// `'BGRA'`, as a four-character code.
    const PIXEL_FORMAT_BGRA: i32 = 0x4247_5241;
    /// `kCGDisplayStreamFrameStatusFrameComplete`.
    const FRAME_COMPLETE: i32 = 0;
    /// `kIOSurfaceLockReadOnly`.
    const LOCK_READ_ONLY: u32 = 1;

    type Handler = block2::Block<dyn Fn(i32, u64, IOSurfaceRef, *const c_void)>;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGMainDisplayID() -> u32;
        fn CGDisplayBounds(display: u32) -> CGRect;
        fn CGDisplayPixelsWide(display: u32) -> usize;
        fn CGDisplayPixelsHigh(display: u32) -> usize;
        fn CGPreflightScreenCaptureAccess() -> bool;
        fn CGRequestScreenCaptureAccess() -> bool;
        fn CGDisplayStreamCreateWithDispatchQueue(
            display: u32,
            output_width: usize,
            output_height: usize,
            pixel_format: i32,
            properties: *const c_void,
            queue: *mut AnyObject,
            handler: &Handler,
        ) -> *mut c_void;
        fn CGDisplayStreamStart(stream: *mut c_void) -> i32;
        fn CGDisplayStreamStop(stream: *mut c_void) -> i32;
    }

    #[link(name = "IOSurface", kind = "framework")]
    unsafe extern "C" {
        fn IOSurfaceLock(surface: IOSurfaceRef, options: u32, seed: *mut u32) -> i32;
        fn IOSurfaceUnlock(surface: IOSurfaceRef, options: u32, seed: *mut u32) -> i32;
        fn IOSurfaceGetBaseAddress(surface: IOSurfaceRef) -> *mut c_void;
        fn IOSurfaceGetBytesPerRow(surface: IOSurfaceRef) -> usize;
        fn IOSurfaceGetWidth(surface: IOSurfaceRef) -> usize;
        fn IOSurfaceGetHeight(surface: IOSurfaceRef) -> usize;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(object: *const c_void);
    }

    // libdispatch is part of libSystem, linked by every program.
    unsafe extern "C" {
        // The same signatures as `camera/macos.rs`, which declares them too.
        fn dispatch_queue_create(label: *const c_char, attr: *const c_void) -> *mut AnyObject;
        fn dispatch_release(object: *mut AnyObject);
    }

    #[derive(Default)]
    struct Newest {
        image: Option<Image>,
    }

    struct Stream {
        stream: *mut c_void,
        queue: *mut AnyObject,
        newest: Arc<(Mutex<Newest>, Condvar)>,
        /// Kept alive as long as the stream may call it.
        _handler: RcBlock<dyn Fn(i32, u64, IOSurfaceRef, *const c_void)>,
    }

    impl Drop for Stream {
        fn drop(&mut self) {
            // SAFETY: both were created by `open` and are released once.
            unsafe {
                CGDisplayStreamStop(self.stream);
                CFRelease(self.stream);
                dispatch_release(self.queue);
            }
        }
    }

    /// The rectangle of `surface` as BGRA rows without padding.
    ///
    /// SAFETY: `surface` is a live `IOSurface` in `'BGRA'`.
    unsafe fn copy(surface: IOSurfaceRef, cut: (u32, u32, u32, u32)) -> Option<Image> {
        let (x, y, width, height) = cut;
        // SAFETY: the caller guarantees a live `'BGRA'` `IOSurface`; it is locked before its memory is read and unlocked after.
        unsafe {
            if IOSurfaceLock(surface, LOCK_READ_ONLY, std::ptr::null_mut()) != 0 {
                return None;
            }
            let base = IOSurfaceGetBaseAddress(surface) as *const u8;
            let pitch = IOSurfaceGetBytesPerRow(surface);
            let (have_w, have_h) = (IOSurfaceGetWidth(surface), IOSurfaceGetHeight(surface));
            let fits = (x + width) as usize <= have_w && (y + height) as usize <= have_h;
            let image = (fits && !base.is_null()).then(|| {
                let mut bgra = Vec::with_capacity(width as usize * height as usize * 4);
                for row in y..y + height {
                    let start = base.add(row as usize * pitch + x as usize * 4);
                    bgra.extend_from_slice(std::slice::from_raw_parts(start, width as usize * 4));
                }
                Image {
                    width,
                    height,
                    bgra,
                }
            });
            IOSurfaceUnlock(surface, LOCK_READ_ONLY, std::ptr::null_mut());
            image
        }
    }

    impl Grab for Stream {
        fn grab(&mut self) -> Result<Image, OsError> {
            let (lock, arrived) = &*self.newest;
            let mut newest = lock.lock().unwrap_or_else(|e| e.into_inner());
            if newest.image.is_none() {
                newest = arrived
                    .wait_timeout_while(newest, Duration::from_secs(2), |n| n.image.is_none())
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
            }
            let image = newest.image.as_ref().ok_or_else(|| {
                OsError::Platform(
                    "the display stream sent no frame in 2 s (is the Screen Recording \
                     permission granted in System Settings?)"
                        .to_string(),
                )
            })?;
            Ok(Image {
                width: image.width,
                height: image.height,
                bgra: image.bgra.clone(),
            })
        }
    }

    pub(crate) fn open(area: Option<Area>) -> Result<Box<dyn Grab>, OsError> {
        // SAFETY: plain C calls; every pointer returned is checked.
        unsafe {
            if !CGPreflightScreenCaptureAccess() {
                // Shows the system's prompt once; the answer applies to
                // the next launch.
                CGRequestScreenCaptureAccess();
            }
            let display = CGMainDisplayID();
            let bounds = CGDisplayBounds(display);
            let size = (
                CGDisplayPixelsWide(display) as u32,
                CGDisplayPixelsHigh(display) as u32,
            );
            crate::capture::bytes_for(size.0, size.1)?;
            let origin = (bounds.origin.x as i32, bounds.origin.y as i32);
            let cut = crop(area, origin, size)?;
            let newest: Arc<(Mutex<Newest>, Condvar)> = Arc::default();
            let inside = newest.clone();
            let handler = RcBlock::new(
                move |status: i32, _time: u64, surface: IOSurfaceRef, _update: *const c_void| {
                    if status != FRAME_COMPLETE || surface.is_null() {
                        return;
                    }
                    // SAFETY: the stream hands a live 'BGRA' surface for
                    // the length of this call.
                    if let Some(image) = copy(surface, cut) {
                        let (lock, arrived) = &*inside;
                        let mut newest = lock.lock().unwrap_or_else(|e| e.into_inner());
                        newest.image = Some(image);
                        arrived.notify_all();
                    }
                },
            );
            let queue = dispatch_queue_create(c"rustx.record".as_ptr(), std::ptr::null());
            if queue.is_null() {
                return Err(OsError::Platform("no dispatch queue".to_string()));
            }
            let stream = CGDisplayStreamCreateWithDispatchQueue(
                display,
                size.0 as usize,
                size.1 as usize,
                PIXEL_FORMAT_BGRA,
                std::ptr::null(),
                queue,
                &handler,
            );
            if stream.is_null() {
                dispatch_release(queue);
                return Err(OsError::Platform(
                    "CGDisplayStreamCreateWithDispatchQueue returned nothing".to_string(),
                ));
            }
            let stream = Stream {
                stream,
                queue,
                newest,
                _handler: handler,
            };
            let started = CGDisplayStreamStart(stream.stream);
            if started != 0 {
                return Err(OsError::Platform(format!(
                    "the display stream did not start (CGError {started})"
                )));
            }
            Ok(Box::new(stream))
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) use real::open;

/// The same name, so that this file is checked on a machine that is not
/// a Mac — see `lib.rs`. Never the platform chosen anywhere else.
#[cfg(not(target_os = "macos"))]
pub(crate) fn open(
    _area: Option<crate::screen::Area>,
) -> Result<Box<dyn crate::record::Grab>, crate::error::OsError> {
    unreachable!("macos/record.rs is never the platform module outside macOS")
}
