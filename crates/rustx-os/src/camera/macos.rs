//! The camera on macOS: AVFoundation.
//!
//! An `AVCaptureSession` with the device's input and an
//! `AVCaptureVideoDataOutput` asked for `32BGRA`: the output converts
//! from whatever the camera sends, so there is one pixel format to read
//! here. Its frames arrive on a dispatch queue of the session's, in the
//! one method of a small delegate class registered here
//! (`captureOutput:didOutputSampleBuffer:fromConnection:`), which copies
//! the pixels out as RGBA and wakes the capture thread.
//!
//! The device's own format nearest to the size asked is made active, and
//! the rate asked is set when that format can do it.
//!
//! # Permission
//!
//! macOS asks the user once per application. Before the session is made,
//! [`authorize`] reads the answer already given or asks for one
//! (`requestAccessForMediaType:completionHandler:`) and waits for it:
//! the dialog is the system's. The application must carry
//! `NSCameraUsageDescription` in its `Info.plist`
//! (`Config::permissions(&["camera"])`), or macOS ends it here.
//!
//! # Written, not run
//!
//! Compiled with `cargo check --target x86_64-apple-darwin` from a
//! Linux machine; never linked against the frameworks, never run against
//! a real camera.

use std::ffi::{CString, c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::Duration;

use block2::RcBlock;
use objc2::encode::{Encode, Encoding, RefEncode};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, NSObject, Sel};
use objc2::{ClassType, class, msg_send, sel};

use super::{Capture, Format, Pixels, Request, Source, convert};
use crate::error::OsError;

/// `CMSampleBufferRef`'s target.
#[repr(C)]
struct SampleBuffer {
    _opaque: [u8; 0],
}
// SAFETY: what the Objective-C runtime writes for a `CMSampleBufferRef`.
unsafe impl RefEncode for SampleBuffer {
    const ENCODING_REF: Encoding =
        Encoding::Pointer(&Encoding::Struct("opaqueCMSampleBuffer", &[]));
}

/// `CMFormatDescriptionRef`'s target.
#[repr(C)]
struct FormatDescription {
    _opaque: [u8; 0],
}
// SAFETY: what the runtime writes for a `CMFormatDescriptionRef`.
unsafe impl RefEncode for FormatDescription {
    const ENCODING_REF: Encoding =
        Encoding::Pointer(&Encoding::Struct("opaqueCMFormatDescription", &[]));
}

/// `CMTime`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct CMTime {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}
// SAFETY: the layout above, which is `CMTime`'s (`{?=qiIq}`).
unsafe impl Encode for CMTime {
    const ENCODING: Encoding = Encoding::Struct(
        "?",
        &[i64::ENCODING, i32::ENCODING, u32::ENCODING, i64::ENCODING],
    );
}

/// `kCMTimeFlags_Valid`.
const TIME_VALID: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy)]
struct CMVideoDimensions {
    width: i32,
    height: i32,
}

/// `kCVPixelFormatType_32BGRA`, `'BGRA'`.
const PIXEL_FORMAT_BGRA: u32 = u32::from_be_bytes(*b"BGRA");
/// `kCVPixelBufferLock_ReadOnly`.
const LOCK_READ_ONLY: u64 = 1;

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeVideo: *const AnyObject;
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMSampleBufferGetImageBuffer(buffer: *mut SampleBuffer) -> *mut c_void;
    fn CMVideoFormatDescriptionGetDimensions(
        description: *const FormatDescription,
    ) -> CMVideoDimensions;
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    static kCVPixelBufferPixelFormatTypeKey: *const AnyObject;
    fn CVPixelBufferLockBaseAddress(buffer: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferUnlockBaseAddress(buffer: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferGetBaseAddress(buffer: *mut c_void) -> *mut c_void;
    fn CVPixelBufferGetBytesPerRow(buffer: *mut c_void) -> usize;
    fn CVPixelBufferGetWidth(buffer: *mut c_void) -> usize;
    fn CVPixelBufferGetHeight(buffer: *mut c_void) -> usize;
    fn CVPixelBufferGetPixelFormatType(buffer: *mut c_void) -> u32;
}

// libdispatch, in libSystem.
unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attr: *const c_void) -> *mut AnyObject;
    fn dispatch_release(object: *mut AnyObject);
}

