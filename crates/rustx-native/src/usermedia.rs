//! The pictures of `navigator.mediaDevices` in the native window: a camera
//! opened by `getUserMedia({ video })` (`rustx_os::camera`), the screen of
//! `getDisplayMedia()` (`rustx_os::record`), and the pixels a
//! page hands over for a canvas's `captureStream()`. Both are shown in a
//! `<video>` whose `srcObject` is the stream, as a frame of a played file is
//! (`crate::canvas::show`): CSS sizes it, `object-fit` places it.
//!
//! The microphone's tracks, `MediaRecorder` and the Web Audio stream nodes
//! are `src/audio.rs`'s (feature `audio`); `js/streams.js` is the page's side
//! of both.
//!
//! A camera that sends MJPEG (most USB webcams) is decoded by
//! `rustx-os/camera`, which the `camera` feature of this crate turns on.
//! Without it the track ends at its first frame, and says why.

use std::cell::RefCell;
use std::collections::HashMap;

use blitz_dom::Document as _;
use rquickjs::{ArrayBuffer, Ctx, Exception, Function, Object};
use rustx_os::camera;

enum Source {
    Camera(camera::Camera),
    Screen(rustx_os::record::Recording),
}

struct Track {
    source: Source,
    /// The index of the last frame shown.
    shown: u64,
}

fn keep(source: Source) -> u32 {
    TRACKS.with(|t| {
        let (next, tracks) = &mut *t.borrow_mut();
        *next += 1;
        tracks.insert(*next, Track { source, shown: 0 });
        *next
    })
}

thread_local! {
    static TRACKS: RefCell<(u32, HashMap<u32, Track>)> = RefCell::new((0, HashMap::new()));
}

/// The page's exception, named as a browser names `getUserMedia`'s.
fn refused(ctx: &Ctx<'_>, error: &rustx_os::OsError) -> rquickjs::Error {
    let name = match error {
        rustx_os::OsError::NoSuchDevice(_) => "NotFoundError",
        rustx_os::OsError::Unsupported(_) => "NotSupportedError",
        _ => "NotReadableError",
    };
    Exception::throw_message(ctx, &format!("{name}: {error}"))
}

/// `pixels` shown in the element `node` of the page.
fn show(node: f64, width: u32, height: u32, pixels: Vec<u8>) {
    crate::js::with_doc_pub(|doc| {
        if let Some(n) = crate::js::node_of(doc, node) {
            crate::canvas::show(&mut doc.html.inner_mut(), n, width, height, pixels);
        }
    });
}

pub(crate) fn install<'js>(ctx: &Ctx<'js>, host: &Object<'js>) -> rquickjs::Result<()> {
    let streams = Object::new(ctx.clone())?;
    // cameras() -> [[deviceId, label], …]
    streams.set(
        "cameras",
        Function::new(ctx.clone(), || -> Vec<Vec<String>> {
            camera::cameras()
                .into_iter()
                .map(|d| vec![d.id, d.name])
                .collect()
        })?,
    )?;
    // open(deviceId or "", width, height, fps) -> [track, width, height, fps]
    streams.set(
        "open",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, id: String, width: f64, height: f64, fps: f64| {
                let side = |v: f64, or: u32| if v >= 1.0 { v as u32 } else { or };
                let mut request = camera::Request::new(side(width, 640), side(height, 480));
                if fps >= 1.0 {
                    request = request.fps(fps as u32);
                }
                let opened = if id.is_empty() {
                    camera::open_default(request)
                } else {
                    camera::open(&id, request)
                };
                let camera = opened.map_err(|e| refused(&ctx, &e))?;
                let format = camera.format();
                let track = keep(Source::Camera(camera));
                Ok::<_, rquickjs::Error>(vec![
                    track as f64,
                    format.width as f64,
                    format.height as f64,
                    format.fps as f64,
                ])
            },
        )?,
    )?;
    // screen(fps) -> track: the whole screen, recorded.
    streams.set(
        "screen",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, fps: f64| {
            let fps = if fps >= 1.0 { fps as u32 } else { 30 };
            let recording = rustx_os::record::start(rustx_os::record::Request::screen().fps(fps))
                .map_err(|e| refused(&ctx, &e))?;
            Ok::<_, rquickjs::Error>(keep(Source::Screen(recording)))
        })?,
    )?;
    // stop(track): the camera is closed, the recording stopped.
    streams.set(
        "stop",
        Function::new(ctx.clone(), |track: u32| {
            TRACKS.with(|t| t.borrow_mut().1.remove(&track));
        })?,
    )?;
    // present(track, node) -> [width, height] when a new frame was shown in
    // the element, [] when none came. Throws when the camera ended.
    streams.set(
        "present",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, track: u32, node: f64| {
            let frame = TRACKS.with(|t| {
                let mut t = t.borrow_mut();
                let Some(tr) = t.1.get_mut(&track) else {
                    return Ok(None);
                };
                let shown = tr.shown;
                let new = match &tr.source {
                    Source::Camera(camera) => {
                        if let Some(why) = camera.ended() {
                            return Err(why);
                        }
                        match camera.latest().filter(|f| f.index != shown) {
                            Some(f) => Some((f.index, f.width, f.height, f.rgba()?.to_vec())),
                            None => None,
                        }
                    }
                    Source::Screen(recording) => {
                        recording.latest().filter(|f| f.index != shown).map(|f| {
                            let mut rgba = f.bgra.to_vec();
                            for px in rgba.as_chunks_mut::<4>().0 {
                                px.swap(0, 2);
                            }
                            (f.index, f.width, f.height, rgba)
                        })
                    }
                };
                if let Some((index, ..)) = &new {
                    tr.shown = *index;
                }
                Ok(new)
            });
            let (width, height, rgba) = match frame {
                Ok(Some((_, w, h, rgba))) => (w, h, rgba),
                Ok(None) => return Ok(vec![]),
                Err(why) => return Err(refused(&ctx, &why)),
            };
            show(node, width, height, rgba);
            Ok::<_, rquickjs::Error>(vec![width, height])
        })?,
    )?;
    // show(node, width, height, rgba): pixels the page handed over (a
    // canvas's stream), shown in the element.
    streams.set(
        "show",
        Function::new(
            ctx.clone(),
            |node: f64, width: f64, height: f64, rgba: ArrayBuffer<'js>| {
                let (w, h) = (width.max(1.0) as u32, height.max(1.0) as u32);
                // SAFETY: copied out before any script runs that could
                // detach or resize the buffer.
                let Some(bytes) = (unsafe { rgba.as_bytes() }).map(<[u8]>::to_vec) else {
                    return;
                };
                if bytes.len() == w as usize * h as usize * 4 {
                    show(node, w, h, bytes);
                }
            },
        )?,
    )?;
    host.set("streams", streams)?;
    Ok(())
}
