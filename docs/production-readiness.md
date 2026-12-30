# Production readiness

Branch `upgrade/phase1-audit`, workspace version 0.9.0, December 2026.
An honest status per area, from the phase-1 audit
(`docs/architecture-audit.md`), updated on 2026-12-30 after phases 3–4. "Verified" means a test, probe or run
showed it. "Read" means deduced from the code only.

## Verdict

rustx is usable for small and medium apps on Linux and Windows with the
native engine. Since the audit, the large-list blocker (R2), engine panics
(R11), idle wakeups (R4, V8) and the LSP read loop (L1) are fixed and
measured; a 30-minute soak shows no leak. It is **not production-ready for
macOS users** (never run on a Mac), and Windows is verified by CI only.
The remaining blockers are in §6.

## 1. Error handling

| Area | Status | Evidence |
|---|---|---|
| Compile errors | Good: `.rsx` coordinates, readable messages (non-UTF-8 files name the byte and the encoding). A build reports the first error; the language server underlines one per markup region (`transpile_all`, `de3fa9e`, C3). | `error.rs`, `BUG.md` |
| Panics in app code | Caught at handlers, jobs, frame callbacks, remote writes, forget hooks. A caught panic during render leaves the page silently un-updated. | `frame.rs:203,219`, `state.rs:1020`, `mount.rs:276`, `panics.rs:16` |
| Panics in the engine | Caught around each frame and window event since `54f0c7b` (R11): reported, the loop goes on; three in a row run `shut_down` and exit 1. Tested (`guard_tests`). | `rustx-native/src/host.rs` `guarded` |
| JS errors | Reported (`console.error`, rejected promises, a failed promise job with its message and stack since `eddc78d`) and caught by headless runs. A task over 10 s (60 s in a debug build) is interrupted. No JS memory limit. | `js.rs` `long_task_ms` |
| Async errors | Tasks are cancelled with their component; stale writes refused. A remote write wakes the engine (`8bb86f0`); the idle floor is 1 s (`a373012`). | `state.rs`, `host.rs` `FLOOR` |
| Missing resources | rustx-os refuses unsupported cases with a sentence. rustx-view panics without a display server (V9). The Linux clipboard has a timeout since `4ade2de` (O2). Headless runs keep `rustx::secret` in memory (`cc3ac27`). | `rustx-view/src/lib.rs`; `linux/clipboard.rs` |
| Logging | `eprintln!` throughout; no structured logging to route or silence. | audit §4 |

## 2. Memory safety

| Crate | `unsafe` | Notes |
|---|---|---|
| `rustx-dom`, `rustx-runtime`, `rustx` facade | 0 | — |
| `rustx-ui` | 0 | no `unwrap`/`expect` outside tests |
| `rustx-view` | 1 (`headless.rs:547`, `set_var` at start-up) | 18 `expect(` calls |
| `rustx-native` | listed, not totalled | `js.rs` `DOC` raw pointer (sound only without re-entry; not enforced); raw QuickJS calls (correct memory handling; input now checked since `e193535`); `render.rs:162` slice view (sound); `mallopt`/`malloc_trim`; about 40 blocks in `webgl.rs` and some in `audio.rs`, feature-gated and not reviewed line by line |
| `rustx-os` | 349 occurrences, 313 blocks; 224 `SAFETY` comments | `from_raw_parts` bounded by API lengths; macOS `Box` round-trips balanced; no `clippy::undocumented_unsafe_blocks` |
| `rustx-compiler`, `rustx-lsp`, `rustx-cli`, `rustx-macros` | not counted | — |

Other memory-safety relevant items:

- `RefCell` re-entrancy panics in `cell`, `keep_at` (R8): fixed in `63c827e`; reading a state inside its own update now panics with the slot's file:line (`32b5384`).
- The QuickJS bytecode cache fed unchecked files to `JS_ReadObject` (R5). Fixed in `e193535`: mark, length and FNV-1a checksum checked before reading; atomic writes.
- Process-wide panic hook swapped during GPU start in both engines (V7). Read.

