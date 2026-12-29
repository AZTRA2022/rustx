# Benchmark methodology

Branch `upgrade/phase1-audit`, December 2026. This document reviews how
rustx is measured today and proposes a protocol whose results can be
reproduced and defended. It answers `UPGRADE.md` §5 ("préserver la
validité scientifique") and §11 (the new benchmark suite).

Apart from §6, no number in this document is a new result. Every number
is quoted from a named source, with its conditions.

## 1. What exists

| Artefact | Content |
|---|---|
| `bench/README.md` | Two standalone projects, outside the workspace: `counter-rustx` (one `.rsx` page, `native-core`) and `counter-gpui` (GPUI 0.3, wgpu). Same release profile: `opt-level = "s"`, fat LTO, `codegen-units = 1`, strip. A latency table (`RUSTX_LATENCY_LOG=1`, 20 clicks). |
| `site/content/docs/getting-started/performance.mdx` | rustx vs GPUI table; latency; frame-budget guards; scroll and animation; view engine; a "measuring again" section in prose; three fixed regressions. |
| `crates/rustx-native/tests/compositing.rs` (`#[ignore]`) | scroll by copy; a spinner over 1 500 cards at 1280×800; a GPU scroll frame of 5 000 rows (`gpu` feature, lavapipe). |
| `crates/rustx-native/tests/style_bench.rs` (`#[ignore]`) | theme switch over 1 500 cards (about 9 000 elements), parallel vs single-thread Stylo, best of 10. |
| `crates/rustx-view/src/lib.rs:1995`, `src/rich.rs:654` (`#[ignore]`) | 10 000 rows (layout, scroll notch median and worst); 10 000 paragraphs (open, scroll, a key), with peak RSS. |
| `crates/rustx-native/tests/js.rs:246` `real_react` (`#[ignore]`) | mount time of a real React bundle; manual environment variables. |
| Headless `bench <n> [selector]` (`crates/rustx-native/src/headless.rs:399`) | n frames, with or without a click; median total, median "script+style+layout", derived paint, worst. |
| `RUSTX_LATENCY_LOG=1` | per input: frame, held, paint taken, raster, present. |
| `RUSTX_FRAME_LOG=1` | per-frame log. |
| `mem-trace` feature of `rustx-native` | counting allocator (`memtrace.rs`). |

There is no benchmark script. The rustx vs GPUI protocol is manual: start
each binary, read `/proc/<pid>/status` (`VmRSS`, `RssAnon`) and
`/proc/<pid>/stat` fields 14 + 15 (utime + stime, in clock ticks) before and
after, send 200 clicks with XTest 30 ms apart. The XTest driver is not in
the repository. There are no raw data files, repetition counts, variance
figures or environment dumps.

### Published numbers and their conditions

Quoted from `UPGRADE.md` §5, which copies the published performance page.
Conditions from that page, as summarised by the audit: HP ProBook 450 G1,
i5 Haswell, Intel HD 4600, 7 GB, Debian-based Linux, X11 with Xfwm4, a
360×240 window. rustx paints on the CPU; GPUI paints through OpenGL (wgpu
fallback; incomplete Vulkan driver). One run per cell as far as the page
shows.

| Measure | rustx `native-core` | rustx `native` | GPUI 0.3 |
|---|---:|---:|---:|
| Program size | 15.4 MB | 20.6 MB | 16.9 MB |
| RSS | 26.9 MB | 28.8 MB | 116 MB |
| Private anonymous memory | 8.1 MB | 8.3 MB | 33 MB |
| CPU to start and show | 70 ms | 70 ms | 300 ms |
| CPU over 10 s idle | 0 ms | 0 ms | 70 ms |
| CPU for 200 clicks | 540 ms | 520 ms | 960 ms |
| Threads | 3 | 3 | 18 |

Read these as one machine, one run, a trivial scene, and unequal rendering
paths (see §2). They are not evidence of general superiority.

## 2. Critique of the current protocol

1. **RSS, private and shared memory.**
   - RssFile (code mapped from disk) is shared and reclaimable. It inflates
     RSS for both frameworks: Mesa and LLVM for GPUI, Stylo code for rustx.
   - PSS (`/proc/<pid>/smaps_rollup`) and USS (Private_Clean +
     Private_Dirty) are not reported. They are the standard "cost of this
     process" metrics.
   - GPU driver memory (GL buffers, kernel side) is not in RSS at all.
     rustx's CPU-painted buffer (softbuffer, an X11 shared-memory segment)
     can appear as RssShmem. The categories therefore differ between the
     two frameworks.
   - The headline chart shows RSS (26.9 vs 116 MB), the number most skewed
     by shared mappings.
2. **CPU time vs wall time.**
   - utime + stime is read at 10 ms resolution (USER_HZ = 100). "0 ms over
     10 s" means under one tick per sample, not zero.
   - The work is not equal. rustx rasterises on the CPU, so its CPU time
     includes raster. GPUI's excludes GPU work. For idle (GPUI redraws every
     16 ms), GPU cost is not counted.
   - No wall-clock start time (time to first present). No energy (RAPL).
   - X server and compositor CPU (Xorg/Xfwm4 handling softbuffer's present)
     is attributed to neither process. This hides part of CPU raster cost.
3. **Idle precision.** One 10 s sample at 10 ms resolution, no variance.
   Cursor position and focus are not stated. The rustx native engine wakes
   10 times a second while idle (`docs/architecture-audit.md` R4); a 10 s
   sample at tick resolution can read 0 ms anyway.
4. **Equal work.** Different fonts, shaping and button styles between the
   two counters. No side-by-side screenshots. A counter measures fixed
   overhead, not scaling.
5. **GPU driver.** GPUI ran on an OpenGL fallback of an old Intel iGPU, a
   worst case for its renderer and memory. No Vulkan, Metal or DX12 result.
   No rustx `gpu` or view-GPU result ("no hardware adapter here").
6. **Refresh rate.** Not stated. Release 0.7.1 changed rustx to paint at
   the screen rate (30–240 Hz), so idle and animation numbers before and
   after are not comparable. Latency is click-to-present, not
   click-to-photon (scan-out adds up to 16.7 ms at 60 Hz).
7. **Cache and warm-up.** Cold vs warm start not stated. Micro-benchmarks
   report best-of (theme switch: best of 10; spinner: minimum over frames
   3–39), which hides jitter. Headless `bench` has no warm-up; its "paint"
   is median(total) − median(style), which is not the median of the
   differences and can be negative. Only median and worst; no p95/p99.
8. **Sample size.** One machine, one run per cell, no confidence
   intervals, no raw data. GPUI 0.3 is compared with a patched Blitz fork;
   both should be pinned by commit hash.
9. **Reproducibility.** The XTest driver and `/proc` sampling are not
   scripted. "Measuring again" is prose.
10. **Headless vs windowed.** Some numbers (view engine RSS "headless,
    painted on the CPU", ioser frame times) leave out present and the
    compositor. They sit on the same page as windowed numbers.

Example of the warm-up problem, from the audit (debug build, loaded
machine, one run, not a performance figure): `hybrid` `bench 30 #add` gave
median 9.92 ms and worst 675.48 ms.

## 3. Scenarios of `UPGRADE.md` §11

| # | Scenario | Goal | Status | Where / note |
|---|---|---|---|---|
| 1 | Empty window | minimal overhead | **missing** | closest is the counter in `bench/` |
| 2 | Counter | interactions | **exists** | `bench/counter-rustx` vs `counter-gpui`; manual protocol |
| 3 | 1 000 elements | DOM | **partial** | 1 500 cards in `compositing.rs` and `style_bench.rs`; headless micro, no window |
| 4 | 10 000 elements | scalability | **partial** | theme switch over about 9 000 elements (style only); rustx-view 10 000 rows and paragraphs (view engine only) |
| 5 | 100 000 virtualised rows | large UIs | **missing** | no virtualisation primitive exists |
| 6 | Interactive table | updates | **missing** | data-intel has tables, no measurement |
| 7 | Dashboard | combined load | **missing** | agent-manager, utility-hub, ops-monitor exist; monkey runs only |
| 8 | Simultaneous animations | smoothness | **partial** | one spinner over 1 500 cards; no N-animation test |
| 9 | Large text | typography | **partial** | rustx-view 10 000 paragraphs; TipTap numbers from an external repo |
| 10 | Resize | layout | **missing** | nothing measures live resize |
| 11 | Theme switch | CSS invalidation | **exists** (micro) | `style_bench.rs`, best of 10 |
| 12 | Three.js | graphics | **missing** | nemo-design uses three.js; no fps, no hardware GPU on the bench machine |
| 13 | 30-minute session | stability | **missing** | no soak test |

Totals: 2 exist, 4 partial, 7 missing.

### Existing numbers for partial scenarios

All from the audit or from documents it quotes. Conditions are part of the
number.

| Scenario | Number | Conditions |
|---|---|---|
| 4, rustx-view | 10 000 rows: layout 4 149.6 ms; scroll notch median 9.796 ms, worst 70.899 ms; VmHWM 205 716 kB; place 2.774 ms, record and paint 8.921 ms on average | release, `cargo test --release -p rustx-view --lib -- --ignored ten_thousand`, one run, machine loaded by other builds |
| 9, rustx-view | 10 000 paragraphs: open 4 037.9 ms; scroll notch median 9.481 ms, worst 421.512 ms; a key 8.44 ms (edit 1.18, HTML 2.51, layout 4.75 ms on average); VmHWM 206 348 kB | same run |
| 9, native, TipTap | first frame and exit 0.56 s, RSS 64 MB; with 60 bench frames 1.40 s and 94 MB; median frame 0.57 ms, worst 12.71 ms | `BUG.md`: release, Linux, headless, 900×640, external `ioser` repo |
| 9, native, TipTap typing | about 75 ms per key | `BUGBOUNTY.md` via the audit: debug build, QuickJS interpreting |

## 4. Proposed protocol

### 4.1 Configurations

Each scenario runs, where it makes sense, on:

- rustx `native-core` (CPU paint);
- rustx `native` (CPU paint; QuickJS started only when the scenario needs it — record whether it started);
- rustx `native-core` + `gpu`;
- rustx `view` CPU;
- rustx `view` + `gpu`;
- GPUI, only for scenarios with equivalent work and visuals (counter, empty window, large list), and only when both run on a comparable GPU path.

Build each benchmark as its own package (`cargo build -p <bench> --release`)
so workspace feature unification does not add `js`, `webgl` or `audio`
(`docs/architecture-audit.md` §1.3). Use the release profile of
`bench/README.md` for all candidates.

### 4.2 Metrics

| Metric | How | Notes |
|---|---|---|
| Binary size | stripped file size | report the profile |
| RSS | `VmRSS` | keep, but never alone |
| PSS, USS | `/proc/<pid>/smaps_rollup`: `Pss`, `Private_Clean + Private_Dirty` | main memory metric |
| RssAnon, RssFile, RssShmem | `/proc/<pid>/status` | shows where memory lives |
| Peak memory | `VmHWM` | |
| Allocations | `mem-trace` feature (count, bytes, peak) | separate build; not mixed with timing runs |
| Start-up, wall | spawn to first present (`RUSTX_LATENCY_LOG` or a first-present marker) | cold and warm reported separately |
| Start-up, CPU | utime + stime from `/proc/<pid>/stat`, or `getrusage` for µs resolution | |
| Idle CPU | CPU over 60 s with the window visible, unfocused, cursor outside; plus wakeups (`perf stat -e sched:sched_wakeup,context-switches`) | also minimised/occluded |
| Active CPU | CPU over the scripted interaction | include X server/compositor CPU over the same window |
| GPU use and memory | `intel_gpu_top` / `radeontop` / `nvidia-smi` where available; otherwise "not measured" | never estimate |
| Threads | `/proc/<pid>/status` `Threads`, at steady state and peak | |
| Frame time | p50, p95, p99, max over ≥ 300 frames after warm-up | from `RUSTX_FRAME_LOG` or headless `bench` |
| FPS | mean and p5 (as "FPS P95") for animation scenarios | |
| Input latency | input event to present, p50/p95/p99 over ≥ 100 inputs | state it excludes scan-out |
| Energy | RAPL (`perf stat -e power/energy-pkg/`) when available | optional |
| Compile time | clean release build; `cargo build --timings` | `CARGO_TARGET_DIR` empty, no sccache |
| Recompile time | touch one `.rsx` page, one `.tsx`, one `.rs`; time `cargo build` | median of 5 |

### 4.3 Environment record

Every run writes a JSON or TOML file next to its raw data:

- CPU model, core count, frequency governor, RAM;
- GPU, driver and version, Mesa version, graphics API used (from the renderer log);
- OS, kernel, display server (X11/Wayland), compositor, display refresh rate, scale factor, window size;
- rustx commit hash, `Cargo.lock` hash, rustc version, features, profile;
- GPUI version and commit, when used;
- load average before the run; whether other processes ran;
- cold or warm; cursor position and focus for idle runs.

### 4.4 Warm and cold

- **Cold start:** `sync; echo 3 > /proc/sys/vm/drop_caches` (root), then start. Report separately.
- **Warm start:** discard the first run, then measure.
- **In-app runs:** discard the first N frames (N ≥ 30) or the first 5 s before collecting frame times.
- QuickJS bytecode cache: state whether `~/.cache/rustx/js` was empty.

### 4.5 Repetitions and statistics

- At least 10 runs per cell; report median and interquartile range, plus min and max.
- Frame and latency distributions: p50/p95/p99 over pooled samples, and the per-run medians.
- No best-of as the headline. Best-of may appear only as a secondary column, labelled.
- Compute "paint" per frame (total − style for the same frame), then take its median.
- A comparison is claimed only when the IQRs do not overlap; otherwise say "no measurable difference".

### 4.6 Fair comparison

- Same window size, fonts, text and visual design; publish side-by-side screenshots.
- State the paint path of each candidate (CPU vs GPU). When one paints on the CPU and the other on the GPU, report CPU and GPU cost separately and say the totals are not comparable.
- Count compositor and X server CPU over the same interval.
- Pin versions by commit hash.

### 4.7 Scripts and raw data

- `bench/run.sh` (or `xtask bench`): builds each configuration, runs each scenario, samples `/proc`, writes raw CSV and the environment file.
- The input driver (XTest on X11; `ydotool` or a headless `click` script elsewhere) lives in `bench/`.
- Each scenario is an app under `bench/scenarios/<name>/` with a `headless.txt` for scripted input where possible.
- Raw results go under `bench/results/<date>-<machine>/`, committed or attached to a release. Published tables link to them.
- A CI job runs a small subset (counter, 1 000 elements, theme switch) headless on every PR and fails on a regression beyond the IQR of the stored baseline from the same runner. CI numbers are for regressions only, never for publication.

### 4.8 Scenario notes

- **Empty window:** one `div`, no text. Measures fixed overhead.
- **1 000 / 10 000 elements:** the same page per configuration; record mount time, one update, and scroll.
- **100 000 virtualised rows:** blocked until a virtualisation primitive exists. Mark "not applicable" rather than measuring a non-virtualised list under that name.
- **Interactive table / dashboard:** reuse data-intel and ops-monitor data with fixed inputs (no live `sysinfo`).
- **Animations:** N = 1, 10, 100 concurrent CSS animations.
- **Resize:** scripted resize steps; time from resize event to present.
- **Theme switch:** windowed, not only `style_bench.rs`.
- **Three.js:** needs a machine with a hardware GPU; until then "not measured". Verify a frame actually rendered (A3 in the audit).
- **30-minute soak:** a scripted session (navigate, type, open and close dialogs, add and remove list rows). Sample PSS, threads and handles every 10 s; fail on a monotonic trend. This is where leaks such as R1 show up.

## 5. What this document does not claim

- It does not claim any configuration is faster or lighter than another.
- It does not re-measure any published number.
- Every "missing" scenario stays "not measured" until the protocol above produces data.

## 6. The harness (`bench/run.sh`)

`bench/run.sh` and `bench/scenarios/` implement part of §4 (usage in
`bench/README.md`). Coverage of the 13 scenarios:

| # | Scenario | Harness | Route |
|---|---|---|---|
| 1 | Empty window | **covered** | `/` |
| 2 | Counter | **covered** | `/counter` |
| 3 | 1 000 elements | **covered** (mount, one update; no scroll) | `/list1k` |
| 4 | 10 000 elements | **covered** (mount, one update; no scroll) | `/list10k` |
| 5 | 100 000 virtualised rows | not covered: no virtualisation primitive | |
| 6 | Interactive table | not covered | |
| 7 | Dashboard | not covered | |
| 8 | Simultaneous animations | not covered | |
| 9 | Large text | **covered** (2 000 paragraphs, one update) | `/text` |
| 10 | Resize | not covered: needs a scripted resize (`xdotool` or a headless step) | |
| 11 | Theme switch | **covered**, windowed start-up and headless switch | `/theme` |
| 12 | Three.js | not covered; nemo-design now checks that a frame rendered (A3) | |
| 13 | 30-minute session | not covered | |

Per run it records binary size, RSS, PSS, USS, `RssAnon`/`RssFile`/
`RssShmem`, `VmHWM`, threads, wall and CPU time to the first painted
frame, CPU, context switches and frames over an idle interval; per
scenario the headless frame-time p50/p95/p99. The configuration is
`native-core` (CPU paint) only. Not done from §4: cold start, GPU and
view configurations, X server and compositor CPU, input latency, energy,
compile time, GPUI.

### First run

`bench/results/2026-12-29-lean-Intel-R-Core-TM-i3-4000M-CPU-2-40GHz/`: counter only, `lean` profile (opt-level `s`, fat
LTO, stripped), 10 kept runs of 10 s idle, 300 headless frames. The
machine was loaded by other builds (load average 2.9/4.9/5.8 on 4 cores
before the run), and the binary was built from a working tree with an
uncommitted change in `rustx-native` (see its `env.txt`). These are raw
results of one loaded run, not published figures.

| Metric | median | q1–q3 | min–max |
|---|---:|---:|---:|
| First painted frame, wall | 129.3 ms | 123.0–161.6 | 120.2–231.8 |
| CPU to first frame (`schedstat`) | 106.6 ms | 102.7–123.3 | 101.0–144.4 |
| Idle CPU over 10 s | 2.77 ms | 2.46–3.68 | 2.07–4.47 |
| Voluntary context switches over 10 s | 40 | 40–40 | 40–49 |
| Threads | 5 | | |
| RSS | 29 208 kB | 29 092–29 260 | |
| PSS | 22 924 kB | 22 797–22 970 | |
| USS | 21 092 kB | 20 972–21 148 | |
| `RssAnon` | 8 228 kB | | |
| Frame (headless click), p50 / p95 / p99 / max | 1.00 / 1.46 / 1.96 / 7.40 ms | | |

Binary: 15 515 664 bytes. Window requested 800×600, mapped 867×650 by
the window manager; 1366×768 at 60.01 Hz; Mesa 25.2.8 on Intel HD 4600
(not used: CPU paint).
