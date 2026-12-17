---
status: pending
---

# Instruction: Scroll and animation tests that lock pixels

## Architecture projection

```txt
.
└── crates/rustx-native/tests/
    └── compositing.rs ✅
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | headless pages: a long list in an `overflow: auto` box, a sticky header, a fixed toolbar, a `transform` animation | fixtures render | system |
| Happy path | scroll the box by 1, 37 and 400 px | each frame's pixels equal a fresh full paint at that offset | system |
| Edge case | scroll with a sticky header and a fixed element over the box | they stay put, pixel-equal to a full paint | system |
| Edge case | a nested scroller inside a scroller | both offsets honoured | system |

## Tasks to do

### `1)` Pixel-equality tests for scrolling and animation

> Any later shortcut must give the same picture as painting everything.

1. `tests/compositing.rs`: render frame N incrementally and from scratch, compare RGBA (tolerance 0 on CPU).

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | the tests pass on main today and fail if a scroll frame is presented without the exposed strip |
