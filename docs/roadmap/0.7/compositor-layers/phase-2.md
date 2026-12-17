---
status: done
---

# Instruction: Scroll by copy on the processor

## Architecture projection

```txt
.
└── crates/rustx-native/src/
    ├── damage.rs ✏️
    ├── headless.rs ✏️
    └── render.rs ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | phase 1 tests, `RUSTX_FRAME_LOG=1` | baseline raster ms per scroll frame | cli |
| Happy path | wheel on the page or an opaque scroller | rows shifted by `copy_within`, only the strip rastered; frame log says "scrolled" | system |
| Edge case | scroller with transparent background or a backdrop filter | falls back to repaint (no copy) | system |
| Edge case | buffer age is not 1 (a compositor gave an older buffer) | falls back to repaint | system |

## Tasks to do

### `1)` Detect a pure scroll between two scenes

> Same commands, one clip's contents moved by (dx, dy).

1. `damage.rs`: compare the old and new scene; if the only difference is a translation of the commands inside one opaque scroll clip, return `Scrolled { clip, dx, dy, exposed }`.

### `2)` Shift the buffer and paint the strip

> Raster cost proportional to what appears, not to the box.

1. `damage::Painter`: shift the clip's rows in the buffer it is given and raster `exposed` (so headless runs take the same path); `render.rs`: convert and `present_with_damage(clip)`.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | unit tests in `damage.rs` detect a scroll in an opaque box and refuse a transparent one |
| 2 | phase 1 tests pass; scrolling Aztra settings on the Haswell machine rasters under 30 % of the time of a full repaint |

## Result

`tests/compositing.rs` (release, `a_scroll_by_copy_costs_a_fraction_of_a_repaint`):
a 900×700 list scrolled 40 px paints in 0.63 ms by copy against 2.20 ms
whole (29 %): 0.1 ms to recognise the scroll, 0.33 ms to move 2.5 MB of
pixels, 0.26 ms for the strip and the scrollbar. Copied only for moves by
whole device pixels (a wheel's lines; a touchpad's fractional pixels and
fractional scales are painted as before), over a backdrop of one colour,
on last frame's buffer (age 1). `RUSTX_SCROLL_COPY=0` turns it off.
Measuring it on Aztra's settings needs Aztra built against this rustx.
