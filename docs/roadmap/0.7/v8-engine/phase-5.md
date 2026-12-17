---
status: pending
---

# Instruction: Packaging, numbers, docs and gates

## Architecture projection

```txt
.
├── CHANGELOG.md ✏️
├── bench/README.md ✏️
├── crates/rustx-cli/src/deb.rs ✏️
└── site/content/docs/getting-started/
    ├── engines.mdx ✏️
    └── performance.mdx ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Happy path | `rustx package` an app with `js-v8` | `.deb`, `.msi`, `.dmg` built, app runs | cli |
| Edge case | offline build | documented `RUSTY_V8_ARCHIVE` path works | cli |
| Happy path | benchmarks of phase 1 on V8, Aztra built with `js-v8` | V8 column next to QuickJS; Aztra frame JS share | cli |

## Tasks to do

### `1)` Packaging

> A V8 app ships like any other.

1. Check `rustx package` on the three systems; `deb.rs` needs no new runtime dependency (V8 is static), confirm with `ldd`.

### `2)` Measure and document

> When to pick V8, with numbers.

1. `bench/README.md`, `performance.mdx`: QuickJS vs V8 (JS ms, binary size, idle RSS, start time), Aztra with each, and the GPUI bench (`bench/counter-gpui`) next to rustx on V8; `engines.mdx`: choosing an engine, offline builds; `CHANGELOG.md`.

### `3)` Contributor checks

> Green before the pull request.

1. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` (with and without `js-v8`), `cargo test --workspace`, `scripts/headless.sh`; CI green on the three systems.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | a packaged V8 counter installs and runs on the three CI systems |
| 2 | `engines.mdx` gives the size, memory and speed cost of V8 measured, and the offline build steps |
| 3 | every gate passes locally and in CI |
