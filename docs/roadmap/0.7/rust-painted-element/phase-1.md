---
status: pending
---

# Instruction: The paint hook in Blitz

## Architecture projection

```txt
.
├── crates/rustx-compiler/src/
│   ├── tags.rs ✏️
│   └── emit.rs ✏️
├── crates/rustx-native/Cargo.toml ✏️
└── vendor/
    ├── blitz-dom/src/
    │   ├── mutator.rs ✏️
    │   └── node/mod.rs ✏️
    └── blitz-paint/src/
        ├── render.rs ✏️
        └── lib.rs ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | `canvas.rs` tests and 2D-canvas scenarios green | baseline | cli |
| Happy path | an element with a registered painter id | the painter is called with the content box and the clip, its commands appear in the scene | system |
| Edge case | element scrolled, transformed, partly clipped | painter called with the right transform; nothing drawn outside the clip | system |
| Edge case | no painter registered for the id | nothing drawn, no panic | system |

## Tasks to do

### `1)` Call a painter from blitz-paint

> The missing half of Blitz's custom paint source.

1. Read Blitz's `custom-widget` (`custom_widget.rs`, `build_custom_widget_scenes`); turn the feature on and use it if it gives box, clip and transform; otherwise add what is missing.
2. blitz-paint: for `SpecialElementData::Canvas` with a custom paint id, call a `PaintHook` from the render context with (id, content box, scale, `&mut impl PaintScene`).
3. blitz-dom: accept the custom element tag as well as `<canvas src>`.
4. `rustx-compiler`: `tags.rs` `is_known` accepts `rustx-paint`; `emit.rs` no longer reports it as unknown.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | a test painter's rectangle appears at the element's position in a headless render, clipped by an `overflow: hidden` parent; canvas tests still pass |
