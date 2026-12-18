---
objective: "Scrolling a box or the page, and animating transform or opacity, moves already painted pixels instead of painting them again, on the processor and on the GPU."
status: in-progress
---

# Plan: Compositor layers (rustx 0.7, 2 of 5)

Source: rustx 0.7 roadmap, item 2 (conversation of 2026-12-17): scrolling and animated subtrees cached as textures, scroll without repaint; measured on Aztra and on the GPUI comparison bench.

## Phases

| #   | Phase                                     | File                         | Depends on |
| --- | ----------------------------------------- | ---------------------------- | ---------- |
| 1   | Scroll and animation tests that lock pixels | [`phase-1.md`](./phase-1.md) | none       |
| 2   | Scroll by copy on the processor           | [`phase-2.md`](./phase-2.md) | 1          |
| 3   | Layers in the scene                       | [`phase-3.md`](./phase-3.md) | 1          |
| 4   | Layers as GPU textures                    | [`phase-4.md`](./phase-4.md) | 3          |
| 5   | Numbers, docs and gates                   | [`phase-5.md`](./phase-5.md) | 2, 4       |

## External sources

| URL | What it settled |
| --- | --- |
| https://developer.chrome.com/docs/chromium/renderingng-architecture | browsers promote scrollers and `transform`/`opacity`/`will-change` subtrees to layers and composite them; the model followed here |
| https://docs.rs/softbuffer/latest/softbuffer/struct.Buffer.html | `buffer.age()` and `present_with_damage`: a CPU scroll can shift the previous frame's pixels and present only the exposed strip |
| https://docs.rs/vello/0.12.1/vello/struct.Renderer.html | Vello 0.12 renders a scene to a texture (`render_to_texture`); the fork already registers textures as image resources (`vendor/anyrender_vello/src/window_renderer.rs:232`) |

## Impact

| Category | Verdict and evidence | Handled in |
| --- | --- | --- |
| runtime | none: softbuffer, vello and wgpu are already dependencies (render.rs, the `gpu` feature) | none |
| regression | high: changes what is painted where; `damage.rs` (`changed`, `cull`, `Painter::paint`) and `vendor/blitz-paint/src/render.rs` (scroll offsets at lines 308, 412, 728) are covered by `damage.rs`'s own unit tests (`:615`), `tests/paint.rs` and the headless apps; phase 1 adds pixel tests first | 1 |
| architecture | today one flat `anyrender::Scene` per frame, diffed against the last (`damage::changed`) and rastered where it differs; it becomes a tree: the page plus one recorded sub-scene per layer, each with its own cache and offset | 3, 4 |
| documentation | `performance.mdx` (scroll numbers), `engines.mdx` (what is a layer, `will-change`), `vendor/README.md` (blitz-paint change), `CHANGELOG.md` | 5 |

## Rules

| Rule | Why it applies |
| --- | --- |
| One cargo build at a time, `-j 2` | every phase builds rustx-native |
| UI fluidity is the top priority | scrolling is what Aztra users feel first |
| Patched upstream crates are published as `rustx-*` forks (vendor/README.md) | blitz-paint is modified |
| No `Co-Authored-By: Claude` in commits | each phase ends in a commit |

## Decisions

| Decision | Why |
| --- | --- |
| CPU scroll-by-copy ships before general layers | it is small (the buffer already keeps the last frame) and covers the most common case on machines without a GPU, such as the reference Haswell |
| Layers are chosen as browsers do: scroll containers, `will-change`, running CSS transform/opacity animations | predictable for web developers; no new API to learn; JavaScript-driven animations get a layer only through `will-change` |
| The scroll shift lives in `damage::Painter`, shared by the window and headless runs | the headless pixel tests then exercise the same code the window uses |
