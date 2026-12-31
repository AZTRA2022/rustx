# Changelog

## Unreleased

## 1.1.1

### Added

- **An `async fn` written beside a page reaches the page's values**: before its first line it asks the thread that draws for handles (`rustx_engine::task::on_page`, the next frame), then reads them directly and posts its writes, as an `async` block of the page does. The compiler used to refuse it. Awaited outside a task of the page, it panics saying so.
- **`window::print()` prints**: both engines paint the page as the window shows it, write it as a PNG in the temporary folder and open the system's print dialog for it (`rustx_os::print::dialog`), beside the window. One picture of one page; `@media print` is not applied. It did nothing before.
- **`rustx_runtime::panics::quietly`**: run a closure, catching a panic without printing it, on this thread only. Both engines use it for wgpu's "no adapter" panics instead of swapping the process's panic hook around the call (a panic on another thread meanwhile went unprinted).

### Fixed

- **Text in Japanese, Chinese, Korean, Arabic, Hebrew, Indic scripts, Thai and 20 more, under an untracked `lang`** (`<html lang="en">`), asked fontconfig again per text node: 2,000 rows of Japanese took 4.6 s to the first frame (release, i3). Their fallbacks are looked up on a thread of their own when the window opens, in a shared font collection: 0.24 s.
- **A window turned on its side** (800×600 to 600×800, view engine) was repainted in part over a buffer with rows of the old width; the buffer is kept by its size, not its length. The GPU path reconfigures its surface on such a change too, and keeps no full-size buffer.
- **An error in a `.rsx` saved with CRLF line endings** was placed one byte earlier per line above it (the language server underlined the wrong characters).
- **Tags nested deep inside braces** made the compiler exponential: each piece was expanded three times per level it sat under (12 levels: 58 ms; 20: minutes). Each is expanded once (12 levels: 2.5 ms); generated Rust is byte-identical on the 98 pages of `apps/` and `bench/`.
- **The view engine's IME** puts the system's candidate window at the field being typed in, not at the corner of the window.
- **The view engine no longer panics** when the window, the display connection or its surface cannot be made: `run` returns the `HostError` saying which.
- **A host function of the page's script reached from another one** (native engine) could have held a second `&mut` to the document; the document is taken out for the length of each use, so a nested one finds none.
- **Media Foundation (Windows)**: a failed `MFStartup` was counted, so a later working start could be shut down by its guard. Type-checked, not run.
- **The frameless window's subclass (Windows)** goes through `SetWindowSubclass` and is removed on `WM_NCDESTROY`, instead of a process-wide list of replaced procedures read under a lock on every message. Type-checked, not run.
- **`apps/remote-files` in a headless run** serves its own folder on 127.0.0.1 only and announces nothing on the network; it now has a `headless.txt` (CI runs it with the others).
- **Dragging out of a native Wayland window**, run under weston for the first time, was refused ("a drag starts while a mouse button is held") when the page's `onPointerDown` ran before the press reached rustx's own reader, and every drag left a button counted as held. It waits up to 100 ms for the press, and forgets held buttons when the pointer comes or goes: text and files now drop into a GTK window.
- `RUSTX_JS_PROFILE` is read once instead of on every call into the page's script.

## 1.1.0

### Added

- **`rustx::virtual_list(count, row_height, height, row)`**: a scrolling list that mounts only the rows in view and 8 more each side; it scrolls natively and moves its rows on `onScroll`. 100,000 rows: first frame 147 ms, a wheel notch 1.5 ms (lean, i3, `bench/scenarios/app/virtual100k`). Fixed row height; native engine. Tested in `crates/rustx-native/tests/virtual_list.rs`.
- **`Event::scroll_top()`**: how far down the element of an `onScroll` is scrolled (native engine; carried in `Event::numbers`).

- **`MediaRecorder.start(timeslice)`, `requestData()`, `pause()` and `resume()`** in the native engine: the WAV is handed over in pieces, every `timeslice` or on request, and a pause leaves out what plays meanwhile.
- **`apps/liquid-glass`**: a window of liquid glass, after iOS's Control Center, with the desktop seen through it, live.
- **`capture::under(area)`**: a rectangle of the desktop under this program's windows (X11 through the compositor's copies of the windows; Windows with `WDA_EXCLUDEFROMCAPTURE`, not run; refused on macOS and Wayland).

### Fixed

- **The first frame of a large page** (native engine) cost about 1.3 ms of CPU per row: the font fallback was asked of fontconfig again for every text node under `<html lang="en">` (or any `lang` fontique does not cache). It is looked up once per common script when the window opens. Lean, i3: 1,000 rows 1.60 s → 261 ms to the first frame, 10,000 rows 13.2 s → 618 ms, 2,000 paragraphs 3.50 s → 768 ms.
- **The `.desktop` entries `rustx build` and `rustx package` write** quote `Exec=` by the Desktop Entry rules (a path with a space is one argument) and escape their values: they are written by `rustx_os::desktop_entry`, now public, like every other entry.
- **An idle window wakes less**: a tray click and a global shortcut press now wake the window (`rustx_os::set_waker`), so the safety floor under work nothing announces goes from 1 s to 10 s (`apps/counter`, native, 20 s idle: 80 → 44 voluntary context switches).
- **A remote file of a page** (native engine: an `https://` stylesheet, image or font) was kept on disk forever: it is now reused only while `Cache-Control: max-age` allows, revalidated with `If-None-Match` / `If-Modified-Since` after that, and never stored with `no-store`. `rustx_os::net::get_with` sends request headers and returns the status and headers.
- **`window::center()` and `window::skip_taskbar()` in the native engine** did nothing: the window is centred on its monitor, and its taskbar button removed (Windows tab, X11 `_NET_WM_STATE_SKIP_TASKBAR`, macOS Dock icon; Windows and macOS type-checked, not run). `rustx_os::window::skip_taskbar` is new.
- **A page `fn` called from an `async` block** wrote a second, empty copy of the page's values on the runtime's thread, so the write never showed. The call is now made on the thread that draws, on the next frame; a call whose result the block reads is refused in words.
- **Pictures are decoded off the interface thread** (native engine, in a window): a `data:` URL or a page file that is a PNG, JPEG, WebP, GIF, BMP or ICO is decoded on worker threads and the window woken when it lands. A hundred thumbnails held the window for 3 s on an i3; the frame now only places them. Stylesheets, fonts and SVG stay synchronous, and the headless runner keeps every picture in its first frame.
- **`rustx::files::url` on many files**: each file served resolved every grant on disk again; a grant is now resolved once, and a file under a folder already granted adds no grant.
- **A picture decoded off the interface thread** could wait for the next input to be shown: the frame now takes it in as soon as it lands.
- **`window::state()` and `window::on_event` in the native engine** stayed at nothing: the window's place, size, scale and focus are now set when it shows, and `Moved`, `Resized` and `Focused` are heard.
- **`backdrop-filter` is faster**: the blur and the lens run on every core, and a box's distance to its edge is kept while its shape stays (a full-window glass pane: 140 ms of filters before, about 60 ms now, on an i3). The lens reads past the window's edge where the page draws there, and never from where nothing is drawn.
- **`backdrop-filter` with many boxes**: a box's picture is drawn again only when what can show through it changed, or when the pixels behind it did; toggling one glass button no longer draws every glass box after it again. The painters are optimised in debug builds too (a dozen glass boxes: 4 to 7 s a frame before, about 0.3 s now).
- **`name.with(|v| …)` in a page** on a value declared at the top of the file compiled to `name.get().with(…)`, which did not compile: a large list can now be looked into without copying it.
- **One row's text in a long list** (native engine) rebuilt the boxes of every row: a text change now rebuilds its own block only (10 000 rows: 335 → 20 ms to style and lay out).
- **The view engine restyles and lays out only what changed**: one row's text in 10 000 rows 157 → 17 ms, a hover 48 → 8 ms. It now applies `zoom` (and `window::set_zoom`), `background`, `tint` and `corner_radius`, draws transparent on the GPU path too, and shows `data:` and `http(s)://` pictures, decoded off the window's thread.
- **An unchanged page is not translated again** at the next build (88 pages: 724 → 69 ms), and a long page translates in linear time (2 000 lines: 251 → 63 ms).
- **The `.rsx` compiler** read a `}` or `move |` inside a string or a comment as code; every HTML 4 entity (`&eacute;`, `&mdash;`, …) is decoded; a type found in two modules glob-imported by `#[rustx::main]` (error E0659) gets a note naming the globs and `module::Name`.

