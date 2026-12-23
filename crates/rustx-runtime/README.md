# rustx-runtime

**The rustx runtime every engine shares: the remote DOM, the frame loop,
the router and the tasks.** The window itself is drawn by `rustx-native`
(or the experimental `rustx-view`), plugged in through `engine`. An internal crate of
[rustx](https://github.com/AZTRA2022/rustx).

> **You probably want the `rustx` crate instead** — the package `rustx-app`,
> which re-exports this one as `rustx::window`, `rustx::router` and the rest.

What it owns:

- the remote DOM: Rust writes operations, one batch per frame, and the engine
  applies them and reports events back;
- natives: synchronous (`register_native`) and asynchronous
  (`register_async_native`) calls from the page's JavaScript into Rust;
- `file://` content served safely to the page (`files`);
- the window: size, position, limits, focus, visibility, events, a close guard,
  remembered state (`window`);
- the seam an engine plugs into (`engine`).

Apache-2.0 OR MIT.
