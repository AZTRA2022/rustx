//! The camera on Linux: V4L2, by its `ioctl`s.
//!
//! No crate and no C library beyond the libc `std` already links: the
//! few structures V4L2 exchanges are written below with the layout of
//! `<linux/videodev2.h>` on a 64-bit machine, and each one's size is
//! pinned by a test, because the size is part of the `ioctl` number
//! and a wrong one is refused by the kernel with `ENOTTY`.
//!
//! The capture is the classic one: four buffers mapped from the driver
//! (`VIDIOC_REQBUFS`, `mmap`), queued, and taken back one at a time
//! (`VIDIOC_DQBUF`) as the camera fills them. A taken buffer is copied
//! or converted, and queued again at once.
//!
//! # Which pixel format
//!
//! YUYV when the size asked is 640×480 or less, MJPEG above it when the
//! camera offers it: a USB 2 webcam has the bandwidth for 640×480 YUYV
//! at 30 frames a second, and for 1280×720 YUYV at about 10.

use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::raw::{c_int, c_ulong, c_void};
use std::os::unix::fs::OpenOptionsExt;
use std::sync::Arc;
use std::time::Duration;

use super::{Capture, Format, Pixels, Request, Source, convert};
use crate::error::OsError;

unsafe extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn mmap(
        addr: *mut c_void,
        len: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: i64,
    ) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
    fn poll(fds: *mut PollFd, count: c_ulong, timeout: c_int) -> c_int;
}

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

const PROT_READ: c_int = 1;
const PROT_WRITE: c_int = 2;
const MAP_SHARED: c_int = 1;
const POLLIN: i16 = 1;
const O_NONBLOCK: c_int = 0o4000;
const EINTR: i32 = 4;
const EAGAIN: i32 = 11;

const fn fourcc(code: &[u8; 4]) -> u32 {
    (code[0] as u32) | ((code[1] as u32) << 8) | ((code[2] as u32) << 16) | ((code[3] as u32) << 24)
}

const YUYV: u32 = fourcc(b"YUYV");
const MJPG: u32 = fourcc(b"MJPG");
const JPEG: u32 = fourcc(b"JPEG");
const RGB3: u32 = fourcc(b"RGB3");

const BUF_TYPE_VIDEO_CAPTURE: u32 = 1;
const MEMORY_MMAP: u32 = 1;
const FIELD_NONE: u32 = 1;
const CAP_VIDEO_CAPTURE: u32 = 0x0000_0001;
const CAP_VIDEO_OUTPUT: u32 = 0x0000_0002;
const CAP_STREAMING: u32 = 0x0400_0000;
const CAP_DEVICE_CAPS: u32 = 0x8000_0000;
const BUFFERS: u32 = 4;

/// `_IOC(dir, 'V', nr, size)`, as `<asm-generic/ioctl.h>` builds it.
const fn ioc(dir: u32, nr: u32, size: usize) -> c_ulong {
    ((dir << 30) | ((size as u32) << 16) | ((b'V' as u32) << 8) | nr) as c_ulong
}
const WRITE: u32 = 1;
const READ: u32 = 2;

const VIDIOC_QUERYCAP: c_ulong = ioc(READ, 0, size_of::<Capability>());
const VIDIOC_ENUM_FMT: c_ulong = ioc(READ | WRITE, 2, size_of::<FmtDesc>());
const VIDIOC_S_FMT: c_ulong = ioc(READ | WRITE, 5, size_of::<V4lFormat>());
const VIDIOC_REQBUFS: c_ulong = ioc(READ | WRITE, 8, size_of::<RequestBuffers>());
const VIDIOC_QUERYBUF: c_ulong = ioc(READ | WRITE, 9, size_of::<Buffer>());
const VIDIOC_QBUF: c_ulong = ioc(READ | WRITE, 15, size_of::<Buffer>());
const VIDIOC_DQBUF: c_ulong = ioc(READ | WRITE, 17, size_of::<Buffer>());
const VIDIOC_STREAMON: c_ulong = ioc(WRITE, 18, size_of::<c_int>());
const VIDIOC_STREAMOFF: c_ulong = ioc(WRITE, 19, size_of::<c_int>());
const VIDIOC_S_PARM: c_ulong = ioc(READ | WRITE, 22, size_of::<StreamParm>());
const VIDIOC_ENUM_FRAMEINTERVALS: c_ulong = ioc(READ | WRITE, 75, size_of::<FrmIvalEnum>());

