//! The camera where it is not written: neither Linux, Windows nor macOS.
//!
//! [`super::TEST_PATTERN`] still opens here.

use super::{Capture, Request};
use crate::error::OsError;

pub fn can_capture(_id: &str) -> bool {
    true
}

pub fn open(_id: &str, _request: Request) -> Result<Box<dyn Capture>, OsError> {
    Err(OsError::Unsupported(
        "reading the camera on this platform",
    ))
}
