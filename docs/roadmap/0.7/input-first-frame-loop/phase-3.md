---
status: done
---

# Instruction: A time budget for JavaScript

## Architecture projection

```txt
.
└── crates/rustx-native/
    ├── js/dom.js ✏️
    ├── src/
    │   ├── apply.rs ✏️
    │   └── js.rs ✏️
    └── tests/
        └── budget.rs ✅
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | a page whose click schedules 200 ms of timer work in 2 ms slices | fixture ready | system |
| Happy path | click, then frames run | each frame's JS time stays under the budget; the work finishes over several frames | system |
| Edge case | a timer that never returns | interrupted after the long-task limit (10 s, `RUSTX_LONG_TASK_MS`; 300 ms in the test), reported, the next timer runs | system |
| Edge case | events queued while timers wait | handled before the deferred timers | system |

## Tasks to do

### `1)` Timers stop at the frame's deadline

> Events first, timers and React's scheduler within what is left.

1. `dom.js` `tick` (`:3431`) runs every due timer at once, `MessageChannel` (`:3175`) goes through `addTimer`: give `tick` a deadline and leave the rest for the next frame, asking for one.
2. `apply.rs::run_js` / `js.rs::tick`: pass the deadline (8 ms after the frame began).

### `2)` Long tasks are reported, the window stays alive

> A script that never yields cannot freeze the window for ever.

1. `Runtime::set_interrupt_handler`: an event handler or a timer is interrupted past the limit (10 s by default, as browsers wait before calling a page unresponsive: stopping a React render leaves its state half-updated, so 1 s was too eager); start-up scripts and first mounts are exempt.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | `tests/budget.rs`: no frame spends more than the budget + one timer's work in JavaScript; the 200 ms of work completes |
| 2 | `tests/budget.rs`: an endless timer is interrupted, a long task is reported, the next timer runs |