/// `v4l2_frmivalenum`: one frame interval a format offers at a size.
#[repr(C)]
struct FrmIvalEnum {
    index: u32,
    pixel_format: u32,
    width: u32,
    height: u32,
    kind: u32,
    /// Discrete: `[numerator, denominator]`; stepwise: min, max, step.
    fractions: [u32; 6],
    reserved: [u32; 2],
}
const FRMIVAL_TYPE_DISCRETE: u32 = 1;

#[repr(C)]
struct Capability {
    driver: [u8; 16],
    card: [u8; 32],
    bus_info: [u8; 32],
    version: u32,
    capabilities: u32,
    device_caps: u32,
    reserved: [u32; 3],
}

#[repr(C)]
struct FmtDesc {
    index: u32,
    kind: u32,
    flags: u32,
    description: [u8; 32],
    pixelformat: u32,
    mbus_code: u32,
    reserved: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PixFormat {
    width: u32,
    height: u32,
    pixelformat: u32,
    field: u32,
    bytesperline: u32,
    sizeimage: u32,
    colorspace: u32,
    private: u32,
    flags: u32,
    ycbcr_enc: u32,
    quantization: u32,
    xfer_func: u32,
}

/// `struct v4l2_format`: a type, then a 200-byte union aligned to 8
/// (one of its members holds a pointer).
#[repr(C)]
struct V4lFormat {
    kind: u32,
    _align: u32,
    pix: PixFormat,
    _rest: [u8; 200 - size_of::<PixFormat>()],
}

#[repr(C)]
struct RequestBuffers {
    count: u32,
    kind: u32,
    memory: u32,
    capabilities: u32,
    flags: u8,
    reserved: [u8; 3],
}

#[repr(C)]
struct Buffer {
    index: u32,
    kind: u32,
    bytesused: u32,
    flags: u32,
    field: u32,
    _align: u32,
    timestamp: [i64; 2],
    timecode: [u32; 4],
    sequence: u32,
    memory: u32,
    /// The union `m`: the offset to `mmap` for `MEMORY_MMAP`.
    offset: u64,
    length: u32,
    reserved2: u32,
    request_fd: u32,
    _tail: u32,
}

#[repr(C)]
struct StreamParm {
    kind: u32,
    capability: u32,
    capturemode: u32,
    /// `timeperframe`: seconds per frame, as a fraction.
    numerator: u32,
    denominator: u32,
    extendedmode: u32,
    readbuffers: u32,
    _rest: [u8; 200 - 24],
}

fn zeroed<T>() -> T {
    // Every structure above is plain integers, for which zero is a value.
    // SAFETY: only called for the `repr(C)` structures above, all integers and arrays of them, for which zero is a value.
    unsafe { std::mem::zeroed() }
}

/// One `ioctl`, retried on `EINTR`, with the error said with its name.
fn call<T>(fd: c_int, request: c_ulong, name: &str, arg: &mut T) -> Result<(), std::io::Error> {
    loop {
        // SAFETY: `arg` is a live, exclusively borrowed structure of the type `request` names.
        let answer = unsafe { ioctl(fd, request, arg as *mut T as *mut c_void) };
        if answer != -1 {
            return Ok(());
        }
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() != Some(EINTR) {
            return Err(std::io::Error::new(
                error.kind(),
                format!("{name}: {error}"),
            ));
        }
    }
}

fn refused(id: &str, error: std::io::Error) -> OsError {
    match error.raw_os_error() {
        Some(16) => OsError::Busy(id.to_string()),
        _ => OsError::Platform(format!("the camera {id}: {error}")),
    }
}

fn device_caps(file: &File) -> Option<u32> {
    let mut caps: Capability = zeroed();
    call(
        file.as_raw_fd(),
        VIDIOC_QUERYCAP,
        "VIDIOC_QUERYCAP",
        &mut caps,
    )
    .ok()?;
    Some(if caps.capabilities & CAP_DEVICE_CAPS != 0 {
        caps.device_caps
    } else {
        caps.capabilities
    })
}

/// A v4l2loopback device: a virtual camera that some other program fills.
fn is_loopback(file: &File) -> bool {
    let mut caps: Capability = zeroed();
    call(
        file.as_raw_fd(),
        VIDIOC_QUERYCAP,
        "VIDIOC_QUERYCAP",
        &mut caps,
    )
    .is_ok()
        && caps.driver.starts_with(b"v4l2 loopback")
}

fn open_node(id: &str) -> Result<File, OsError> {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(O_NONBLOCK)
        .open(id)
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => OsError::NoSuchDevice(id.to_string()),
            std::io::ErrorKind::PermissionDenied => OsError::Platform(format!(
                "{id} cannot be opened by this account ({error}): it is usually \
                 group `video`, which the user has to be in"
            )),
            _ => refused(id, error),
        })
}

