---
status: not-built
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

## Result

Not built: no measurement on this machine can show a gain. wgpu sees only
Mesa lavapipe (a software adapter; `RUSTX_RENDERER=gpu WGPU_BACKEND=vulkan`);
the window falls back to the processor's painter on software adapters by
design, because that is faster. A scroll frame of a 5,000-row list at
900x700 (`gpu_scroll_frame_of_a_long_list_costs`, `--features gpu`, release):

| | ms |
| --- | --- |
| record the scene | 1.9 |
| Vello on wgpu (lavapipe), whole scene, with read-back | 18.6 (an empty scene: 6.7) |
| Vello CPU, the same scene | 3.3 |
| the processor's painter by scroll copy (400 rows) | 0.63 |

Textures would cut the 11.9 ms above the empty scene on lavapipe, but nobody
runs that path. The criterion (under 2 ms a scroll frame on a hardware
GPU) cannot be measured here, and a texture-layer path written without
being able to run it on hardware would be untested code in the renderer. The
bench is kept so it can be run on a machine with a GPU.
