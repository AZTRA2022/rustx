# rustx-softbuffer: softbuffer 0.4.8, patched for rustx

Upstream: <https://github.com/rust-windowing/softbuffer>, version 0.4.8,
unchanged except for one opt-in switch:

- `softbuffer::present_alpha(bool)` (`src/lib.rs`), off by default. On, the
  top byte of each presented word is premultiplied alpha:
  - macOS (`src/backends/cg.rs`): `kCGImageAlphaPremultipliedFirst` instead
    of `kCGImageAlphaNoneSkipFirst`;
  - Wayland (`src/backends/wayland/buffer.rs`): `Argb8888` instead of
    `Xrgb8888`.
- Windows (`BitBlt` from a 32-bit DIB keeps the byte) and X11 (a 32-bit
  visual takes it) needed no change.

`rustx-native` turns it on for a window made with `Config::transparent()`.
Published as `rustx-softbuffer` (library name `softbuffer`), which
`rustx-native` depends on by path and version, so an application using rustx
from crates.io or by path gets it without a `[patch]`. Other crates of the
tree (anyrender's softbuffer renderer, `rustx-view`) keep upstream softbuffer.
