---
status: pending
---

# Instruction: Input, focus and IME

## Architecture projection

```txt
.
└── crates/rustx-native/src/
    ├── painted.rs ✏️
    ├── events.rs ✏️
    └── host.rs ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Happy path | click, drag, wheel over a painted element | the painter gets local coordinates; returning `Handled::Yes` stops page handlers | system |
| Happy path | element focused with `tabindex`, keys typed | painter gets key events | system |
| Edge case | IME preedit and commit (dead keys, Japanese) | preedit text delivered, candidate window placed at the painter's caret | system |
| Edge case | painter does not handle wheel | the page scrolls as before | system |

## Tasks to do

### `1)` Route input to painters

> Hit-test by the element's box, coordinates made local.

1. `events.rs`: before the page's handlers, give pointer and key events to the focused or hit painter.

### `2)` IME

> Text input that works in every language.

1. `host.rs`: enable IME when a painter that accepts text is focused; forward `Ime::Preedit`/`Commit`; the caret area through `request_ime_update` (winit 0.31; `set_ime_cursor_area` is deprecated, as `vendor/blitz-shell/src/lib.rs:128` shows) from `EventCx::set_caret`.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | headless test: clicks at known points reach the painter at the expected local coordinates; handled wheel does not scroll the page |
| 2 | a test feeding `Ime` events gets the committed text; manual check with ibus on Linux recorded in the phase |
