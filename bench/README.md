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
