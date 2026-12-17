---
status: pending
---

# Instruction: The public `Painted` trait

## Architecture projection

```txt
.
├── crates/rustx-native/src/
│   ├── painted.rs ✅
│   └── lib.rs ✏️
├── crates/rustx/src/
│   └── lib.rs ✏️
└── crates/rustx-native/tests/
    └── painted.rs ✅
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Happy path | `rustx::painted::register("chart", ChartPainter)` and `<rustx-paint name="chart" />` in `.rsx` | the chart paints, resizes with CSS | system |
| Happy path | same tag from a React component | identical | system |
| Edge case | painter state changed from Rust (`handle.invalidate()`) | repainted next frame, only its box damaged | system |

## Tasks to do

### `1)` Public API

> Small, stable, engine-neutral.

1. `trait Painted { fn paint(&mut self, cx: &mut PaintCx, size: Size); fn event(&mut self, cx: &mut EventCx, e: &Event) -> Handled { No } }`; `PaintCx` exposes `fill`, `stroke`, `glyphs` (Parley layout), `image`, `push_clip`.
2. Registry per window, `invalidate()` handle, re-exported from `rustx-app` as `rustx::painted`.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | `tests/painted.rs`: a painter draws a grid sized by CSS in `.rsx` and in React, pixels checked; `invalidate()` repaints only the element's box (frame log damage equals its rect) |
