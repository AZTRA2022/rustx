# External technology research for rustx (AUDIT.md section 3 A-G, 5, 6, 7)

Date of research: 2026-12-09. Method: GitHub REST API / raw files, crates.io API, npm registry, Mesa/Zed docs, WebFetch of pages.
Labels: **[V]** Verified (URL in refs or inline), **[U]** Unverified / secondary / inferred. "NF" = not found.
Key rustx constraint: today .rsx -> HTML/DOM in system webview (WebKitGTK / WebView2) via wry-like crate; JS/React from npm runs in that webview.
Any non-webview backend breaks "npm React libs that touch DOM/CSS" -- this is the central trade-off throughout.

---------------------------------------------------------------------
## A. GPUI (Zed)

- Repo: **[V]** two locations. Standalone `https://github.com/zed-industries/gpui` (created 2022-06; ~3.0k stars, pushed 2026-12-09) and the monorepo `https://github.com/zed-industries/zed` (96.6k stars, v1.32.0 released 2026-12-09). README of standalone repo: "pre-1.0 ... releases can include breaking API changes", no MSRV guarantee, tracks latest stable Rust.
- License: **[V]** GPUI = Apache-2.0 (README + crates.io). Zed repo itself reports NOASSERTION (mixed GPL/AGPL/Apache) -- depend on the `gpui` crates, not the Zed monorepo.
- Crate: **[V]** `gpui` 0.3.0 published 2026-12-09 (0.2.x Oct 2025; 693k downloads) https://crates.io/crates/gpui . Standalone workspace crates: gpui, gpui_platform, gpui_platform_{linux,macos,windows,apple,ios,web}, gpui_renderer_wgpu, gpui_renderer_d3d11, gpui_scheduler, gpui_macros, sum_tree, refineable, http_client. Several of the renamed sub-crates (gpui_platform_linux etc.) are NOT yet on crates.io [V: crates.io 404s for gpui_linux/gpui_windows/gpui_wgpu; rename is in RELEASE_NOTES "Unreleased"] -> published `gpui` 0.3.0 pulls them some other way; check Cargo.lock before assuming. [U]
- Platforms: **[V]** macOS (Metal), Windows (DirectX 11, crate gpui_renderer_d3d11), Linux (Wayland + X11, wgpu renderer: Vulkan + GL backends), Web (WebGPU/WebGL2), experimental iOS. Source: standalone README, gpui_renderer_wgpu Cargo (`wgpu` features metal/gles/vulkan/wgsl/webgpu; `backends: VULKAN | GL`).
- Renderer: **[V]** wgpu on Linux (Zed replaced Blade with wgpu; commit evidence via news summaries; code in gpui_renderer_wgpu shows wgpu), D3D11 on Windows, Metal on macOS. Shaders WGSL (storage-buffer and WebGL variants).
- Layout: **[V]** Taffy (flexbox/block/grid via taffy_tree) -- gpui Cargo.toml.
- Text: **[V]** Linux: cosmic-text 0.19 + swash (gpui_renderer_wgpu Cargo, `cosmic_text_system.rs`); Windows: DirectWrite (gpui_platform_windows Cargo feature Win32_Graphics_DirectWrite); macOS: CoreText (font-kit default feature) [U for macOS detail]. Glyph atlas on GPU (BetterStack article, [U] secondary).
- Accessibility: **[V]** `accesskit` dependency in gpui; Linux AT-SPI via accesskit_unix feature; README docs list "accessibility" guide.
- IME: **[U]** GPUI has platform input handler (Zed editor uses it); GPUIX README claims native input has IME (see B). No primary source read for Linux Wayland IME quality.
- Programming model: Rust-only, Entities + `Render` trait returning element tree, "without a Virtual DOM or hooks" [V README]. No JS. Immediate-mode view rebuild per frame + retained entity state ("hybrid").
- Resource numbers:
  - **[U]** Single small chat app benchmark: idle ~88 MB GPUI / 142 MB Tauri / 150 MB Electron; binary 4.6 / 6.7 / 259 MB; 500-msg scroll stress GPUI 60 fps ~24% of one core vs Tauri 14% vs Electron 11%. Source: BetterStack article https://betterstack.com/community/guides/scaling-nodejs/gpui-rust-desktop-rendering ; the article itself says it lacks hardware matrix and repeated runs. Machine/OS NF.
  - **[U]** Discord GPUI rewrite early build "idles ~290 MB" (press, no methodology) https://hwbusters.com/news/discord-is-dropping-electron-for-a-rust-client-and-an-early-build-idles-at-290mb-of-ram/ . Treat as not a benchmark.
  - Note: GPUI idle CPU may exceed webview (24% vs 14% above) -- relevant to i3 target.