/// Any camera `devices` lists can be read: `system_profiler` lists
/// capture devices only.
pub fn can_capture(_id: &str) -> bool {
    true
}

/// Where the delegate puts the latest picture, for [`Capture::next`].
#[derive(Default)]
struct Inbox {
    latest: Mutex<Option<(u32, u32, Vec<u8>)>>,
    arrived: Condvar,
}

/// Each delegate's inbox, by the delegate's address: the class has no
/// instance variable, its one method looks itself up here.
static INBOXES: Mutex<Vec<(usize, Arc<Inbox>)>> = Mutex::new(Vec::new());

fn inbox_of(delegate: *const AnyObject) -> Option<Arc<Inbox>> {
    let inboxes = INBOXES.lock().unwrap_or_else(|e| e.into_inner());
    inboxes
        .iter()
        .find(|(at, _)| *at == delegate as usize)
        .map(|(_, inbox)| inbox.clone())
}

/// `captureOutput:didOutputSampleBuffer:fromConnection:`, on the
/// session's queue: the pixels out of the buffer, as RGBA.
extern "C" fn did_output(
    this: *mut AnyObject,
    _sel: Sel,
    _output: *mut AnyObject,
    buffer: *mut SampleBuffer,
    _connection: *mut AnyObject,
) {
    let Some(inbox) = inbox_of(this) else { return };
    // SAFETY: the sample buffer AVFoundation hands its delegate, valid for
    // the call; its image buffer is locked for reading while it is read.
    let picture = unsafe {
        let image = CMSampleBufferGetImageBuffer(buffer);
        if image.is_null() || CVPixelBufferGetPixelFormatType(image) != PIXEL_FORMAT_BGRA {
            return;
        }
        if CVPixelBufferLockBaseAddress(image, LOCK_READ_ONLY) != 0 {
            return;
        }
        let (width, height) = (CVPixelBufferGetWidth(image), CVPixelBufferGetHeight(image));
        let stride = CVPixelBufferGetBytesPerRow(image);
        let base = CVPixelBufferGetBaseAddress(image).cast::<u8>();
        let picture = (!base.is_null()).then(|| {
            let data = std::slice::from_raw_parts(base, stride * height);
            convert::bgrx_to_rgba(data, width as u32, height as u32, stride as isize)
                .ok()
                .map(|rgba| (width as u32, height as u32, rgba))
        });
        CVPixelBufferUnlockBaseAddress(image, LOCK_READ_ONLY);
        picture.flatten()
    };
    if let Some(picture) = picture {
        *inbox.latest.lock().unwrap_or_else(|e| e.into_inner()) = Some(picture);
        inbox.arrived.notify_all();
    }
}

fn delegate_class() -> Result<&'static AnyClass, OsError> {
    static CLASS: std::sync::OnceLock<Result<&'static AnyClass, OsError>> =
        std::sync::OnceLock::new();
    CLASS
        .get_or_init(|| {
            let mut builder = ClassBuilder::new(c"RustxCameraDelegate", NSObject::class())
                .ok_or_else(|| {
                    OsError::Platform(
                        "an Objective-C class named RustxCameraDelegate already exists".to_string(),
                    )
                })?;
            // SAFETY: the method takes three objects (the sample buffer is a
            // CoreMedia reference) and returns nothing, as this function does.
            unsafe {
                builder.add_method(
                    sel!(captureOutput:didOutputSampleBuffer:fromConnection:),
                    did_output
                        as extern "C" fn(
                            *mut AnyObject,
                            Sel,
                            *mut AnyObject,
                            *mut SampleBuffer,
                            *mut AnyObject,
                        ),
                );
            }
            Ok(builder.register())
        })
        .clone()
}

fn ns_string(text: &str) -> Result<Retained<AnyObject>, OsError> {
    let text = CString::new(text.replace('\0', " "))
        .map_err(|_| OsError::Failed("a NUL in a string".to_string()))?;
    let pointer: *const c_char = text.as_ptr();
    // SAFETY: a NUL-terminated UTF-8 string that outlives the call.
    let made: Option<Retained<AnyObject>> =
        unsafe { msg_send![class!(NSString), stringWithUTF8String: pointer] };
    made.ok_or_else(|| OsError::Failed("NSString refused a string".to_string()))
}

