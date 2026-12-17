---
objective: "An app can place a Rust component in its .rsx or React page that paints straight into the window's scene, receives pointer, keyboard and IME input, and lays out like any element."
status: pending
---

# Plan: Rust-painted element API (rustx 0.7, 4 of 5)

Source: rustx 0.7 roadmap, item 4 (conversation of 2026-12-17): a public GPUI-like element (paint into the Vello scene, hit-test, input, IME) mixed with .rsx and the DOM; measured on Aztra and on the GPUI comparison bench.

## Phases

| #   | Phase                                     | File                         | Depends on |
| --- | ----------------------------------------- | ---------------------------- | ---------- |
| 1   | The paint hook in Blitz                   | [`phase-1.md`](./phase-1.md) | none       |
| 2   | The public `Painted` trait                | [`phase-2.md`](./phase-2.md) | 1          |
| 3   | Input, focus and IME                      | [`phase-3.md`](./phase-3.md) | 2          |
| 4   | A real component: a virtual text view     | [`phase-4.md`](./phase-4.md) | 3          |
| 5   | Webview fallback, docs and gates          | [`phase-5.md`](./phase-5.md) | 4          |

## External sources

| URL | What it settled |
| --- | --- |
| https://docs.rs/gpui/latest/gpui/trait.Element.html | GPUI's element: request layout, prepaint, paint with bounds; the shape followed |
| https://docs.rs/winit/0.31.0-beta.2/winit/event/enum.Ime.html | IME events: `Preedit`, `Commit`, enabling and cursor area (`set_ime_cursor_area`) |
| https://docs.rs/parley/latest/parley/ | text layout already used by Blitz; a Rust element can shape its own text with the document's font context |

## Impact

| Category | Verdict and evidence | Handled in |
| --- | --- | --- |
| runtime | one new dependency, `ropey` (phase 4 text storage); Parley, Vello and winit are already in the tree | 4 |
| regression | medium: Blitz already has a `custom-widget` feature (`vendor/blitz-dom/src/node/custom_widget.rs:75` `trait Widget`, painted by `vendor/blitz-paint/src/lib.rs:59-104`), turned off in rustx-native's `Cargo.toml`; it also parses `<canvas src="…">` into `CanvasData { custom_paint_source_id }` (`vendor/blitz-dom/src/mutator.rs:1532`) but blitz-paint paints nothing for it; `canvas.rs` (2D canvas) uses the image path and must keep working (`tests/paint.rs`, canvas scenarios) | 1 |
| architecture | today every pixel comes from the DOM through blitz-paint; it adds a registry of Rust painters keyed by element, called by blitz-paint inside the element's box and clip, with layout size from CSS and input routed by `events.rs` | 1, 2, 3 |
| documentation | new guide `site/content/docs/guides/painted-elements.mdx`, `engines.mdx`, `vendor/README.md`, `CHANGELOG.md` | 5 |

## Rules

| Rule | Why it applies |
| --- | --- |
| Patched upstream crates are published as `rustx-*` forks | blitz-paint and blitz-dom change |
| No dummy components: every shipped component works for real (Aztra rule) | phase 4 ships a real text view, not a demo |
| One cargo build at a time, `-j 2` | every phase builds rustx-native |
| No `Co-Authored-By: Claude` in commits | each phase ends in a commit |

## Decisions

| Decision | Why |
| --- | --- |
| The element is a tag (`<rustx-paint name="…">`) sized by CSS; Rust paints inside its box | layout stays the DOM's, so painted elements mix with any page; the `.rsx` compiler must accept the tag (`rustx-compiler/src/tags.rs:151` knows HTML and SVG only) |
| Build on Blitz's `custom-widget` (`trait Widget`) where it fits, add only what it lacks | less fork surface than a new hook |
| Painting records into the same `anyrender::Scene` | works on CPU and GPU, with damage and layers (plan 2) for free |