/// Whether this node is a picture source (and not, say, the metadata
/// node every UVC camera has beside its real one).
pub fn can_capture(id: &str) -> bool {
    let Ok(file) = open_node(id) else {
        return false;
    };
    device_caps(&file)
        .is_some_and(|caps| caps & CAP_VIDEO_CAPTURE != 0 && caps & CAP_STREAMING != 0)
}

/// The pixel formats this camera offers.
fn formats(fd: c_int) -> Vec<u32> {
    let mut found = Vec::new();
    for index in 0..64 {
        let mut desc: FmtDesc = zeroed();
        desc.index = index;
        desc.kind = BUF_TYPE_VIDEO_CAPTURE;
        if call(fd, VIDIOC_ENUM_FMT, "VIDIOC_ENUM_FMT", &mut desc).is_err() {
            break;
        }
        found.push(desc.pixelformat);
    }
    found
}

/// The fastest rate `format` offers at `width`×`height`, if the driver says.
fn fastest(fd: c_int, format: u32, width: u32, height: u32) -> Option<f32> {
    let mut best: Option<f32> = None;
    for index in 0..64 {
        let mut e: FrmIvalEnum = zeroed();
        e.index = index;
        e.pixel_format = format;
        e.width = width;
        e.height = height;
        if call(
            fd,
            VIDIOC_ENUM_FRAMEINTERVALS,
            "VIDIOC_ENUM_FRAMEINTERVALS",
            &mut e,
        )
        .is_err()
        {
            break;
        }
        // The shortest interval: a discrete one, or a range's minimum.
        let [n, d, ..] = e.fractions;
        if n > 0 {
            let fps = d as f32 / n as f32;
            best = Some(best.map_or(fps, |b| b.max(fps)));
        }
        if e.kind != FRMIVAL_TYPE_DISCRETE {
            break;
        }
    }
    best
}

/// Which of the formats offered to ask for, at this size. `rate` says the
/// fastest a format goes at that size (`None`: the driver does not say).
/// Raw pixels for small pictures and JPEG for large ones, as USB carries
/// them; but a format that keeps the rate asked comes first: a webcam
/// often gives 720p at 60 only in MJPEG, and YUYV at 10.
fn choose(offered: &[u32], request: Request, rate: impl Fn(u32) -> Option<f32>) -> Option<u32> {
    let large = u64::from(request.width) * u64::from(request.height) > 640 * 480;
    let mjpeg = [MJPG, JPEG].into_iter().find(|f| offered.contains(f));
    let raw = [YUYV, RGB3].into_iter().find(|f| offered.contains(f));
    let order: Vec<u32> = if large { [mjpeg, raw] } else { [raw, mjpeg] }
        .into_iter()
        .flatten()
        .collect();
    let keeps = |f: &u32| rate(*f).is_none_or(|fps| fps + 0.5 >= request.fps as f32);
    order.iter().copied().find(keeps).or_else(|| {
        // None keeps it: the one that comes closest.
        order
            .iter()
            .copied()
            .max_by(|a, b| rate(*a).unwrap_or(0.0).total_cmp(&rate(*b).unwrap_or(0.0)))
    })
}

