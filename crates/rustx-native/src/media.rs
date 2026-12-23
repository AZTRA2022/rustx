//! `<video>` and `<audio>` in the native window, played by GStreamer.
//!
//! `js/dom.js` gives the page `HTMLMediaElement` (play, pause, currentTime,
//! volume, playbackRate, the media events) over `host.media`, installed
//! here. Each element that loads a source gets a `playbin` whose video goes
//! to an appsink as RGBA frames and whose sound goes to the system's output
//! (`autoaudiosink`). The newest frame is shown in the element as a picture,
//! the way a canvas is (`crate::canvas::show`): CSS sizes it, `object-fit`
//! places it.
//!
//! What GStreamer decodes is what is installed: on Debian,
//! gstreamer1.0-plugins-base and -good (WebM, Ogg, VP8/9, Opus, Vorbis,
//! FLAC, WAV) and gstreamer1.0-libav (H.264, AAC, MP3 ...). A file nothing
//! decodes is an `error` event with GStreamer's words, as a browser's
//! MediaError is.
//!
//! Sources: the application's own files (bundled or on disk), a granted
//! local file (`rustx::files::url`, `file://`), and http(s), which
//! GStreamer fetches itself.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use blitz_dom::Document as _;
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use gstreamer_video as gst_video;
use gstreamer_video::prelude::*;
use rquickjs::{Ctx, Exception, Function, Object};

/// The newest frame of a player, until it is shown.
struct Frame {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

struct Player {
    playbin: gst::Element,
    sink: gst_app::AppSink,
    frame: Arc<Mutex<Option<Frame>>>,
    size: Arc<Mutex<(u32, u32)>>,
    /// The rate asked for, applied with every seek.
    rate: f64,
    ended: bool,
    /// Duration last reported to the page, to tell it when it changes.
    duration: f64,
}

thread_local! {
    static PLAYERS: RefCell<HashMap<u64, Player>> = RefCell::new(HashMap::new());
}

/// GStreamer, started once; the reason when it cannot be.
fn started() -> Result<(), String> {
    static INIT: OnceLock<Result<(), String>> = OnceLock::new();
    INIT.get_or_init(|| gst::init().map_err(|e| format!("GStreamer could not start: {e}")))
        .clone()
}

/// The URI GStreamer opens for a page's `src`, or the bytes of an
/// application file it is fed from memory.
enum Source {
    Uri(String),
    Bytes(Vec<u8>),
}

fn source_of(src: &str) -> Result<Source, String> {
    let lower = src.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Ok(Source::Uri(src.to_string()));
    }
    if let Some(rest) = src
        .split(rustx_runtime::files::PATH)
        .nth(1)
        .filter(|_| src.contains(rustx_runtime::files::PATH))
    {
        let path = rustx_runtime::files::granted_path(rest)
            .ok_or("NotAllowedError: that file was not granted to the page")?;
        return gst::glib::filename_to_uri(&path, None)
            .map(|u| Source::Uri(u.to_string()))
            .map_err(|e| e.to_string());
    }
    if lower.starts_with("file://") {
        let path = gst::glib::filename_from_uri(src)
            .map_err(|e| e.to_string())?
            .0;
        if !rustx_runtime::files::is_granted(&path) {
            return Err("NotAllowedError: that file was not granted to the page".into());
        }
        return Ok(Source::Uri(src.to_string()));
    }
    // The application's own files.
    let path = src
        .split("://")
        .last()
        .unwrap_or(src)
        .trim_start_matches("app");
    let root = crate::js::with_doc_pub(|doc| doc.root.clone()).ok_or("the document is gone")?;
    let served = rustx_runtime::assets::serve(&root, path);
    if served.status != 200 {
        return Err(format!(
            "NotFoundError: {src} is not one of the application's files"
        ));
    }
    Ok(Source::Bytes(served.body))
}

