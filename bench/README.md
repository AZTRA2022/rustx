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
