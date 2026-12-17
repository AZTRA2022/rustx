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

`RUSTX_LATENCY_LOG=1` prints, for each click, key or wheel turn that reached
the screen, where its milliseconds went. 20 clicks on `counter-rustx`
(release build, CPU painter, Intel Haswell i5, X11), from the click to
`present`:

| | median | p95 |
|---|---|---|
| 0.6.1 (paint held until 16.6 ms after the last one) | 5.2 ms | 17.6 ms |

The clicks the p95 catches were held a whole frame by the animation pacing.
