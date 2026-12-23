//! What `rustx` says when it is asked what it does.
//!
//! Every command, one line each, every flag any of them takes, and the
//! sentence that says what a reload keeps and what it does not. That
//! last part is here rather than only in the documentation because the
//! place a developer finds out that their component's state went back
//! to zero is the moment they watched it happen, and `--help` is the
//! nearest thing to hand.
//!
//! The parity between this text and what `arguments::read` accepts is a
//! law of the test suite, not a habit: a flag the command line takes
//! and the help does not mention is a feature nobody can find, and a
//! flag the help promises and the command line refuses is worse.

/// The whole of `rustx --help`.
pub fn text() -> String {
    format!(
        "rustx {} — native software, written in Rust, drawn natively (or by the system's webview).\n\
         \n\
         \x20 rustx new <name>    write a project that compiles the first time\n\
         \x20 rustx dev           watch the files, rebuild, bring the window back\n\
         \x20 rustx build         build, and give the .exe its own name and icon\n\
         \x20 rustx build --release\n\
         \x20                     the build that ships, and what ships beside it\n\
         \x20 rustx run           build and run once, without watching\n\
         \x20 rustx run --release the same, from the release build\n\
         \x20 rustx package       the folder that ships: the binary, the engine's own\n\
         \x20                     runtime, the assets, a manifest, and a .zip of it\n\
         \x20 rustx package --debug\n\
         \x20                     the same, from the debug build\n\
         \x20 rustx package --no-zip\n\
         \x20                     the folder and no archive\n\
         \x20 rustx package --out <dir>\n\
         \x20                     somewhere other than `dist/`\n\
         \x20 rustx package --publish\n\
         \x20                     then the .zip and its .sha256 on the GitHub release\n\
         \x20                     v<version>, with `gh` (GH_REPO, or the git remote)\n\
         \x20 rustx --version     the version of this command line\n\
         \x20 rustx --help        this\n\
         \n\
         `rustx new` writes the project into the directory you are in, under the\n\
         name you gave it. There is no flag for anywhere else: `cd` first.\n\
         \n\
         `rustx dev` relaunches the application; it does not reload native code\n\
         with the process still alive. What comes back across a relaunch: the\n\
         shared state declared with a `let mut` at the top of a page, and the\n\
         page that was open. What does not: the cells inside a component, whose\n\
         identity is a place in code that has just changed, and any value this\n\
         cannot write down — anything that is not a number, a string or a yes.\n\
         It always builds in debug; an optimised build is not something to\n\
         wait for between two keystrokes.\n\
         \n\
         `rustx build` adds nothing to what cargo does except the icon and the\n\
         version in the file's properties. `cargo build` still works; the\n\
         binary it makes simply looks anonymous in an explorer window. The one\n\
         path it prints is the binary.\n\
         \n\
         Where it builds is cargo's business and cargo's alone: CARGO_TARGET_DIR,\n\
         then `[build] target-dir` in a `.cargo/config.toml` at or above the\n\
         project, then `target/` at the root of the workspace. This command line\n\
         reads the same three in the same order, so it looks where cargo wrote.\n\
         \n\
         `rustx package` builds in release, stamps the binary, and copies into\n\
         one folder everything the program reads at run time: the `.exe`, which\n\
         draws its own window (or uses the system's webview, when the project\n\
         asks for it), and the application's own `assets/`.\n\
         It writes\n\
         `rustx-release.json` beside them, which names the version and carries\n\
         the SHA-256 of every file, and a `.zip` of the whole folder unless it\n\
         is told not to. That folder runs from anywhere, including a machine\n\
         that has never built it; the one path it prints is the archive, or\n\
         the folder when there is no archive.\n\
         \n\
         It signs the binary when, and only when, the environment asks:\n\
         RUSTX_SIGN_PFX with RUSTX_SIGN_PASSWORD for a certificate file, or\n\
         RUSTX_SIGN_SUBJECT for one already in the machine's store. With\n\
         neither, nothing is signed and nothing is said. With one of them and\n\
         no `signtool` on the PATH, it says so rather than shipping unsigned.\n\
         \n\
         It needs cargo on the PATH, and nothing else: no node, no npm, no\n\
         Python, no shell. A project that reaches for a JavaScript library needs\n\
         npm, and says so itself when it does.\n",
        env!("CARGO_PKG_VERSION")
    )
}