## 1.0.0

The API is stable from here: a change that breaks a program waits for 2.0.

### Added

- **Media streams in the page** (native engine, `js` feature): `navigator.mediaDevices.getUserMedia` (a camera through `rustx::os::camera`, a microphone with the `audio` feature), `getDisplayMedia` (the screen, through `rustx::os::record`), `enumerateDevices`, `MediaStream` and `MediaStreamTrack`, `<video>.srcObject`, `canvas.captureStream()` and `video.captureStream()`, `AudioContext.createMediaStreamSource` and `MediaStreamAudioDestinationNode.stream`, and `MediaRecorder` for sound (`audio/wav`). Tested in `crates/rustx-native/tests/streams.rs` with rustx-os's test-pattern camera, a canvas, the X11 screen and a realtime context. A stream with pictures is refused (no video encoder); `timeslice`, `pause` and `requestData` refuse or wait for `stop`.
- **`backdrop-filter` in the view engine**: the same code as the native engine's (moved to `backdrop` in rustx's fork of the processor painter, `rustx-anyrender-vello-cpu` 0.20.1), the liquid glass included. Tested in `rustx-view`'s `a_backdrop_filter_blurs_what_is_behind_the_card_only`.
- **Dragging out of a native Wayland window**: `drag::start` on the connection winit opened, with its own seat, pointer and data device. Written and unit-tested; not run against a compositor.
- **`Camera::ended()`**: why a capture ended by itself, or `None` while it runs.

### Fixed

- **A menu drawn in the page near the window's edge** opens above the point or to its left instead of leaving the window. `crates/rustx-native/tests/layout.rs`.
- **Two windows playing sound took each other's news**: a source's `ended`, a context's `statechange` and a recorder's data were in one list for the whole program; each page's thread has its own.
- **The minimum Rust is 1.96 for the native engine** (`rustx-app`, `rustx-native`): Blitz and Stylo need it. The manifests said 1.88, which failed to build there.

## 0.10.0

### Added

