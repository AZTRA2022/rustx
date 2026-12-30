# rustx

Native software, written in Rust, drawn by a browser engine.

Components live in `.rsx` files — JSX's syntax, Rust's language — and a
`let mut` in one of them is state: no annotation, no macro, no
`store::`. npm libraries (React, Recharts, Tailwind, shadcn) are used
from the `.rsx` itself, and a project's `main.rs` is four lines, because
the ceremony is the framework's job.

rustx draws its own window (Blitz, Stylo and Vello), with no webview, and
React runs in an embedded QuickJS when the application has npm components.
An `onClick` runs your Rust closure, and props cross the boundary as
values, and callbacks that call back into Rust.

> **State of the work.** The workspace is `0.10.0` and on crates.io. The
> API can still move. Linux (X11) is where it is developed and where CI
> runs the native engine; Windows is written and run in CI; macOS is
> compiled in CI and its counter run there, never by a person. A system call that is not written for a
> platform refuses in a sentence that names the capability and the
> platform, rather than doing nothing quietly.

## Install

```sh
cargo install rustx-cli      # rustx new, dev, build, run
```

Rust 1.88 or newer, and nothing else: the window is drawn by rustx itself,
linked into the binary, so an application needs no runtime on the machine.
An application that uses no npm library needs neither Node nor npm. For JavaScript libraries, Node and
npm, like any project that uses them.

```sh
rustx new counter
cd counter
rustx dev
```

## The whole of it, in a dozen examples

`main.rs` is the ceremony, and there is not much of it:

```rust
#[rustx::main]
fn main() -> Result<(), rustx::Error> {
    rustx::App::new(rustx::Config::new("Counter").size(900, 600))?.run()
}
```

A file under `app/` is a screen. Its state is a `let mut` at the top of
the file, and mutating it is all there is to do:

```rust
let mut count = 0;

fn Page() -> Element {
    return <main className="p-8">
        <h1>{count}</h1>
        <button onClick={move |_| count += 1}>"one more"</button>
    </main>;
}
```

Attributes and events are written as they look, and an event carries
what it is about:

```rust
let mut term = String::new();

fn Search() -> Element {
    return <div>
        <input value={term.clone()} onInput={move |event| term = event.value} />
        <input onKeyDown={move |event| if event.key == "Enter" { start(&term) }} />
    </div>;
}
```

A component is a function, and its props are its parameters:

```rust
fn Badge(label: String, muted: bool) -> Element {
    return <span className={if muted { "opacity-50" } else { "font-semibold" }}>
        {label}
    </span>;
}
```

A list is an iterator, and a condition is Rust's own:

```rust
fn Rows(names: Vec<String>) -> Element {
    return <ul>
        {names.into_iter().map(|name| <li key={name.clone()}>{name}</li>)}
    </ul>;
}
```

```rust
fn Screen(ready: bool) -> Element {
    return match ready {
        true => <p>"ready"</p>,
        false => <p className="opacity-60">"still working"</p>,
    };
}
```

A route takes its parameters the same way a component takes its props:

```rust
fn Page(owner: String, name: String) -> Element {
    return <h1>{owner}" / "{name}</h1>;
}
```

A `.await` in the body of a component is written as it is. The frame
does not stop for it:

```rust
fn Settings() -> Element {
    let text = tokio::fs::read_to_string("settings.toml")
        .await
        .unwrap_or_default();

    return <pre>{text}</pre>;
}
```

An `async` block as a **statement** goes to the runtime. Nothing is
written around it:

```rust
let mut lines = Vec::<String>::new();

fn Panel() -> Element {
    async move {
        let answer = load().await;
        lines.push(answer);
    };

    return <ul>{lines.len()}" lines"</ul>;
}
```

A thread that owns hardware posts its work back to the thread that owns
the DOM, and learns when the window is gone:

```rust
let mut last = None::<Image>;

fn Camera() -> Element {
    task(move |alive| {
        let stream = open_the_camera();
        while alive.get() {
            let frame = stream.read();
            if alive.post(move || last = Some(frame)).is_err() {
                break;
            }
        }
    });

    return <p>{last.is_some()}</p>;
}
```

An npm component is a tag, with Rust closures on it:

```rust
fn Panel(points: Vec<f64>) -> Element {
    return <Card className="p-4">
        <Button variant="outline" onClick={move |_| refresh()}>"reload"</Button>
        <LineChart width={320} height={160} data={points} />
    </Card>;
}
```

And the system is a function call, not a plugin:

```rust
fn Copy(text: String) -> Element {
    return <button onClick={move |_| { let _ = rustx::clipboard::set_text(&text); }}>
        "copy"
    </button>;
}
```

## What has been built with it

Eighteen applications live in [`apps/`](apps), and they are what the
framework is proved against rather than illustrations drawn for a
README. Eight of them:

