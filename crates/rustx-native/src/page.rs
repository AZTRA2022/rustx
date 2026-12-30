//! The document the window starts from: the application's `index.html`,
//! with its stylesheets in it and its scripts out.

use std::path::Path;

/// The page at `entry` under `root` (or the application's own document),
/// ready for Blitz: `<link rel=stylesheet>` read from `root` and inlined,
/// `<script>` taken out and returned in order (their text, a `src` read from
/// `root`), for the JavaScript engine to run when the page first needs it. When the page links no
/// stylesheet, the `.css` files at the top of `root` are used, `tailwind.css`
/// first: that is where a rustx build puts the styles its bundle would load.
pub fn load(root: &Path, entry: &str, document: Option<&str>) -> (String, Vec<String>) {
    let html = match document {
        Some(d) => d.to_string(),
        None => {
            std::fs::read_to_string(root.join(entry.trim_start_matches('/'))).unwrap_or_else(|_| {
                "<!doctype html><html><head></head><body><div id=\"app\"></div></body></html>"
                    .to_string()
            })
        }
    };
    let (html, linked) = inline_links(&html, root);
    let scripts = scripts(&html, root);
    let mut html = strip(&html, "<script", "</script>");
    if !linked {
        let mut sheets: Vec<_> = std::fs::read_dir(root)
            .map(|d| {
                d.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "css"))
                    .collect()
            })
            .unwrap_or_default();
        sheets.sort_by_key(|p| (p.file_name().is_none_or(|n| n != "tailwind.css"), p.clone()));
        let css: String = sheets
            .iter()
            .filter_map(|p| std::fs::read_to_string(p).ok())
            .map(|c| format!("<style>{c}</style>"))
            .collect();
        html = insert_head(&html, &css);
    }
    let html = insert_head(
        &html,
        &format!(
            "<style>{}</style>",
            rustx_runtime::base::css_with(std::env::var_os("RUSTX_INTER").is_some())
        ),
    );
    // The application's own sheets (the Tailwind one `#[rustx::main]`
    // compiled in, `Config::stylesheet`), last in `<head>`, so they win
    // over the page's, as the webview's `<style>` did. No JavaScript.
    let own: String = STYLESHEETS
        .lock()
        .map(|sheets| {
            sheets
                .iter()
                .map(|css| format!("<style id=\"rustx-stylesheet\">{css}</style>"))
                .collect()
        })
        .unwrap_or_default();
    let html = insert_head_end(&html, &own);
    (html, scripts)
}

static STYLESHEETS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// A stylesheet every window of this process starts with, after the page's
/// own: the engine adds it to the document itself, with no script.
pub fn add_stylesheet(css: &str) {
    if let Ok(mut sheets) = STYLESHEETS.lock()
        && !sheets.iter().any(|s| s == css)
    {
        sheets.push(css.to_string());
    }
}

/// `what` just before `</head>` (or at the start of `<body>`, or the end).
fn insert_head_end(html: &str, what: &str) -> String {
    if what.is_empty() {
        return html.to_string();
    }
    match html.find("</head>").or_else(|| html.find("<body")) {
        Some(i) => format!("{}{what}{}", &html[..i], &html[i..]),
        None => format!("{html}{what}"),
    }
}

/// The text of each `<script>`, in order: inline, or the file its `src`
/// names under `root` (a remote one is skipped).
fn scripts(html: &str, root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find("<script") {
        let Some(open_end) = rest[i..].find('>').map(|j| i + j + 1) else {
            break;
        };
        let tag = &rest[i..open_end];
        let Some(close) = rest[open_end..].find("</script>").map(|j| open_end + j) else {
            break;
        };
        let src = tag.split("src=").nth(1).and_then(|v| {
            let q = v.chars().next()?;
            (q == '"' || q == '\'').then(|| v[1..].split(q).next().unwrap_or("").to_string())
        });
        match src {
            Some(src) if !src.contains("://") => {
                if let Ok(text) = std::fs::read_to_string(root.join(src.trim_start_matches('/'))) {
                    out.push(text);
                }
            }
            Some(_) => {}
            None => out.push(rest[open_end..close].to_string()),
        }
        rest = &rest[close + 9..];
    }
    out
}

fn insert_head(html: &str, what: &str) -> String {
    match html.find("<head>") {
        Some(i) => format!("{}{what}{}", &html[..i + 6], &html[i + 6..]),
        None => format!("{what}{html}"),
    }
}

/// `<link rel="stylesheet" href="x.css">` becomes `<style>` with the file.
fn inline_links(html: &str, root: &Path) -> (String, bool) {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    let mut any = false;
    while let Some(i) = rest.find("<link") {
        out.push_str(&rest[..i]);
        let end = rest[i..].find('>').map_or(rest.len(), |j| i + j + 1);
        let tag = &rest[i..end];
        let href = tag.split("href=").nth(1).and_then(|v| {
            let q = v.chars().next()?;
            (q == '"' || q == '\'').then(|| v[1..].split(q).next().unwrap_or("").to_string())
        });
        match (tag.contains("stylesheet"), href) {
            (true, Some(h)) if !h.contains("://") => {
                any = true;
                let css = std::fs::read_to_string(root.join(h.trim_start_matches('/')))
                    .unwrap_or_default();
                out.push_str(&format!("<style>{css}</style>"));
            }
            _ => out.push_str(tag),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    (out, any)
}

fn strip(s: &str, open: &str, close: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(open) {
        out.push_str(&rest[..i]);
        match rest[i..].find(close) {
            Some(j) => rest = &rest[i + j + close.len()..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn links_are_inlined_and_scripts_dropped() {
        let dir = std::env::temp_dir().join(format!("rustx-native-page-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.css"), "p{color:red}").unwrap();
        std::fs::write(dir.join("b.js"), "fromfile()").unwrap();
        let (html, scripts) = super::load(
            &dir,
            "/x",
            Some(
                "<html><head><link rel=\"stylesheet\" href=\"/a.css\"><script src=\"/b.js\"></script></head><body><script>bad()</script><p id=k>hi</p></body></html>",
            ),
        );
        assert!(
            html.contains("p{color:red}")
                && !html.contains("bad()")
                && html.contains("<p id=k>hi</p>")
        );
        assert_eq!(scripts, ["fromfile()", "bad()"]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
