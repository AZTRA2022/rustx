---
status: pending
---

# Instruction: Input frames are never paced

## Architecture projection

```txt
.
├── crates/rustx-native/src/
│   ├── host.rs ✏️
│   └── render.rs ✏️
└── vendor/anyrender_vello/src/window_renderer.rs ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | latency log of phase 1 | baseline known | cli |
| Happy path | click right after an animation frame | the log shows no pacing wait | system |
| Edge case | wheel burst | still one frame per refresh, turns added up (`events::take_bursts`) | system |
| Edge case | animation nobody sees | still slowed to `STILL_GAP` (unit test) | system |

## Tasks to do

### `1)` An input-driven redraw skips the pacing

> A person never waits for the animation clock.

1. The pure function returns "paint now" when an input arrived since the last paint; `FRAME` pacing stays for animation-driven redraws.
2. After input, run the pending frame (`WANTED`) before painting, so the paint shows what the handlers wrote.

### `2)` Present with the lowest latency the surface offers

> No queued frame between the raster and the screen.

1. `rustx-anyrender-vello` fork: the present mode is hard-coded `AutoVsync` (`window_renderer.rs:423`); add an option and choose `Mailbox` when the surface supports it (frame latency is already 1, `:95`).

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | unit tests: input-driven redraws are not held, animation ones are; latency log median click → presented lower than the phase 1 baseline; all rustx-native tests pass |
| 2 | with `RUSTX_RENDERER=gpu`, the log shows presented − raster done under 2 ms where Mailbox is supported (checked on lavapipe here; hardware GPU unverified) |
