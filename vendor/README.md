# Patched dependencies

A `[patch]` does not travel with a published crate, so the crates below are
published under their own names, with upstream's library names and versions:

| upstream | published as | changed |
|---|---|---|
| taffy 0.16.1 | `rustx-taffy` | yes (below) |
| blitz-dom 0.3.0-beta.7 | `rustx-blitz-dom` | yes (below) |
| blitz-paint 0.3.0-beta.7 | `rustx-blitz-paint` | yes (below) |
| softbuffer 0.4.8 | `rustx-softbuffer` | yes: `present_alpha(bool)` for see-through windows (see softbuffer/README.rustx.md) |
| vello_cpu 0.5.0 | `rustx-vello-cpu` | yes (below) |
| stylo_taffy, blitz-html, blitz-shell 0.3.0-beta.7 | `rustx-stylo-taffy`, `rustx-blitz-html`, `rustx-blitz-shell` | only their manifest: they depend on the forks above |
| blitz-vibey-cdp-server 0.3.0-beta.7 | `rustx-blitz-cdp-server` | only its manifest: it depends on the blitz-dom fork; its tests (which pull upstream blitz) are left out. Behind blitz-shell's `devtools` |
| anyrender_vello_cpu 0.20.0 | `rustx-anyrender-vello-cpu` (0.20.1) | its manifest, and `backdrop` (rustx's own: `backdrop-filter` resolved on a recording, which both engines paint through) |
| wgpu_context 0.11.0 | `rustx-wgpu-context` | yes (below) |
| anyrender_vello 0.17.0 | `rustx-anyrender-vello` | yes (below) |

Each keeps upstream's licence files. Publish them in that order (a crate after
what it depends on): taffy, stylo_taffy, softbuffer, blitz-dom, blitz-html, blitz-paint,
blitz-cdp-server, blitz-shell, vello_cpu, anyrender_vello_cpu, wgpu_context, anyrender_vello.

A fork changed after it was published goes out under the next version
(crates.io never takes a version twice): blitz-dom, blitz-html, blitz-paint
and blitz-shell are `0.3.0-beta.10` (blitz-html, blitz-paint and blitz-shell for their exact pin on
blitz-dom; beta.9 for rustx 0.8.0: blitz-dom loads an `<img>` out of the document; beta.10 for rustx 0.10.0: the keyboard with nothing focused, the backdrop-filter marker and `url(#liquid-glass)`, AT-SPI and the CDP server in blitz-shell), as is blitz-cdp-server, anyrender_vello `0.17.1`. softbuffer is `0.4.9`: x11rb 0.14,
winit's, so a build compiles one x11rb. Upstream's numbers in the table and
the headings below are the ones the forks started from.

## taffy 0.16.1

One change, in `src/compute/grid/track_sizing.rs` (`track_sizing_algorithm`,
step 11.6 Maximise Tracks): under a min-content constraint in the block axis,
tracks are maximised as under a max-content one. The min-content block size of
a grid container is its max-content block size; the expansion steps of the
same function already map it that way, but `maximise_tracks` still saw zero
free space.