## 3. Stability and leaks

| Item | Status |
|---|---|
| Keyed-row state leak and resurrection (R1) | **Verified** by probe; **fixed** in `136cc4d` with a test. |
| Quadratic state bookkeeping (R2) | Was 43.6 ms at 1 000 rows, 1.31 s at 8 000; **fixed** in `9f27d62` (sets and reverse maps). |
| rustx-view rich-editor state in reused slots (V2) | **Fixed** `ff52105`. |
| rustx-view image cache unbounded (V3) | **Fixed** `5eda341`: 256 MiB cap on unused images. |
| Editor undo holds 500 document copies (V5) | **Fixed** `70c5c0f`: range snapshots, 64 MiB cap. |
| `Remote` mailbox unbounded between frames | Read. |
| LSP: rust-analyzer notifications pile up in an unbounded channel (L3) | **Fixed** `7fb2739`. |
| Linux clipboard zombie on write error (O2) | **Fixed** `4ade2de`. |
| Tray lost on panel restart (O3) | **Fixed** `0b326ca`. |
| Windows subclass list never purged (O6) | Read. |
| Window close | `shut_down` unmounts roots before the async runtime stops. A programmatic close calls `process::exit(0)` without saving placement. rustx-view exits with `process::exit(0)` after the loop. |
| Soak (30 min) | **Run** 2026-12-29 on `apps/monitor` (live charts, a frame a second), real X11 window, **debug** build, loaded machine (`target/soak/`): RSS 17.6 MB at start, 60 MB peak in the first minutes, then 23–25 MB to the end; slope over the second half −6.6 kB/min; threads 6 throughout; no crash. CPU averaged 54 % of one core, but in a debug build: not a release figure. A release soak is still to do. |
| Deadlocks, races | None found. Single UI thread; workers write through mailboxes. Not stress-tested. |

## 4. Tests and CI

### Run in phase 4 (2026-12-29/30, Linux X11, debug, loaded machine: load 8–11)

| Suite | Result |
|---|---|
| `rustx-compiler` | 384 passed, 0 failed, 3 ignored |
| `rustx-lsp` | 213 passed, 1 ignored |
| `rustx-cli` | 136 passed, 1 ignored |
| `rustx-macro` | 19 passed, 1 ignored |
| `rustx-dom` | 196 passed, 1 ignored |
| `rustx-runtime` | 155 passed, 1 ignored |
| `rustx-app` (facade) | 110 passed, 5 ignored |
| `rustx-native` | 97 passed, 1 failed, 4 ignored. The failure is `a_realtime_context_runs_its_clock` (a 10 s wall-clock deadline) under load. |
| `rustx-view` | 54 passed, 2 ignored |
| `rustx-ui` | 19 passed |
| `rustx-os` | 397 passed, 1 failed, 7 ignored. The failure is `linux_x11_records_frames_of_the_screen` (needs ≥ 5 frames a second; got 3) under load. |
| `rustx-os --test drag_x11` | passed 6 times (real XDND drag between two X windows) |
| Headless app scripts (`scripts/headless.sh`, 2026-12-30) | 15 of 16 pass. video-editor does not build here: GStreamer's development files are not installed on this machine (CI installs them) |

The two timing failures are deadlines measured with the machine at load
9–11. Rerun on 2026-12-30 at load 2, after the audio crates were optimised
in dev (`93f47a0`): both pass (`a_realtime_context_runs_its_clock`,
`linux_x11_records_frames_of_the_screen`).

### Coverage gaps

