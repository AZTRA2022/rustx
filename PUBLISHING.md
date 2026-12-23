# Publishing

Eleven crates go to crates.io, and they depend on each other, so they go
in an order. Each one's manifest asks for its siblings by an exact
version — `rustx-dom = { path = "crates/rustx-dom", version = "X.Y.Z" }`
in `[workspace.dependencies]` — so a crate cannot be published before the siblings it names are there.
`cargo package` says so plainly when you get it wrong:

    failed to select a version for the requirement `rustx-compiler = "^0.4.0"`
    candidate versions found which didn't match: 0.2.0, 0.1.1, 0.1.0

## The order

    0. the forks in vendor/   see vendor/README.md (softbuffer, the
                              blitz crates, anyrender_vello, ...)
    1. rustx-dom         nothing internal
    2. rustx-compiler    nothing internal
    3. rustx-os          nothing internal
    4. rustx-ui          nothing internal
    5. rustx-macro       rustx-compiler
    6. rustx-runtime     rustx-dom, rustx-os
    7. rustx-native      rustx-runtime, rustx-os
    8. rustx-view        rustx-runtime, rustx-os, rustx-ui
    9. rustx-app         rustx-dom, rustx-runtime, rustx-native, rustx-view, rustx-macro, rustx-os, rustx-compiler
    10. rustx-cli        rustx-compiler, rustx-dom, rustx-os
    11. rustx-lsp        rustx-compiler

The first four can go in any order among themselves, and in parallel.
After each publish, crates.io takes a moment to index; `cargo publish`
of the next one fails until it has, and the fix is to wait and run it
again, not to change anything.

`rustx` is taken on crates.io, so the package is **`rustx-app`** and the
library inside it is `rustx` — an application writes `rustx::` and never
sees the difference. `rustx-macros` is likewise the directory and
**`rustx-macro`** the package.

## Before any of it

    cargo test --workspace
    cargo package -p <each> --no-verify

`--no-verify` checks the manifest and the file list without building,
which is the half that catches the mistakes that are actually made:
a missing file, a path dependency with no version, a `readme` that is
not there.

## The version

One number for all of them: `version` in `[workspace.package]` of the
root `Cargo.toml`. It is the only place it is written by hand.

- Every crate reads it: `version.workspace = true`.
- The siblings are named once, in `[workspace.dependencies]` of the root
  `Cargo.toml` (path and exact version), and each crate writes
  `rustx-dom.workspace = true`. `cargo publish` writes the version into
  the uploaded manifest; a mixed set of these crates is not a thing
  anybody wants to debug.
- `rustx new` writes the whole version of the command line that made the
  project (`wanted_version` in `crates/rustx-cli/src/new.rs`, from
  `CARGO_PKG_VERSION`).
- The site reads it at build time (`site/lib/rustx-version.ts`); a docs
  page writes `{{rustx_version}}` in code where the version goes, and the
  changelog page is `CHANGELOG.md`.

What cannot read it is a copy: the `[workspace.dependencies]` lines, the
editor extension's `package.json` and `package-lock.json`, `README.md`
and the crate readmes. One command rewrites all of them:

    scripts/set-version.sh 0.7.0

Then write the `## 0.7.0` section of `CHANGELOG.md`.
`cargo test -p rustx-cli --test one_version` fails while any copy, or the
changelog, says something else, and names the line.

The applications under `apps/` are all `publish = false` and depend on
the framework by bare path, so none of this touches them.

## What is not published

`apps/`, `site/`, `editors/`. Only `crates/`.
