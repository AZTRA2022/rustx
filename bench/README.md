# The same counter, twice

`counter-rustx` and `counter-gpui` draw the same window: a title, a number,
and a button that adds one. Each is a project of its own (outside the
workspace), built with the same release profile, so that what is compared
is the framework and not the settings.

```sh
cd bench/counter-rustx && cargo build --release
cd bench/counter-gpui  && cargo build --release
```

What is measured, and how, is in the docs: `site/content/docs/getting-started/performance.mdx`.

## Input latency (rustx 0.7 roadmap, plan 1)

`RUSTX_LATENCY_LOG=1` prints, for each click, key or wheel turn, where its
milliseconds went until the paint that showed its effect reached `present`
(a click counts from the button's release, when it acts; a key from its
press). 20 clicks on `counter-rustx` (release build, CPU painter, Intel
Haswell i5, X11):

| | median | p95 | worst |
|---|---|---|---|
| 0.6.1: a paint waits until 16.6 ms after the last one | 5.3 ms | 6.1 ms | 18.4 ms |
| input paints are never held by the pacing | 1.9 ms | 2.2 ms | 2.2 ms |

The worst case of 0.6.1 is a click held a whole frame by the animation
pacing. The display then adds its own refresh (up to 16.7 ms at 60 Hz),
for every program alike.

## The scripted suite (`run.sh`, `scenarios/`)

`scenarios/` is one program with a route per scenario of
`docs/benchmark-methodology.md` §3: `/` empty window, `/counter`,
`/list1k` and `/list10k` (keyed rows), `/theme` (1 000 cards, a class
flipped), `/text` (2 000 paragraphs). It is outside the workspace, so its
features are its own: `native-core`, no JavaScript.

```sh
bench/run.sh --profile lean --runs 10 --idle 10 --frames 300 counter
bench/run.sh                      # every scenario, dev profile
bench/run.sh --no-build list1k    # the binary already built
```

It builds into the workspace's `target/` and writes
`results/<date>-<profile>-<cpu>/`:

- `env.txt`: CPU, governor, RAM, GPU and OpenGL driver, kernel, X11 or
  Wayland, window manager, refresh rate, commit, uncommitted files,
  `Cargo.lock` hash, rustc, features, profile, load average and the
  busiest processes before the run, binary size (and stripped).
- `runs.csv`: one line per windowed run (run 0 is discarded as warm-up):
  spawn to first painted frame (the first `RUSTX_FRAME_LOG` line), CPU at
  that moment (per-thread `schedstat`, ns, and `stat` ticks), CPU,
  context switches and frames over the idle interval, threads, `VmRSS`,
  PSS, USS (`Private_Clean + Private_Dirty` of `smaps_rollup`),
  `RssAnon`/`RssFile`/`RssShmem`, `VmHWM`, the window's real size.
- `frames.csv`: headless frame times, one `bench 1 <selector>` per
  sample after 30 warm-up frames.
- `summary.csv`: median, quartiles, min and max of the kept runs; p50,
  p95 and p99 of the frames.

What it does not do yet: cold start (needs root to drop caches),
scripted resize (no `xdotool` here), GPU or view-engine configurations,
X server and compositor CPU, GPUI. Results are raw: no number from it
is published without its `env.txt`.
