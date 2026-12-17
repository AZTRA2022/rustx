---
objective: "A key press or click in a native rustx window reaches the screen in under one frame, and no script, style pass or layout ever makes a frame miss its deadline."
status: pending
---

# Plan: Input-first frame loop (rustx 0.7, 1 of 5)

Source: rustx 0.7 roadmap, item 1 (conversation of 2026-12-17): lowest input-to-photon latency, JavaScript never blocks a frame, style and layout off the main thread; measured on Aztra and on the GPUI comparison bench.

## Phases

| #   | Phase                                   | File                         | Depends on |
| --- | --------------------------------------- | ---------------------------- | ---------- |
| 1   | Latency probe and baseline              | [`phase-1.md`](./phase-1.md) | none       |
| 2   | Input frames are never paced            | [`phase-2.md`](./phase-2.md) | 1          |
| 3   | A time budget for JavaScript            | [`phase-3.md`](./phase-3.md) | 1          |
| 4   | Style in parallel                       | [`phase-4.md`](./phase-4.md) | 1          |
| 5   | Numbers, docs and gates                 | [`phase-5.md`](./phase-5.md) | 2, 3, 4    |

## External sources

| URL | What it settled |
| --- | --- |
| https://docs.rs/winit/0.31.0-beta.5/winit/event_loop/enum.ControlFlow.html | `ControlFlow::WaitUntil` and `request_redraw` are the only pacing tools; the shell paces itself in `host.rs` |
| https://docs.rs/rquickjs/0.15/rquickjs/struct.Runtime.html | `Runtime::set_interrupt_handler` can stop a script between bytecodes (budget enforcement) |
| https://github.com/facebook/react/tree/main/packages/scheduler | React's scheduler yields when `performance.now()` passes its deadline and resumes through `MessageChannel`/`setTimeout`: a budget is honoured if `now` and the macrotask queue behave as in a browser |

## Impact

| Category | Verdict and evidence | Handled in |
| --- | --- | --- |
| runtime | none: no new dependency; winit, rquickjs and Stylo are already in the tree (crates/rustx-native/Cargo.toml) | none |
| regression | medium: `apply.rs::run_js` is covered by `tests/forget.rs:23`, `tests/animation.rs:163` and `scripts/headless.sh`; the window pacing (`FRAME`, `STILL_GAP`, `urgent`, `paced`, `host.rs:192-290`) is covered by no test, since headless runs go through `frame_with` (`headless.rs:123`) and bypass `Shell`; phase 1 extracts the pacing decision into a pure function and tests it | 1 |
| architecture | today: input reaches `Shell::window_event`, which forwards it to Blitz and marks `urgent`; handlers' writes set `WANTED`, `about_to_wait` runs `run_frame` (`frame_with`: runtime tick, ops, `doc.run_js()`) and requests a redraw; `RedrawRequested` is paced by `FRAME` and paints through `render.rs`. It becomes: an input-driven redraw is never held by the pacing, script timers are sliced by a deadline, style traversal runs on Stylo's pool (`StyleThreading::Parallel`, already in `vendor/blitz-dom/src/config.rs:22`, set in `host.rs` `DocumentConfig`) | 2, 3, 4 |
| documentation | `site/content/docs/getting-started/performance.mdx` (new latency numbers, how to measure), `CHANGELOG.md` | 5 |

## Rules

| Rule | Why it applies |
| --- | --- |
| One cargo build at a time, `-j 2` (memory: one-build-at-a-time) | every phase builds rustx-native; the machine has 7 GB |
| UI fluidity is the top priority (memory: ui-fluidity-and-themes) | the whole plan exists for it |
| No `Co-Authored-By: Claude` in commits (memory: no-claude-coauthor) | each phase ends in a commit |
| Commits as Aztra Corporation Inc. | rustx convention |

## Decisions

| Decision | Why |
| --- | --- |
| The document stays on the main thread; only Stylo's traversal goes parallel | Blitz's `BaseDocument` is not `Send`; moving it would fork Blitz deeper than the patches in `vendor/` |
| A budget, not a JavaScript thread | host functions (`rect`, `familyOf`, `attr`) read the document synchronously; a worker thread would make every read a round trip |
| Taffy layout stays on the main thread in 0.7; only style traversal goes parallel | layout needs the mutable document Blitz does not share; the source's "layout off the main thread" is deferred, stated here rather than dropped silently |
| Latency is measured in the real window by the app's own log, not in headless tests | headless runs bypass pacing and presentation; there is no input injector on the reference machine (no xdotool, no Xvfb) |
