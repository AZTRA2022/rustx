# Runtime architecture: how a frame flows

Branch `upgrade/phase1-audit`, December 2026. This document describes what
the code does today, as read and tested in the phase-1 audit
(`docs/architecture-audit.md`). It is not a design target. File and line
references are at the audit baseline and may have moved by a few lines.

## 1. Overview

```text
.rsx page
  └─ rustx-compiler (scan → parse → promote state → emit)      build time
       └─ generated Rust, included by #[rustx::main]
            └─ component functions return rustx_dom::Element     run time
                 └─ diff(old tree, new tree) → patches
                      └─ rustx-runtime: patches → DOM commands (JSON)
                           └─ engine applies commands
                                ├─ native: Blitz DOM → Stylo → Taffy → paint
                                └─ view:   own tree → own CSS → Taffy → paint
                                     └─ CPU: vello_cpu, damaged rects → softbuffer
                                        GPU: Vello on wgpu, full frame
```

## 2. Build time: `.rsx` to Rust

- `#[rustx::main]` (`crates/rustx-macros`) copies `app/` into
  `target/rustx-tree-<pid>` and compiles every page (`compile_app`,
  `crates/rustx-macros/src/lib.rs:88-110`, `:396-466`).
- `rustx-compiler::transpile` runs four stages: scan, parse, state
  promotion (`promote_state`), emit. Measured on the largest page
  (remote-files, 1 741 lines, release, loaded machine): scan 1–3 ms, parse
  42–100 ms, promotion 1.9–2.4 s, emit 44–54 ms. Promotion was the hotspot
  (C1 in the audit); `d2a646f` bounds its name search and reports 0.21 s
  per transpile for that page (commit message, not re-measured).
- The generated file keeps the `.rsx` line count
  (`transpile.rs:132-162`). Errors are reported in `.rsx` coordinates.
- Output goes to `target/rustx-pages/<page>.rs`, written only when the
  content changed (`build.rs:216-246`). A `pages.rs` is `include!`d by the
  macro.
- When the app has npm components, the macro bundles `components/` and
  `lib/` with esbuild (`bundle_inputs`, `rustx-macros/src/lib.rs:723-728`).
  Without the `js` feature, npm components are refused at compile time
  (`__requires_js!`, `crates/rustx/src/lib.rs:496-512`).
- Since `aff1eb0`, the scanner skips comments when it matches braces in
  `{…}` attributes, and block comments nest.

## 3. The element tree and the diff

- `Element` (`crates/rustx-dom/src/element.rs:8`) is an owned enum:
  `Tag(TagElement)`, `Text(String)`, `Fragment(Vec<Element>)`, `Empty`,
  `Foreign{..}` (a React island). `TagElement` holds attributes, handlers,
  children and an optional key.
- Every render allocates a complete new tree, strings included.
- `rustx_dom::diff::diff(old, new)` returns `Patch`es addressed by
  `Path(Vec<usize>)` into the new tree.
- Keyed children are matched through a hash index (`compare_keyed`). The
  survivors that form one longest increasing subsequence of their old
  positions stay; only the others move (`longest_increasing`, 0.9.0). Each
  Move or Insert reindexes the position map.
- `rustx_runtime::render::apply` (`crates/rustx-runtime/src/render.rs:352`)
  turns patches into DOM commands. Since `b55d314`, a new last item of a
  list is placed before the static sibling that follows the list
  (`following`).

## 4. DOM commands

- Commands are typed `rustx_runtime::Op` values, for example
  `Op::Element { node, tag }` (`crates/rustx-runtime/src/op.rs`).
- They queue in a thread-local `OPS` (`crates/rustx-runtime/src/dom.rs`) and
  the engine drains them (`engine::take_typed_ops`).
- The native engine applies each through a Blitz `DocumentMutator`
  (`NativeDoc::apply_ops`, `crates/rustx-native/src/apply.rs`), with no
  JSON in between.
