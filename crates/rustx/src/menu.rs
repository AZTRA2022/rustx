//! Menus. [`popup`] and [`application`] are the system's own (see
//! `rustx::os::menu`); [`show`] and [`bar`] are drawn in the page, so they
//! look the same on Windows, macOS and Linux, where the system has none.
//!
//! ```no_run
//! use rustx::menu::{self, Item};
//!
//! // In an `onContextMenu` handler: where the pointer is, in the page.
//! # let event = rustx::Event::of("contextmenu");
//! menu::show(
//!     &[Item::new("copy", "Copy"), Item::separator(), Item::new("delete", "Delete")],
//!     (event.x, event.y),
//!     |picked| if let Some(id) = picked { println!("{id}") },
//! );
//! ```

use std::cell::RefCell;
use std::rc::Rc;

pub use rustx_os::menu::*;

use crate::{AttributeValue, Element, Handler, Node};

const CSS: &str = "\
#rustx-layer{position:fixed;left:0;top:0;width:0;height:0;z-index:2147483647}\
.rustx-menu-backdrop{position:fixed;left:0;top:0;width:100vw;height:100vh}\
.rustx-menu{position:fixed;min-width:180px;max-width:320px;padding:6px;box-sizing:border-box;\
display:flex;flex-direction:column;background:#fff;color:#1d1b20;border-radius:10px;\
border:1px solid rgba(0,0,0,.08);box-shadow:0 8px 28px rgba(0,0,0,.18);\
font:14px/1.3 system-ui,sans-serif;overflow:auto}\
.rustx-menu-item{display:flex;align-items:center;gap:8px;text-align:left;border:0;margin:0;\
padding:7px 12px;border-radius:6px;background:transparent;color:inherit;font:inherit;cursor:default}\
.rustx-menu-item:hover,.rustx-menu-item:focus-visible{background:rgba(103,80,164,.12);outline:none}\
.rustx-menu-tick{width:14px;flex:none}\
.rustx-menu-separator{height:1px;margin:5px 8px;background:rgba(0,0,0,.12)}\
.rustx-menubar{display:flex;gap:2px;padding:2px 6px;font:14px/1.3 system-ui,sans-serif;\
background:#f4f2f7;color:#1d1b20;border-bottom:1px solid rgba(0,0,0,.08)}\
.rustx-menubar>button{border:0;margin:0;padding:4px 10px;border-radius:6px;background:transparent;\
color:inherit;font:inherit}\
.rustx-menubar>button:hover,.rustx-menubar>button:focus-visible{background:rgba(103,80,164,.12);outline:none}\
@media (prefers-color-scheme:dark){.rustx-menu{background:#2b2930;color:#e6e0e9;\
border-color:rgba(255,255,255,.08)}.rustx-menu-separator{background:rgba(255,255,255,.14)}\
.rustx-menubar{background:#211f26;color:#e6e0e9;border-color:rgba(255,255,255,.08)}}";

thread_local! {
    /// The menu open now: its container, to take it away.
    /// Its tree is kept too: the handlers live as long as it does.
    static OPEN: RefCell<Option<(Node, crate::rustx_engine::tree::Mounted)>> =
        const { RefCell::new(None) };
}

/// Open a menu drawn in the page at `at` (page pixels, as an event's `x` and
/// `y` give them) and return at once; `on_pick` is called once, with the
/// chosen item's id, or `None` when the user clicks outside it or presses
/// Escape. A menu already open is closed first (its `on_pick` gets `None`).
///
/// Its items are buttons: Tab moves between them, Enter and Space choose.
/// It is drawn on every platform the same way, unlike [`popup`], which is
/// the system's own and does not exist on Linux.
pub fn show(items: &[Item], at: (f64, f64), on_pick: impl FnOnce(Option<String>) + 'static) {
    if let Err(error) = open(items, at, Box::new(on_pick)) {
        eprintln!("rustx::menu::show: {error}");
    }
}

/// Close the menu [`show`] opened, if one is; its `on_pick` gets `None`.
pub fn close() {
    if let Some((open, mounted)) = OPEN.with(|o| o.borrow_mut().take()) {
        let _ = open.remove();
        drop(mounted);
    }
    let owed = PENDING.with(|p| p.borrow_mut().take());
    if let Some(on_pick) = owed.and_then(|pick| pick.borrow_mut().take()) {
        on_pick(None);
    }
}

/// Where the menu goes: at the point, or above it and to its left when it
/// would cross the window's bottom or right edge, as a system menu flips.
/// Its size is estimated from its items (it is not drawn yet, so it cannot
/// be measured); CSS compares it with the window's (`100vw`, `100vh`): the
/// `clamp` is 0 when the menu fits and its whole size when it does not.
fn place(items: &[Item], at: (f64, f64)) -> String {
    let (x, y) = (at.0.max(0.0), at.1.max(0.0));
    let height = 14.0
        + items
            .iter()
            .map(|i| if i.label.is_empty() { 11.0 } else { 32.0 })
            .sum::<f64>();
    let longest = items
        .iter()
        .map(|i| i.label.chars().count())
        .max()
        .unwrap_or(0);
    let width = (longest as f64 * 7.5 + 48.0).clamp(180.0, 320.0);
    let flip = |at: f64, size: f64, window: &str| {
        format!(
            "max(0px,calc({at}px - clamp(0px,calc(({at}px + {size}px - {window}) * 1000),{size}px)))"
        )
    };
    format!(
        "left:{};top:{};max-height:calc(100vh - 8px)",
        flip(x, width, "100vw"),
        flip(y, height, "100vh")
    )
}

type Pick = Rc<RefCell<Option<Box<dyn FnOnce(Option<String>)>>>>;