/// What `NSError` says.
fn described(error: *mut AnyObject) -> String {
    if error.is_null() {
        return "no reason given".to_string();
    }
    // SAFETY: an `NSError` the call wrote; `localizedDescription` is an
    // `NSString`, `UTF8String` a C string inside it.
    unsafe {
        let text: Option<Retained<AnyObject>> = msg_send![error, localizedDescription];
        let Some(text) = text else {
            return "no reason given".to_string();
        };
        let utf8: *const c_char = msg_send![&*text, UTF8String];
        if utf8.is_null() {
            return "no reason given".to_string();
        }
        std::ffi::CStr::from_ptr(utf8)
            .to_string_lossy()
            .into_owned()
    }
}

/// `AVAuthorizationStatus`.
const NOT_DETERMINED: isize = 0;
const RESTRICTED: isize = 1;
const AUTHORIZED: isize = 3;

/// How long the user may take to answer the system's dialog.
const ANSWER: Duration = Duration::from_secs(300);

/// Whether this application may use the camera, asking the user when
/// they have not been asked yet.
fn authorize() -> Result<(), OsError> {
    // SAFETY: a class method taking the media type constant.
    let status: isize = unsafe {
        msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: AVMediaTypeVideo]
    };
    let granted = match status {
        AUTHORIZED => true,
        NOT_DETERMINED => {
            let (said, heard) = mpsc::channel();
            let answer = RcBlock::new(move |granted: Bool| {
                let _ = said.send(granted.as_bool());
            });
            // SAFETY: the documented call; the block is copied by AVFoundation
            // and called once, on a queue of its own.
            unsafe {
                let _: () = msg_send![
                    class!(AVCaptureDevice),
                    requestAccessForMediaType: AVMediaTypeVideo,
                    completionHandler: &*answer
                ];
            }
            heard.recv_timeout(ANSWER).map_err(|_| {
                OsError::Platform(format!(
                    "macOS asked whether this application may use the camera, and nobody answered in {} seconds",
                    ANSWER.as_secs()
                ))
            })?
        }
        RESTRICTED => {
            return Err(OsError::Platform(
                "the camera is restricted on this Mac (parental controls or a device profile)"
                    .to_string(),
            ));
        }
        _ => false,
    };
    if granted {
        Ok(())
    } else {
        Err(OsError::Platform(
            "the camera was refused: System Settings › Privacy & Security › Camera decides \
             whether this application may use it"
                .to_string(),
        ))
    }
}

/// The elements of an `NSArray`.
///
/// # Safety
///
/// `array` must be an `NSArray`.
unsafe fn elements(array: &AnyObject) -> Vec<Retained<AnyObject>> {
    // SAFETY: the caller guarantees `array` is an `NSArray`; `count` and `objectAtIndex:` within it.
    unsafe {
        let count: usize = msg_send![array, count];
        (0..count)
            .filter_map(|i| {
                let item: Option<Retained<AnyObject>> = msg_send![array, objectAtIndex: i];
                item
            })
            .collect()
    }
}

/// A device format's size.
///
/// # Safety
///
/// `format` must be an `AVCaptureDeviceFormat`.
unsafe fn size_of(format: &AnyObject) -> (u32, u32) {
    // SAFETY: the caller guarantees `format` is an `AVCaptureDeviceFormat`; a null description is checked.
    unsafe {
        let description: *const FormatDescription = msg_send![format, formatDescription];
        if description.is_null() {
            return (0, 0);
        }
        let d = CMVideoFormatDescriptionGetDimensions(description);
        (d.width.max(0) as u32, d.height.max(0) as u32)
    }
}

/// The highest rate a device format can do, and whether it can do `fps`.
///
/// # Safety
///
/// `format` must be an `AVCaptureDeviceFormat`.
unsafe fn rates_of(format: &AnyObject, fps: f64) -> (f64, bool) {
    // SAFETY: the caller guarantees `format` is an `AVCaptureDeviceFormat`; each range is an `AVFrameRateRange`.
    unsafe {
        let ranges: Option<Retained<AnyObject>> = msg_send![format, videoSupportedFrameRateRanges];
        let Some(ranges) = ranges else {
            return (0.0, false);
        };
        let mut best = 0.0f64;
        let mut can = false;
        for range in elements(&ranges) {
            let low: f64 = msg_send![&*range, minFrameRate];
            let high: f64 = msg_send![&*range, maxFrameRate];
            best = best.max(high);
            // Never above `high`: a frame shorter than the format allows
            // is an NSException in `setActiveVideoMinFrameDuration:`.
            can |= low <= fps + 0.01 && fps <= high;
        }
        (best, can)
    }
}

