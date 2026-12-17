---
status: pending
---

# Instruction: Layers in the scene

## Architecture projection

```txt
.
├── vendor/blitz-dom/src/document.rs ✏️
├── vendor/blitz-paint/src/
│   ├── render.rs ✏️
│   └── layers.rs ✏️
└── crates/rustx-native/src/
    ├── damage.rs ✏️
    └── layers.rs ✅
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | phase 1 fixtures | pass | system |
| Happy path | scroll a layer, animate a `transform` layer | the layer's content scene is reused (recorded once), only its offset/transform changes | system |
| Edge case | content changes inside a layer while it scrolls | that layer is recorded again, others are not | system |
| Edge case | 200 candidate layers | capped (largest first); memory bounded | system |

## Tasks to do

### `1)` blitz-paint records layers apart

> The painter says which subtrees are layers and paints each into its own scene.

1. Promote scroll containers, `will-change: transform|opacity|scroll-position`, and nodes with a running CSS transform/opacity animation (blitz-dom's animation state, `document.rs:310,381`, made public to blitz-paint).
2. Emit a layer node (id, bounds, offset, transform, opacity, content scene) instead of inlining its commands.

### `2)` Damage per layer

> Diff a layer's content only when it changed.

1. `layers.rs`: cache content scenes by layer id; `damage.rs` diffs the page scene and changed layers separately.
2. CPU: a layer's raster is cached as an RGBA image and drawn with its offset (falls back to direct paint above a memory cap of 64 MB).

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | phase 1 tests pass with layers on; frame log lists the layers of the Aztra launcher |
| 2 | a `transform` animation over a static page records zero content commands per frame after the first |
