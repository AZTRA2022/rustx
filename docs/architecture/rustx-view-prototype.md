# rustx-view: the prototype measured (pure-Rust plan, phase 3, task 1)

`crates/rustx-view` is rustx's own engine: the runtime's commands applied to
an element tree of its own, inline styles read without a CSS engine, Taffy
for layout, Parley for text, Vello on the CPU, a winit window through
softbuffer. No Blitz, no Stylo, no JavaScript. `apps/counter` runs on it with
`cargo run --no-default-features --features view`.

## Measured on `apps/counter`

Release, empty target directory, no compiler cache; 4-core Intel Haswell,
Linux X11, display scale 1.08 (975x693 device pixels).

| | Blitz engine (`native-core`) | `rustx-view` |
|---|---|---|
| crates compiled | 299 | 175 |
| cold release build | 9 min 42 s | 4 min 47 s |
| program size | 35.5 MB | 15.9 MB |
| memory once shown (RSS) | 26.9 MB (bench, 0.6) | 23.8 MB |
| a whole frame (layout and paint) | — | 10.7 ms |

## Decision

Continue: under 200 crates and 40 MB, the thresholds the plan set.

## What the prototype does not do yet

- style sheets, selectors, `:hover`/`:focus`, `@media` (task 3 compiles them at build time);
- keyboard, focus, text fields, selection, IME, scrolling, accessibility;
- damage tracking: every frame repaints the window (rustx-native paints only what changed);
- list markers; `flex: 1` inside a `position: fixed` row (the window controls of counter sit left instead of right);
- npm components: a page that mounts one says so on stderr.