- Headless scripts now assert what the pages show (`a52023b`, `8feb7b3`) for every app but video-editor.
- App scenario tests (8 apps) run only on Windows.
- No Linux or macOS `cargo test --workspace`.
- rustx-native's GPU painter now runs in CI on Lavapipe (Mesa's Vulkan on the processor): `tests/gpu_paint.rs` paints a page with Vello on wgpu and compares it with the processor's painter (mean difference 0.28/255 here), the `viewport3d` tests run with `RUSTX_REQUIRE_GPU` (a skip fails), and the `viewport3d` example's window draws its frames with `RUSTX_RENDERER=gpu`. The code is the same on a hardware GPU; the driver and the surface are not, and no CI runner has a GPU, so a hardware run stays manual. Known bad hardware: an Intel HD 4600 (wgpu offers no Vulkan adapter; Mesa's GL crashes on Vello's shaders), which falls back to the processor and says so. rustx-view's `gpu` and WebGL still never render in CI.
- No performance or regression benchmark job; `bench/run.sh` covers 6 of 13 scenarios (`ed1abf0`). The soak is a manual script.
- `native-core` clippy is clean (`44074a1`) and has a CI job (`1a8d70d`), which has not run yet.
- Site `.mdx` examples are not compile-checked.

### CI state

The latest `main` run (2026-12-26) failed in `gates (windows)`: `fmt` and
one real clippy error, both in `apps/glass-notes/src/main.rs`. The gate
reported "116 diagnostic(s)" because it counts rustx-view CSS warnings (A1).
Build, 1510 tests and docs passed in that run. Earlier failures (2026-12-24)
were not inspected.

## 5. Multi-platform

| Platform | Status |
|---|---|
| Linux X11 | Primary development platform; most features verified. Several services depend on external programs (`xclip`, `zenity`, `notify-send`, `curl`). |
| Linux Wayland | Window, transparency and blur through winit/softbuffer; screenshots refuse; window control by handle refuses without XWayland; global shortcuts need the `shortcut-portal` feature. Not exercised in the audit. |
| Windows | Broadest native implementation (Win32). Verified by CI gates only; no Windows machine in the audit. |
| macOS | 18 of 26 platform files have never been compiled for or run on a Mac. CI macOS runners are reported "not acquired" and do not block. **Treat as unsupported until run on a Mac.** |

Detail per feature: `docs/compatibility-matrix.md`.

## 6. Blockers before calling rustx "production"

Closed on this branch: R1 (`136cc4d`), R2 (`9f27d62`), R4 (`8bb86f0`, `a373012`), R5 (`e193535`), R11 (`54f0c7b`), L1 (`7e44755`), V8 (`79a8c31`), most of C1 (`d2a646f`), A2 (`eb3211c`).

Still open, in order:

1. **CI**: the new `linux-workspace` job (`1a8d70d`) has never run; app scenario tests still run on Windows only.
2. A **release** soak and the benchmark scenarios still missing (resize, cold start, GPU, view).
3. **macOS**: run the platform layer on a Mac, or document macOS as unsupported. Drag-out, glass, recording and the tray menu on macOS are type-checked only.
4. **V4** (view restyle, needs a design). R3 (sub-root re-render) was rejected by the owner on 2026-12-30 (`docs/performance-roadmap.md`); R7 (`prevent_default` and capture) shipped in 0.9.0.

## 7. Verified vs not verified

**Verified on this branch (tests or real runs, Linux X11):** the suites in
§4; R1, R2, R8, C2 by probe and test; idle wakeups (R4: about 200 → 20–34
voluntary switches in 20 s, counter; V8: 2 502 → 94, view); one JS timer
thread (R6: 720 → 7 thread creations); localStorage debounce (R10: 2 003
→ 3 syscalls); the soak (§3); drag-out over XDND into a real GTK window;
glass corners, rim and sheen in a real window; checkbox `change`,
`blob:` textures for three.js, headless secrets, quoted selectors.

**Type-checked only:** every Windows and macOS addition of this branch
(drag-out, recording, tray menu, glass, jump list).

**Not verified:** anything run on macOS; Windows outside CI; Wayland
specifics; rustx-view `gpu`; GPU memory; a release soak; React 19; IME and
bidi in a real window.