- The JSON shape of the former webview engine (`["el", id, tag]`) is kept
  for the page's own JavaScript: `Op::to_json` and `Op::from_json` convert,
  and `engine::take_ops` still returns JSON. Typed in process since 0.9.0
  (R9 in the audit).

## 5. State model

- **Identity.** An `InstanceId` comes from a thread-local counter. A child
  is identified by (parent, call-site `Slot`, key path) in `CHILD_IDS`
  (`state.rs:122`, `component_at` at `state.rs:157`).
- **`State<T>`** is `Rc<RefCell<T>>` plus an owner and a key
  (`state.rs:254`). It is `!Send`: all state lives on the UI thread.
- **Writes.** `set` and `update` mark the owner dirty in a thread-local
  `Vec` (`mark_dirty`, `state.rs:321`), then call the thread-local `WOKEN`
  hook → `frame::wake` → `host::wake`, coalesced by an `AtomicBool`.
- **Reads in generated code.** Per `BUG.md` (fixed), `store.field` reads
  only that field (`store.with(|s| s.field.clone())`); `store.method()`
  still reads the whole value (`store.get().method()`).
- **Dirty roots.** A dirty instance is mapped to its root (`root_of`,
  `state.rs:234`). The whole root re-renders and its whole tree is diffed
  (`render_dirty`, `render.rs:243-305`; `re_render`, `:311-350`). There is
  no subtree re-render and no memoisation (R3).
- **Cleanup.** `drop_instance` (`state.rs:418`) drops the cells.
  `end_render` (`state.rs:697`) drops children no longer declared and keyed
  rows no longer reached. Effects hold a guard dropped before they re-run
  (`effect_at`, `state.rs:610`). Keyed rows are matched on their first
  path segment (fixed in `136cc4d`, R1). The bookkeeping uses sets and
  reverse maps since `9f27d62` (R2); a store's readers and the dirty list
  are sets since 0.9.0.
- **Async.** A tokio multi-thread runtime is built lazily at the first
  future (`crates/rustx-runtime/src/runtime.rs:50,91`). Futures write state
  through `Remote<T>` into a per-thread `Mailbox`, drained by
  `apply_remote` at the start of each tick. Since `8bb86f0`,
  `Remote::post` calls a waker the runtime installs (`host::wake`), as
  `Poster::post` already did (`frame.rs:98-101`). A dropped `Task`
  cancels its future; stale writes are refused.
- **Panics** in handlers, jobs, frame callbacks and remote writes are
  caught (`frame.rs:203,219`, `state.rs:1020`, `mount.rs:276`,
  `panics.rs:16`). Since `54f0c7b` (R11) the engine's frame and window
  events run in `guarded` (`rustx-native/src/host.rs`): a panic is
  reported and the loop goes on; three in a row run `shut_down` and exit 1.
- **Events** go up the chain target-first; `Event::stop_propagation`
  (`90acf72`) ends a dispatch for the handlers above. A checkbox or radio
  toggle fires `input` then `change` (`740534d`). Since 0.9.0 the native
  engine runs `.rsx` handlers inside the window's dispatch, before its
  default action, so `Event::prevent_default` works, and `on…Capture`
  handlers run from the root down before the others (R7).
- **Shutdown.** `shut_down` unmounts roots on window close before stopping
  the async runtime (`crates/rustx-runtime/src/host.rs:70-77`).

## 6. One frame in the native engine

`host::frame` (`crates/rustx-native/src/host.rs:43`) runs, in order:

1. input bursts collected since the last frame;
2. `frame::tick`: remote writes (`apply_remote`) → posted jobs → frame
   callbacks, including `render_dirty`;
3. `take_typed_ops` → `doc.apply_ops` (commands into Blitz);
4. pictures;
5. `run_js` (React mount/unmount, JS events, timers) when the `js`
   feature is on and QuickJS has started.

Then Blitz renders:

1. **Style.** Stylo restyles, in parallel when the machine has more than 2
   cores (`style_threading`, `host.rs:520`). A vendor patch makes
   colour-only changes repaint without relayout.
2. **Layout.** Taffy. A vendor patch skips undamaged subtrees and their
   rounding.
3. **Record.** blitz-paint records an anyrender scene.
4. **Damage.** `damage::record` compares it with the previous scene.
5. **Raster and present.**
   - CPU (default): `vello_cpu` paints only changed rectangles, aware of
     buffer age, and presents with damage through the patched softbuffer.
     Scrolls are copied.
   - GPU (`gpu` feature): Vello on wgpu redraws the full frame when the
     scene differs from the last one (`Gpu::draw`, `render.rs:434`).
   - Since `60f937b`, the engine paints `Config::tint` under the page and
     clips the frame to `Config::corner_radius`.

## 7. Events

- Blitz's `EventDriver` builds the target chain.
- `Collect::handle_event` (`crates/rustx-native/src/events.rs:29-77`)
  records every `.rsx` listener on the chain (capture listeners from the
  root down, then the others from target to root) as JSON records, plus one
  record for the nearest JS-owned node.
  JS (`dom.js`) runs its own capture and bubble.
- Delivery: `deliver` → `route` (pointer moves and wheel coalesced to one
  per frame) → `send` → `json_to_value` → `engine::event` →
  `mount::dispatch` → `Event::from_value` → handler.
- Since 0.9.0, `.rsx` handlers run inside Blitz's dispatch, before the
  default action: capture listeners (`onClickCapture`) from the root down,
  then the others from the target up. `Event::stop_propagation` and
  `Event::prevent_default` work. Events that come in a stream (`mousemove`,
  `wheel`, `dragover`, `scroll`, `touchmove`) still reach the handlers
  once a frame and cannot be prevented (R7).
- Controlled inputs carry a per-field sequence number, so a stale `sp
  value` does not overwrite newer typing (`apply.rs:531-541`,
  `mount.rs:264`).

## 8. QuickJS (`native` engine, `js` feature)

- `rquickjs` 0.15 (QuickJS-NG).
- **Not linked** in `native-core`.
- **Lazy in `native`.** `Js::start` runs at the first React (`fm`) task, or
  at boot when `index.html` carries its own `<script>`
  (`apply.rs:272-284`). At start-up the engine only installs a script
  handler and the app title. `apps/counter` has a script in `index.html`,
  so it starts QuickJS at boot.
- **Bytecode cache.** Bundles of 64 KB or more are compiled to stripped
  bytecode and cached under `~/.cache/rustx/js` (`js.rs:431-530`). Since
  `e193535`, each file carries a mark, a length and an FNV-1a checksum,
  is written to a temporary file then renamed, and is deleted and
  recompiled when the check fails.
- **Rust → JS:** `bridge.mount/unmount/event/tick` with props, children and
  event records as JSON strings (`js.rs:315-352`).
- **JS → Rust:** `dom.js` batches DOM operations and calls
  `host.apply(JSON.stringify(batch))`, parsed with serde_json
  (`dom.js:76-85`, `js.rs:646-653`).
- Host functions reach the document through a thread-local raw pointer
  (`DOC`, `js.rs:28-30,90-95`) set for the duration of `Js::call`.
- **GC.** `collect_when_quiet` runs when no timer is due within 50 ms and
  Blitz holds 500 more nodes than last time, or after 30 s
  (`js.rs:388-422`). An interrupt handler stops a task that runs more than
  10 s, 60 s in a debug build (`long_task_ms`). No memory limit is set.
- **Timers.** One thread, `rustx-js-timer`, sleeps until the earliest
  deadline `wake_in` set and wakes the loop (`5e79590`, R6; it used to be a
  thread per deadline: 720 thread creations in 11 s of a 16 ms interval,
  now 7 for the whole run).
- **Storage.** `localStorage` writes are debounced 100 ms on a
  `rustx-storage` thread and flushed at exit (`f2e8716`, R10).