- **Styles and fonts from Rust** (`rustx::style`): `Config::font`, `monospace_font`, `font_face`, `font_face_with(FontFace)`, `font_size`, `css_var` and `stylesheet` at start; `rustx::style::set_var`, `set_font`, `set_font_size`, `set`, `remove` and `remove_var` while the window is open. No `index.html` or `.css` to write; the engine puts the CSS last in `<head>` itself, with no JavaScript. Tested in `crates/rustx-native/tests/runtime_style.rs`, and on a project from `rustx new`: a variable set in `Config` then changed by a click repaints the element (`rgb(10, 200, 30)` then `rgb(200, 10, 30)`), and a `font_face` file changes the text (452 px wide in the shipped monospace font, 397 px in the system's).
- **The keyboard with nothing focused** (asked by uniform): a key goes to the page's root element instead of `<html>`, Tab focuses the first focusable element and Shift+Tab the last; Enter clicks a focused button, link or `<summary>`, Space released clicks a button, checkbox or radio; `:focus-visible` matches after keyboard navigation and in text fields, not after a click. `crates/rustx-native/tests/keyboard.rs`.

- **Glass inside the page**: `backdrop-filter` is drawn (it was parsed and dropped by both painters), with `blur`, `saturate`, `brightness`, `contrast`, `grayscale`, `sepia`, `hue-rotate`, `invert`, `opacity` in their order and the box's rounded corners; `url(#liquid-glass)` adds thick glass (what is behind bent outwards near the edge, the colours parted a little there, a lit rim). Done on the frame's recording, so the processor and GPU painters draw it alike; a picture is reused while what is behind, the box and the filters stay the same. `crates/rustx-native/tests/backdrop.rs`.
- **Canvas 2D, what was missing**: `createPattern` (with `setTransform`, all four repetitions), `createConicGradient` (drawn as a sweep, was a linear gradient), `shadowColor`/`shadowBlur`/`shadowOffsetX`/`shadowOffsetY` (kept by `save`/`restore`), all 26 `globalCompositeOperation` values, `toDataURL`/`toBlob` as PNG (was `"data:,"` and `null`), and `isPointInPath`/`isPointInStroke` (answered `false`). `crates/rustx-native/tests/web_apis.rs`.
- **Auto-update is all or nothing**: an archive without this program is refused before a file moves, and a file that cannot be put in place undoes every move already made.
- **`terminal::spawn`**: a script's output line by line as it comes (`Line::Out`/`Line::Err`), `wait`, `wait_for`, `kill`.
- **`contenteditable` in `.rsx` pages takes typing** (with the `js` feature): the engine starts for it, a click places the caret, keys type, as in pages with scripts.
- **Menus drawn in the page** on every platform: `rustx::menu::show(items, at, on_pick)` (a context menu: Escape, Enter, Tab, a click outside), `menu::below`, `menu::bar` and `class="rustx-menubar"`, `menu::styles()`. Linux, which has no system menu, gets one this way, and Windows and Linux a menu bar.
- **`.rsx`: a `move` closure inside a handler** (a callback handed to `menu::show`, a timer) gets its own clones of the page values it writes, instead of failing with "cannot move out of a captured variable".
- **Developer tools** (`devtools` feature): F12 opens the Chrome DevTools on a native window's page (elements, styles, box model, picker), through Blitz's CDP server, vendored as `rustx-blitz-cdp-server`, with its frontend embedded.
- **Liquid glass that bends**: the lens is a bevel on the Euclidean distance to the outline (about 53 px wide, up to 48 px of bend), with a thin rim and a soft glow; shapes crossing the edge curve into the glass instead of only blurring.
- **`os::devices` holds every device**: `devices::camera`, `devices::microphone`, `devices::sound`, `devices::screen`, `devices::bluetooth` (the top-level paths stay). **`sound::play`** plays `f32` samples on the default output, converted to its rate and channels (`sound::fit`), with `sound::tone`; `sound` feature (cpal). `rustx` forwards `microphone`, `sound` and `camera`.
- **`os::net::interfaces()`**: each network card with its kind (Ethernet, Wi-Fi, cellular), state, MAC, IPv4 and IPv6 addresses, gateway, MTU, speed and byte counters, and for Wi-Fi the SSID, BSSID, frequency, band (`Band`: 2.4, 5, 6, 60 GHz), channel, signal in dBm and as 0–100, security and rate; `net::wifi()` for the associated one. Linux (sysfs, `getifaddrs`, `nmcli`/`iw`), Windows (IP Helper, WLAN API), macOS (`ifconfig`, `system_profiler`). Run on Linux; type-checked for Windows and macOS. `cargo run -p rustx-os --example net`.
- **`rustx::window::set_zoom(f32)`** while the window is open (native engine), clamped 0.25–4 (asked by uniform). `crates/rustx-native/tests/runtime_style.rs`.

### Fixed

- **`rustx::data` before `App::new` wrote into a folder the application never reads** (`rustx-app/`, before the title was known): it now returns an error that says so, in an application (`#[rustx::main]`); a program without it keeps `rustx-app`. The headless sandbox is put in place as `main`'s first step, so a file written before `App::run` no longer reaches the user's folders (asked by uniform).
- **The `a11y` feature reached no screen reader on Linux**: Blitz's shell took AccessKit without its AT-SPI backend. It is on now, and `rustx-app` forwards `a11y`. `role` and `aria-label` reach the tree: `crates/rustx-native/tests/a11y.rs`.
- **`RUSTX_INTER` drew text naming `Inter` in the serif fallback**: the framework's faces were inside its `@layer`, and Blitz loads fonts from top-level `@font-face` rules only. `crates/rustx-native/tests/default_font.rs` (226 px, the serif's width, before; Inter after).
- **The docs said `backdrop-filter: blur()` worked on every platform**: it was drawn nowhere until this release.
- **Tailwind did nothing in a project from `rustx new`**: the compiled stylesheet reached a native window only through a script, and a window made only of `.rsx` runs none. The engine now puts it in the document from the first frame (also `Config::without_scrollbars()`). Checked on a fresh `rustx new` project: `className="bg-violet-500"` paints `rgb(142, 81, 255)`.

