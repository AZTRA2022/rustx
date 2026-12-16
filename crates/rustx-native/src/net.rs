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
        if url.scheme() != "rustx" {
            // shortcut: no network yet; the page's remote resources stay unloaded.
            return handler.error(href, "remote resources are not loaded".into());
        }
        // A file the application granted the page (`rustx::files::url`),
        // as the webview's scheme serves it.
        if let Some(rest) = url.path().strip_prefix(rustx_webview::files::PATH) {
            let answer = rustx_webview::files::serve(rest, None, false);
            return if answer.status == 200 {
                handler.bytes(href, Bytes::from(answer.body))
            } else {
                handler.error(href, format!("{}", answer.status))
            };
        }
        let served = rustx_webview::assets::serve(&self.root, url.path());
        if served.status == 200 {
            handler.bytes(href, Bytes::from(served.body));
        } else {
            handler.error(href, format!("{}", served.status));
        }
    }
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
        if b[i] == b'%' && i + 3 <= b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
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