## 9. Frame pacing and idle

- **Triggers.** `host::wake` sets `WANTED`, checked in `proxy_wake_up` and
  `about_to_wait` (`host.rs:331-345,452-456`). JS timers wake through
  `wake_in`.
- **Pacing.** Redraws are held to one screen period (`frame_for`, `hold`,
  `host.rs:248-275`). Animations whose pixels do not change are throttled to
  250 ms (`STILL_GAP`). Input frames skip pacing (`unpaced`).
- **Idle floor.** A thread wakes the loop every `FLOOR` for the life of
  the window, with `FLOOR = 1 s` since `a373012` (it was 100 ms). It is a
  safety net for "work nothing announces"; `Remote` writes (`8bb86f0`) and
  remote fetches (`net.rs`) call `host::wake` themselves. Measured on the
  counter, real X11 window, 20 s idle: about 200 voluntary context switches
  and 80–150 ms CPU before, 20–34 switches and 10 ms after.
- **Memory tuning.** On glibc the engine sets `M_ARENA_MAX=1` and calls
  `malloc_trim` (`host.rs:514,524`).

## 10. The view engine's path (`rustx-view`)

Per frame (`crates/rustx-view/src/lib.rs:467-526`, `render_frame`):

1. **Commands → own tree.** `Engine::frame` (`lib.rs:285-373`) applies the
   runtime's typed commands (`engine::take_typed_ops`) to a slot-indexed
   arena (`tree.rs`).
2. **Style.** A hand-written selector and cascade engine (`css.rs`, no
   Stylo), rules indexed by id, class and tag. `style.rs` turns declaration
   strings into a `Computed` (Taffy style plus paint properties) on every
   restyle (`view.rs:534-597`). Hover and focus changes restyle the whole
   tree (`view.rs:504-527`).
3. **Layout.** A new `TaffyTree` on every layout (`view.rs:604`); text
   measured with Parley; shaped text reused when a leaf's key matches.
4. **Paint.** Walk the flat `placed` list, cull off-screen boxes, record an
   anyrender `Scene` (`view.rs:1953+`).
5. **Raster.**
   - CPU (default): `damage::Painter` diffs the command list with the
     previous frame and rasterises changed rectangles with vello_cpu;
     scrolls are blitted. The RGBA buffer is then converted to `0RGB` and
     copied whole into softbuffer every frame (`lib.rs:545-551`).
   - GPU (`gpu` feature): the scene is replayed into Vello on wgpu when it
     changed at all (`gpu.rs:113-123`).
6. **Input.** winit events → linear hit test with an affine inverse per box
   (`view.rs:1490`) → DOM-like bubbling to the runtime (`lib.rs:420-447`).

Differences from the native engine that affect the frame:

- no JS, no Blitz, no Stylo;
- the loop is deadline-driven since `79a8c31` (V8): 2 502 → 94 voluntary
  context switches in 20 s idle (counter, debug, X11);
- the window plan is applied by `placement.rs` (`3efe003`, V1), except
  zoom, background, tint, corner radius and the glass rim;
- the CPU path drops alpha, so transparent windows are impossible.

Measured (release, one run, loaded machine): 10 000 rows lay out in
4 149.6 ms; a scroll notch then takes 9.796 ms median, 70.899 ms worst.

## 11. Threads in a running app

From the code, not counted at run time:

- the UI thread (winit event loop, runtime, engine, QuickJS);
- the idle-floor thread (one wake a second);
- Stylo worker threads when parallel styling is on;
- tokio workers, one per core, created at the first future;
- `rustx-js-timer` and, once `localStorage` is written, `rustx-storage`
  (`native` with JS);
- an XDND thread while a drag out of the window is in progress (X11);
- platform threads from `rustx-os` (tray, shortcuts) when used.

The published benchmark counted 3 threads for the counter
(`docs/benchmark-methodology.md` §1).