- **The docs said 0.7.1 under 0.9.0**: the version is compiled into each docs page, and the bundler's build cache, kept between deployments, kept pages whose `.mdx` had not changed. The root `Cargo.toml` is now a dependency of every page. Checked by building with the cache in place after changing the version: the page followed it (it said `0.7.1` before the change).
- **`scripts/set-version.sh` left drifted copies behind without a word**: it rewrote only copies holding the previous version (`rustx-os`'s README still asked for `0.3`). It now rewrites any version, covers every crate README, and fails naming the file when a copy still lacks the new version. `one_version` checks crate READMEs and the site's dependency on `Cargo.toml`.
- **Docs that no longer matched the code**: crate counts (eleven), the README's `main` (it did not compile) and `clipboard::set_text`, typed commands and the keyed diff in `docs/runtime-architecture.md`, JavaScript start-up and `RUSTX_THEME` in `.rsx`-only windows, `window::how_many_are_open` (never existed), Linux shortcuts and tray (written), the features of `rustx-app` and `rustx-native`, what CI runs on Windows and macOS, and "To 0.8.0" and "To 0.9.0" in the upgrading guide.

## 0.9.0

### Added

- **Badge and progress on the launcher icon under Linux** (`tray` feature): `attention::badge` and `attention::progress` publish a `com.canonical.Unity.LauncherEntry` object on the session bus, which Ubuntu's dock, KDE Plasma, Plank and Latte draw. They refused before. The application needs its installed `.desktop` entry. Tested against a private `dbus-daemon` (signal and `Query`); not seen on a dock.
- **`Event::prevent_default()` and capture handlers**: the native engine now runs `.rsx` handlers inside the window's dispatch, before its default action, so a handler can keep a key from being typed or a box from being ticked (Enter to send in a textarea). Events that come in a stream (`mousemove`, `wheel`, `dragover`, `scroll`, `touchmove`) still reach the handlers once a frame and cannot be prevented. `onClickCapture` (any `on…Capture`) hears the event from the outermost element down before the ordinary handlers. Tested in `crates/rustx-native/tests/prevent.rs` (the Enter test fails without the change). The view engine gets the capture phase and `prevent_default` on keys; no committed test there. `.rsx` handlers now run before the page's JavaScript listeners for the same event.

### Performance

- **Commands handed to the native engine typed, not as JSON** (R9): the runtime writes `rustx_runtime::Op` values and the native and view engines apply them as they are; JSON stays the format of the page's own JavaScript (`engine::take_ops()` unchanged, `engine::take_typed_ops()` added). Mounting 10,000 keyed rows, render + hand-over + apply, release, three runs each: 76–82 ms → 61–68 ms (`crates/rustx-native/tests/ops_cost.rs`).
- **Keyed lists move only what moved**: the keyed diff keeps the longest run of rows already in order and moves the rest, and finds repeated keys through a set. 1,000 keyed rows, release, mean of 20 diffs: a row dragged to the end 999 patches and 49.6 ms → 1 patch and 2.7 ms; a reversed list 50.0 → 5.4 ms (999 moves, as before); one row replaced 6.7 → 2.5 ms; an unchanged list 7.2 → 3.7 ms.
- **A store read by thousands of rows**: its readers and the dirty list are sets, not lists searched in full. 8,000 readers, release, one run: enrolling 28.5 → 8.9 ms, a write and `take_dirty` 26.9 → 7.5 ms, unmounting them 41.3 → 7.8 ms.

### Fixed

- **The GPU painter is run in CI, not only compiled**: on Lavapipe, a page painted by Vello on wgpu is compared with the processor's painter, the `viewport3d` tests may no longer skip there, and a window painted by the GPU painter must draw its frames. The X11 screen-recording test waits for frames instead of counting them in one second (it failed 1 run in 5 under load).
- **A window that paints on the processor although the machine has a GPU says why**, every time (not only under `RUSTX_FRAME_LOG`), naming the adapters wgpu saw; `RUSTX_RENDERER=gpu` says which adapter it landed on (llvmpipe through Vulkan on an Intel HD 4600, whose Vulkan driver wgpu does not offer; its OpenGL driver crashes compiling Vello's shaders). `viewport3d`'s public fields are documented (28 `missing_docs` warnings with the feature on). Reported from uniform_app.
- **A `<select>` written in `.rsx` was an empty box on the native engine**: Blitz draws none, and the stand-in (the chosen option shown, a list on a press) lived in the page's JavaScript, which never sees the runtime's nodes. The native engine now marks the chosen option of the runtime's selects and opens the same list itself; a pick sets the value and fires `input` then `change`. Arrow keys on a closed `.rsx` select do not change it yet. Tested in `crates/rustx-native/tests/rsx_select.rs`. Reported from uniform_app.
- **A `//` comment line that names a tag** (`// draws <select> badly`) between children reported "unclosed tag <div>": the scanner now skips comments in markup text by the parser's rule. Reported from uniform_app.

## 0.8.0

### Added

- **Actions on the taskbar icon's menu (Windows)**: `rustx::os::tasks::offer(&[Task::new("New note", &["--new"])?])` fills the jump list. The module existed but was never compiled; it now is, with the `windows` features it needs. Type-checked for `x86_64-pc-windows-gnu`, not run on a machine.
- **The icon's menu on Linux and macOS, and an AppUserModelID on Windows**: on Linux, `tasks::offer` writes `[Desktop Action]` groups into the application's per-user `.desktop` entry (tested, and checked by `desktop-file-validate`); on macOS it fills the Dock menu (type-checked for `x86_64-apple-darwin`, never run on a Mac). `tasks::app_id("Publisher.Product")` sets the Windows process and jump list id (type-checked only).
- **Screen recording as raw frames**: `rustx::os::record::start(Request::screen().fps(30))` hands BGRA frames through `frame(timeout)` and `latest()`, like the camera; dropping the recording stops it. Linux X11 through the MIT-SHM capture, tested (9–11 frames in 1 s at 10 fps, 1366×768). Windows (DXGI Desktop Duplication) and macOS (`CGDisplayStream`) type-checked, never run. Wayland refused in a sentence. Encoding is the application's.
- **A glass window from Rust alone**: `Config::tint(r, g, b, alpha)` lays a colour under the whole page, and `Config::corner_radius(px)` clips the whole frame to rounded corners. The engine paints both, so no stylesheet is needed. Native engine only.
- **The view engine opens the window as `Config` says**: `min_size`, `max_size`, `resizable`, `centered`, `position`, `always_on_top`, `remember_window`, `transparent` (CPU painter), `blur` and `assets/icon.png` now apply in `rustx-view` too, by the native engine's rules. `zoom`, `background`, `tint` and `corner_radius` still do nothing there.
- **rust-analyzer's Rust errors in the page**: the language server dropped the diagnostics rust-analyzer published for a page's shadow, so a type error showed nowhere until `cargo build`. They are now moved back to the `.rsx` through the position map and published with the compiler's, while the page compiles; those about generated code, and those about the file built for a single question, are left out.
- **A scripted benchmark suite**: `bench/run.sh` builds `bench/scenarios` (empty window, counter, 1,000 and 10,000 rows, theme switch, large text; `native-core`), runs each scenario N times in a real window and headless, and writes the machine's description and raw CSV under `bench/results/`: first painted frame (wall and CPU), idle CPU and context switches, threads, RSS, PSS, USS, and frame time p50/p95/p99. One first run of the counter is committed, with its conditions (a loaded machine).
- **`Event::stop_propagation()`**: a handler stops its event from reaching the handlers on the elements around it (a delete button inside a clickable row). Native and view engines; checked headless on both with a button inside a clickable row. `prevent_default` and capture handlers are still missing (handlers run after the window has handled the event).
- **Every markup mistake of a page at once**: `rustx_compiler::transpile::transpile_all` reports one mistake per markup region instead of stopping at the first, and the language server underlines them all. `transpile` is unchanged (it gives the first). A mistake in the Rust around the markup, or one that stops the scan, is still the only one reported.
- **Usage examples in the rustdoc**: every item the facade defines (`Config`'s builder methods, `App`, `data`, `update`, `screens`, `setup`), and the most used items behind it (`window`, `task`, `router`, `files`, `frame`, natives; `Element`, `Event`, `State`, `store`, `Value`; `clipboard`, `notify`, `shell`, `data`, `dialog`, `system`, `tasks`, `record`, `tray`, `secret`, `screen`), now shows a short example, compiled by `cargo test --doc` (`no_run` where it would open a window or touch the machine). Items with an example: facade 5 → 79, `rustx-dom` 1 → 54, `rustx-runtime` 0 → 83, `rustx-os` 2 → 118 (`python3 scripts/doc-coverage.py`). The site's API reference links the rustdoc, and `rustx-app` declares `documentation = "https://docs.rs/rustx-app"`.
- **Drag out of the window** (`rustx::drag`): `drag::start(Drag::files([..]) | Drag::url(..) | Drag::text(..))`, called while the mouse button is held, hands files, a link or text to a file manager, editor or browser. X11/XWayland speaks XDND v5 (`text/uri-list`, `text/plain`), tested against an in-process XDND target; Windows (`SHDoDragDrop`, `CF_HDROP` + `CF_UNICODETEXT`) and macOS (`NSDraggingSession`) are type-checked only; native Wayland refuses with an error. `os::window::drag_out`, which refused everywhere, now drags. remote-files: a file of this machine drags out of the list.
- `Config::glass()`: blur, tint, rounded corners, a sheen and a bright rim painted by the engine; the system's `NSGlassEffectView` on macOS 26+. `rustx::os::window::glass_behind`.
- **`<Viewport3D>`: a surface the application draws with wgpu** (feature `viewport3d`, native engine). `rustx::viewport3d` gives the wgpu device and queue the window paints with, a per-frame callback with the size and scale factor, texture registration (`Rgba8Unorm`, `COPY_SRC`, unpremultiplied alpha), continuous redraw, and pointer, wheel and key input. `Config::wgpu_features` and `Config::wgpu_limits` ask the device for more before the window opens. With the processor's painter the texture is read back each frame. Example: `cargo run -p rustx-app --example viewport3d --features viewport3d`.

### Changed

- **The example applications' headless scripts check what their pages show**: `expect`, `count` and `absent` steps for data-intel, multitask-hub, ops-monitor, utility-hub and vault-storage, and new scripts for agenda, camera-demo and nemo-design (`scripts/headless.sh` runs them).
- **A transparent window ignores the page's background on `html` and `body`**: an important rule in the native engine's user-agent sheet makes both see-through, so a template's `body` background no longer hides the desktop. Use `Config::tint` for a colour behind the whole page.
- The GPU painter draws a frame identical to the last one again when a texture is registered with it (its pixels change with no change to the scene).

### Performance

- **The compiler's tests run twice as fast in a debug build**: `rustx-compiler` is built at `opt-level = 1` in the `dev` profile. Its `pages` test, same machine, loaded (load 7–9 on 4 cores): 34 s of CPU (29–42 s wall) before, 15 s (13–15 s wall) after.
- **Large pages translate up to 8× faster**: a page value's uses are searched for within each code span instead of through the rest of the file, and the page's shared values are read once per file instead of once per component. Measured on one machine, release build, mean of 20 runs: `remote-files` (1,741 lines) went from 1.77 s to 0.21 s, `agenda` (1,329 lines) from 439 ms to 114 ms, and `ops-monitor/layout` (287 lines) from 13.6 ms to 6.6 ms. The generated Rust is byte-identical on all 89 pages in `apps/`.

- **One thread for every JavaScript timer**: a page with a 16 ms `setInterval` created a new thread for each deadline. `apps/counter`, debug, real window, the interval injected through `RUSTX_PROBE_DIR`, counted with `strace -f -e clone,clone3` over about 11 s: 720 thread creations before, 7 in the whole run after.
- **An idle window wakes once a second instead of ten times**: the engine's floor tick goes from 100 ms to 1 s, now that a task's writes, window orders and network images wake it themselves. `apps/counter`, debug build, a real X11 window, 20 s idle after 5 s, two runs each: about 200 voluntary context switches and 80–150 ms of CPU before; 20–34 switches and 10 ms after.
- **Big keyed lists stay within a frame**: the end of each render and the release of a component no longer scan their lists for every entry. One machine, release build, one run each, the state bookkeeping alone (no layout or paint): re-rendering 8,000 keyed rows with one value each went from 709 ms to 7.6 ms (1,000 rows: 12 ms to 0.8 ms), and removing 8,000 row components from 219 ms to 12 ms.
- **The language server compiles a page once per change, off the thread that reads the editor**: the underlines and the shadow file came from two compiles, and nothing else was read meanwhile. Now one compile, on a worker, with the latest text winning; a completion in the markup is answered during a compile. `apps/remote-files/app/page.rsx`, debug server, no rust-analyzer: an open and a change went from 5.9 s to 3.1 s (about 2.9 s to 1.5 s per change), and a completion sent between them from 2.9 s to 16 ms.
- **rust-analyzer builds dependencies once for all applications**: behind the language server it checked each application in a target directory of its own, about 0.9 GB per application opened (908 MB and 906 MB measured for `agenda` and `remote-files`). It now uses one shared directory in the user cache (`RUSTX_ANALYZER_TARGET` overrides it). Not re-measured after the change.
- **An idle view-engine window no longer wakes every 16 ms**: `rustx-view` waits for events, runtime writes and a 1 s floor, and wakes on its own only for the caret's blink and the first frames. `apps/counter --no-default-features --features view`, debug build, real X11 window, 20 s idle after 5 s, two runs each: 2,502 and 2,547 voluntary context switches before, 94 and 80 after.
- **`<rx-editor>` undo keeps only what each change reached**: a step held a full copy of the document (up to 500). 1,000 one-key edits at different places of an 882,000-byte document: 828,000 bytes of history (before: about 441 MB, computed). Capped at 500 steps and 64 MiB.
- **The view engine's image cache is bounded**: past 256 MiB of decoded pixels, images the last layout did not use go first; a missing or rewritten file is read again.
- **`localStorage.setItem` no longer writes the file each time**: a burst of changes is written once, about 100 ms later, by a thread of its own, and what waits is written at exit. `apps/counter`, debug, real window, 1000 `setItem` calls injected through `RUSTX_PROBE_DIR` then the window closed by the window manager, counted with `strace -e openat,rename*`: 2003 calls on the storage file before, 3 after; the file holds the last values both times.

### Fixed

- **A hanging clipboard helper no longer freezes a Linux window**: `xclip`, `wl-copy` and `wl-paste` are waited for at most 1 s, then killed and reaped. Tested with a fake `xclip` that sleeps 10 s.
- **The Linux tray icon comes back after the panel restarts**: it registers again when a new `StatusNotifierWatcher` appears on the bus. Tested with a fake watcher that restarts.
- **One `.desktop` writer in `rustx-os`**: the installed entry, autostart, and the file and URL handlers quote `Exec=` by the specification, and the URL handler's `MimeType=` line no longer starts with spaces.
- **`matchMedia('(prefers-color-scheme: …)')` agrees with the CSS and follows the system's theme**: it was read once from `gsettings` (blocking the first call) and never changed, while CSS followed the window. Both now read the window's colour scheme; when the window system gives no theme (X11), the desktop's setting is applied to the CSS as well; `change` listeners hear a theme switch. Headless runs are light unless `RUSTX_THEME=dark`.
- **A page sees every dependency of its application in the editor**: the language server copied only the lines under `[dependencies]` into its shadow crate, so `[dependencies.foo]` tables, `[target.'cfg(…)'.dependencies]` (`libc` in `remote-files`) and `foo.workspace = true` were lost, and their types were `{unknown}` in pages. The manifest is now read as TOML; inherited dependencies are resolved against the workspace, and `optional` is dropped.
- **rust-analyzer behind the language server is told what the editor can do**: it was started with empty capabilities, so hovers were plain text and no completion brought its own `use`. The editor's `textDocument` capabilities are now passed on, with UTF-16 positions; `workspace`, `window` and `experimental` are left out because the server cannot answer for them. Not tried against a live rust-analyzer yet.
- **A panic inside the native engine's loop no longer ends the program on the spot**: a panic in a frame, in event handling or in painting is reported and the window goes on; three in a row run `shut_down` (component `Drop`s, saved state) before the program exits.
- **A `keep(|| …)` or a state initialiser may declare state itself**: it panicked with `RefCell`'s "already borrowed". Reading a state inside its own `update` is still refused, now with a message that names the `.rsx` line and says to read it into a `let` first.
- **A brace inside a comment no longer closes an attribute**: `// }` inside an `onClick={…}` handler used to end the attribute, and the tag was then reported unclosed. Block comments now nest, as in Rust.
- **A list's new last item goes before the static sibling written after the list**, not after that sibling.
- **`map.get(&k)` in a render is a read again** when the application also defines a `get(&mut self)`: the standard collections' read methods (`get`, `contains_key`, `len`, `iter`…) are never taken as writes by name alone.
- **A page value at the end of a match guard is read, not written**: in `Ok(p) if a || flag => …`, the `=>` was read as `flag = …`.
- **A task's result reaches the screen at once**: a write through a `Remote` (the result of `task(…)`, `awaited`, an HTTP answer) now wakes the engine. Before, it waited for the engine's next 100 ms tick, 50 ms on average. The 100 ms tick itself is unchanged for now.
- **A damaged JavaScript bytecode cache no longer crashes start-up**: cache files in `~/.cache/rustx/js` now carry a header with their length and checksum, are written to a temporary file then renamed, and a file that fails the check is deleted and compiled again. Files from earlier versions are recompiled once.
- **A removed keyed row releases its state even when its key prefixes another row's** (`1` and `10`). Before, its kept values leaked, came back if the row did, and the render printed a false "value not reached" warning.
- **Typing in a page no longer touches what the build compiles**: the language server wrote each unsaved buffer into `target/rustx-pages/`, the files `#[rustx::main]` includes, so cargo rebuilt after every edit and a build could pick up unsaved text. Its shadow crate now lives in `target/rustx-editor/`, with copies of the pages.
- **A new `<rx-editor>` no longer inherits a removed one's undo history** in the view engine, and removed editors are freed.
- **A slow rust-analyzer no longer freezes the underlines**: a question waited on the language server's reading thread for up to 15 s (3 s, then 12 s more after an empty answer), and nothing the editor sent was read meanwhile. Questions are now answered on their own thread, matched to their answers by id, and `$/cancelRequest` is honoured and forwarded. Test with a downstream server that stays silent for 10 s: a change behind the question was published after about 5 ms, and the cancelled question answered after about 56 ms.
- **`rustx dev` rebuilds when a component, a library file or the manifest changes**: it watched `app/`, `src/` and `system/` only, so saving `components/ui/*.tsx`, a file under `lib/` (`.mjs` included) or `Cargo.toml` left the old window on screen with no message. The watched inputs now cover what `#[rustx::main]` bundles, checked by a test that reads the macro's list.
- **The rustx-view CSS report is printed only for rustx-view builds**: every build named the style rules rustx-view does not draw, whatever the engine. `apps/agenda` (native): 40 lines before, 0 after; `RUSTX_CSS_REPORT=1` brings them back for any engine.
- **Headless `click` and `type` reach elements below the fold, and `click` works on a table row**: the pointer's page coordinates left out the viewport's scroll, so the click landed 411 px higher in `apps/hybrid`; a `<tr>` (no box of its own in Blitz) is clicked in the box around its cells. `hybrid` and `agent-manager` scripts now click `#add`, type in `#titre` and click the row itself.
- Headless scripts accept selectors with quoted attribute values, such as `input[placeholder='Name']`.
- Native engine: `onChange` on a checkbox or radio runs when it is toggled (Blitz reported only `input`).
- Headless runs keep `rustx::secret` in memory instead of the user's keyring.
- Native engine: three.js GLTF models with embedded textures load (`fetch` of `blob:` URLs, `createImageBitmap` of a Blob, `new Image()` out of the document).
- Native engine: a script bytecode cache written by another QuickJS build no longer fails the page ("invalid version"); it is compiled again.
- Debug builds: `new AudioContext()` no longer stalls the page for 15 s. web-audio-api builds its HRTF database when a context opens, and hrtf, rubato, rustfft, realfft and web-audio-api ran it at `opt-level = 0`; they are now built at `opt-level = 3` in the `dev` profile (opening a context: 6.9 s alone, 15–18 s in a page, now 0.24–0.53 s). In nemo-design a click on Play came back after the playhead had already run past the project's 10 s, so the button was "Play" again and a headless `count [aria-label=Pause] 1` failed at random; the selector matching was not at fault.

## 0.7.2

### Added

- **An `.rpm`**, written directly by `rustx package` on Linux beside the `.deb`, with no `rpmbuild`: SHA-256 header and payload digests, the linked libraries required by soname, the licence from `Cargo.toml`. CI checks it with `rpmkeys -K` and installs it into a scratch root.
- **An AppImage** when `appimagetool` is on the `PATH`. A program started from an AppImage counts as installed and does not offer to install itself again.
- **One `assets/icon.png` is enough**: without an `.ico` it is stamped into the `.exe`, and without an `.icns` it becomes the `.app`'s icon, as it is (no rescaling).
- **A frameless window resizes by its outer pixels**, with the matching cursor.
- **Headless `key` holds modifiers**: `key Ctrl+k`, `key Shift+Tab`.

### Changed

- **Screen capture on X11 goes through MIT-SHM** when the server offers it, so the picture is not copied through the socket.
- A window shown again is presented whole.

## 0.7.1

### Changed

- **The first build runs `npm install`** when the application declares libraries in `package.json` and has no `node_modules` (a project `rustx new` just made, a fresh clone). It stopped and asked for it before.
- **A window paints at its screen's rate**, read when it opens (30 to 240 Hz), instead of 60 at most: a 120 or 144 Hz screen shows a 120 fps camera or an animation at its rate.
- **The camera keeps the rate asked**: on Linux, the format chosen is the first that gives the rate at the size asked (a webcam often gives 720p at 60 only in MJPEG). Measured: 59.6 to 60.2 pictures a second in a window from a 60 fps source.
- **One `x11rb` in a build** (0.14, winit's), not two: `rustx-os` moves to 0.14, `rustx-view` takes the `rustx-softbuffer` fork, which is 0.4.9.

### Added

- Documentation: *Pictures, video and sound* (what to write for each kind of media) and *Data used everywhere* (an application's context, as React does with `useContext`, a store or TanStack Query).

## 0.7.0

### Changed

- **`<rx-editor>`: a key in 10,000 paragraphs, 5.96 to 1.1–1.4 ms.** The editor says which blocks a change reached, and only those are compared and shaped again; peak memory of that document 210 to 82 MB.
- **The system screens' values are named `rx_<screen>_<name>`** (`rx_install_step`, `rx_settings_found`, ...): they share the application's store by name, and a page's own `step` or `found` no longer collides with them.
- `Config` loses `scheme`, `allow`, `data_dir` and `devtools`, which the native engine never read.
- **`rustx-webview` is renamed `rustx-runtime`**: the crate the engines share no longer holds a web view. `rustx::` is unchanged; a direct dependency renames it (see upgrading).
- **Scrolling by copy on the processor**: a pure scroll over a backdrop of one colour moves the last frame's pixels and paints only the strip that appears (900×700 list, 40 px: 2.21 to 0.63 ms). `RUSTX_SCROLL_COPY=0` turns it off.
- **An animation no longer lays out or constructs the page**: a spinner over 1,500 cards resolves in 0.45 ms a frame instead of 4.07 ms.
- **A theme switch no longer lays the page out**: a style change that only touches colours, border radii or shadows is repainted, not relaid out. Layout over 9,000 elements: 6.6 ms to 7 us.
- **A click or a key is never held by the frame pacing**: two paints after a person's input skip the 16.6 ms gap animations keep. `counter-rustx`, click to screen: median 5.3 to 1.9 ms, worst 18.4 to 2.2 ms. On the GPU, frames are presented with `Mailbox` where the surface offers it.
- **Timers within a frame budget**: due timers stop after 8 ms per frame, the rest wait for the next one.
- **Style on Stylo's thread pool** above two cores (`RUSTX_STYLE_THREADS=0` to turn it off): a theme switch over 9,000 elements styles 1.6 times faster on 4 cores.

### Added

- **`rustx-view`'s `a11y` feature**: what a screen reader reads (AT-SPI, UI Automation, NSAccessibility). Each element on screen with its role, name, value and place, and a reader's click and focus; the tree is built only while a reader listens.
- **`rustx::frame`**: an RGBA image published by name and shown by `<img src="rustx-frame://name">`, swapped in place without encoding (a 1280×720 camera at 30 frames a second, 7.5 ms a frame on the processor).
- **The camera on macOS** (AVFoundation, with the permission request), beside Linux (V4L2) and Windows (Media Foundation).
- **A value declared at the top of two pages with two types is a build error** naming both pages, instead of a type error in generated code.
- `rustx-view` and `rustx-ui` are published (the `view` feature needs them). The forks changed since their last release are `rustx-blitz-*` 0.3.0-beta.8 and `rustx-anyrender-vello` 0.17.1; `rustx-softbuffer` 0.4.8 is published for the first time.
- A disabled `<button>` is drawn at half opacity by the base sheet.
- `RUSTX_LATENCY_LOG=1`: from each input to the screen, in milliseconds, and where they went.
- Event handlers and timers that run longer than the long-task limit (10 s, `RUSTX_LONG_TASK_MS`) are stopped and reported; the page carries on.

## 0.6.1

### Added

- **`gpu` (off by default): native windows painted on the GPU** (Vello on wgpu: Vulkan, Metal, DirectX 12) when the machine has a hardware one, on the processor otherwise (checked before any shader is compiled, about 45 ms). `RUSTX_RENDERER=cpu|gpu` decides at run time. Only the area antialiasing's shaders are compiled (13 s to 1.5 s on llvmpipe). OpenGL only with `WGPU_BACKEND=gl`: some drivers crash on Vello's compute shaders.
- Two more forks, `rustx-wgpu-context` 0.11.0 and `rustx-anyrender-vello` 0.17.0: the wgpu instance gets the window's display (OpenGL needs it), shaders are compiled on one thread under OpenGL, and only the antialiasing in use is compiled.

## 0.6.0

### Added

- **`native-core`**: the native engine without the JS engine, WebGL and audio, for an application made only of `.rsx` (15 MB binary, 27 MB resident for a counter).
- `RUSTX_PROBE_DIR=<dir>`: a script written to `<dir>/in.js` is run in the open window, its result on stderr. `RUSTX_JS_PROFILE=1` also counts the layouts a script forced.

### Changed

- **The native engine is drawn with rustx's forks, published**: `rustx-taffy`, `rustx-stylo-taffy`, `rustx-blitz-dom`, `rustx-blitz-html`, `rustx-blitz-paint`, `rustx-blitz-shell`, `rustx-vello-cpu`, `rustx-anyrender-vello-cpu` (vendor/README.md). A `[patch.crates-io]` for any of their upstreams is no longer needed, and no longer applies.
- **Glyphs are cached in 1024×1024 pages** instead of one 4096×4096 atlas: a native counter falls from 90 MB to 27 MB resident.
- `media` (GStreamer) is a Linux and macOS feature; on Windows it compiles to nothing.
- A native `.deb` depends on `libxkbcommon-x11-0`.

### Fixed

- **No slowdown with use**: nodes a page removes are freed (a weak registry, a reaper, a collection when the tree has grown), and an observer left watching nothing no longer keeps what it saw (Radix's `useSize`).
- **Tooltips and popovers repaint their own place only**: frames are compared command by command (a Myers pairing), not by prefix and suffix; a tooltip costs 4 forced layouts instead of 158.
- Popovers, menus and selects close on a click elsewhere; `animationend` and `transitionend` reach the page; `scrollIntoView` scrolls nested boxes.
- A `<script>` in `assets/index.html` runs at start, as in a browser, components or not.
- An element written in `.rsx` shows its children and attributes to page JavaScript (`innerHTML`, `firstChild`).
- A second window finds its route in `location.hash`.

## 0.5.3 (unreleased)

### Added

- **A native engine, and the default for every project.** `rustx-native` draws the window itself: Blitz (Stylo for CSS, Taffy for layout, Parley for text), Vello CPU for pixels, softbuffer to present them, winit for the window, and QuickJS for the React components a page uses. No web view, no browser process. `rustx new` writes native projects; the system web view stays available behind the `webview` feature.
- **Only what changed is painted.** Each frame's drawing is compared with the last one's; the rectangle that differs is rasterized, and only the commands that touch it. A blinking cursor or a spinner costs a few hundred pixels, not the window.
- **The Web Animations API** (`element.animate`, `Animation`, `KeyframeEffect`, `document.timeline`, `getAnimations`): keyframes in both shapes, every timing option, `cubic-bezier`, `steps` and `linear()` easings, the `finished` promise and the `finish` and `cancel` events. motion (framer-motion), which animates through it, now runs; before, a `motion.div` that faded in stayed invisible.
- **WebGL 1 and 2** for `<canvas>`, on the system's OpenGL ES 3 through EGL (the `webgl` feature, on by default): three.js scenes draw in a native window.
- **The window opens as `Config` says**: `min_size`, `max_size`, `resizable`, `centered`, `position`, `always_on_top` and `remember_window` are honoured, and a size larger than the screen is shrunk to fit and centred.
- `RUSTX_FRAME_LOG=1` prints each frame's interval, recording and raster time, and the share of the window painted; `RUSTX_JS_PROFILE=1` prints the slow script entries, animation frames, timers and events.

### Changed

- **Animations are drawn at 60 frames a second at most.** A CSS animation used to repaint, and run a script frame, as fast as the processor allowed.
- **Pointer moves are coalesced**: a burst of `mousemove` / `pointermove` reaches the page once per frame, the last position, instead of once per event.
- **`ResizeObserver` and `IntersectionObserver` measure once per frame**, every observed element from one layout, instead of one layout per element.

### Fixed

- `rustx --help` described the engine as a browser engine and mentioned Chromium.
- The Windows-only tests of `rustx-cli` (resources read back with the explorer's call, a running `.exe` that cannot be deleted) no longer fail on Linux and macOS.

## 0.5.2 (2026-11-22)

### Fixed

- **A click that writes a value from itself panicked.** `store.open = !store.open` (and `n += n`) read the page value inside the write borrow of `update`, so the first click ended in "already borrowed" and the window went. The right-hand side is now read before the write: from a snapshot taken just before (`let __r = store.get(); store.update(|__v| { __v.open = !__r.open; })`), or, for a compound assignment, evaluated into a binding first.

## 0.5.1 (2026-11-22)

Found by building a large application (a 144-level simulation, a dozen pages, a shared state of forty fields) on 0.5.0.

### Fixed

- **A handler of several parameters that writes a page value got only the first argument.** The state rewrite wraps such a closure in a block (`{ let store = store.clone(); move |a, b| … }`) and the emitter, reading from the front, counted one parameter and saw no type annotation. It now starts from the closure itself.
- **`<Input onInput={move |event| …}>` was `type annotations needed`.** A prop of a component whose name is a DOM event (`onInput`, `onClick`, `onKeyDown`, …) is read as an `Event`, as it already was on a lowercase tag. A type written on the first parameter (`|v: rustx::Value|`) still wins, and a prop that is not a DOM event (`onValueChange`) is still a `Value`. `rustx::Event` is exported at the root.
- **Reading one field copied the whole page value.** `store.level` was `store.get().level`; it is now `store.with(|__s| __s.level.clone())`, and `let x = store.name.as_str()` binds the cloned field rather than the whole value.
- **`let outcome = store.exec()` with `exec(&mut self)` was `E0596`, or silently ran on a copy.** The methods that take `&mut self` are found in the application's own source, and calling one on a page value goes through the cell (`update_with`), where the change lands. New: `State::update_with` and `Shared::update_with`, which return what the change computed.
- **Editing a script under `components/` or `lib/` did not rebuild the application.** Nothing named those files, so the old bundle stayed in the binary. They are named now.

### Known

- A mutating method is recognised by name, from the application's own source: a name written both with `&self` and `&mut self` is left as a read, and a name that mutates on one type and is a plain read on another is not told apart. Calling such a method inside a render (not a handler) marks the component for the next frame, every frame.

## 0.5.0 (2026-11-21)

The workspace, the editor extension and the language server are all at 0.5.0.

### Breaking

- **The engine is the system's web view** (WebView2, WKWebView, WebKitGTK, through `wry` and `tao`). The Chromium Embedded Framework is gone: there is no `libcef`, no engine folder beside the executable, and a counter is about 2 MB. What a page can decode and draw is what the system's web view can.
- **There is no separate setup program.** `rustx package` stamps the application binary so that it installs itself (Windows, macOS, Linux), updates itself and uninstalls itself with `--uninstall`. `RUSTX_INSTALLER=inno` still writes an Inno Setup script. A `main.rs` that wants to stay portable says `Config::portable()`.
- **Every window starts with Inter and a default theme** (CSS variables `--rx-*`, in a CSS layer so an application's own rules win). The default not-found and error screens are Next.js's. The text of the not-found screen is now "This page could not be found."
- `Config::version`, `description` and `publisher` default to what `Cargo.toml` says.

### Added

- **`system/` pages**, in locked file names: `install`, `update`, `uninstall`, `license`, `permissions`, `about`, `settings`. The framework ships a default for each, in `rustx::setup` terms. `RUSTX_START=/__system/about` opens one to look at it.
- **Updates from the settings screen** (`Config::updates("owner/name")`): check, download with the digest verified, install, restart. `RUSTX_UPDATE_API` points the check elsewhere.
- **A missing WebView2 runtime is offered once**, downloaded and installed, instead of ending in an error.
- **Window control**: `Config` takes size limits, position, `centered`, `always_on_top`, `remember_window`, `background`, `frameless`; `rustx::window` has setters and `is_frameless()`; the second window is ordered over a pipe (`set_title`, `set_size`, `set_position`).
- `Config::redirect(from, to)`, `Config::capabilities(&[..])` (the natives a page may call), `Config::permissions(&[..])` and the macOS usage descriptions that follow from it; `rustx::screens::{not_found, forbidden, unauthorized, error_screen}`.
- A `<title>` in a page names the window while the page is shown.
- **Packaging**: the licence is carried inside the binary; the install stamp survives Windows signing; macOS signing (`RUSTX_MAC_IDENTITY`, `-` for ad hoc) and notarisation (`RUSTX_NOTARY_PROFILE`, never run against Apple's service); a Linux desktop entry with its icon; an update over a running copy.
- `rustx dev` watches `system/`.
- The editor: the language server answers for `system/*.rsx` as it does for `app/`; two snippets (`rtitle`, `rsystem`).
- Sample applications: the counter is the Next.js home page with RustX; Nemo Design (a node graph, a glTF viewport, a timeline, real export) and the video editor were rebuilt after their showcase images.

### Fixed

- A write inside a handler nested in conditional JSX (`{if … { <button onClick=…> }}`) compiled to a read.
- Two compilations of one crate (the binary and its tests) deleted each other's staged pages.
- A signed Windows executable lost its install stamp.

### Checked, and not

Run on Windows, Ubuntu (under Xvfb) and macOS on every push: the web view suite, the packaged application installing, updating and uninstalling itself, the seven `system/` screens, the frameless controls, the update check against a local release page. **Not** run: macOS notarisation, Microsoft's real WebView2 bootstrapper outside a CI step that has not yet passed, and any of it on a person's own desktop. See [what's left](site/content/docs/whats-left.mdx).
