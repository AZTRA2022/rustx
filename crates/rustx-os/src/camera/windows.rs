//! The camera on Windows: Media Foundation's source reader.
//!
//! The device is opened by its symbolic link (the id `devices` lists),
//! and the source reader is asked for `RGB32` at the size and rate
//! wanted: with `MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING` it converts
//! from whatever the camera sends (YUY2, NV12, MJPEG) itself, so there
//! is one pixel format to read here.
//!
//! # Written, not run
//!
//! Compiled with `cargo check --target x86_64-pc-windows-gnu` from a
//! Linux machine; never run against a real camera.

use std::sync::Arc;
use std::time::Duration;

use windows::Win32::Media::MediaFoundation::{
    IMFMediaSource, IMFSourceReader, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, MF_MT_DEFAULT_STRIDE,
    MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
    MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_SOURCE_READERF_ENDOFSTREAM, MFCreateAttributes, MFCreateDeviceSource, MFCreateMediaType,
    MFCreateSourceReaderFromMediaSource, MFMediaType_Video, MFVideoFormat_RGB32,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::core::HSTRING;

use super::{Capture, Format, Pixels, Request, Source, convert};
use crate::error::OsError;

/// Any camera `devices` lists can be read: Media Foundation lists
/// capture sources only.
pub fn can_capture(_id: &str) -> bool {
    true
}

fn failed(id: &str, what: &str, error: windows::core::Error) -> OsError {
    // MF_E_HW_MFT_FAILED_START_STREAMING / E_ACCESSDENIED: someone else, or the privacy switch.
    if error.code().0 as u32 == 0x8007_0005 {
        return OsError::Platform(format!(
            "the camera {id} was refused ({what}): Settings › Privacy › Camera decides \
             whether desktop applications may use it"
        ));
    }
    OsError::Platform(format!("the camera {id}: {what}: {error}"))
}

pub struct MediaFoundation {
    id: String,
    reader: IMFSourceReader,
    source: IMFMediaSource,
    format: Format,
    stride: isize,
    // Dropped after the reader and the source (fields drop in order):
    // Media Foundation, then COM, are put down last.
    _started: crate::platform::media::Started,
    _com: Com,
}

/// COM on this thread, for as long as the capture lives.
struct Com(bool);

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the `CoInitializeEx` that succeeded on this thread in `open`.
            unsafe { CoUninitialize() };
        }
    }
}

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

pub fn open(id: &str, request: Request) -> Result<Box<dyn Capture>, OsError> {
    // SAFETY: COM for this thread, left again by `Com`'s drop only when this call entered it.
    let com = Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok());
    let started = crate::platform::media::started();
    // SAFETY: COM and Media Foundation are up (`com`, `started`); every out-parameter is a live local, and each interface is used only after its creation succeeded.
    unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 2).map_err(|e| failed(id, "attributes", e))?;
        let attributes =
            attributes.ok_or_else(|| OsError::Platform("no attributes".to_string()))?;
        attributes
            .SetGUID(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
            )
            .map_err(|e| failed(id, "source type", e))?;
        attributes
            .SetString(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
                &HSTRING::from(id),
            )
            .map_err(|e| failed(id, "symbolic link", e))?;
        let source =
            MFCreateDeviceSource(&attributes).map_err(|_| OsError::NoSuchDevice(id.to_string()))?;

        let mut options = None;
        MFCreateAttributes(&mut options, 1).map_err(|e| failed(id, "attributes", e))?;
        let options = options.ok_or_else(|| OsError::Platform("no attributes".to_string()))?;
        options
            .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
            .map_err(|e| failed(id, "video processing", e))?;
        let reader = MFCreateSourceReaderFromMediaSource(&source, &options)
            .map_err(|e| failed(id, "source reader", e))?;

        let wanted = MFCreateMediaType().map_err(|e| failed(id, "media type", e))?;
        wanted
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| failed(id, "media type", e))?;
        wanted
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
            .map_err(|e| failed(id, "media type", e))?;
        let _ = wanted.SetUINT64(
            &MF_MT_FRAME_SIZE,
            (u64::from(request.width) << 32) | u64::from(request.height),
        );
        let _ = wanted.SetUINT64(&MF_MT_FRAME_RATE, (u64::from(request.fps) << 32) | 1);
        if reader.SetCurrentMediaType(STREAM, None, &wanted).is_err() {
            // That size or rate is not one the camera has: RGB32 at its own.
            let _ = wanted.DeleteItem(&MF_MT_FRAME_SIZE);
            let _ = wanted.DeleteItem(&MF_MT_FRAME_RATE);
            reader
                .SetCurrentMediaType(STREAM, None, &wanted)
                .map_err(|e| failed(id, "RGB32 output", e))?;
        }
        let current = reader
            .GetCurrentMediaType(STREAM)
            .map_err(|e| failed(id, "media type", e))?;
        let size = current.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0);
        let (width, height) = ((size >> 32) as u32, size as u32);
        let rate = current.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0);
        let fps = if rate as u32 == 0 {
            request.fps as f32
        } else {
            (rate >> 32) as f32 / rate as u32 as f32
        };
        let stride = current
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .map(|s| s as i32 as isize)
            .unwrap_or(width as isize * 4);
        Ok(Box::new(MediaFoundation {
            id: id.to_string(),
            reader,
            source,
            format: Format {
                width,
                height,
                fps,
                source: Source::Bgrx,
            },
            stride,
            _started: started,
            _com: com,
        }))
    }
}

impl Capture for MediaFoundation {
    fn format(&self) -> Format {
        self.format
    }

    fn next(&mut self, _timeout: Duration) -> Result<Option<(u32, u32, Pixels)>, OsError> {
        let mut flags = 0u32;
        let mut sample = None;
        // SAFETY: `reader` is live; `data` is read for the `length` bytes `Lock` gave, before `Unlock`.
        unsafe {
            self.reader
                .ReadSample(STREAM, 0, None, Some(&mut flags), None, Some(&mut sample))
                .map_err(|e| failed(&self.id, "reading a frame", e))?;
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Err(OsError::NoSuchDevice(self.id.clone()));
            }
            let Some(sample) = sample else {
                return Ok(None);
            };
            let buffer = sample
                .ConvertToContiguousBuffer()
                .map_err(|e| failed(&self.id, "a frame's buffer", e))?;
            let mut data = std::ptr::null_mut();
            let mut length = 0u32;
            buffer
                .Lock(&mut data, None, Some(&mut length))
                .map_err(|e| failed(&self.id, "a frame's buffer", e))?;
            let bytes = std::slice::from_raw_parts(data, length as usize);
            let rgba =
                convert::bgrx_to_rgba(bytes, self.format.width, self.format.height, self.stride);
            let _ = buffer.Unlock();
            match rgba {
                Ok(rgba) => Ok(Some((
                    self.format.width,
                    self.format.height,
                    Pixels::Rgba(Arc::new(rgba)),
                ))),
                Err(_) => Ok(None),
            }
        }
    }
}

impl Drop for MediaFoundation {
    fn drop(&mut self) {
        // SAFETY: the source this capture opened, shut down once.
        unsafe {
            let _ = self.source.Shutdown();
        }
    }
}
