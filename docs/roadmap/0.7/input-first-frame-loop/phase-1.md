---
status: pending
---

# Instruction: Latency probe and baseline

## Architecture projection

```txt
.
├── crates/rustx-native/src/
│   ├── host.rs ✏️
│   ├── render.rs ✏️
│   └── latency.rs ✅
└── bench/
    └── README.md ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | `RUSTX_LATENCY_LOG=1 target/release/counter` | the window opens | cli |
| Happy path | a person clicks the counter's button | one line: input → frame run → paint begun → presented, in ms, and the pacing wait | system |
| Edge case | the pacing decision for a redraw that comes 5 ms after a paint, urgent or not | unit tests of the pure function give the current answers | system |
| Edge case | variable unset | nothing printed, one relaxed atomic load per event | system |

## Tasks to do

### `1)` Timestamp an input through the frame

> Know where the milliseconds go between an event and `present`.

1. `latency.rs`: the time of the oldest input not yet painted, set in `Shell::window_event` for pointer, wheel and key events.
2. Stamps: `run_frame` done, `RedrawRequested` taken (and how long pacing held it), raster done, presented (`render.rs`, CPU and GPU paths); one line per painted input.

### `2)` The pacing decision as a pure function

> Lock today's behaviour before changing it.

1. Extract from `window_event` `fn hold(now, last_paint, gap, urgent) -> bool` and the `gap()` rule; unit tests of the current answers.

### `3)` Baseline numbers

> Numbers to beat.

1. Click and type in `apps/counter`, `bench/counter-rustx` and Aztra desktop (built against this rustx with the scratch `build.sh` patch), 20 inputs each; median and p95 in `bench/README.md`.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | with the variable set, each click prints one line whose stamps add up to its total |
| 2 | `cargo test -p rustx-native --lib` covers the pacing function: a redraw 5 ms after a paint is held, an input-driven one is held too (today's behaviour) |
| 3 | `bench/README.md` lists median and p95 input → presented for the three programs |
