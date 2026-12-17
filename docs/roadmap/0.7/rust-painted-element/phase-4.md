---
status: pending
---

# Instruction: A real component: a virtual text view

## Architecture projection

```txt
.
├── crates/rustx-native/Cargo.toml ✏️
├── crates/rustx-native/src/painted/
│   └── text_view.rs ✅
└── apps/
    └── code-view/ ✅
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | a 100 MB text file | opens | system |
| Happy path | scroll to the end, type at the caret | only visible lines shaped and painted; typing latency (plan 1 probe) under 8 ms on the Haswell machine | system |
| Edge case | very long line, tabs, emoji, right-to-left text | correct shaping and caret movement | system |

## Tasks to do

### `1)` `TextView`, shipped as a built-in painted element

> Proves the API on the hardest common case and gives apps a fast text area.

1. Rope storage, visible-line shaping with a line cache, selection, caret, IME, clipboard through `rustx-os`.
2. `apps/code-view`: an example opening a file, with a headless scenario.
3. Measure typing latency and RSS against the same view in Aztra and a GPUI text editor example; record in `bench/README.md`.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | the scenario opens 100 MB, scrolls end to end and types; latency probe under 8 ms median on the reference machine; RSS under 150 MB above the file's size |
