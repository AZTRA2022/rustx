---
status: pending
---

# Instruction: Numbers, docs and gates

## Architecture projection

```txt
.
├── CHANGELOG.md ✏️
├── bench/README.md ✏️
└── site/content/docs/getting-started/performance.mdx ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Happy path | rerun the phase 1 measurements | new medians and p95 next to the baseline | cli |
| Edge case | GPUI bench, same machine | input → present compared with `bench/counter-gpui` | cli |

## Tasks to do

### `1)` Measure and publish

> The gain is shown, not claimed.

1. Rerun on `apps/counter`, `bench/counter-rustx`, `bench/counter-gpui`, Aztra desktop; update `bench/README.md` and `performance.mdx` (a "Latency" section, how to measure with `RUSTX_LATENCY_LOG`).
2. `CHANGELOG.md` entry.

### `2)` Contributor checks

> Green before the pull request.

1. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (scripts/gates.ps1), `scripts/headless.sh`; CI green on the three systems.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | `performance.mdx` shows before/after latency for the four programs, numbers matching `bench/README.md` |
| 2 | every gate passes locally and in CI |
