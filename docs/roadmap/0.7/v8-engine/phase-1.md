---
status: pending
---

# Instruction: JavaScript benchmarks and a test matrix

## Architecture projection

```txt
.
├── crates/rustx-native/tests/
│   └── js_bench.rs ✅
└── bench/
    └── README.md ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | headless pages: React list of 5,000 rows, a JSON parse of 5 MB, a tight numeric loop | fixtures ready | system |
| Happy path | run each, `RUSTX_FRAME_LOG=1` | JS ms per case printed, QuickJS baseline recorded | cli |
| Edge case | Aztra desktop start | time to first frame and JS share recorded | cli |

## Tasks to do

### `1)` Benchmarks that an engine change can be judged on

> Know how much time QuickJS costs today.

1. `tests/js_bench.rs` (ignored by default, run with `--ignored`): the three cases, printing ms.
2. Baseline in `bench/README.md`, with Aztra start.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | `cargo test -p rustx-native --test js_bench -- --ignored` prints the three timings; `bench/README.md` has the QuickJS column |
