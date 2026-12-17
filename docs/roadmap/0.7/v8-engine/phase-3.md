---
status: pending
---

# Instruction: The V8 engine

## Architecture projection

```txt
.
├── crates/rustx-native/
│   ├── Cargo.toml ✏️
│   └── src/js/
│       ├── v8.rs ✅
│       └── snapshot.rs ✅
├── crates/rustx/Cargo.toml ✏️
└── .github/workflows/ci.yml ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | `cargo build --features js-v8` | V8 archive downloaded, binary links | cli |
| Happy path | rustx-native tests with `--features js-v8` | same results as QuickJS | cli |
| Edge case | both `js` and `js-v8` enabled | V8 chosen, a compile-time note | cli |
| Edge case | infinite loop | `TerminateExecution` from the watchdog, page kept | system |

## Tasks to do

### `1)` V8 isolate behind the trait

> Same page, faster engine.

1. Check `v8` 158's minimum Rust version against the workspace `rust-version = "1.88"` (`Cargo.toml:14`); raise it if needed, noted in the CHANGELOG.
2. Feature `js-v8 = ["dep:v8"]` in rustx-native, `js-v8` in rustx-app; `v8.rs`: one isolate and context per window, host functions as `FunctionTemplate`s from `host.rs`, microtasks run at the end of `tick`.
3. Interrupt: a watchdog thread calls `isolate.terminate_execution()` past the long-task limit.

### `2)` Startup snapshot

> Keep start-up near QuickJS's.

1. `snapshot.rs`: snapshot the context after `dom.js` is evaluated, built at compile time (build script) or on first run into the cache dir.

### `3)` CI

> Prove it on the three systems.

1. A job step `cargo test -p rustx-native --features js-v8` on Linux, macOS, Windows.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | the rustx-native suite passes with `js-v8`; an infinite loop is terminated and the next click works |
| 2 | time to first frame of `apps/counter` with V8 within 30 ms of QuickJS |
| 3 | the V8 step is green on the three systems |
