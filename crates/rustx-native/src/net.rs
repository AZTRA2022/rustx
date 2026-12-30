//! The page's own files (`<img src>`, `url()` in CSS, fonts), read from the
//! application's folder as the webview's custom scheme serves them.

use std::path::PathBuf;

use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};

/// The base every relative URL of the page resolves against.
pub const ORIGIN: &str = "rustx://app/";

/// The page's files, served from `root` (and `data:`, `http(s):` URLs).
pub struct Files {
    /// The application's folder.
    pub root: PathBuf,
}

impl NetProvider for Files {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        let url = request.url;
        let href = url.to_string();
        if url.scheme() == "data" {
            match data_url(&href) {
                Some(bytes) => deliver(handler, href, bytes),
                None => handler.error(href, "bad data: URL".into()),
            }
            return;
        }
        if url.scheme() == "http" || url.scheme() == "https" {
            // An image, a stylesheet or a font from the network: fetched on a
            // thread of its own, the window never waits for it.
            std::thread::spawn(move || {
                match remote(&href) {
                    Ok(body) => handler.bytes(href, Bytes::from(body)),
                    Err(error) => handler.error(href, error),
                }
                // Arrived on this thread: the window draws it on the frame
                // this asks for, not on the next floor tick.
                rustx_runtime::host::wake();
            });
            return;
        }
        if url.scheme() != "rustx" {
            return handler.error(href, format!("{} URLs are not loaded", url.scheme()));
        }
        // A file the application granted the page (`rustx::files::url`),
        // as the webview's scheme serves it.
        if let Some(rest) = url.path().strip_prefix(rustx_runtime::files::PATH) {
            let answer = rustx_runtime::files::serve(rest, None, false);
            return if answer.status == 200 {
                deliver(handler, href, answer.body)
            } else {
                handler.error(href, format!("{}", answer.status))
            };
        }
        let served = rustx_runtime::assets::serve(&self.root, url.path());
        if served.status == 200 {
            deliver(handler, href, served.body);
        } else {
            handler.error(href, format!("{}", served.status));
        }
    }
}

/// Whether a picture is decoded off the interface thread: set by the window,
/// left off by the headless runner and the tests, whose first frame must
/// already hold every picture.
static OFF_THREAD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Pictures decoded on a worker since the last frame: their answers wait in
/// the document's queue, which nothing else drains while the page is still.
static LANDED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Whether pictures landed since the last call (the frame asks, then takes
/// them in and draws).
pub(crate) fn take_landed() -> bool {
    LANDED.swap(0, std::sync::atomic::Ordering::AcqRel) > 0
}

/// Decode pictures on worker threads from now on (the window calls this).
pub(crate) fn decode_off_thread() {
    OFF_THREAD.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Whether these bytes are a raster picture (what `image` decodes): PNG,
/// JPEG, WebP, GIF, BMP, ICO. A stylesheet, a font or an SVG is not.
fn is_picture(b: &[u8]) -> bool {
    b.starts_with(b"\x89PNG")
        || b.starts_with(&[0xFF, 0xD8, 0xFF])
        || (b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP")
        || b.starts_with(b"GIF8")
        || b.starts_with(b"BM")
        || b.starts_with(&[0, 0, 1, 0])
}

/// Hand the bytes over. A picture's handler decodes it in `bytes`, which on
/// the interface thread cost about 30 ms a thumbnail: a hundred results held
/// the window for 3 s. In a window it runs on a few worker threads instead,
/// and the window is woken when it lands, as a browser decodes images.
fn deliver(handler: Box<dyn NetHandler>, href: String, bytes: Vec<u8>) {
    if !OFF_THREAD.load(std::sync::atomic::Ordering::Relaxed) || !is_picture(&bytes) {
        return handler.bytes(href, Bytes::from(bytes));
    }
    type Job = Box<dyn FnOnce() + Send>;
    static POOL: std::sync::OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<Job>>> =
        std::sync::OnceLock::new();
    let pool = POOL.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Job>();
        let rx = std::sync::Arc::new(std::sync::Mutex::new(rx));
        // One core left to the interface thread.
        let workers =
            std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1).max(1));
        for i in 0..workers {
            let rx = rx.clone();
            let _ = std::thread::Builder::new()
                .name(format!("rustx-image-{i}"))
                .spawn(move || {
                    loop {
                        let job = match rx.lock().unwrap_or_else(|e| e.into_inner()).recv() {
                            Ok(job) => job,
                            Err(_) => return,
                        };
                        // A picture that panics its decoder is one picture missing.
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                        LANDED.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                        rustx_runtime::host::wake();
                    }
                });
        }
        std::sync::Mutex::new(tx)
    });
    let job: Job = Box::new(move || handler.bytes(href, Bytes::from(bytes)));
    if let Err(std::sync::mpsc::SendError(job)) =
        pool.lock().unwrap_or_else(|e| e.into_inner()).send(job)
    {
        job();
    }
}