| | |
|---|---|
| **AI Agent Manager** — deploy and manage AI agents. Recharts, Tailwind, Lucide. The chat answers from a stub in Rust, not a paid API; there is no backend. | ![AI Agent Manager](site/assets/promise-1.webp) |
| **R Intelligent Data** — tables held in memory: load a dropped or picked `.csv`, query, sort, chart and write back to a file. shadcn table, Recharts, Tailwind. | ![R Intelligent Data](site/assets/promise-2.webp) |
| **Vault-Storage Secure** — secret storage. A QR code from `react-qrcode-logo` (npm), a monospace face, plain CSS. | ![Vault-Storage Secure](site/assets/promise-3.webp) |
| **Ops Monitor** — the machine it runs on: CPU, per-process load and memory from `sysinfo`, the graphics adapter through the shell, the network link, and a desktop notification as the alert. | ![Monitor](site/assets/promise-4.webp) |
| **MultiTask Hub** — orchestration across many projects at once: their tasks, their blocked work, one roll-up. `.rsx` only, no backend. | ![MultiTask Hub](site/assets/promise-5.webp) |
| **Utility Hub** — a production office: departments, crew, call sheets, budget lines; CSV import and export through the system dialogs, clipboard, desktop notifications, autostart. Recharts, Tailwind. | ![Utility Hub](site/assets/promise-6.webp) |
| **Nemo Design** — a node editor, a 3D viewport and a timeline. React, Three.js, Radix, Tailwind; the music is made in the page. | ![Nemo Design](site/assets/promise-7.webp) |
| **Altlassian Raw** — a small video editor: real cuts, trims, colour, burned-in subtitles, rendered by ffmpeg. | ![Altlassian Raw](site/assets/promise-8.webp) |

## The documentation

**Everything is in the documentation, and the way to know this framework
is to run it locally.** Eighty-one pages, each with examples that
compile, and they are the source of the documentation site itself:

```sh
git clone https://github.com/AZTRA2022/rustx
cd rustx/site
npm install
npm run dev                  # http://localhost:3000
```

The pages are plain MDX in [`site/content/docs`](site/content/docs), so
they can be read in an editor without running anything. What is known to
be missing or broken is one of those pages rather than a file here.

The examples above are the short form. Attributes, props, `keep`,
`effect` and `task`, routes and their waiting and falling over, async,
worker threads, JavaScript libraries, the window, what the web cannot
do, the commands, and what to do when it does not work: all of it is
there, at length.

## The packages

Eleven crates, all published at `0.10.0`.

| | |
|---|---|
| `rustx-app` | the facade: `App`, `Config`, `#[rustx::main]` — written `rustx::` |
| `rustx-cli` | `rustx new`, `dev`, `build`, `run` |
| `rustx-lsp` | what an editor asks about an `.rsx` |
| `rustx-compiler` | `.rsx` → `.rs`, and the position map |
| `rustx-dom` | the tree, the state, the diff, the routes |
| `rustx-runtime` | the runtime every engine shares: the frame loop, the router, the tasks |
| `rustx-native` | the native engine: Blitz, Stylo, Vello, and QuickJS with `js` |
| `rustx-view` | the experimental engine of the `view` feature: its own tree, Taffy, Parley, Vello. No Blitz, no Stylo, no JavaScript |
| `rustx-ui` | native components: the rich text editor's document and commands, drawn by `rustx-view` as `<rx-editor>` |
| `rustx-os` | the clipboard, the dialogs, the tray, the rest of the system |
| `rustx-macro` | `#[rustx::main]`, `#[derive(ToValue)]` |

An application names one of them: `rustx-app`. The others come with it.
An application that outgrows the facade can call `rustx_engine`
directly: nothing is hidden, and every line the attribute adds is code
you could have written by hand.

## The editor

```sh
rustup component add rust-analyzer
cargo install rustx-lsp
code --install-extension editors/vscode/rustx-framework-extension-0.10.0.vsix
```

`.rsx` highlighting; the compiler's errors underlined at **their real
coordinates** in the `.rsx` and not in the generated Rust; completion of
tags, attributes, events and the file's own components; completion of
**the components of the installed libraries**, read from `node_modules`
and `components/ui`, with the library's name beside each, and of what
those tags take (`variant`, `size`, `asChild` on a `<Button `); tag
closing that leaves `Vec<u32>` and `=>` alone; and inside a `{ }`,
`rust-analyzer` answering from behind the server.

## In this repository

| | |
|---|---|
| [`crates/`](crates) | the eleven packages, each with its own README |
| [`apps/`](apps) | eighteen applications, which are what the plans are proved against |
| [`site/`](site) | the documentation, and the site that serves it |
| [`editors/vscode`](editors/vscode) | the extension |
| [`scripts/gates.ps1`](scripts/gates.ps1) | the quality gates |

The gates run with `powershell -File scripts/gates.ps1`, and `-List`
prints them. `.github/workflows/ci.yml` runs the same ones, plus the two
Node trees and the jobs that build and test the framework on Linux and
macOS.

## The licence

MIT or Apache-2.0, at your choice — [`LICENSE-MIT`](LICENSE-MIT) and
[`LICENSE-APACHE`](LICENSE-APACHE).
