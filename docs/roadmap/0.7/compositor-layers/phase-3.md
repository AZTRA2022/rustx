---
status: not-built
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

## Measured first (`a_spinner_over_a_heavy_page_costs`, release)

A spinner over 1,500 cards, 1280×800, per frame, before this phase:
resolve 4.07 ms (layout 2.7, construct 0.7), scene recording 1.5 ms,
painting what changed 0.25 ms. Layers save recording and painting; most of
the frame was Blitz walking the whole tree with nothing to lay out. Fixed
first (vendor/README.md, blitz-dom): rounding skipped when no layout
changed, construction skips undamaged subtrees. Now: resolve 0.50 ms,
recording 0.98 ms (flex page), painting 0.25 ms.

Recording is what layers would still save (about 1 ms on this page).
Open: a theme switch still lays the page out (6.6 ms over 9,000 nodes):
Stylo's generated `restyle_damage_rebuild_box` counts border colours and
radii as box rebuilds, so a colour-only change is `RELAYOUT`. Narrowing it
in Blitz (`compute_layout_damage`) must keep text colours, which Parley's
inline layouts hold, repainted.

## Result

Not built: layers do not pay on this machine. Release numbers
(`tests/compositing.rs`, Haswell i5, 7 GB):

| Frame | Resolve | Record scene | Paint |
| --- | --- | --- | --- |
| spinner over 1,500 cards, 1280x800 | 0.45 ms | 0.99 ms | 0.25 ms |
| scroll 40 px, 900x700 list (400 rows) | n/a | 1 to 2 ms (1.91 ms with 5,000 rows) | 0.63 ms by copy |

A layer would save the recording of the layer's content, at most 1 to 2
ms of a 16.6 ms frame, after the resolve cost was removed by the two
blitz-dom patches and the colour-only restyle fix (theme switch layout 6.6
ms to 7 us, `tests/restyle.rs`). Against that it needs a restructure of
`blitz-paint`'s render (scroll offsets, stacking contexts, clips, per-layer
caches and a 64 MB memory cap) with a high regression risk for every page.
Revisit if recording grows (very large visible scenes) or if a hardware GPU
makes phase 4 measurable.