/// A remote file, fetched once per process however many ask at the same
/// time (a page asks for the same font sheet twice), and kept on disk: a
/// page with Google Fonts names about ninety files, every start.
///
/// shortcut: the disk copy is never revalidated (no `Cache-Control`, no
/// `ETag`); fine for fonts and images, which change their URL when they
/// change. Upgrade when a page needs a remote file that changes in place.
fn remote(url: &str) -> Result<Vec<u8>, String> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    type Once = Arc<OnceLock<Result<Vec<u8>, String>>>;
    static FETCHED: OnceLock<Mutex<HashMap<String, Once>>> = OnceLock::new();
    let once = FETCHED
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(url.to_string())
        .or_default()
        .clone();
    once.get_or_init(|| {
        let file = cache_dir().map(|dir| {
            dir.join(format!("{:016x}", {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                url.hash(&mut h);
                h.finish()
            }))
        });
        if let Some(body) = file.as_ref().and_then(|f| std::fs::read(f).ok()) {
            return Ok(body);
        }
        let body = rustx_os::net::get(url, "rustx-native").map_err(|e| e.to_string())?;
        if let Some(file) = file {
            let _ = std::fs::create_dir_all(file.parent().unwrap_or(&file));
            let _ = std::fs::write(&file, &body);
        }
        Ok(body)
    })
    .clone()
}

/// `~/.cache/rustx/http` (or the system's own cache folder).
fn cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("rustx").join("http"))
}

/// The bytes of `data:[type][;base64],payload`.
pub(crate) fn data_url(href: &str) -> Option<Vec<u8>> {
    let (head, payload) = href.strip_prefix("data:")?.split_once(',')?;
    if head.ends_with(";base64") {
        base64(payload)
    } else {
        Some(percent(payload))
    }
}

fn percent(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 3 <= b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

fn base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        } as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn pictures_are_told_from_other_files() {
        assert!(super::is_picture(b"\x89PNG\r\n"));
        assert!(super::is_picture(&[0xFF, 0xD8, 0xFF, 0xE0]));
        assert!(super::is_picture(b"RIFF\0\0\0\0WEBPVP8 "));
        assert!(!super::is_picture(b"<svg xmlns"));
        assert!(!super::is_picture(b"body { color: red }"));
        assert!(!super::is_picture(b"wOFF"));
    }

    #[test]
    fn data_urls_decode() {
        assert_eq!(
            super::data_url("data:text/plain;base64,aGk=").unwrap(),
            b"hi"
        );
        assert_eq!(
            super::data_url("data:image/svg+xml,%3Csvg%3E").unwrap(),
            b"<svg>"
        );
    }
}

#[cfg(all(test, feature = "js"))]
mod blob_tests {
    use blitz_dom::Document as _;
    use serde_json::json;

    /// three.js's GLTFLoader: a texture in the model is a `blob:` URL that
    /// ImageBitmapLoader fetches and hands to `createImageBitmap` as a Blob,
    /// with `imageOrientation: "flipY"`.
    #[test]
    fn a_blob_url_is_fetched_and_decoded_into_a_bitmap() {
        let html = blitz_html::HtmlDocument::from_html(
            "<html><body><div id=app></div></body></html>",
            blitz_dom::DocumentConfig {
                ua_stylesheets: crate::ua::sheets(),
                base_url: Some(super::ORIGIN.to_string()),
                net_provider: Some(std::sync::Arc::new(super::Files {
                    root: std::env::temp_dir(),
                })),
                ..Default::default()
            },
        );
        let mut doc = crate::NativeDoc::new(html);
        doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
            window_size: (800, 600),
            ..Default::default()
        });
        // 1×2 PNG: red above blue.
        let png = "[137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,1,0,0,0,2,8,6,0,0,0,153,129,182,39,0,0,0,17,73,68,65,84,120,156,99,248,207,192,0,68,12,255,255,3,0,17,248,3,253,117,2,46,72,0,0,0,0,73,69,78,68,174,66,96,130]";
        doc.set_scripts(vec![format!(
        "window.__rustx_react = {{ mount(name, container) {{ \
           const url = URL.createObjectURL(new Blob([new Uint8Array({png})], {{ type: 'image/png' }})); \
           fetch(url).then((r) => r.blob()).then((b) => createImageBitmap(b, {{ imageOrientation: 'flipY' }})) \
             .then((bmp) => {{ const d = bmp._bitmap.data; container.setAttribute('data-r', [bmp.width, bmp.height, d[0], d[2]].join(' ')); }}, \
                   (e) => container.setAttribute('data-r', 'error ' + e.message)); \
         }}, unmount() {{}} }};"
    )]);
        doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "P", {}, []])]);
        let mut got = String::new();
        for _ in 0..200 {
            doc.run_js();
            doc.inner_mut().handle_messages();
            let inner = doc.inner();
            let app = inner.get_element_by_id("app").unwrap();
            got = inner
                .get_node(app)
                .unwrap()
                .attr(blitz_dom::LocalName::from("data-r"))
                .unwrap_or_default()
                .to_string();
            drop(inner);
            if !got.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // Flipped: the blue row comes first.
        assert_eq!(got, "1 2 0 255");
    }
}
