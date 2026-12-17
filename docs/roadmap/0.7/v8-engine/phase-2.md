---
status: pending
---

# Instruction: An engine trait over QuickJS

## Architecture projection

```txt
.
└── crates/rustx-native/src/
    ├── js.rs ❌
    ├── js/
    │   ├── mod.rs ✅
    │   ├── engine.rs ✅
    │   ├── host.rs ✅
    │   └── quickjs.rs ✅
    ├── apply.rs ✏️
    ├── webgl.rs ✏️
    ├── audio.rs ✏️
    └── media.rs ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | current suite green | baseline | cli |
| Happy path | same suite after the refactor | identical results, identical `js_bench` timings within 5 % | cli |
| Edge case | a host function throws | same exception text reaches the page | system |

## Tasks to do

### `1)` Define the engine interface

> What `apply.rs` needs from an engine, nothing more.

1. `engine.rs`: `trait JsEngine { start, eval, call, mount, unmount, event, tick, collect, memory, set_interrupt }` and `JsValue` (undefined, bool, number, string, bytes, json).
2. `host.rs`: the host functions as plain Rust functions over `JsValue`, registered by name through `fn register(&mut self, name, HostFn)`.

### `2)` Move QuickJS behind it

> A pure refactor: no behaviour change.

1. `quickjs.rs`: today's `Js` (moved out of `js.rs`, which is deleted: `js/mod.rs` replaces it) implementing the trait; `webgl.rs`, `audio.rs`, `media.rs` register through `host.rs` instead of `Function::new`.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | no `rquickjs` import outside `js/quickjs.rs` (checked by `grep` in CI) |
| 2 | all rustx-native tests, the scenarios and `scripts/headless.sh` pass; `js_bench` within 5 % of phase 1 |