What it fixes: a grid that is a flex item in a column (`display: flex;
flex-direction: column`), whose rows are `auto` and whose items are scroll
containers (`overflow: hidden`, as shadcn's `Card`). When the flex algorithm
asks for the grid's automatic minimum size, every row came back at zero, the
grid was shrunk below its content and the cards were cut. Browsers size those
rows to their content. Test: `crates/rustx-native/tests/layout.rs`,
`a_grid_of_clipped_cards_keeps_its_rows_in_a_flex_column`.

The patch applies to this workspace and to applications that build rustx from
source with the same `[patch.crates-io]`. To be proposed upstream (DioxusLabs/taffy).

## blitz-dom 0.3.0-beta.7

Four changes.

In `src/node/node.rs` (`Node::hit`): an element whose transform
is not invertible (`scale(0)`, `scaleX(0)`, which motion and CSS animations
start from) is not hit, nor is anything in it. The inverse of such a
transform is NaN; every bounds comparison with NaN is false, so the box
matched every point of the window and took every click (a 2 px scroll
progress bar at `scaleX(0)` swallowed the clicks of the page under it).
To be proposed upstream (DioxusLabs/blitz).

In `src/stylo/traversal.rs` (`resolve_stylist`, with a field
`restyle_after_cancel` in `src/document.rs`): an element whose CSS
animation or transition is cancelled is restyled at the next frame. Stylo
samples the animations before it processes the new style, so the style
computed in the traversal that cancels one still holds the cancelled
animation's value; Servo restyles such an element on its next tick, and
Blitz never did, so the element kept that value for good. Radix opens an
accordion that starts open by writing `animation-name: none`, which left
it 0 px high with its content clipped. Test:
`crates/rustx-native/tests/animation.rs`. To be proposed upstream.

In `src/resolve.rs` (`resolve_layout`, with a counter `layouts_set` in
`src/layout/mod.rs` and a field `layout_rounded` in `src/document.rs`):
rounding is skipped when the pass changed no unrounded layout. It walked
every node each frame, 2.5 ms over 9,000, for a `transform` animation
that lays nothing out.

In `src/resolve.rs` (`resolve_layout_children`): subtrees with no damage
are skipped, with the rule `propagate_damage_flags` already uses
(anonymous boxes are never skipped). It walked every node each frame,
0.7 ms over 9,000. Measure: `a_spinner_over_a_heavy_page_costs` in
`crates/rustx-native/tests/compositing.rs`. To be proposed upstream.

In `src/layout/damage.rs` (`only_paint_differs`, `narrow_paint_only`, new
damage bit `LAYOUT_AFFECTING`, applied in `propagate_damage_flags` and
`refresh_anonymous_block_styles`): a style change whose only differences are
border colours, border radii, box shadows, `color` and `text-emphasis-color`
is `REPAINT`, not `RELAYOUT`. Stylo 0.25's generated
`restyle_damage_rebuild_box` lists those as box rebuilds, so a theme switch
laid the whole page out (6.6 ms over 9,000 nodes, now 7 us). Text colour is
read from the node's style at paint time (the Parley brush holds the node
id), so nothing is rebuilt. Test: `crates/rustx-native/tests/restyle.rs`
(pixels equal a fresh document's). To be proposed upstream.

## blitz-paint 0.3.0-beta.7

One change, in `src/render.rs` (`draw_inline_layout`, new `ElementCx::ellipsis`):
`text-overflow: ellipsis`. Blitz parsed the property (rustx enables Stylo's
`layout.css.text-overflow.enabled`) but never painted it: Tailwind's
`truncate` cut text mid-letter with no ellipsis. When a box that clips its
inline overflow has a first line wider than its content box, the line is
clipped after its last glyph that leaves room for "…" (U+2026, or three dots
when the font has none), drawn in the line's first font and the box's colour.
Test: `crates/rustx-native/tests/paint.rs`. To be proposed upstream
(DioxusLabs/blitz).

### blitz-dom: CSS animation and transition events (rustx)

`BaseDocument::take_animation_events` returns the `animationstart`,
`animationiteration`, `animationend`, `animationcancel`, `transitionrun`,
`transitionstart`, `transitionend` and `transitioncancel` of the style passes,
recorded where the traversal changes an animation's state
(`stylo/traversal.rs`). Upstream dispatches none; Radix's `Presence` waits for
`animationend` to unmount a closing popover, so without them every animated
Select, Dialog or menu stayed on screen. rustx-native delivers them to the
page's JavaScript.

### blitz-dom: geometry of a scrolled box, and scrollIntoView (rustx)

`physical_unrounded_geometry` no longer takes a box's own scroll offset off
its own position (only its ancestors' scrolling moves it); a scrolled panel's
`getBoundingClientRect` moved by its `scrollTop`. `scroll_into_view` scrolls
every scrolling ancestor, innermost first, then the viewport (upstream: the
viewport only).

## Animating nodes restyled once per animation time

`stylo/traversal.rs`, `document.rs` (`animations_ticked_at`): `resolve_stylist`
marked every node with a running animation for restyle on each call. A script
reading geometry forces a resolve per read, all at the same frame time, so an
infinite animation anywhere on the page (a shimmering text) made each read a
restyle and a relayout. Nodes are now marked once per animation time: at the
same time their animated values are the same.

## vello_cpu: glyph atlas pages of 1024², not 4096²

`vello_cpu` 0.5.0, vendored whole for two lines. `render.rs`
(`DEFAULT_GLYPH_ATLAS_SIZE`, `GLYPH_ATLAS_PAGES`) and `text.rs`
(`GlyphAtlasResources::with_config`): the glyph atlas allocated a 4096×4096
RGBA page at the first glyph drawn, 64 MiB resident for any window with text
(a counter: 90 MB, 64 of them this page). Pages are now 1024² (4 MiB), up to
16 of them, added as they fill: the same ceiling, paid only when used.

## wgpu_context 0.11.0 and anyrender_vello 0.17.0 (the `gpu` feature)

`wgpu_context`: `WGPUContext::with_display` makes the wgpu instance with the
display the windows are on (an upstream `TODO`): wgpu's OpenGL backend (EGL)
cannot make a surface for a window without it. Its backends are Vulkan,
Metal and DirectX 12 unless `WGPU_BACKEND` names others, since some OpenGL
drivers (Mesa's crocus, Intel Haswell) crash compiling compute shaders.

`anyrender_vello`, `src/window_renderer.rs`: `resume` makes its context again
with the window's display before its first surface; shaders are compiled on
one thread under OpenGL (a GL context is current on one thread: several
deadlocked); only the shaders of the antialiasing in use are compiled
(upstream: all three, 13 s on llvmpipe instead of 1.5). `AaConfig` is
re-exported. To be proposed upstream (DioxusLabs/anyrender).