struct Mapped {
    at: *mut c_void,
    length: usize,
}

pub struct V4l2 {
    id: String,
    file: File,
    buffers: Vec<Mapped>,
    format: Format,
    pixelformat: u32,
    stride: usize,
}

pub fn open(id: &str, request: Request) -> Result<Box<dyn Capture>, OsError> {
    let file = open_node(id)?;
    let fd = file.as_raw_fd();
    let caps = device_caps(&file)
        .ok_or_else(|| OsError::Platform(format!("{id} is not a V4L2 device")))?;
    if caps & CAP_VIDEO_CAPTURE == 0 && (caps & CAP_VIDEO_OUTPUT != 0 || is_loopback(&file)) {
        // v4l2loopback with `exclusive_caps=1`, before its producer starts.
        return Err(OsError::Platform(format!(
            "{id} is a virtual camera with nothing writing into it yet (v4l2loopback): \
             start its producer (scrcpy, ffmpeg) first"
        )));
    }
    if caps & CAP_VIDEO_CAPTURE == 0 || caps & CAP_STREAMING == 0 {
        return Err(OsError::Platform(format!(
            "{id} is not a camera that streams (a UVC camera's second node carries metadata only)"
        )));
    }
    let offered = formats(fd);
    let pixelformat = choose(&offered, request, |f| {
        fastest(fd, f, request.width, request.height)
    })
    .ok_or_else(|| {
        let names: Vec<String> = offered
            .iter()
            .map(|f| String::from_utf8_lossy(&f.to_le_bytes()).into_owned())
            .collect();
        OsError::Platform(format!(
            "{id} offers {} and none of YUYV, MJPEG or RGB24",
            names.join(", ")
        ))
    })?;

    let mut format: V4lFormat = zeroed();
    format.kind = BUF_TYPE_VIDEO_CAPTURE;
    format.pix.width = request.width;
    format.pix.height = request.height;
    format.pix.pixelformat = pixelformat;
    format.pix.field = FIELD_NONE;
    call(fd, VIDIOC_S_FMT, "VIDIOC_S_FMT", &mut format).map_err(|e| refused(id, e))?;
    // The driver answers with the nearest it can do.
    let pix = format.pix;

    let mut parm: StreamParm = zeroed();
    parm.kind = BUF_TYPE_VIDEO_CAPTURE;
    parm.numerator = 1;
    parm.denominator = request.fps.max(1);
    // Not every driver lets the rate be set; the default is then what it is.
    let fps = match call(fd, VIDIOC_S_PARM, "VIDIOC_S_PARM", &mut parm) {
        Ok(()) if parm.numerator > 0 => parm.denominator as f32 / parm.numerator as f32,
        _ => request.fps as f32,
    };

    let mut asked: RequestBuffers = zeroed();
    asked.count = BUFFERS;
    asked.kind = BUF_TYPE_VIDEO_CAPTURE;
    asked.memory = MEMORY_MMAP;
    call(fd, VIDIOC_REQBUFS, "VIDIOC_REQBUFS", &mut asked).map_err(|e| refused(id, e))?;
    if asked.count == 0 {
        return Err(OsError::Platform(format!("{id} gave no capture buffers")));
    }

    let mut capture = V4l2 {
        id: id.to_string(),
        file,
        buffers: Vec::new(),
        format: Format {
            width: pix.width,
            height: pix.height,
            fps,
            source: match pix.pixelformat {
                YUYV => Source::Yuyv,
                RGB3 => Source::Rgb,
                _ => Source::Mjpeg,
            },
        },
        pixelformat: pix.pixelformat,
        stride: pix.bytesperline as usize,
    };
    for index in 0..asked.count {
        let mut buffer: Buffer = zeroed();
        buffer.index = index;
        buffer.kind = BUF_TYPE_VIDEO_CAPTURE;
        buffer.memory = MEMORY_MMAP;
        call(fd, VIDIOC_QUERYBUF, "VIDIOC_QUERYBUF", &mut buffer).map_err(|e| refused(id, e))?;
        // SAFETY: `fd` is the open device; offset and length are the ones `VIDIOC_QUERYBUF` gave; unmapped in `Drop`.
        let at = unsafe {
            mmap(
                std::ptr::null_mut(),
                buffer.length as usize,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                fd,
                buffer.offset as i64,
            )
        };
        if at as isize == -1 {
            return Err(refused(id, std::io::Error::last_os_error()));
        }
        capture.buffers.push(Mapped {
            at,
            length: buffer.length as usize,
        });
        call(fd, VIDIOC_QBUF, "VIDIOC_QBUF", &mut buffer).map_err(|e| refused(id, e))?;
    }
    let mut kind = BUF_TYPE_VIDEO_CAPTURE as c_int;
    call(fd, VIDIOC_STREAMON, "VIDIOC_STREAMON", &mut kind).map_err(|e| refused(id, e))?;
    Ok(Box::new(capture))
}

