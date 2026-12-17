---
status: done
---

# Instruction: Style in parallel

## Architecture projection

```txt
.
└── crates/rustx-native/src/host.rs ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | Aztra settings page, `RUSTX_FRAME_LOG=1` | baseline restyle time | cli |
| Happy path | theme toggle with `StyleThreading::Parallel` | restyle at least 1.5× faster on 4 cores | system |
| Edge case | `taskset -c 0` | no slower than baseline + 5 % | system |
| Edge case | memory | `bench/counter-rustx` RSS within 3 MB | system |

## Tasks to do

### `1)` Turn on Stylo's parallel traversal where it pays

> Blitz already has it (`vendor/blitz-dom/src/config.rs:22`, `stylo/traversal.rs:149`); rustx asks for `Sequential` by default.

1. `host.rs` `DocumentConfig`: `StyleThreading::Parallel` when the machine has more than 2 cores, `RUSTX_STYLE_THREADS=0` to turn it off; pool size as Stylo's `layout.threads` pref allows.
2. Measure restyle time and RSS; keep it only if the criteria hold.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | the theme toggle restyles at least 1.5× faster on 4 cores; RSS of `bench/counter-rustx` within 3 MB; all rustx-native tests and `scripts/headless.sh` pass |

## Result

`tests/style_bench.rs` (release, 4 cores, theme switch over ~9,000 elements):
style 11 ms sequential, 6.9 ms parallel (1.6×); the whole `resolve` 23.9 to
20.2 ms, since layout (8.5 ms) runs again though only colours changed (a
Blitz damage issue, left to the layers plan). `bench/counter-rustx`: RSS
26.7 to 27.0 MB, 3 to 5 threads.
