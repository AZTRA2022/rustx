---
status: pending
---

# Instruction: Layers as GPU textures

## Architecture projection

```txt
.
├── .github/workflows/ci.yml ✏️
├── vendor/anyrender_vello/src/window_renderer.rs ✏️
└── crates/rustx-native/src/
    ├── render.rs ✏️
    └── layers.rs ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | `RUSTX_RENDERER=gpu` on a hardware GPU (CI: lavapipe with `RUSTX_RENDERER=gpu`) | GPU path active | system |
| Happy path | scroll a long list | each layer rendered to a texture once; scrolling only composites | system |
| Edge case | GPU device lost or texture allocation fails | that layer painted directly, warning once | system |

## Tasks to do

### `1)` Render a layer to a texture and composite it

> The GPU draws a scrolled layer as one textured quad.

1. In the `rustx-anyrender-vello` fork: render a sub-scene to a texture and register it with the existing `register_texture` (`window_renderer.rs:232`).
3. CI: install `mesa-vulkan-drivers` on the native Linux job and run the phase 1 tests with `RUSTX_RENDERER=gpu` (lavapipe).
2. `render.rs` GPU path: draw cached layers with their offset/transform/opacity; re-render a layer only when its content changed.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | pixel tests of phase 1 pass on lavapipe within a tolerance of 1/255; GPU time per scroll frame on a list of 5,000 rows under 2 ms on a hardware GPU |