fn open(
    items: &[Item],
    at: (f64, f64),
    on_pick: Box<dyn FnOnce(Option<String>)>,
) -> Result<(), crate::DomError> {
    close();
    styles();
    let document = crate::Document::current().ok_or(crate::DomError::NoContext)?;
    let layer = crate::rustx_engine::dom::layer()?;
    let container = document.create_element("div")?;
    layer.append_child(&container)?;
    let pick: Pick = Rc::new(RefCell::new(Some(on_pick)));
    let done = move |pick: &Pick, id: Option<String>| {
        // The first answer wins: a click on an item also reaches the backdrop.
        let on_pick = pick.borrow_mut().take();
        if let Some(on_pick) = on_pick {
            close();
            on_pick(id);
        }
    };
    let mut menu = Element::tag("div")
        .attribute("class", text("rustx-menu"))
        .attribute("role", text("menu"))
        .attribute("style", text(&place(items, at)));
    let mut first_taken = false;
    for item in items {
        if item.label.is_empty() {
            menu = menu.child(
                Element::tag("div")
                    .attribute("class", text("rustx-menu-separator"))
                    .attribute("role", text("separator"))
                    .build(),
            );
            continue;
        }
        let (pick, id, done) = (pick.clone(), item.id.clone(), done);
        let focused = std::mem::replace(&mut first_taken, true);
        let mut line = Element::tag("button")
            .attribute("class", text("rustx-menu-item"))
            // Focus in the menu at once: Escape and Enter reach it.
            .attribute("autofocus", AttributeValue::Flag(!focused))
            .attribute(
                "role",
                text(if item.checked.is_some() {
                    "menuitemcheckbox"
                } else {
                    "menuitem"
                }),
            )
            .handler(
                "click",
                Handler::new(move |_| done(&pick, Some(id.clone()))),
            );
        if let Some(checked) = item.checked {
            line = line
                .attribute("aria-checked", text(if checked { "true" } else { "false" }))
                .child(
                    Element::tag("span")
                        .attribute("class", text("rustx-menu-tick"))
                        .child(Element::Text(if checked { "✓" } else { "" }.into()))
                        .build(),
                );
        }
        menu = menu.child(line.child(Element::Text(item.label.clone())).build());
    }
    let (escape, outside) = ((pick.clone(), done), (pick.clone(), done));
    let menu = menu
        .handler(
            "keydown",
            Handler::new(move |event| {
                if event.key == "Escape" {
                    (escape.1)(&escape.0, None)
                }
            }),
        )
        .build();
    let backdrop = Element::tag("div")
        .attribute("class", text("rustx-menu-backdrop"))
        .handler(
            "click",
            Handler::new(move |_| (outside.1)(&outside.0, None)),
        )
        .build();
    let mounted = crate::rustx_engine::mount::mount_tree(
        Element::Fragment(vec![backdrop, menu]),
        &container,
    )?;
    OPEN.with(|o| *o.borrow_mut() = Some((container, mounted)));
    PENDING.with(|p| *p.borrow_mut() = Some(pick));
    Ok(())
}

thread_local! {
    /// The answer the open menu still owes.
    static PENDING: RefCell<Option<Pick>> = const { RefCell::new(None) };
}

/// The menus' stylesheet (`.rustx-menu`, `.rustx-menubar`), put in the page
/// now rather than at the first [`show`]: for a bar written in `.rsx` with
/// `class="rustx-menubar"`. Calling it again changes nothing.
pub fn styles() {
    crate::style::set("rustx-menu", CSS);
}

/// Where a menu opened by a button goes: under it, left-aligned, from the
/// button's click event.
///
/// ```ignore
/// <button onClick={move |event| menu::show(&file, menu::below(&event), move |id| last = id.unwrap_or_default())}>File</button>
/// ```
pub fn below(event: &crate::Event) -> (f64, f64) {
    (
        event.x - event.local_x,
        event.y - event.local_y + event.height,
    )
}

fn text(value: &str) -> AttributeValue {
    AttributeValue::Text(value.to_string())
}

/// A menu bar drawn in the page: one button per menu, each opening its items
/// under it with [`show`]. Put it at the top of the page's markup; `on_pick`
/// gets the chosen item's id. For a view built in Rust: in `.rsx`, a page's
/// state is written in its own `on…` handlers, so write the bar's buttons
/// there with [`show`] and [`below`] (see the documentation's menus page). On macOS the system's bar is [`application`];
/// this one is for Windows and Linux, where the bar belongs to the window
/// and rustx draws the window's whole content.
///
/// ```no_run
/// use rustx::menu::{self, Item};
/// let bar = menu::bar(
///     vec![
///         ("File", vec![Item::new("open", "Open…"), Item::new("quit", "Quit")]),
///         ("Edit", vec![Item::new("copy", "Copy")]),
///     ],
///     |id| println!("{id}"),
/// );
/// ```
pub fn bar(menus: Vec<(&str, Vec<Item>)>, on_pick: impl Fn(String) + 'static) -> Element {
    styles();
    let on_pick = Rc::new(on_pick);
    let mut row = Element::tag("div")
        .attribute("class", text("rustx-menubar"))
        .attribute("role", text("menubar"));
    for (title, items) in menus {
        let on_pick = on_pick.clone();
        row = row.child(
            Element::tag("button")
                .attribute("role", text("menuitem"))
                .attribute("aria-haspopup", text("menu"))
                .handler(
                    "click",
                    Handler::new(move |event| {
                        let on_pick = on_pick.clone();
                        show(&items, below(&event), move |id| {
                            if let Some(id) = id {
                                on_pick(id)
                            }
                        });
                    }),
                )
                .child(Element::Text(title.to_string()))
                .build(),
        );
    }
    row.build()
}
