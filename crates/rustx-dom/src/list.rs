//! A list of many rows that mounts only the rows in view.

use crate::state::{Slot, cell, component_at, with_key};
use crate::{AttributeValue, Element, Event, Handler};

/// Rows mounted above and below the visible ones, so that a wheel turn
/// shows rows already laid out rather than an empty band for a frame.
pub const OVERSCAN: usize = 8;

/// A scrolling list of `count` rows of `row_height` pixels, in a box
/// `height` pixels tall, that mounts only the rows in view plus
/// [`OVERSCAN`] on each side: 100 000 rows cost what 40 do.
///
/// `row(i)` draws row `i`; it is called for the mounted rows only, again
/// as they scroll into view. The box scrolls natively; its `onScroll`
/// moves the window of rows, and a frame renders again only when the
/// first visible row changes. Each row is keyed by its index unless it
/// carries a `key` of its own, and a row's `let mut` state lives while the
/// row is mounted (scrolled far away and back, it starts again).
///
/// ```rust,ignore
/// fn Page() -> Element {
///     let names: Vec<String> = (0..100_000).map(|i| format!("file {i}")).collect();
///     return <main>
///         {rustx::virtual_list(names.len(), 28.0, 600.0, |i| <div className="row">{names[i].clone()}</div>)}
///     </main>;
/// }
/// ```
///
/// Native engine (`onScroll` carries the offset there).
// shortcut: fixed row height only; measure rows (a height per row, a
// prefix sum to find the first) when a page needs rows of varying height.
#[track_caller]
pub fn virtual_list(
    count: usize,
    row_height: f64,
    height: f64,
    row: impl Fn(usize) -> Element,
) -> Element {
    let at = std::panic::Location::caller();
    let slot = Slot {
        file: at.file(),
        line: at.line(),
        column: at.column(),
    };
    // An instance of its own: its offset is its state, and two lists in
    // one page (two call sites) do not share it.
    component_at(slot, || {
        let first = cell(slot, || 0usize);
        let row_height = row_height.max(1.0);
        let (start, end) = shown(count, row_height, height, first.get());
        let rows: Vec<Element> = (start..end)
            .map(|i| {
                with_key(i, || match row(i) {
                    Element::Tag(mut tag) => {
                        // Keyed, so a scroll by one row inserts one and
                        // removes one rather than rewriting every row.
                        tag.key.get_or_insert_with(|| i.into());
                        Element::Tag(tag)
                    }
                    other => Element::tag("div").key(i).child(other).build(),
                })
            })
            .collect();
        let on_scroll = Handler::new(move |event: Event| {
            let at = ((event.scroll_top() / row_height).max(0.0) as usize).min(count);
            if at != first.get() {
                first.set(at);
            }
        });
        let style = |css: String| AttributeValue::Text(css);
        Element::tag("div")
            .attribute(
                "style",
                style(format!("height:{height}px;overflow-y:auto")),
            )
            .handler("onScroll", on_scroll)
            .child(
                Element::tag("div")
                    .attribute(
                        "style",
                        // The full height keeps the scrollbar true; the
                        // padding puts the mounted rows where they belong;
                        // the grid gives each row its height.
                        style(format!(
                            "box-sizing:border-box;height:{}px;padding-top:{}px;display:grid;grid-auto-rows:{row_height}px;align-content:start",
                            count as f64 * row_height,
                            start as f64 * row_height,
                        )),
                    )
                    .child(Element::Fragment(rows))
                    .build(),
            )
            .build()
    })
}

/// The rows to mount, `start..end`, when `first` is the first visible.
fn shown(count: usize, row_height: f64, height: f64, first: usize) -> (usize, usize) {
    let visible = (height.max(0.0) / row_height).ceil() as usize + 1;
    let start = first.min(count).saturating_sub(OVERSCAN);
    let end = (first + visible + OVERSCAN).min(count);
    (start, end)
}

#[cfg(test)]
mod tests {
    use super::shown;

    #[test]
    fn the_rows_in_view_and_the_overscan_are_mounted() {
        // 600 px of 28 px rows: 22 rows reach the box, then 8 each side.
        assert_eq!(shown(100_000, 28.0, 600.0, 0), (0, 31));
        assert_eq!(shown(100_000, 28.0, 600.0, 1000), (992, 1031));
        assert_eq!(shown(100_000, 28.0, 600.0, 99_990), (99_982, 100_000));
        assert_eq!(shown(10, 28.0, 600.0, 0), (0, 10));
        assert_eq!(shown(0, 28.0, 600.0, 0), (0, 0));
    }
}