fn open(id: u64, src: &str) -> Result<(), String> {
    started()?;
    close(id);
    let source = source_of(src)?;
    let playbin = gst::ElementFactory::make("playbin").build().map_err(|_| {
        "NotSupportedError: GStreamer's playbin is not installed (gstreamer1.0-plugins-base)"
            .to_string()
    })?;
    let frame = Arc::new(Mutex::new(None));
    let size = Arc::new(Mutex::new((0u32, 0u32)));
    let sink = gst_app::AppSink::builder()
        .caps(
            &gst_video::VideoCapsBuilder::new()
                .format(gst_video::VideoFormat::Rgba)
                .build(),
        )
        .max_buffers(1)
        .drop(true)
        .build();
    let take = {
        let (frame, size) = (frame.clone(), size.clone());
        move |sample: gst::Sample| {
            let (Some(buffer), Some(caps)) = (sample.buffer(), sample.caps()) else {
                return;
            };
            let Ok(info) = gst_video::VideoInfo::from_caps(caps) else {
                return;
            };
            let Ok(video) = gst_video::VideoFrameRef::from_buffer_ref_readable(buffer, &info)
            else {
                return;
            };
            let (w, h) = (info.width(), info.height());
            let stride = video.plane_stride()[0] as usize;
            let Ok(data) = video.plane_data(0) else {
                return;
            };
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for row in 0..h as usize {
                rgba.extend_from_slice(&data[row * stride..row * stride + w as usize * 4]);
            }
            *size.lock().unwrap_or_else(|p| p.into_inner()) = (w, h);
            *frame.lock().unwrap_or_else(|p| p.into_inner()) = Some(Frame {
                width: w,
                height: h,
                rgba,
            });
            rustx_runtime::host::wake();
        }
    };
    let take_preroll = take.clone();
    sink.set_callbacks(
        gst_app::AppSinkCallbacks::builder()
            .new_sample(move |s| {
                if let Ok(sample) = s.pull_sample() {
                    take(sample);
                }
                Ok(gst::FlowSuccess::Ok)
            })
            .new_preroll(move |s| {
                if let Ok(sample) = s.pull_preroll() {
                    take_preroll(sample);
                }
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );
    playbin.set_property("video-sink", &sink);
    let sink_kept = sink.clone();
    match source {
        Source::Uri(uri) => playbin.set_property("uri", &uri),
        Source::Bytes(bytes) => {
            playbin.set_property("uri", "appsrc://");
            let bytes = Arc::new(Mutex::new(Some(bytes)));
            playbin.connect("source-setup", false, move |values| {
                let src = values[1].get::<gst::Element>().ok()?;
                let appsrc = src.downcast::<gst_app::AppSrc>().ok()?;
                if let Some(data) = bytes.lock().unwrap_or_else(|p| p.into_inner()).take() {
                    appsrc.set_size(data.len() as i64);
                    appsrc.set_stream_type(gst_app::AppStreamType::Seekable);
                    // The bytes are served from where GStreamer asks:
                    // `seek_data` moves the read position.
                    let all = Arc::new(data);
                    let at = Arc::new(Mutex::new(0usize));
                    appsrc.set_callbacks(
                        gst_app::AppSrcCallbacks::builder()
                            .need_data({
                                let (all, at) = (all.clone(), at.clone());
                                move |src, _| {
                                    let mut pos = at.lock().unwrap_or_else(|p| p.into_inner());
                                    if *pos >= all.len() {
                                        let _ = src.end_of_stream();
                                        return;
                                    }
                                    let end = (*pos + 64 * 1024).min(all.len());
                                    let _ = src.push_buffer(gst::Buffer::from_slice(
                                        all[*pos..end].to_vec(),
                                    ));
                                    *pos = end;
                                }
                            })
                            .seek_data(move |_, offset| {
                                *at.lock().unwrap_or_else(|p| p.into_inner()) =
                                    (offset as usize).min(all.len());
                                true
                            })
                            .build(),
                    );
                }
                None
            });
        }
    }
    playbin
        .set_state(gst::State::Paused)
        .map_err(|_| "NotSupportedError: the source could not be opened".to_string())?;
    PLAYERS.with(|p| {
        p.borrow_mut().insert(
            id,
            Player {
                playbin,
                sink: sink_kept,
                frame,
                size,
                rate: 1.0,
                ended: false,
                duration: f64::NAN,
            },
        )
    });
    Ok(())
}

fn close(id: u64) {
    if let Some(player) = PLAYERS.with(|p| p.borrow_mut().remove(&id)) {
        let _ = player.playbin.set_state(gst::State::Null);
    }
}

fn with<T>(id: u64, f: impl FnOnce(&mut Player) -> Result<T, String>) -> Result<T, String> {
    PLAYERS.with(|p| match p.borrow_mut().get_mut(&id) {
        Some(player) => f(player),
        None => Err("InvalidStateError: the element has no source".into()),
    })
}

fn seek(player: &mut Player, at: Option<f64>) -> Result<(), String> {
    let position = match at {
        Some(t) => gst::ClockTime::from_nseconds((t.max(0.0) * 1e9) as u64),
        None => player
            .playbin
            .query_position::<gst::ClockTime>()
            .unwrap_or(gst::ClockTime::ZERO),
    };
    let flags = gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE;
    let done = if player.rate >= 0.0 {
        player.playbin.seek(
            player.rate,
            flags,
            gst::SeekType::Set,
            position,
            gst::SeekType::None,
            gst::ClockTime::NONE,
        )
    } else {
        player.playbin.seek(
            player.rate,
            flags,
            gst::SeekType::Set,
            gst::ClockTime::ZERO,
            gst::SeekType::Set,
            position,
        )
    };
    done.map_err(|_| "the media cannot seek there".to_string())?;
    player.ended = false;
    Ok(())
}

/// What happened to every player since the last call: `[id, event,
/// detail]` for loadedmetadata, durationchange, canplay, ended, error,
/// seeked.
fn poll() -> Vec<(f64, String, String)> {
    let mut out = Vec::new();
    PLAYERS.with(|p| {
        for (id, player) in p.borrow_mut().iter_mut() {
            let Some(bus) = player.playbin.bus() else {
                continue;
            };
            while let Some(message) = bus.pop() {
                use gst::MessageView;
                match message.view() {
                    MessageView::Eos(_) => {
                        player.ended = true;
                        out.push((*id as f64, "ended".into(), String::new()));
                    }
                    MessageView::Error(e) => {
                        out.push((*id as f64, "error".into(), e.error().to_string()));
                    }
                    MessageView::AsyncDone(_) => {
                        out.push((*id as f64, "settled".into(), String::new()))
                    }
                    MessageView::DurationChanged(_) => player.duration = f64::NAN,
                    _ => {}
                }
            }
            let duration = player
                .playbin
                .query_duration::<gst::ClockTime>()
                .map_or(f64::NAN, |d| d.nseconds() as f64 / 1e9);
            if !duration.is_nan() && duration != player.duration {
                player.duration = duration;
                out.push((*id as f64, "duration".into(), duration.to_string()));
            }
        }
    });
    out
}

/// Shows the newest frame of every player in its element.
fn present() {
    let frames: Vec<(u64, Frame)> = PLAYERS.with(|p| {
        p.borrow()
            .iter()
            .filter_map(|(id, player)| {
                Some((
                    *id,
                    player
                        .frame
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .take()?,
                ))
            })
            .collect()
    });
    if frames.is_empty() {
        return;
    }
    crate::js::with_doc_pub(|doc| {
        for (id, frame) in frames {
            let Some(node) = doc.ids.get(&id).copied() else {
                continue;
            };
            crate::canvas::show(
                &mut doc.html.inner_mut(),
                node,
                frame.width,
                frame.height,
                frame.rgba,
            );
        }
    });
}

fn throw<T>(ctx: &Ctx<'_>, r: Result<T, String>) -> rquickjs::Result<T> {
    r.map_err(|m| Exception::throw_message(ctx, &m))
}

pub(crate) fn install<'js>(ctx: &Ctx<'js>, host: &Object<'js>) -> rquickjs::Result<()> {
    let media = Object::new(ctx.clone())?;
    media.set(
        "open",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: f64, src: String| {
            throw(&ctx, open(id as u64, &src))
        })?,
    )?;
    media.set(
        "close",
        Function::new(ctx.clone(), |id: f64| close(id as u64))?,
    )?;
    media.set(
        "play",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: f64| {
            throw(
                &ctx,
                with(id as u64, |p| {
                    if p.ended {
                        seek(p, Some(0.0))?;
                    }
                    p.playbin
                        .set_state(gst::State::Playing)
                        .map(|_| ())
                        .map_err(|_| "NotSupportedError: the media cannot play".to_string())
                }),
            )
        })?,
    )?;
    media.set(
        "pause",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: f64| {
            throw(
                &ctx,
                with(id as u64, |p| {
                    p.playbin
                        .set_state(gst::State::Paused)
                        .map(|_| ())
                        .map_err(|_| "the media cannot pause".to_string())
                }),
            )
        })?,
    )?;
    media.set(
        "seek",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: f64, at: f64| {
            throw(&ctx, with(id as u64, |p| seek(p, Some(at))))
        })?,
    )?;
    media.set(
        "rate",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: f64, rate: f64| {
            throw(
                &ctx,
                with(id as u64, |p| {
                    if rate == 0.0 || !rate.is_finite() {
                        return Err("NotSupportedError: the rate must be a non-zero number".into());
                    }
                    p.rate = rate;
                    seek(p, None)
                }),
            )
        })?,
    )?;
    media.set(
        "volume",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, id: f64, volume: f64, muted: bool| {
                throw(
                    &ctx,
                    with(id as u64, |p| {
                        p.playbin.set_property("volume", volume.clamp(0.0, 1.0));
                        p.playbin.set_property("mute", muted);
                        Ok(())
                    }),
                )
            },
        )?,
    )?;
    // [currentTime, duration, videoWidth, videoHeight, playing]
    media.set(
        "state",
        Function::new(ctx.clone(), |id: f64| -> Vec<f64> {
            with(id as u64, |p| {
                let position = p
                    .playbin
                    .query_position::<gst::ClockTime>()
                    .map_or(0.0, |t| t.nseconds() as f64 / 1e9);
                let (mut w, mut h) = *p.size.lock().unwrap_or_else(|e| e.into_inner());
                // Before the first frame is pulled, the size the decoder
                // negotiated.
                if w == 0
                    && let Some(info) = p
                        .sink
                        .static_pad("sink")
                        .and_then(|pad| pad.current_caps())
                        .and_then(|c| gst_video::VideoInfo::from_caps(&c).ok())
                {
                    (w, h) = (info.width(), info.height());
                }
                let playing = p.playbin.current_state() == gst::State::Playing;
                Ok(vec![
                    position,
                    p.duration,
                    w as f64,
                    h as f64,
                    if playing { 1.0 } else { 0.0 },
                ])
            })
            .unwrap_or_default()
        })?,
    )?;
    media.set(
        "poll",
        Function::new(ctx.clone(), || -> Vec<Vec<String>> {
            poll()
                .into_iter()
                .map(|(id, kind, detail)| vec![id.to_string(), kind, detail])
                .collect()
        })?,
    )?;
    media.set("present", Function::new(ctx.clone(), present)?)?;
    // What this machine can decode, by MIME type, for canPlayType.
    media.set(
        "canPlay",
        Function::new(ctx.clone(), |mime: String| -> String {
            if started().is_err() {
                return String::new();
            }
            let base = mime
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let needs: &[&str] = match base.as_str() {
                "video/webm" | "audio/webm" => &["matroskademux"],
                "video/mp4" | "audio/mp4" | "audio/aac" | "audio/x-m4a" => {
                    &["qtdemux", "avdec_aac"]
                }
                "video/ogg" | "audio/ogg" => &["oggdemux"],
                "audio/mpeg" | "audio/mp3" => &["mpegaudioparse"],
                "audio/wav" | "audio/wave" | "audio/x-wav" => &["wavparse"],
                "audio/flac" => &["flacparse"],
                "video/x-matroska" => &["matroskademux"],
                _ => return String::new(),
            };
            let codecs_ok =
                !mime.contains("avc1") || gst::ElementFactory::find("avdec_h264").is_some();
            if codecs_ok && needs.iter().all(|n| gst::ElementFactory::find(n).is_some()) {
                if mime.contains("codecs") {
                    "probably".into()
                } else {
                    "maybe".into()
                }
            } else {
                String::new()
            }
        })?,
    )?;
    host.set("media", media)?;
    Ok(())
}
