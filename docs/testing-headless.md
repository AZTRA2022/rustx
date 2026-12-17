# Testing a rustx application with no window

The native engine runs an application without opening a window when
`RUSTX_HEADLESS` is set. It uses the same document, the same runtime and
JavaScript, and the same events, but a script plays the part of the
person in front of the screen. The process exits with code 0 when every
step passed, and with code 1 otherwise, so it fits in CI as it is.

```sh
RUSTX_HEADLESS="expect button 'Clicked 0 times'; click button; expect button 'Clicked 1 times'" cargo run
```

## Steps

Separate steps with `;` or with new lines.

| Step | What it does |
|---|---|
| `click <selector>` | Moves the pointer to the centre of the element, then presses and releases it. |
| `type <selector> '<text>'` | Clicks the field, then types the text one key at a time. |
| `key <name>` | Presses a key on the focused element: `Enter`, `Tab`, `Escape`, `Backspace`, the arrow keys, or a character. |
| `expect <selector> '<text>'` | Checks that the element's text contains the given text. |
| `absent <selector>` | Checks that nothing matches the selector. |
| `count <selector> <n>` | Checks that exactly `n` elements match the selector. |
| `go <path>` | Navigates to a route, for example `/settings`. |
| `frames <n>` / `wait <ms>` | Runs frames, which advances timers and animations. |
| `monkey <n> [seed]` | Makes `n` clicks on anything a person could click. The targets are chosen from a fixed seed, so a run that failed fails again the same way. |
| `shot <file.png>` | Saves the window's pixels, painted the way the window paints them. |
| `bench <n> [selector]` | Runs `n` frames, clicking the selector if one is given, and measures style, layout and paint for each. It prints the median and the worst frame time. |
| `print` | Prints the document's text. |

## What counts as a failure

Besides a step that fails, the run fails on any of these, including
those that happen while the page opens:

- a script error or a rejected promise;
- a `console.error`, which is where React reports its errors;
- a command the document refused (a DOM-invalid insertion, for example);
- a panic.

`RUSTX_JS_DEBUG=1` keeps the JavaScript source and line numbers, so
error stacks point at a line and column of the bundle.

## What a headless run will not do

A run that clicks every button must not change the machine it runs on.
With `RUSTX_HEADLESS` set:

- `open_url` prints the link instead of starting the browser;
- installing, uninstalling, applying an update, restarting and launching
  the installed copy are refused;
- `window::open` opens no second window;
- a process started by a headless run exits at once, so the run cannot
  multiply itself;
- file, folder and message dialogs answer as if cancelled, without
  opening;
- notifications are not shown, and a notification that asks answers
  nothing;
- the clipboard is the process's own: what the run copies is read back,
  and the desktop's clipboard is never touched;
- the working folder and `XDG_DATA_HOME`, `XDG_CONFIG_HOME` and
  `XDG_STATE_HOME` point to a fresh `<temp>/rustx-headless-<pid>`, so what
  the application writes does not land in the user's folders.

The run is configured by:

| variable | default | |
|---|---|---|
| `RUSTX_HEADLESS` | | the script, `;` or newline between steps |
| `RUSTX_HEADLESS_SIZE` | the `Config` size | the viewport, `<width>x<height>` |
| `RUSTX_HEADLESS_TIMEOUT` | `60` | seconds without a frame before the run fails |

The full reference is in the site's documentation, under Tooling,
Headless testing (`site/content/docs/tooling/headless.mdx`).

An application that has native commands of its own with lasting effects
(powering off, writing system settings) must guard them in the same way
before a `monkey` run is pointed at it.

## Every example application

`scripts/headless.sh` runs the `headless.txt` of every application under
`apps/`. Pass application names to run only those. The CI job `native`
runs it after the tests of `rustx-native`, which include 300 random
sequences of DOM commands and input events that must never panic.