- Hardware/fallbacks:
  - **[V]** Linux needs Vulkan-capable GPU; failure message `NoSupportedDeviceFound`; `ZED_DEVICE_ID`, `GPUI_DEVICE_ID` env vars; Wayland by default, fallback XWayland with `WAYLAND_DISPLAY=""`; `GPUI_X11_SCALE_FACTOR`. https://raw.githubusercontent.com/zed-industries/zed/main/docs/src/linux.md
  - **[V]** Windows requires DirectX 11 GPU (HD 4600 qualifies) https://raw.githubusercontent.com/zed-industries/zed/main/docs/src/windows.md
  - **[V]** GL fallback exists in the wgpu renderer; on Intel HD 4000 (Ivy Bridge, Vulkan hidden as non-compliant) first failed ("Storage address space requires std430") and was fixed in Nightly Mar 2026; GL fallback not guaranteed on all hardware (GeForce 820M X11 still failed). https://github.com/zed-industries/zed/issues/50184 , PR #50983.
  - **[V]** Software adapter (llvmpipe) is selectable by wgpu but headless code warns about benchmarks on CPU adapters; whether windowed llvmpipe is a supported path: **[U]** (a NixOS user reported fallback to llvmpipe https://discourse.nixos.org/t/running-nixos-unstable-zed-editor-on-stable-nixos-with-gpu/75922).
- Use as pure backend under rustx? **[V/U mix]**
  - GPUI is a full framework (App, Entities, Windows, Executors, Actions) not a renderer-only crate. It does expose `Element` trait and the Scene/primitive layer, but the platform+renderer are not separable as a "paint this retained tree" API. GPUIX (B) does exactly "retained tree -> GPUI elements each frame", proving an external retained tree can be fed in, at the cost of being a GPUI app.
  - Integration complexity: HIGH if rustx keeps the webview/DOM model; the DOM/CSS model has no mapping beyond flex/box styles (GPUI styles are Tailwind-like Rust methods).
- Maturity: **[V]** Production in Zed (and Delta, Discord rewrite reported), but explicit pre-1.0, breaking changes expected. Ecosystem: `gpui-component` crate 0.13.0 (2026-12-07, Apache-2.0, 1.1M downloads, 60+ components) https://crates.io/crates/gpui-component repo moved to longbridge/gpui-kit.

---------------------------------------------------------------------
## B. GPUIX (React and Solid on GPUI) -- REAL, verified

- Repo: **[V]** `https://github.com/remorses/gpuix` -- "Node.js & Bun bindings for Zed's GPUI. React or Solid.js". Apache-2.0, ~3.05k stars, last commit 2026-11-28; npm `@gpuix/react` / `@gpuix/native` / `@gpuix/solid` 0.11.0 (2026-10-20), Apache-2.0. Pre-1.0: README says "a new release can break either package"; pin exact versions. NOT a crates.io crate (`gpuix` on crates.io is an unrelated 2026-08 placeholder, [V] API listing).
- Related: `khromov/gpuix-svelte` (534 stars, MIT), `jasonkneen/quickgui-gpuix`, `amafjarkasi/atlas-ui` [U, tiny].
- Architecture **[V]** (README "Architecture", "Mutation API", "Event Flow"):
  - Real React reconciler (`@gpuix/react` host config) running in JS (Bun, Node, or hermes-node) in the SAME process. Napi-rs Node-API addon (desktop) or wasm-bindgen (browser).
  - Mutations: reconciler collects host changes at commit into ONE atomic batch: `applyBatch([["createElement",1,"div"],["setStyle",1,{...}],["setRoot",1]])` -> Rust `RetainedTree` -> each GPUI frame `GpuixView::render()` rebuilds GPUI elements from the tree. Element IDs are JS counters; new nodes stay in JS until commit (concurrent-mode safe).
  - Events: Rust GPUI closure -> `ThreadsafeFunction` -> JS registry keyed (elementId, eventType). Rust knows only whether a listener exists. Handlers run in JS; setState -> new batch.
  - Hooks/lifecycle: **[V]** "useState and JSX still apply"; it is the real react-reconciler so function components, hooks, context, effects, keys, memo, concurrent semantics preserved. `flushSync` supported. `memo` reduces applyBatch mutations.
- Real-world React libs: **[V]** NOT DOM. Host elements are fixed: div, text, code, diff, markdown, input, textarea, virtual-list, img, svg, anchored (canvas planned). Style is a JS object (flexbox subset + hover/active/focus), no CSS cascade, no selectors, no className. Text does not inherit color (must set per `<text>`). **Nested scrolling not supported.** WOFF/WOFF2 fonts unsupported. So: logic/state libs (zustand, jotai, react-query, immer, react-hook-form logic) work [U, inferred]; DOM/CSS libs (react-dom-based Radix, MUI, Tailwind classes, framer-motion DOM) do NOT; GPUIX ships its own headless Select/Combobox/Dialog/Tooltip. README requires `jsxImportSource: "@gpuix/react"`.
- Accessibility **[V]**: React `role`/`aria-*` props mapped through AccessKit (macOS AX, Windows UIA, Linux AT-SPI). Node exists only when it has a role.
- Platforms **[V]**: npm optional deps `native-darwin-arm64`, `native-linux-x64-gnu`, `native-win32-x64-msvc`, `native-win32-arm64-msvc`; Linux Wayland+X11 via GPUI. macOS x64 / Linux arm64 not listed. Linux ignores window focus on automation; AppImage packaging via cargo-packager.
- Build deps: uses a **pinned GPUI fork** (README "Check out the pinned GPUI fork") -> rustx would inherit fork drift risk. **[V]**
- Packaging numbers **[V, self-reported, macOS]**: Bun-compiled chat .app 82 MB; hermes-node counter .app 34 MB (hermes 12 MB + 22 MB native sidecar). Wasm module ~19 MB. 75,000-element chat retained Rust tree 33.6 MB vs 44.5 MB. Includes `collectGarbageWhenIdle()` since JS heap does not shrink. Embedded-JS idle RAM/CPU: NF.
- Debug/UX: hot reload (`bun --hot`), headless test renderer, "automation" API for agents, frame debug overlay.
- Fit to rustx: **partial**. Preserves React programming model, TypeScript DX, hooks, native text input/IME (claimed), virtualization, a11y. Loses: HTML/DOM/CSS, any DOM-based npm component lib, webview-based content. Adopting means rustx's `.rsx -> HTML` path would need a second compile target `.rsx -> React.createElement(host elements)` or direct mutation ops. Maturity: young (<1yr active, single maintainer `remorses`, pre-1.0, breaks between minor versions). Reuse the *design* (mutation batch protocol, JS-side id counter, handler registry) more safely than the code.
- Resource note: embeds a JS engine (Bun/JSC, Node/V8, or Hermes) -> baseline RAM of that engine (not measured here, NF).

---------------------------------------------------------------------
## C. Other React/Vue/Solid-on-native-Rust renderers (existence verified via GitHub search 2026-12-09)

All [V] existence/license/dates from GitHub API; quality claims [U] unless stated.
| Project | URL | Stars / last push | Renderer | Notes |
|---|---|---|---|---|
| react-native-gpui (streetwriters) | https://github.com/streetwriters/react-native-gpui | 71 / 2026-12-07, MIT | GPUI | "React Native for macOS, Windows and Linux", **Alpha**, targets RN 0.87, Reanimated/Gesture Handler/SVG, installers .dmg/NSIS/.deb/.AppImage. CLI `@react-native-gpui/cli` 0.87.0-alpha.6 (2026-11-30). RN API (View/Text), not DOM. |
| react-native-gpui (natew) | https://github.com/natew/react-native-gpui | 68 / 2026-09-27, MIT | GPUI Metal | npm `react-native-gpui` 0.0.1; macOS arm64 only. Real `react-reconciler`. |
| gpui-react (fzdwx) | https://github.com/fzdwx/gpui-react | 26 / 2026-01-16, MIT | GPUI via Bun FFI | "not yet" published; demo-level. |
| solid-gpui (lxsmnsyc, Cyenoch, heyhuynhgiabuu), solo (octacity-org), gpuix-solid | github | 7-34 stars | GPUI | experiments; GPUIX has official Solid adapter (preferred). |
| gpuix-svelte | https://github.com/khromov/gpuix-svelte | 534 / 2026-12-03, MIT | GPUI | Svelte 5 on GPUIX; used by apps (kilo 444 stars). |
| Lynx (ByteDance) | https://github.com/lynx-family/lynx | Apache-2.0 | own native engine | ReactLynx, CSS-like; official targets iOS/Android/Web; README says Windows/Linux "not yet verified or guaranteed", Explorer has Windows/macOS runtimes. Desktop "custom renderer" claimed. [V README]. Closed dual-thread (main thread script / background) model, not React DOM. Linux: not supported officially. |
| Dioxus (Rust "React-like") | below (F) | | Blitz | RSX Rust syntax; no JS runtime. |
| Servo / CEF / Verso | below (G) | | | Browser engines, not React-native. |

Takeaway [U inference]: every GPUI-based React renderer is 1 maintainer, alpha/pre-1.0, with host-element sets that are NOT the DOM. GPUIX is the most developed (docs 4000 lines, tests, release cadence). Nobody found providing a DOM+CSS-compatible React renderer on native GPU except Blitz+JS (D).

---------------------------------------------------------------------
## D. Blitz / Dioxus Native

- Repo: **[V]** https://github.com/DioxusLabs/blitz -- Apache-2.0 OR MIT (stylo_taffy also MPL-2.0); ~4.6k stars; pushed 2026-12-09; crates `blitz`, `blitz-dom`, `blitz-html`, `blitz-paint`, `blitz-shell`, `blitz-traits` all `0.3.0-beta.7` (2026-12-09) on crates.io (blitz-dom 407k downloads). `dioxus-native` 0.8.0-alpha.4 (2026-11-27). README status: **"beta ... usable for early adopters ... many bugs and missing features"**.
- Stack **[V]** (README): Stylo (Servo CSS engine) for CSS parse/cascade; Taffy for box layout (block/flex/grid; table emulated via grid); Parley for text (Fontique, HarfRust, ICU4X); html5ever parser; `blitz-paint` -> **AnyRender** draw commands; AnyRender backends: vello (compute GPU), vello_gpu (hybrid, no compute shaders), vello_cpu, Skia (skia-safe), tiny-skia; softbuffer/pixels window renderers. Shell: winit + AccessKit + muda (menus). Networking via reqwest.
- CSS status page https://blitz.is/status/css **[V via WebFetch]**: Grid supported (no subgrid); flexbox full; 2D transforms; transitions & animations; overflow:scroll yes, `overflow:auto` NOT; position:fixed yes, **sticky in progress**; filter full only on Skia (Vello Hybrid: blur and drop-shadow only); **backdrop-filter Skia only**; 3D transforms no; SVG styling (fill/stroke) not supported; writing-mode block-level only.
- Roadmap https://github.com/DioxusLabs/blitz/issues/119 **[V via WebFetch]**: 0.3 Beta planned: text selection, touch/pointer events, clip-path, mask, floats, text-shadow, overlay scrollbars, devtools (CDP), Android/iOS. 1.0 planned: sticky, table layout, Shadow DOM/custom elements, more form controls (select/range/color), IME/composition events, richer a11y, better font fallback. => **IME NOT done** as of roadmap (status could have advanced; check). Roadmap says "JavaScript: not supported ... community experiments (QuickJS bridge Jul 2026, boa)".
- JS: **[V]** repo contains `packages/blitz-vibey-script` (publish = false) -- "JavaScript execution for Blitz using the Boa engine"; exposes document/elements/events/timers backed by blitz-dom; doc comment says "capable of running real-world JavaScript frameworks such as Preact". Also `blitz-vibey-cdp-server`. Not published, name suggests experimental. Boa is slower than V8/JSC (perf of Boa for React: NF). React itself (react-dom) on it: **[U]**, not claimed; only Preact claimed.
- DOM API: blitz-dom has its own Rust DOM + mutator; web DOM API via ScriptDocument is partial [U]. Dioxus integration (dioxus-native-dom) already drives blitz-dom from a VirtualDom mutation stream -- the same pattern a React reconciler could use: **React reconciler (in JS) -> mutation batch -> blitz-dom mutator** [U design inference; no existing project found].
- Library use as backend **[V]**: yes -- designed to be modular: `blitz-dom` (style+layout+events, no rendering), `blitz-paint` + AnyRender (rendering to any AnyRender backend), `blitz-shell` optional. A host can own the tree. Example `wgpu_texture` renders into wgpu textures; `blitz` wrapper renders an HTML string (non-interactive).
- Platforms: winit (Windows/macOS/Linux Wayland+X11), Android; browser UI downloads page https://blitz.is/downloads (not fetched). Wayland/X11 specifics: **[U]**.
- Accessibility **[V]**: AccessKit in blitz-shell ("richer a11y" planned for 1.0).
- Resource numbers **[V]** GitHub issue #286 "Excessive Memory Usage in Blitz" (open, C-Performance): todomvc >200 MB at start on Windows 11, ~50 MB after 30+ idle minutes; >400 MB on AMD 5560U/Win10 at startup; ~100-135 MB Win11 and 85 MB Linux in other reports; Vello CPU + softbuffer ~20 MB or less; Skia: leaks on resize reported; wgpu path is the suspect; `MemoryHints::MemoryUsage` helped partially (Dec 2025). https://github.com/DioxusLabs/blitz/issues/286 . No CPU/startup benchmarks: NF.
- Production readiness: not claimed. Missing: IME (roadmap), sticky, nested document, form controls, text selection (0.3 plan), real JS. Likely best "Strategy 4" candidate for static/Dioxus-like content, high risk for arbitrary npm React UI.
- Integration notes for rustx: rustx already emits HTML+CSS -> Blitz could ingest HTML (blitz-html) directly; JS side would need DOM shim (Boa) or a custom reconciler writing into blitz-dom. CSS ecosystem compatibility strongest of all native options (Stylo = real cascade). Bundle: no webview, but Stylo+Vello+wgpu add MBs [size NF].

---------------------------------------------------------------------
## E. Taffy + wgpu / Vello / Parley (own renderer)

- Taffy **[V]** https://github.com/DioxusLabs/taffy MIT, v0.16.1 (2026-11-30), 24.9M downloads; CSS Block + Flexbox + Grid; README benchmark vs Yoga: "huge nested" 10,000 nodes 2.69 ms vs Yoga 3.29 ms (layout only). Already used by GPUI, Blitz, Floem, Slint? (not Slint), Bevy UI. -> **layout is solved**; rustx doesn't implement flex/grid.
- Vello **[V]** https://github.com/linebender/vello Apache-2.0, `vello` 0.12.1 (2026-12-07). Three renderers: `vello_cpu` (multithreaded CPU), `vello_gpu` (hybrid CPU path prep + GPU raster; **no compute shaders required**; wgpu backend), and original compute-centric `vello` ("remains an experimental implementation for compute-capable GPUs", moved under research/). Relevant for old iGPU: use vello_gpu or vello_cpu.
- Parley **[V]** 0.14.0 (2026-12-02): layout + selection/editing utilities on Fontique (font enum/fallback), HarfRust (shaping), Skrifa, ICU4X (bidi, segmentation). Used by Xilem/Masonry, Blitz.
- cosmic-text **[V]** 0.19.0 (2026-04-22; slower cadence), HarfRust shaping + swash raster + custom layout/bidi; used by GPUI-Linux, iced, Floem?, egui? [U]. Both are viable; Parley is more active and has editing/a11y plumbing.
- AccessKit **[V]** 0.25.2; adapters Windows UIA, macOS, Unix AT-SPI (zbus), Android; winit adapter; used by egui, Slint(?), Xilem, GPUI, Blitz, Iced? [U partially].
- AnyRender **[V]** (DioxusLabs/anyrender) 2D abstraction trait + backends (vello, vello_gpu, vello_cpu, skia, tiny-skia). **Best "renderer seam"**: if rustx owns a retained scene, AnyRender lets it swap GPU/CPU backends without writing shaders.
- Build-your-own cost assessment [U, my estimate from components, no source]:
  - Free from crates: flex/grid (Taffy), shaping/bidi/fallback (Parley/HarfRust), glyph raster, vector fill/stroke/clip/gradients/images/blend/some filters (Vello/AnyRender), SVG (usvg+anyrender_svg), a11y bridge (AccessKit), windowing (winit 0.31 beta).
  - Must write: widget semantics (focus order, text editing field UX, IME integration glue, selection/caret, scroll physics + overscroll, hit testing with clip/transform, animation/transition scheduler, CSS-ish style resolution (unless Stylo), cursor/drag/drop, clipboard, tooltips/overlays, DPI handling, damage tracking for idle efficiency). This is Xilem/Masonry's and Blitz's entire scope: years of work. Recommendation: do not own; adopt Masonry (retained widget tree + AccessKit + Parley + Vello, Apache-2.0) or Blitz as the substrate.
  - Idle efficiency (RAM/CPU on i3/4GB) depends on damage-based redraw -- GPUI redraws per frame on dirty, egui redraws entire UI (immediate) [V egui README via description; U for CPU numbers].

---------------------------------------------------------------------
## F. Dioxus / Wry / Tauri / Slint / Iced / Floem (+Xilem, Makepad, Freya, egui)

### F1. Wry / Tao / Tauri (rustx's current substrate)
- **[V]** wry https://github.com/tauri-apps/wry Apache-2.0 (+MIT), 0.58.2 (2026-11-26), 56.8M downloads; tao 0.38.0; Tauri repo 113k stars.
- Backends **[V]** (wry README): Windows = WebView2 (Windows 7/8/10/11 via Evergreen runtime), Linux = **WebKitGTK 4.1 (webkit2gtk-4.1)** requiring GTK; Wayland+X11 only via `build_gtk` on a gtk container (tao provides it); with non-GTK windowing (winit) you must pump the GTK loop; "Linux (X11 only)" when using raw window handle. macOS WKWebView, Android WebView, iOS.
- Resource numbers: **[U]** BetterStack benchmark (screen recorder app, macOS): idle 109 MB Tauri (sum of main ~36 MB + helper webview procs) vs Electron 128 MB vs Deno Desktop 98 MB; startup median 311 ms Tauri vs 273 ms Electron; bundle 57 MB vs 323 MB https://betterstack.com/community/guides/scaling-nodejs/tauri-vs-electron-vs-deno-vs-electrobun . Tauri issue #5889 thread: WebView2-Tauri ~ Electron memory on Windows (user reports) https://github.com/tauri-apps/tauri/issues/5889 . **No WebKitGTK-specific idle measurement found.**
- Option within Strategy 1: tauri-apps/cef-rs `cef` crate 158.1.0 (2026-12-06, Apache-2.0, 550k downloads) bundles Chromium (CEF) -> consistent web engine across platforms but larger/heavier [V crate; size NF]. Whether Tauri has a stable CEF runtime: NF/[U].
- Fit: this is rustx's baseline; ceiling = memory of system webview multi-process (UI, network, GPU procs). Software rendering in WebKitGTK: env `WEBKIT_DISABLE_COMPOSITING_MODE=1` / `LIBGL_ALWAYS_SOFTWARE=1` exist [U, known folklore, not re-verified].

### F2. Dioxus (desktop and native)
- **[V]** https://github.com/DioxusLabs/dioxus Apache-2.0 (MIT), 40k stars, v0.7.11 (2026-11-27); `dioxus-desktop` 0.8.0-alpha.4 uses wry (same webview stack as rustx); `dioxus-native` 0.8.0-alpha.4 = Blitz. Rust RSX (the syntax rustx's .rsx resembles) -> VirtualDom -> mutation stream -> either wry DOM or blitz-dom. Dioxus is the closest architectural analog/reference for "one component model, two renderers (webview or native)" [V from blitz README]. No JS/React.

### F3. Slint
- **[V]** https://github.com/slint-ui/slint v1.19.1 (2026-11-24), pushed 2026-12-09, ~24.9k stars, crates.io slint 3.1M downloads. License: **GPL-3.0-only OR Royalty-free-2.0 OR commercial** (README) -> proprietary desktop apps free under Royalty-free license, acceptable but not Apache/MIT: check legal for rustx distribution. [V]
- Renderers **[V]**: femtovg (OpenGL ES 2.0), skia, **software** (CPU). winit backend with Wayland/X11 features. Language: own `.slint` DSL (compiled), bindings Rust/C++/JS(Node, Beta)/Python. Layout: own engine (not Taffy) [U]. Accessibility: AccessKit in winit backend [U, grep showed accesskit_xplat in blitz only; Slint's accesskit use not verified here].
- Memory: **[U]** dev.to author: egui ~135 MB -> Slint software renderer ~30 MB RSS (50 MB with GPU) on Linux, app rproc https://dev.to/trystan_sarrade/how-i-took-my-rust-gui-from-135-mb-to-30-mb-by-ditching-the-gpu-2i7d (single anecdote).
- Fit: **architectural reference / not a React host**: its own DSL, no DOM/CSS. Best-in-class for software rendering fallback and low RAM; JS binding is for logic not React. Could serve a "Rust-only native backend" but would discard npm/React.

### F4. Iced
- **[V]** https://github.com/iced-rs/iced MIT, 0.14.0 (2025-12-07; no 2026 release seen), 32k stars, pushed 2026-12-09. README: "currently experimental software". Renderers: `iced_wgpu` (Vulkan/Metal/DX12) + `iced_tiny_skia` software fallback; renderer-agnostic runtime; Elm architecture; cosmic-text; Linux/Windows/macOS/Web. a11y: no AccessKit mention in README [U]. IME: [U].
- Fit: architectural reference (Elm + dual renderer) only. No JS.

### F5. Floem
- **[V]** https://github.com/lapce/floem MIT, v0.2.0 (2024-11-15 release; main pushed 2026-09-24), 4.4k stars. README: "still maturing ... occasional breaking changes". wgpu via vger or vello, Skia via AnyRender, CPU tiny-skia fallback if no GPU; Taffy flex+grid; fine-grained signals (leptos-like); used by Lapce. Slow cadence. Reference value only.

### F6. Xilem / Masonry (Linebender)
- **[V]** https://github.com/linebender/xilem Apache-2.0, v0.5.0 (2026-12-03), 5.6k stars. "experimental". Masonry = retained widget tree + event/update passes; Xilem = reactive view layer (also has a web backend). Built on winit, Vello+wgpu, Parley+Fontique, AccessKit [V README]. Crates `xilem` 0.5.0, `masonry` 0.5.0 [V crates.io]. Best-aligned with "Masonry as pure retained renderer under another frontend": Masonry is explicitly "a toolkit for building UI frameworks". A React-reconciler -> Masonry widget mutation bridge is plausible [U design] (no existing project found).
- Hardware: Vello (compute) was the default; vello_gpu hybrid avoids compute shaders [V vello README] -- whether Masonry exposes it: [U].

### F7. Makepad
- **[V]** https://github.com/makepad/makepad MIT, 7.6k stars, pushed 2026-12-08; crates.io `makepad-widgets` 1.0.0 (2025-05-13) -- repo has since moved to a "Script Engine"/live DSL ("splash"); API churn likely [U]. Own renderer (GPU shaders in DSL), own text and layout; native desktop + wasm + mobile. Linux deps: X11/Wayland/ALSA/Pulse. Not designed to host external frontends. Reference/inspiration for shader-driven UI; low reuse.

### F8. Freya
- **[V]** https://github.com/freya-rs/freya MIT, stable `freya` 0.5.4 (2026-11-22), `0.6.0-alpha.4` (2026-12-06), 3.5k stars. "native, declarative GUI for Rust"; **Skia** via skia-safe (`powered by Skia` in crate description), Torin layout (own), winit, hooks-like API (`use_state`), animations, devtools. a11y: README credits contributors for accessibility; AccessKit use [U]. Skia = prebuilt binaries needed, larger binary [U]. Memory/CPU numbers: NF.
- Fit: Rust-only; component model similar to React-ish hooks in Rust -- reference for "hooks in native Rust".

### F9. egui / eframe
- **[V]** https://github.com/emilk/egui Apache-2.0 (+MIT), 0.38.0 (2026-12-01), 32.7k stars, 35.8M downloads. Immediate-mode; backends egui_glow (OpenGL) and egui-wgpu. AccessKit optional (README says currently Windows and macOS; Linux AT-SPI adapter exists in accesskit_unix, README may be stale [U]). Immediate-mode redraws full UI -> higher idle CPU unless `request_repaint_after` throttled [U secondary]. Poor fit for React-like retained tree.

---------------------------------------------------------------------
## G. Additional alternatives found

1. **Servo as embeddable engine** **[V]** crate `servo` 0.8.0 (2026-11-07) on crates.io, first crates.io release 0.1.0 on 2026-04-13 (LTS version offered half-yearly) https://servo.org/blog/2026/04/13/servo-0.1.0-release/ ; project of Linux Foundation Europe; MPL-2.0 [U license]. Embeddable via `ServoBuilder`; real web engine with JS (SpiderMonkey) -> only candidate that keeps *HTML/DOM/CSS + npm React* without Chromium. Platforms: 64-bit Linux, Windows, macOS, Android, OpenHarmony [V README]. Not 1.0; web-compat gaps vs WebKit/Chromium (WPT pass rates at servo.org); memory/CPU for full pages: NF. `iced_servo` 0.1.0 crate exists as embedding example [U, search result]. Strong candidate for Strategy 4 variant "Servo instead of wry"; breaking monthly releases expected, hence LTS.
2. **CEF via cef-rs** (see F1): Chromium-in-Rust, high compat, high memory.
3. **AnyRender + Blitz-paint** as stand-alone render seam (D/E).
4. **gpui-component** (Apache-2.0, 60+ components, 1.1M downloads) -- shows GPUI ecosystem for Rust-side native widgets [V crates.io].
5. **Lynx** (C) -- React + native engine; desktop/Linux unverified.
6. Not researched (flag): Qt/QML, Flutter Linux, Compose Multiplatform, Sciter, Ultralight, Electron/Electrobun/Deno Desktop (BetterStack lists Deno 2.9 Desktop June 2026, 98 MB idle, still early [U]), Ladybird (no embedding API) -- mark Unverified.
7. Hybrid patterns worth considering [design, U]: (a) keep webview for content-heavy apps and offer a native "lite" path for shell chrome (taskbar, launcher) -- Aztra OS shell parts via GPUI/Masonry; (b) shared mutation protocol (GPUIX-style `applyBatch`) emitted from both React reconciler and .rsx compiler, with two hosts (webview DOM applier, native retained-tree applier). This "Strategy 3/2 hybrid" preserves both worlds.

---------------------------------------------------------------------
## Summary comparison table

Legend: Mat = maturity (S stable / B beta / A alpha-pre-1.0). RN = reuse as backend under rustx. Dates from crates.io/GitHub 2026-12-09.

| Tech | License | Latest release seen | Mat | Linux (Wayland/X11) | Win | mac | Renderer | Layout | Text | a11y | JS/React story | Resource # (source quality) | RN |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| GPUI | Apache-2.0 | gpui 0.3.0 (2026-12-09) | B (pre-1.0, prod in Zed) | W+X11 [V] | D3D11 [V] | Metal | wgpu (Vulkan/GL) | Taffy | cosmic-text+swash (Linux) | AccessKit [V] | none (Rust) | 88 MB idle small chat, 24% CPU scroll [U] | Hard (framework) |
| GPUIX | Apache-2.0 | 0.11.0 (2026-10-20) | A | W+X11 [V] | [V] x64/arm64 | arm64 [V] | GPUI | Taffy (GPUI) | GPUI | AccessKit [V] | React+Solid reconciler, atomic `applyBatch` [V]; fixed host elems, no DOM/CSS | .app 82/34 MB [V self-report]; RAM NF | Design reuse |
| react-native-gpui | MIT | 0.87.0-alpha.6 | A | .deb/.AppImage [V] | NSIS [V] | .dmg | GPUI | RN/Yoga-like [U] | GPUI | [U] | RN (not DOM) | NF | no |
| Blitz | Apache/MIT | 0.3.0-beta.7 (2026-12-09) | B | winit [V] | [V] | [V] | AnyRender: vello/vello_gpu/vello_cpu/Skia/tiny-skia | Stylo+Taffy | Parley | AccessKit [V] | none shipped; Boa `blitz-vibey-script` (unpublished, Preact) [V] | todomvc 50-400 MB [V issue]; CPU-renderer ~20 MB | Best (modular crates) |
| Taffy/Vello/Parley DIY | MIT/Apache | 0.16.1 / 0.12.1 / 0.14.0 | S-B | via winit | | | wgpu/CPU | Taffy | Parley/cosmic | AccessKit | you write | NF | n/a (huge scope) |
| Wry/Tauri | Apache/MIT | wry 0.58.2 | S | WebKitGTK 4.1 [V] | WebView2 [V] | WKWebView | system webview | CSS | web | web | full web/npm | 109 MB idle (macOS app, multi-proc) [U]; WebKitGTK NF | Current |
| Dioxus desktop/native | Apache/MIT | 0.7.11 / native 0.8-alpha.4 | S / A | | | | webview / Blitz | | | | Rust RSX | NF | reference |
| Slint | GPL3 / Royalty-free / commercial | 1.19.1 | S | winit | | | femtovg GL ES 2 / skia / software | own | own | [U] | JS binding for logic only | 30 MB software vs 135 egui [U anecdote] | Reference |
| Iced | MIT | 0.14.0 (2025-12) | A ("experimental") | | | | wgpu / tiny-skia | own | cosmic-text | [U] | none | NF | Reference |
| Floem | MIT | 0.2.0 (2024-11) | A | | | | vger/vello/Skia/tiny-skia | Taffy | [U] | [U] | none | NF | Reference |
| Xilem/Masonry | Apache-2.0 | 0.5.0 (2026-12-03) | A ("experimental") | winit | | | Vello+wgpu | own widgets (Masonry) | Parley | AccessKit [V] | none | NF | Plausible (Masonry as retained tree) |
| Makepad | MIT | widgets 1.0.0 (2025-05) | B/A | X11/Wayland | | | own GPU shaders | own | own | [U] | none | NF | Low |
| Freya | MIT | 0.5.4 / 0.6.0-alpha.4 | A | | | | Skia | Torin | Skia/Paragraph [U] | [U] | none | NF | Reference |
| egui | Apache/MIT | 0.38.0 | S (API churn) | | | | glow / wgpu | immediate | epaint | AccessKit [V] | none | ~102-135 MB anecdotes [U] | No |
| Servo (embed) | MPL-2.0 [U] | servo 0.8.0 (2026-11-07) | B | [V] | [V] | [V] | GL/wgpu [U] | own CSS engine | own | [U] | full JS+DOM (SpiderMonkey) | NF | Candidate for webview replacement |
| CEF (cef-rs) | Apache-2.0 | 158.1.0 (2026-12-06) | S-ish | [U] | [U] | [U] | Chromium | | | | full web | NF (heavy) | Fallback for Strategy 1 |
| Lynx | Apache-2.0 | n/a | B (mobile) | not verified [V README] | partial | partial | own | CSS-like | own | [U] | ReactLynx | NF | no |

---------------------------------------------------------------------
## Hardware notes (old Intel iGPU, e.g. HD 4600 Haswell)

- Linux Mesa: Vulkan for Ivy Bridge/Haswell/Broadwell moved to a separate driver **hasvk** in Mesa 22.3; distro packages may not enable it (Arch tasks FS#76724/76725, Debian-x list, Gentoo bug 888057) [V via search results]. It prints "MESA-INTEL: warning: Haswell Vulkan support is incomplete" (https://bugs.launchpad.net/bugs/2038313, HD 4600 confirmed) and advertises non-conformance [V]. Mesa 22.3 notes list a hasvk bug "noperspective broken on Haswell (HD 4400)" [V]. Whether hasvk reports Vulkan 1.3 on Haswell: unverified. => wgpu/Vulkan apps (GPUI, Vello, Iced, Xilem) run only if hasvk is installed; correctness risk; otherwise wgpu GL (OpenGL 4.5 on HD 4600 via i965/crocus/iris) path or llvmpipe. GPUI on HD 4000 needed GL fallback fixes in Mar 2026 [V, issue 50184].
- Windows: Haswell/HD 4600 has no official Intel Vulkan driver (Intel staff: Vulkan not supported on Haswell; Windows Vulkan from Gen9/Skylake) [V via Intel community search results: https://community.intel.com/t5/Graphics/Vulkan-support-for-HD4600-on-windows/m-p/398463 ; PC Gamer]. 2016 beta confusion only. => wgpu falls to DX12 (HD 4600 supports DX11.1; DX12 FL11_1 on Win10 [U]) or DX11/GL; GPUI uses its own D3D11 renderer (works on HD 4600 class [V requires DX11]); WebView2 uses D3D11 compositor -> fine.
- Software rendering fallbacks: Slint `software` renderer; Iced `tiny-skia`; Floem tiny-skia; Blitz/AnyRender `vello_cpu` + softbuffer (~20 MB reported) or tiny-skia; GPUI: no first-class CPU renderer found (relies on llvmpipe/lavapipe via wgpu [U]); wry: WebKitGTK/WebView2 have their own software paths [U].
- 4 GB RAM target: webview multi-process baseline vs native engines differ by tens-hundreds MB; but Blitz wgpu path reported 100-400 MB (issue 286) -> **native does not automatically win on RAM**; Slint-software ~30 MB and Blitz vello_cpu ~20 MB are the only low points, with CPU cost (GPUI 24% vs Tauri 14% in one test) [U]. No benchmark exists in this research on i3/HD 4600: all numbers above are from other machines. Run own PoCs (AUDIT section 6) per toolkit; do not extrapolate.
- Wayland/X11/HiDPI: GPUI selects Wayland if WAYLAND_DISPLAY non-empty else X11 [V GPUIX README]; GPUI X11 scale via Xft.dpi/RandR/`GPUI_X11_SCALE_FACTOR` [V]. wry on Linux requires gtk container for Wayland [V]. Multi-monitor / input devices: not researched.

---------------------------------------------------------------------
## Integration notes for rustx (current: .rsx -> HTML/DOM in wry webview; npm React in webview)

1. **Keep npm React/DOM** only works with real DOM engines: wry (WebKitGTK/WebView2), CEF, Servo (embed), or Blitz+JS (immature). Everything else (GPUI/GPUIX/Masonry/Slint) needs React-with-host-elements = "React for native", losing DOM libs. This is the decisive compatibility axis (30% weight).
2. **GPUIX is the only working React-reconciler + GPUI bridge** (not a speculative one). Reuse its protocol ideas; do not assume library compatibility. A rustx native path would add a second compile target (.rsx -> host-element ops) + a GPUIX-like host.
3. **Blitz is the only candidate that keeps the HTML/CSS model natively** (Stylo + Taffy + Parley + Vello/Skia/CPU). Blockers: no stable JS/DOM story (Boa experiment, unpublished), IME not done, memory issues, beta. Risk medium-high; payoff: .rsx -> HTML path reusable verbatim for static/Dioxus-like content.
4. **Servo embedding** (crate 0.8.0) is a webview alternative retaining JS/DOM; evaluate as Strategy 1b before any native rewrite; unknown RAM, compat gaps.
5. Layout/text/a11y crates (Taffy, Parley/cosmic-text, AccessKit, AnyRender, winit) are shared by nearly all candidates -> a rustx-owned *scene/mutation layer* (retained tree + AnyRender backend) would be portable across Blitz/Masonry/GPUI pieces and reduces lock-in (Architectural independence 10%).
6. Licensing flags: Slint (GPL or royalty-free), Zed monorepo (mixed; use gpui Apache-2.0 crates), Servo MPL-2.0 [U], Stylo MPL-2.0 [U].

---------------------------------------------------------------------
## Reference URLs

GPUI / Zed
- https://github.com/zed-industries/gpui (README, RELEASE_NOTES.md, crates/gpui/Cargo.toml, crates/gpui_renderer_wgpu, crates/gpui_platform_linux)
- https://github.com/zed-industries/zed ; https://crates.io/crates/gpui
- https://raw.githubusercontent.com/zed-industries/zed/main/docs/src/linux.md ; .../windows.md
- https://github.com/zed-industries/zed/issues/50184 ; https://github.com/zed-industries/zed/pull/50983
- https://betterstack.com/community/guides/scaling-nodejs/gpui-rust-desktop-rendering
- https://hwbusters.com/news/discord-is-dropping-electron-for-a-rust-client-and-an-early-build-idles-at-290mb-of-ram/
- https://crates.io/crates/gpui-component ; https://github.com/longbridge/gpui-kit
GPUIX / React-on-native
- https://github.com/remorses/gpuix ; https://www.npmjs.com/package/@gpuix/react ; https://www.npmjs.com/package/@gpuix/native
- https://github.com/khromov/gpuix-svelte ; https://github.com/streetwriters/react-native-gpui ; https://github.com/natew/react-native-gpui ; https://github.com/fzdwx/gpui-react
- https://github.com/lynx-family/lynx
Blitz / Dioxus
- https://github.com/DioxusLabs/blitz ; https://blitz.is/status/css ; https://github.com/DioxusLabs/blitz/issues/119 ; https://github.com/DioxusLabs/blitz/issues/286
- https://github.com/DioxusLabs/blitz/tree/main/packages/blitz-vibey-script
- https://github.com/DioxusLabs/anyrender ; https://github.com/DioxusLabs/dioxus ; https://crates.io/crates/blitz-dom
Layout / text / render libs
- https://github.com/DioxusLabs/taffy ; https://github.com/linebender/vello ; https://github.com/linebender/parley ; https://github.com/pop-os/cosmic-text ; https://github.com/AccessKit/accesskit
Other toolkits
- https://github.com/tauri-apps/wry ; https://github.com/tauri-apps/tauri ; https://github.com/tauri-apps/cef-rs ; https://crates.io/crates/cef
- https://github.com/slint-ui/slint ; https://github.com/iced-rs/iced ; https://github.com/lapce/floem ; https://github.com/linebender/xilem ; https://github.com/makepad/makepad ; https://github.com/freya-rs/freya ; https://github.com/emilk/egui
- https://servo.org/blog/2026/04/13/servo-0.1.0-release/ ; https://crates.io/crates/servo
Benchmarks / hardware
- https://betterstack.com/community/guides/scaling-nodejs/tauri-vs-electron-vs-deno-vs-electrobun
- https://github.com/tauri-apps/tauri/issues/5889
- https://dev.to/trystan_sarrade/how-i-took-my-rust-gui-from-135-mb-to-30-mb-by-ditching-the-gpu-2i7d
- https://bugs.launchpad.net/bugs/2038313 (Haswell Vulkan incomplete) ; https://docs.mesa3d.org/relnotes/22.3.0.html ; https://bugs.archlinux.org/task/76725
- https://community.intel.com/t5/Graphics/Vulkan-support-for-HD4600-on-windows/m-p/398463

Caveats: GitHub unauthenticated API hit rate limit mid-run (dates before that are from API; later facts from raw files/crates.io). Several secondary articles/LinkedIn posts were excluded or marked [U]. No benchmark was run; all resource numbers are from other machines and not comparable.