impl Capture for V4l2 {
    fn format(&self) -> Format {
        self.format
    }

    fn next(&mut self, timeout: Duration) -> Result<Option<(u32, u32, Pixels)>, OsError> {
        let fd = self.file.as_raw_fd();
        let mut wait = PollFd {
            fd,
            events: POLLIN,
            revents: 0,
        };
        // SAFETY: `wait` is a live local, and the count is one.
        let ready = unsafe {
            poll(
                &mut wait,
                1,
                timeout.as_millis().min(i32::MAX as u128) as c_int,
            )
        };
        if ready == 0 {
            return Ok(None);
        }
        if ready < 0 {
            let error = std::io::Error::last_os_error();
            return if error.raw_os_error() == Some(EINTR) {
                Ok(None)
            } else {
                Err(refused(&self.id, error))
            };
        }
        let mut buffer: Buffer = zeroed();
        buffer.kind = BUF_TYPE_VIDEO_CAPTURE;
        buffer.memory = MEMORY_MMAP;
        if let Err(error) = call(fd, VIDIOC_DQBUF, "VIDIOC_DQBUF", &mut buffer) {
            if error.raw_os_error() == Some(EAGAIN) {
                return Ok(None);
            }
            // ENODEV: unplugged while streaming.
            return Err(if error.raw_os_error() == Some(19) {
                OsError::NoSuchDevice(self.id.clone())
            } else {
                refused(&self.id, error)
            });
        }
        let mapped = &self.buffers[buffer.index as usize];
        let used = (buffer.bytesused as usize).min(mapped.length);
        // SAFETY: the buffer the driver handed back is mapped at `at` for `length` bytes, and `used` is at most that.
        let data = unsafe { std::slice::from_raw_parts(mapped.at as *const u8, used) };
        let (width, height) = (self.format.width, self.format.height);
        let converted = match self.pixelformat {
            YUYV => convert::yuyv_to_rgba(data, width, height, self.stride)
                .map(|p| Pixels::Rgba(Arc::new(p))),
            RGB3 => convert::rgb_to_rgba(data, width, height, self.stride)
                .map(|p| Pixels::Rgba(Arc::new(p))),
            _ => Ok(Pixels::Jpeg(Arc::new(
                convert::complete_jpeg(data).into_owned(),
            ))),
        };
        // Back to the driver before anything can fail.
        let requeued = call(fd, VIDIOC_QBUF, "VIDIOC_QBUF", &mut buffer);
        let pixels = match converted {
            Ok(pixels) => pixels,
            // A frame cut short (a USB hiccup) is skipped, not fatal.
            Err(_) => return Ok(None),
        };
        requeued.map_err(|e| refused(&self.id, e))?;
        // A JPEG says its own size; a driver that scaled differently
        // than it announced is believed by what it sent.
        let (width, height) = match &pixels {
            Pixels::Jpeg(jpeg) => convert::jpeg_size(jpeg).unwrap_or((width, height)),
            Pixels::Rgba(_) => (width, height),
        };
        Ok(Some((width, height, pixels)))
    }
}

