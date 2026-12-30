# Compatibility matrix

Branch `upgrade/phase1-audit`, December 2026. Two tables: npm libraries on
the native engine, and platform features per OS. Each verdict names its
evidence. Where the evidence is thin, the verdict says so.

## 1. npm libraries (`native` engine, QuickJS)

### What counts as evidence today

- The "Measured" table in
  `site/content/docs/javascript-libraries/compatibility.mdx` was measured on
  the system-webview engine, which rustx no longer has. The page says so.
  It is not evidence for the current engine.
- Current evidence: headless monkey runs in CI (200 random clicks; catches
  JS errors, `console.error`, rejected promises, refused DOM commands and
  panics, but not wrong output); app scenario tests (Windows CI only);
  `crates/rustx-native/tests/`; ad-hoc headless checks made during the
  audit (Linux X11, debug builds).
- JS platform limits that matter below: `fetch` handles GET/HEAD of local
  files and `data:` URLs only; there is no `XMLHttpRequest`, `WebSocket` or
  `indexedDB`.
- npm components need the `native` engine (or `native-core` + `js`).
  `native-core` and `view` refuse them at compile time.

### Verdicts

| Library | Verdict | Evidence | Conditions |
|---|---|---|---|
| **React 18** (18.3.1) | **Compatible** | All 11 npm apps pin 18.3.1. `crates/rustx-native/tests/js.rs:73` mounts React nodes. zoo and hybrid scenario tests assert state and callbacks (Windows CI). Audit, headless: zoo Radix Tabs switch and `onValueChange` reaches Rust state. | No render props or refs from `.rsx`. Multi-argument callbacks were fixed (`BUG.md`). |
| **React 19** | **Unverified** | Only `real_react` (`tests/js.rs:246`, `#[ignore]`, manual environment variables) mounts a React 19 bundle. The compatibility page lists React 19 as not tried. | Run `real_react` in CI and port one app before claiming support. |
| **Tiptap** | **Partial; needs adaptation** | Verified out of tree only (`ioser` repo, debug, headless): typing, Enter, Backspace, arrow left, Bold then typing (`BUG.md`). Fixes landed: Sass loader, `Selection`/`Range`, `MutationObserver`, `contenteditable` editing (`crates/rustx-native/js/dom.js`, `tests/editing.rs`). Release headless: median frame 0.57 ms, worst 12.71 ms (`BUG.md`). | Not verified: IME/composition, multi-line keyboard selection in a real window, bidirectional text. Needs `npm i -D sass`, manual `@import` of template styles into `assets/tailwind.css`, and a wrapping TSX component. About 75 ms per key in a debug build (`BUGBOUNTY.md`). No app in this repo uses it. |
| **Recharts** (2.12.7) | **Compatible, minor defect suspected** | Used by 6 apps; monkey runs pass in CI. Audit, headless: hybrid's LineChart redraws from a Rust `let mut` (`count .recharts-dot 4`, screenshot). | Some Y-axis tick labels are dropped (0, 3, 6, 12; 9 missing). Suspected text measurement (`getBBox`, BUGBOUNTY bug 98); not proven. No pixel test in CI. |
| **Three.js** (0.169.0) | **Partial** (GLTF models with embedded textures load since the `blob:` fixes, headless `monkey` on nemo-design) | Only nemo-design (WebGL 1/2 on system GLES3 via `webgl`). Its viewport falls back to text without WebGL, and its test skips GL assertions in that case (A3). No headless script; not run in Linux CI. CI renders with `RUSTX_SOFTWARE=1`. `BUGBOUNTY.md` §3: WebGL and audio "non sondés". | Needs the `native` engine and a working GLES3/EGL. No evidence a frame rendered correctly. |
| **Lucide** (`lucide-react` 0.436–1.95) | **Compatible** | 10 apps. zoo test `icons_are_components_with_numbers_and_strings_for_props`. Audit screenshot: 3 coloured icons drawn natively. | — |
| **shadcn/ui** | **Partial; needs adaptation** | Components copied in 9 apps. Audit, headless: hybrid Dialog opens in a portal; Tabs switch. `<Input onInput>` now receives an `Event` (`BUG.md`, fixed). The "7 measured components" were measured on the webview. | `shadcn add` works; `shadcn init` does not. Manual `components.json` and `tsconfig` alias. `asChild`/render-prop APIs cannot be driven from `.rsx`. Portals and focus traps in frameless windows untested. SCSS needs `sass`. |
| **Tailwind v4** (4.3) | **Compatible; setup needs adaptation** | Built by `@tailwindcss/cli` at compile time in 9 apps; rendered by Stylo. | Needs the `@theme inline` bridge or the window opens white (`whats-left.mdx`). The stylesheet is `assets/tailwind.css`, which ecosystem CLIs do not find. Under `view`, many rules are not drawn (`:has`, `@keyframes`, `filter`, `clip-path`, pseudo-elements). |
| **Tailwind v3** | **Unverified** | "Supported by the code, not measured" (compatibility page). | — |
| **Supabase** (JS client) | **Incompatible; needs adaptation** | No app uses it (README's claim for agent-manager is false). The compatibility page says the client does not, or not fully, work. | No `WebSocket` (realtime), `fetch` POST or JS auth storage. Call Supabase from Rust (a native or a task) instead. |
| **Convex** (JS client) | **Incompatible; unverified** | No app uses it. The client needs WebSocket and `fetch` POST, which do not exist. `crates/rustx-cli/src/new.rs:271` says `npm install convex` needs nothing more; that comment is wrong. | Call Convex from Rust. |

Other libraries seen in apps, with monkey runs as the only evidence:
framer-motion (video-editor), react-markdown 9 (zoo, video-editor; the audit
saw a heading and bold text drawn), react-colorful, @phosphor-icons,
react-qrcode-logo, the radix-ui umbrella package.

## 2. Platforms

### Legend

- ✅ implemented and exercised on that OS by a test or CI here
- 🟡 implemented, compile-checked only or never run (as the file itself says)
- 🔶 depends on an external program or an optional feature
- ❌ refuses with an error
- ⛔ silent no-op

**macOS:** 18 of the 26 files in `crates/rustx-os/src/macos/` say at their
top that they were never compiled for a Mac and never run. macOS CI runners
are reported "not acquired". Every 🟡 macOS cell is code that has **never
run on a Mac**.

**Windows:** no Windows machine was used in the audit. Windows ✅ cells rest
on the Windows CI gates (1510 tests in the last run) and on the code.

**Linux:** the audit machine is Linux X11. Several Linux files still say
"jamais lancé"; those headers are stale (O4 in the audit).

### Matrix

The source audit often gives one value for Linux. Where it does, both Linux
columns carry that value; a Wayland-specific value appears only where the
audit or the code names one.

| Capability | Windows | Linux X11 | Linux Wayland | macOS | Evidence |
|---|---|---|---|---|---|
| Window create, size, min/max (engine) | ✅ winit | ✅ winit | ✅ winit | 🟡 winit | `rustx-native/src/host.rs` |
| Window control by handle (maximize, on-top, close) | ✅ Win32 | 🔶 `x11rb` (EWMH) | ❌ without XWayland | 🟡 NSWindow (objc2) | `windows/window.rs`, `linux/window.rs:1-45`, `macos/window.rs:1-30` |
| Frameless | ✅ winit + `WM_NCCALCSIZE` | ✅ `_MOTIF_WM_HINTS` | ✅ winit | 🟡 | `windows/window.rs:100-196` |
| Transparency (native engine) | ✅ | ✅ | ✅ vendored softbuffer patch | 🟡 vendored patch | `rustx-native/src/host.rs` |
| Tint and rounded corners (`Config::tint`, `corner_radius`) | 🟡 engine-painted | ✅ real window (XFCE compositor) | 🟡 engine-painted | 🟡 engine-painted | `rustx-native/src/damage.rs` `record_with`; native engine only |
| Glass (`Config::glass`: blur, tint, sheen, rim) | 🟡 Acrylic + engine rim | ✅ rim and sheen in a real window; blur only under KWin | 🟡 winit blur + engine rim | 🟡 `NSGlassEffectView` on macOS 26+, else frost | `damage.rs` `sheen`/`rim`, `macos/window.rs` `glass_behind` (`8003a51`) |
| Blur behind | ✅ Acrylic/DWM | 🔶 KWin property | 🔶 winit `set_blur` | 🟡 winit `set_blur` | `rustx-native/src/host.rs:159-176`, `windows/window.rs:527` |
| Drag window | ✅ | ✅ | ✅ | 🟡 | `rustx-view/src/window.rs:84` |
| Drag files, text, a link out (`rustx::drag`) | 🟡 `SHDoDragDrop` (CF_HDROP + text) | ✅ XDND v5, `drag_x11` test + a real GTK3 target | ❌ refused (winit exposes no data device; works under XWayland) | 🟡 `beginDraggingSessionWithItems` | `rustx-os/src/drag.rs`, `linux/drag.rs` (`f46d4c5`) |
| Drag files in | ✅ native engine | ✅ native engine | ✅ native engine | 🟡 native engine | `vendor/blitz-shell/src/window.rs:988-1020` |
| Keyboard / IME | ✅ | ✅ | ✅ | 🟡 | winit |
| Clipboard text | ✅ Win32 | 🔶 `xclip` | 🔶 `wl-copy` | 🔶 `pbcopy`/`pbpaste` | `linux/clipboard.rs:106-143`, `macos/clipboard.rs:48-77` |
| Clipboard image | ✅ | ❌ (PNG bytes via `custom("image/png")`) | ❌ | ❌ | `linux/clipboard.rs:155-172`, `macos/clipboard.rs:79-93` |
| Notifications | ✅ tray balloon (no buttons, no WinRT toast) | 🔶 `notify-send` | 🔶 `notify-send` | 🔶 `osascript` | `windows/notify.rs:23-67` |
| Global shortcuts | ✅ `RegisterHotKey` | ✅ `XGrabKey` (tested) | 🔶 `shortcut-portal` feature | 🟡 Carbon | `linux/shortcut.rs`, `linux/mod.rs:35-60` |
| Tray | ✅ `Shell_NotifyIconW` | 🔶 SNI + dbusmenu, `tray` feature | 🔶 same; no host on stock GNOME | 🟡 NSStatusItem | `linux/tray.rs:318-376` |
| File dialogs | ✅ `IFileOpenDialog` | 🔶 `zenity`/`kdialog` | 🔶 same (no portal) | 🔶 `osascript choose file` | `linux/dialog.rs`, `macos/dialog.rs` |
| App directories | ✅ `%APPDATA%` | ✅ XDG | ✅ XDG | ✅ `~/Library/…` | `data.rs:207-258` |
| Network status | ✅ NLM | 🟡 `/sys/class/net` | 🟡 same | 🟡 | `linux/net.rs` |
| HTTP (updater) | ✅ WinHTTP | 🔶 `curl`/`wget` | 🔶 same | 🔶 `curl` | `piped.rs:1-40` |
| HiDPI | ✅ | ✅ winit + RandR | ✅ winit | 🟡 | `linux/screen.rs:96` |
| Screenshot (still) | ✅ GDI BitBlt / PrintWindow | ✅ MIT-SHM | ❌ | 🔶 `screencapture` | `linux/capture.rs:1-29` |
| Screen recording (raw frames) | 🟡 DXGI Desktop Duplication, primary monitor | ✅ MIT-SHM, `record.rs` test | ❌ refused (no PipeWire) | 🟡 `CGDisplayStream` | `record.rs`, `*/record.rs` (`6e7e137`) |
| Taskbar progress | ✅ | ❌ | ❌ | 🟡 | `linux/attention.rs:24-35` |
| Taskbar badge | ❌ | ❌ | ❌ | 🟡 | same |
| Jump list / dock menu / `.desktop` actions | 🟡 jump list + `app_id` | ✅ `[Desktop Action]` text tested, 🔶 needs a per-user entry | same as X11 | 🟡 `applicationDockMenu:` | `tasks.rs`, `*/tasks.rs`, `desktop_entry.rs` |
| WebGL (`native`) | not verified | compiled in CI; never rendered there (`RUSTX_SOFTWARE=1`) | not verified | 🟡 | `rustx-native/src/webgl.rs` |
| Audio (`native`) | not verified | ✅ audit machine, PipeWire/PulseAudio (one timing-sensitive test) | same as X11 (audio does not use the display server) | 🟡 | `rustx-native/tests/audio.rs` |
| Video (`media`, GStreamer) | not verified | ✅ CI media test (ubuntu, GStreamer installed) | not verified | 🟡 | `apps/video-editor`, `.github/workflows/ci.yml` |

### rustx-view differences

The view engine shares the OS layer but not the native engine's window
handling:

- applies only title, size and decorations of the window plan (no min/max,
  position, remember, transparency, blur, icon, tint, corner radius);
- no transparency (CPU path drops alpha);
- no file drop in;
- mouse only: touch and pen ignored;
- IME candidate window placed at the window origin;
- `WindowOp::Center`, `SkipTaskbar`, `Print` are ⛔ in both engines.

### Not run in the audit

`--features tray` and `--features shortcut-portal` tests (need a session bus
with a StatusNotifierWatcher or portal); all macOS and Windows targets.
