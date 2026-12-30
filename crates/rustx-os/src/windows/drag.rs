//! Dragging out of the window, on Windows: `SHDoDragDrop`.
//!
//! # Type-checked, never run
//!
//! Checked with `cargo check --target x86_64-pc-windows-gnu`; it has
//! never run on Windows.
//!
//! # How
//!
//! An empty shell data object (`SHCreateDataObject`) is given the
//! formats by `SetData`: `CF_HDROP` (a `DROPFILES` and the paths, what
//! Explorer and every file target read) for files, and
//! `CF_UNICODETEXT` for all three kinds. `SHDoDragDrop` with no drop
//! source of ours uses the shell's own (it ends the drag when the
//! button is released, cancels on Escape) and draws the drag image.
//!
//! It is modal, as every Windows drag is: it runs its own message loop
//! and returns at the drop, so the [`Dragging`] it gives already holds
//! the outcome. Called with no button held, it returns at once with no
//! effect, which is [`Outcome::Cancelled`].
//!
//! OLE must be initialised on the calling thread (winit does it on its
//! own, as a drop target); `OleInitialize` is called again here, which
//! only counts once more and is undone at the end.
//!
//! [`Outcome::Cancelled`]: crate::drag::Outcome::Cancelled

use windows::Win32::Foundation::{GlobalFree, HGLOBAL, HWND, POINT};
use windows::Win32::System::Com::{
    DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropSource, OleInitialize, OleUninitialize,
};
use windows::Win32::UI::Shell::{DROPFILES, SHCreateDataObject, SHDoDragDrop};

use crate::drag::{Drag, Dragging, Outcome, What};
use crate::error::OsError;
use crate::window::Pane;

pub const AVAILABLE: bool = true;

/// `CF_UNICODETEXT`.
const CF_UNICODETEXT: u16 = 13;

fn refused(what: &str, error: impl std::fmt::Display) -> OsError {
    OsError::Platform(format!("dragging out of the window: {what}: {error}"))
}

/// Text as UTF-16, ended by a NUL.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// `CF_HDROP`'s bytes: a `DROPFILES`, then each path in UTF-16 ended by
/// a NUL, then one more NUL.
fn hdrop(paths: &[std::path::PathBuf]) -> Vec<u8> {
    let header = std::mem::size_of::<DROPFILES>();
    let mut bytes = vec![0u8; header];
    let files = DROPFILES {
        pFiles: header as u32,
        pt: POINT { x: 0, y: 0 },
        fNC: false.into(),
        fWide: true.into(),
    };
    // SAFETY: `DROPFILES` is plain data, copied into a buffer its size.
    unsafe {
        std::ptr::copy_nonoverlapping((&raw const files).cast::<u8>(), bytes.as_mut_ptr(), header);
    }
    for path in paths {
        for unit in wide(&path.to_string_lossy()) {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&0u16.to_le_bytes());
    bytes
}

/// Hand `bytes` to the data object under `format`; it owns them after.
fn give(data: &IDataObject, format: u16, bytes: &[u8]) -> Result<(), OsError> {
    // SAFETY: a moveable block the size of `bytes`, filled and unlocked,
    // then owned by the data object (`fRelease`), or freed here if it
    // refused it.
    unsafe {
        let block: HGLOBAL =
            GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|e| refused("memory", e))?;
        let at = GlobalLock(block);
        if at.is_null() {
            let _ = GlobalFree(Some(block));
            return Err(refused("memory", "GlobalLock failed"));
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at.cast::<u8>(), bytes.len());
        let _ = GlobalUnlock(block);
        let format = FORMATETC {
            cfFormat: format,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        let medium = STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: block },
            pUnkForRelease: std::mem::ManuallyDrop::new(None),
        };
        if let Err(e) = data.SetData(&format, &medium, true) {
            let _ = GlobalFree(Some(block));
            return Err(refused("the data object refused a format", e));
        }
    }
    Ok(())
}

/// Undoes this file's `OleInitialize` however the drag ends.
struct Ole;

impl Drop for Ole {
    fn drop(&mut self) {
        // SAFETY: paired with the successful `OleInitialize` that made this.
        unsafe { OleUninitialize() };
    }
}

pub fn start(pane: Pane, drag: &Drag) -> Result<Dragging, OsError> {
    // SAFETY: no reserved argument; an MTA thread is refused here.
    unsafe { OleInitialize(None) }.map_err(|e| {
        refused(
            "OLE could not be initialised on this thread (a drag starts on the window's thread)",
            e,
        )
    })?;
    let _ole = Ole;
    // SAFETY: an empty shell data object, no folder, no items.
    let data: IDataObject = unsafe { SHCreateDataObject(None, None, None::<&IDataObject>) }
        .map_err(|e| refused("the shell's data object", e))?;
    if let What::Files(paths) = &drag.what {
        give(&data, CF_HDROP.0, &hdrop(paths))?;
    }
    let text: Vec<u8> = wide(&drag.plain())
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    give(&data, CF_UNICODETEXT, &text)?;
    let window = pane.exists().then_some(HWND(pane.0 as *mut _));
    // SAFETY: a data object holding its formats, the shell's default
    // drop source, on an OLE thread.
    let effect = unsafe { SHDoDragDrop(window, &data, None::<&IDropSource>, DROPEFFECT_COPY) }
        .map_err(|e| refused("SHDoDragDrop", e))?;
    Ok(Dragging::ended(Ok(if effect == DROPEFFECT_NONE {
        Outcome::Cancelled
    } else {
        Outcome::Dropped
    })))
}