pub struct AvFoundation {
    session: Retained<AnyObject>,
    output: Retained<AnyObject>,
    delegate: Retained<AnyObject>,
    queue: *mut AnyObject,
    inbox: Arc<Inbox>,
    format: Format,
}

pub fn open(id: &str, request: Request) -> Result<Box<dyn Capture>, OsError> {
    autoreleasepool(|_| open_in_pool(id, request)).map(|c| Box::new(c) as Box<dyn Capture>)
}

fn open_in_pool(id: &str, request: Request) -> Result<AvFoundation, OsError> {
    let platform = |what: &str| OsError::Platform(format!("the camera {id}: {what}"));
    // SAFETY: every message below is AVFoundation's documented API, sent
    // with the argument and return types its headers declare.
    unsafe {
        let wanted = ns_string(id)?;
        let mut device: Option<Retained<AnyObject>> =
            msg_send![class!(AVCaptureDevice), deviceWithUniqueID: &*wanted];
        if device.is_none() {
            // `devices` names a camera by its name when it has no unique id.
            let all: Option<Retained<AnyObject>> =
                msg_send![class!(AVCaptureDevice), devicesWithMediaType: AVMediaTypeVideo];
            for candidate in all.as_deref().map(|a| elements(a)).unwrap_or_default() {
                let name: Option<Retained<AnyObject>> = msg_send![&*candidate, localizedName];
                let same: Bool = match &name {
                    Some(name) => msg_send![&**name, isEqualToString: &*wanted],
                    None => Bool::NO,
                };
                if same.as_bool() {
                    device = Some(candidate);
                    break;
                }
            }
        }
        let device = device.ok_or_else(|| OsError::NoSuchDevice(id.to_string()))?;
        // Only now: a camera that is not there is said so without a
        // permission dialog (which nobody answers on a CI machine).
        authorize()?;

        let mut error: *mut AnyObject = null_mut();
        let input: Option<Retained<AnyObject>> = msg_send![
            class!(AVCaptureDeviceInput),
            deviceInputWithDevice: &*device,
            error: &mut error
        ];
        let input = input.ok_or_else(|| platform(&described(error)))?;

        let session: Option<Retained<AnyObject>> = msg_send![class!(AVCaptureSession), new];
        let session = session.ok_or_else(|| platform("no capture session"))?;
        let output: Option<Retained<AnyObject>> = msg_send![class!(AVCaptureVideoDataOutput), new];
        let output = output.ok_or_else(|| platform("no video output"))?;

        let bgra: Option<Retained<AnyObject>> =
            msg_send![class!(NSNumber), numberWithUnsignedInt: PIXEL_FORMAT_BGRA];
        let bgra = bgra.ok_or_else(|| platform("no NSNumber"))?;
        let settings: Option<Retained<AnyObject>> = msg_send![
            class!(NSDictionary),
            dictionaryWithObject: &*bgra,
            forKey: kCVPixelBufferPixelFormatTypeKey
        ];
        let settings = settings.ok_or_else(|| platform("no NSDictionary"))?;
        let _: () = msg_send![&*output, setVideoSettings: &*settings];
        let _: () = msg_send![&*output, setAlwaysDiscardsLateVideoFrames: Bool::YES];

        let class = delegate_class()?;
        let delegate: Option<Retained<AnyObject>> = msg_send![class, new];
        let delegate = delegate.ok_or_else(|| platform("no delegate"))?;
        let inbox = Arc::new(Inbox::default());
        INBOXES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((Retained::as_ptr(&delegate) as usize, inbox.clone()));
        let queue = dispatch_queue_create(c"rustx-camera".as_ptr(), null());
        let _: () = msg_send![&*output, setSampleBufferDelegate: &*delegate, queue: queue];

        // From here, dropping `capture` undoes what was done.
        let mut capture = AvFoundation {
            session,
            output,
            delegate,
            queue,
            inbox,
            format: Format {
                width: request.width,
                height: request.height,
                fps: request.fps as f32,
                source: Source::Bgrx,
            },
        };

        let session = &*capture.session.clone();
        let _: () = msg_send![session, beginConfiguration];
        let can_in: Bool = msg_send![session, canAddInput: &*input];
        let can_out: Bool = msg_send![session, canAddOutput: &*capture.output];
        if !can_in.as_bool() || !can_out.as_bool() {
            let _: () = msg_send![session, commitConfiguration];
            return Err(platform("the capture session refused the camera (in use?)"));
        }
        let _: () = msg_send![session, addInput: &*input];
        let _: () = msg_send![session, addOutput: &*capture.output];
        let _: () = msg_send![session, commitConfiguration];

        // The device's format nearest the size asked, then the rate.
        let fps = f64::from(request.fps);
        let formats: Option<Retained<AnyObject>> = msg_send![&*device, formats];
        let chosen = formats
            .as_deref()
            .map(|f| elements(f))
            .unwrap_or_default()
            .into_iter()
            .map(|format| {
                let (w, h) = size_of(&format);
                let (top, can) = rates_of(&format, fps);
                let distance = (i64::from(w) - i64::from(request.width)).abs()
                    + (i64::from(h) - i64::from(request.height)).abs();
                (distance, !can, (w, h), top, can, format)
            })
            .min_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
        let mut error: *mut AnyObject = null_mut();
        let locked: Bool = msg_send![&*device, lockForConfiguration: &mut error];
        if let Some((_, _, (w, h), top, can, format)) = chosen
            && locked.as_bool()
        {
            let _: () = msg_send![&*device, setActiveFormat: &*format];
            let rate = if can { fps } else { top };
            if rate >= 1.0 {
                let duration = CMTime {
                    value: 1000,
                    // Down, so the frame is never shorter than `rate` allows.
                    timescale: (rate * 1000.0).floor() as i32,
                    flags: TIME_VALID,
                    epoch: 0,
                };
                let _: () = msg_send![&*device, setActiveVideoMinFrameDuration: duration];
                let _: () = msg_send![&*device, setActiveVideoMaxFrameDuration: duration];
            }
            capture.format.width = w;
            capture.format.height = h;
            capture.format.fps = rate as f32;
        }
        if locked.as_bool() {
            let _: () = msg_send![&*device, unlockForConfiguration];
        } else {
            let active: Option<Retained<AnyObject>> = msg_send![&*device, activeFormat];
            if let Some(active) = active {
                let (w, h) = size_of(&active);
                capture.format.width = w;
                capture.format.height = h;
            }
        }

        let _: () = msg_send![session, startRunning];
        let running: Bool = msg_send![session, isRunning];
        if !running.as_bool() {
            return Err(platform("the capture session did not start"));
        }
        Ok(capture)
    }
}

impl Capture for AvFoundation {
    fn format(&self) -> Format {
        self.format
    }

    fn next(&mut self, timeout: Duration) -> Result<Option<(u32, u32, Pixels)>, OsError> {
        let latest = self.inbox.latest.lock().unwrap_or_else(|e| e.into_inner());
        let (mut latest, _) = self
            .inbox
            .arrived
            .wait_timeout_while(latest, timeout, |l| l.is_none())
            .unwrap_or_else(|e| e.into_inner());
        Ok(latest
            .take()
            .map(|(width, height, rgba)| (width, height, Pixels::Rgba(Arc::new(rgba)))))
    }
}

impl Drop for AvFoundation {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            // SAFETY: the objects this capture made; the delegate is taken
            // off the output before the queue it runs on is released.
            unsafe {
                let _: () = msg_send![&*self.session, stopRunning];
                let none: *const AnyObject = null();
                let no_queue: *mut AnyObject = null_mut();
                let _: () =
                    msg_send![&*self.output, setSampleBufferDelegate: none, queue: no_queue];
                if !self.queue.is_null() {
                    dispatch_release(self.queue);
                }
            }
        });
        let at = Retained::as_ptr(&self.delegate) as usize;
        INBOXES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(of, _)| *of != at);
    }
}