impl Drop for V4l2 {
    fn drop(&mut self) {
        let mut kind = BUF_TYPE_VIDEO_CAPTURE as c_int;
        let _ = call(
            self.file.as_raw_fd(),
            VIDIOC_STREAMOFF,
            "VIDIOC_STREAMOFF",
            &mut kind,
        );
        for mapped in &self.buffers {
            // SAFETY: each mapping was made by `mmap` in `open` with this length, and is unmapped once.
            unsafe {
                munmap(mapped.at, mapped.length);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_structures_have_the_kernels_sizes() {
        // From <linux/videodev2.h> on x86_64 and aarch64.
        assert_eq!(size_of::<Capability>(), 104);
        assert_eq!(size_of::<FmtDesc>(), 64);
        assert_eq!(size_of::<V4lFormat>(), 208);
        assert_eq!(size_of::<RequestBuffers>(), 20);
        assert_eq!(size_of::<Buffer>(), 88);
        assert_eq!(size_of::<StreamParm>(), 204);
        assert_eq!(std::mem::offset_of!(Buffer, offset), 64);
        assert_eq!(std::mem::offset_of!(Buffer, memory), 60);
    }

    #[test]
    fn the_ioctl_numbers_are_the_kernels() {
        // As printed by a C program including <linux/videodev2.h>.
        assert_eq!(VIDIOC_QUERYCAP, 0x8068_5600);
        assert_eq!(VIDIOC_S_FMT, 0xC0D0_5605);
        assert_eq!(VIDIOC_REQBUFS, 0xC014_5608);
        assert_eq!(VIDIOC_QBUF, 0xC058_560F);
        assert_eq!(VIDIOC_DQBUF, 0xC058_5611);
        assert_eq!(VIDIOC_STREAMON, 0x4004_5612);
        assert_eq!(VIDIOC_S_PARM, 0xC0CC_5616);
        assert_eq!(VIDIOC_ENUM_FRAMEINTERVALS, 0xC034_564B);
    }

    #[test]
    fn a_format_that_keeps_the_rate_asked_comes_first() {
        let both = [MJPG, YUYV];
        // A webcam: 720p at 60 in MJPEG, 10 in YUYV; 480p at 30 in both.
        let webcam = |f: u32| Some(if f == MJPG { 60.0 } else { 10.0 });
        let small = Request::new(640, 480).fps(60);
        assert_eq!(choose(&both, small, webcam), Some(MJPG));
        assert_eq!(
            choose(&both, Request::new(640, 480).fps(10), webcam),
            Some(YUYV)
        );
        // Neither keeps it: the faster.
        let slow = |f: u32| Some(if f == MJPG { 30.0 } else { 15.0 });
        assert_eq!(
            choose(&both, Request::new(640, 480).fps(60), slow),
            Some(MJPG)
        );
        // 29.97 is 30.
        let ntsc = |_| Some(29.97);
        assert_eq!(
            choose(&both, Request::new(640, 480).fps(30), ntsc),
            Some(YUYV)
        );
    }

    #[test]
    fn small_sizes_ask_for_yuyv_and_large_ones_for_mjpeg() {
        let both = [MJPG, YUYV];
        let unknown = |_| None;
        assert_eq!(choose(&both, Request::new(640, 480), unknown), Some(YUYV));
        assert_eq!(choose(&both, Request::new(1280, 720), unknown), Some(MJPG));
        assert_eq!(
            choose(&[YUYV], Request::new(1920, 1080), unknown),
            Some(YUYV)
        );
        assert_eq!(choose(&[MJPG], Request::new(320, 240), unknown), Some(MJPG));
        assert_eq!(
            choose(&[fourcc(b"GREY")], Request::default(), unknown),
            None
        );
        assert_eq!(fourcc(b"YUYV"), 0x5659_5559);
    }
}
