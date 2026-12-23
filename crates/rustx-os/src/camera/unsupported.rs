//! The camera where it is not written yet: macOS (AVFoundation needs an
//! `AVCaptureVideoDataOutput` delegate class, which is its own piece of
//! work) and whatever else is neither Linux nor Windows.
//!
//! [`super::TEST_PATTERN`] still opens here.

use super::{Capture, Request};
use crate::error::OsError;

pub fn can_capture(_id: &str) -> bool {
    true
}

pub fn open(_id: &str, _request: Request) -> Result<Box<dyn Capture>, OsError> {
    Err(OsError::Unsupported(
        "reading the camera (AVFoundation capture is not written yet; the list of cameras is)",
    ))
}
