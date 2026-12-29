//! The page's own files (`<img src>`, `url()` in CSS, fonts), read from the
//! application's folder as the webview's custom scheme serves them.

use std::path::PathBuf;

use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};

/// The base every relative URL of the page resolves against.
pub const ORIGIN: &str = "rustx://app/";

pub struct Files {
    pub root: PathBuf,
}

impl NetProvider for Files {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        let url = request.url;
        let href = url.to_string();
        if url.scheme() == "data" {
            match data_url(&href) {
                Some(bytes) => handler.bytes(href, Bytes::from(bytes)),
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
                handler.bytes(href, Bytes::from(answer.body))
            } else {
                handler.error(href, format!("{}", answer.status))
            };
        }
        let served = rustx_runtime::assets::serve(&self.root, url.path());
        if served.status == 200 {
            handler.bytes(href, Bytes::from(served.body));
        } else {
            handler.error(href, format!("{}", served.status));
        }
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
