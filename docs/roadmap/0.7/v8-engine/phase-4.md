---
status: pending
---

# Instruction: WebGL, Web Audio and media on V8

## Architecture projection

```txt
.
└── crates/rustx-native/src/
    ├── webgl.rs ✏️
    ├── audio.rs ✏️
    ├── media.rs ✏️
    └── js/v8.rs ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | `apps/nemo-design` (three.js and `AudioContext`), `apps/video-editor` (media) | build with `js-v8` | cli |
| Happy path | their headless scenarios | same reports as on QuickJS | system |
| Edge case | typed arrays shared with Rust (vertex buffers, audio frames) | no copy for `ArrayBuffer` backing stores ≥ 64 KB | system |

## Tasks to do

### `1)` Byte buffers without copies

> WebGL and audio move megabytes per frame.

1. `JsValue::Bytes` maps to V8 `ArrayBuffer` backing stores shared with Rust; QuickJS keeps its current copy.

### `2)` Port the remaining host functions

> Every feature works on both engines.

1. Run the WebGL, audio and media scenarios on V8; fix differences.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | a test with a counting global allocator: a 1 MB `bufferData` call allocates less than 64 KB on the V8 path |
| 2 | `scripts/headless.sh` passes for all 13 apps with `js-v8` |
