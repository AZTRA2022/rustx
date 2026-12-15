//! Whatever commands a page sends, in whatever order, the window does not
//! go down: a command the document cannot take is refused and counted, never
//! a panic. Random sequences over every verb, ids that exist and ids that do
//! not, text nodes as parents, nodes removed and then used.

use serde_json::{Value as Json, json};

/// A small, fixed-seed generator: the same sequences on every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len() as u64) as usize]
    }
}

const TAGS: &[&str] = &["div", "span", "button", "input", "textarea", "select", "option", "ul", "li", "p", "svg", "path", "img", "a", "table", "tr", "td"];
const ATTRS: &[&str] = &["class", "id", "style", "value", "checked", "disabled", "href", "src", "data-x", "aria-label", "viewBox", "d", "type"];
const VALUES: &[&str] = &["", "a", "color: red; display: flex", "display:none", "x y z", "true", "0 0 10 10", "M0 0L1 1", "checkbox", "100%", "<b>&amp;"];
const EVENTS: &[&str] = &["click", "input", "keydown", "pointerdown", "scroll", "focus", "change"];

fn random_ops(rng: &mut Rng, count: usize) -> Vec<Json> {
    let mut ops = vec![json!(["by", 1, "app"])];
    let mut next_id = 2u64;
    for _ in 0..count {
        // Mostly ids that exist, sometimes one that never did.
        let mut any = |rng: &mut Rng| if rng.below(10) == 0 { 10_000 + rng.below(5) } else { 1 + rng.below(next_id) };
        let op = match rng.below(12) {
            0 | 1 => {
                next_id += 1;
                json!(["el", next_id - 1, rng.pick(TAGS)])
            }
            2 => {
                next_id += 1;
                json!(["tx", next_id - 1, rng.pick(VALUES)])
            }
            3 => json!(["st", any(rng), rng.pick(VALUES)]),
            4 => json!(["sa", any(rng), rng.pick(ATTRS), rng.pick(VALUES)]),
            5 => json!(["ra", any(rng), rng.pick(ATTRS)]),
            6 => json!(["sp", any(rng), rng.pick(&["value", "checked", "scrollTop"]), rng.pick(VALUES), rng.below(5)]),
            7 | 8 => json!(["ap", any(rng), any(rng)]),
            9 => {
                let before = if rng.below(3) == 0 { Json::Null } else { json!(any(rng)) };
                json!(["ib", any(rng), any(rng), before])
            }
            10 => json!(["rm", 2 + rng.below(next_id)]),
            _ => json!(["on", any(rng), rng.pick(EVENTS)]),
        };
        ops.push(op);
    }
    ops
}

#[test]
fn random_command_sequences_never_bring_the_window_down() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for round in 0..300 {
        let html = blitz_html::HtmlDocument::from_html("<html><head></head><body><div id=app></div></body></html>", Default::default());
        let mut doc = rustx_native::NativeDoc::new(html);
        {
            use blitz_dom::Document as _;
            doc.inner_mut().set_viewport(blitz_traits::shell::Viewport { window_size: (640, 480), ..Default::default() });
        }
        let ops = random_ops(&mut rng, 80);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // In batches, with style and layout between them, as frames do.
            for batch in ops.chunks(8) {
                doc.apply(batch);
                use blitz_dom::Document as _;
                doc.inner_mut().resolve_frame(blitz_traits::time::Timestamp::ZERO);
            }
        }));
        assert!(result.is_ok(), "round {round} panicked; the commands were:\n{}", serde_json::to_string_pretty(&ops).unwrap());
    }
}
