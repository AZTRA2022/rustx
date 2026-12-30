//! Stylesheets the application sets from Rust while the window is open
//! (`rustx::style`): named, in the order they were first set, read by the
//! engine at its next frame and put in the document as one sheet.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

static SHEETS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static VERSION: AtomicU64 = AtomicU64::new(0);

/// Set the sheet `name` (a new one goes last; a known one keeps its place).
pub fn set(name: &str, css: &str) {
    let mut sheets = SHEETS.lock().unwrap_or_else(|p| p.into_inner());
    match sheets.iter_mut().find(|(n, _)| n == name) {
        Some((_, old)) if old == css => return,
        Some((_, old)) => *old = css.to_string(),
        None => sheets.push((name.to_string(), css.to_string())),
    }
    drop(sheets);
    changed();
}

/// Take the sheet `name` away.
pub fn remove(name: &str) {
    let mut sheets = SHEETS.lock().unwrap_or_else(|p| p.into_inner());
    let before = sheets.len();
    sheets.retain(|(n, _)| n != name);
    let gone = sheets.len() != before;
    drop(sheets);
    if gone {
        changed();
    }
}

fn changed() {
    VERSION.fetch_add(1, Ordering::AcqRel);
    crate::host::wake();
}

/// For an engine: the sheets as one CSS text, when they changed since the
/// version it last saw (`seen`, updated). `None` when nothing changed.
pub fn take_changed(seen: &mut u64) -> Option<String> {
    let now = VERSION.load(Ordering::Acquire);
    if now == *seen {
        return None;
    }
    *seen = now;
    let sheets = SHEETS.lock().unwrap_or_else(|p| p.into_inner());
    Some(
        sheets
            .iter()
            .map(|(_, css)| css.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_set_twice_is_replaced_in_place_and_removed_once() {
        let mut seen = VERSION.load(Ordering::Acquire);
        set("t-a", "a{}");
        set("t-b", "b{}");
        set("t-a", "a{color:red}");
        let css = take_changed(&mut seen).unwrap();
        let (a, b) = (css.find("a{color:red}").unwrap(), css.find("b{}").unwrap());
        assert!(a < b);
        assert_eq!(take_changed(&mut seen), None);
        remove("t-a");
        assert!(!take_changed(&mut seen).unwrap().contains("a{"));
        remove("t-b");
    }
}
