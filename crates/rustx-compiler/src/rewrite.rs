//! Turning a promoted local into a cell, and its uses with it.
//!
//! What the developer writes:
//!
//! ```ignore
//! let mut n = 0;
//! return <button onClick={|| n += 1}>{n}</button>;
//! ```
//!
//! What comes out: a cell identified by where that `let mut` sits, a
//! handler that owns a clone of the handle instead of borrowing it, and
//! `{n}` reading the cell. The developer writes no conversion, no
//! `move`, no `Rc`, and no `use_state`.
//!
//! Every edit is confined to the line it starts on, because the line map
//! of plan 2 has to keep holding: a rewrite that moved lines would put
//! every `rustc` error back where it was before that map existed.

use crate::error::CompileError;
use crate::promote::{CallKind, Component, MutationKind, analyse};
use crate::scan::Span;

/// One replacement, in offsets of the source being rewritten.
#[derive(Clone)]
struct Edit {
    span: Span,
    text: String,
}

/// Rewrite every component of a `.rsx` that has state.
///
/// Source in, source out: what comes back is still `.rsx`, with its JSX
/// untouched, so the rest of the pipeline runs on it unchanged.
pub fn promote_state(source: &str) -> Result<String, CompileError> {
    let components = analyse(source)?;
    let page_fns: Vec<String> = components
        .iter()
        .filter(|component| {
            component.returns_jsx.is_empty()
                && !component.promoted.is_empty()
                && !component.asynchronous
        })
        .map(|component| component.name.clone())
        .collect();
    PAGE_FNS.with(|held| *held.borrow_mut() = page_fns);
    for component in &components {
        let whole = component.asynchronous.then_some(component.body);
        for future in component.remote_regions.iter().chain(whole.iter()) {
            if let Some(call) = page_calls(source, *future)
                .into_iter()
                .find(|call| !call.statement)
            {
                let name = &source[call.name.start..call.name.end];
                return Err(CompileError::flagged(
                    call.name.start,
                    format!(
                        "`{name}` reaches a value of the page, and it is called here from \
                         an `async` block, which runs on another thread. The call is sent \
                         to the thread that draws and runs on the next frame, so it can only \
                         be a statement of its own -- `{name}(…);` -- and what it returns \
                         is not seen here. To use a result, compute it in the block, or \
                         write the value from the block itself."
                    ),
                )
                .resolve(source));
            }
        }
    }
    let mut edits = Vec::new();
    for component in &components {
        if component.asynchronous {
            edits.push(async_fn_edit(source, component));
        } else {
            edits.extend(edits_for(source, component));
        }
    }

    // A value declared at the top of the page becomes the type that
    // names it. There is nothing to store here — the value itself is
    // built on the first ask, in whichever component asks first — so
    // what is left behind is the name, as a type nobody else can spell.
    for declaration in crate::promote::shared_of(source) {
        let original = &source[declaration.declaration.start..declaration.declaration.end];
        edits.push(Edit {
            span: declaration.declaration,
            // Nothing is left behind: the value is built on the first ask,
            // by whichever component asks first, and found by the name
            // it was written with. What was a declaration is now the
            // blank line it occupied, so every line after it keeps its
            // number.
            text: pad_to(String::new(), original),
        });
        // And the doc comment that documented it, if there is one. The
        // declaration is gone, so `///` above the blank it left is a doc
        // comment on whatever comes next -- which is `fn Page`, three
        // blank lines further down, and `rustc` warns about exactly that
        // (`empty lines after doc comment`) in a file the developer
        // cannot edit. Demoted to a plain comment, on the same bytes:
        // `///` and `// ` are three characters either way, so no
        // position moves.
        for line in doc_lines_above(source, declaration.declaration.start) {
            edits.push(Edit {
                span: line,
                text: String::from("// "),
            });
        }
    }

    Ok(apply(source, edits))
}

/// The `///` of each doc-comment line immediately above `at`, innermost
/// first. Only the run that touches it: a doc comment two blank lines
/// up documents something else.
fn doc_lines_above(source: &str, at: usize) -> Vec<Span> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    let mut cursor = at;
    loop {
        // Back to the start of the line this is on, then to the line
        // before it.
        let start_of_line = source[..cursor].rfind('\n').map(|at| at + 1);
        let Some(line_start) = start_of_line else {
            return found;
        };
        if line_start == 0 {
            return found;
        }
        let Some(previous_end) = source[..line_start - 1].rfind('\n').map(|at| at + 1) else {
            return found;
        };
        let line = source[previous_end..line_start - 1].trim_start();
        let indent = source[previous_end..line_start - 1].len() - line.len();
        if !line.starts_with("///") {
            return found;
        }
        let begins = previous_end + indent;
        found.push(Span {
            start: begins,
            end: begins + 3,
        });
        cursor = begins;
        if bytes.get(cursor).is_none() {
            return found;
        }
    }
}

/// What a read of a promoted value becomes: `name.get()`, a copy, except in
/// `name.with(|value| …)`, which borrows. A list of a hundred data URLs looked
/// up once per row was copied whole a hundred times a render: `with` is how a
/// page reads without that copy, and `name.get().with(…)` did not compile.
fn read_text(source: &str, read: Span, name: &str) -> String {
    if source[read.end..].trim_start().starts_with(".with(") {
        name.to_string()
    } else {
        format!("{name}.get()")
    }
}

fn edits_for(source: &str, component: &Component) -> Vec<Edit> {
    let mut edits = Vec::new();

    for call in &component.calls {
        edits.push(call_edit(source, component, call));
    }

    for waited in &component.awaited {
        edits.extend(awaited_edits(source, waited));
    }

    // The work a handler starts is held here, so it stops with the component.
    if !component.handler_tasks.is_empty() {
        let (line, column) = line_and_column(source, component.body.start);
        edits.push(Edit {
            span: Span {
                start: component.body.start + 1,
                end: component.body.start + 1,
            },
            text: format!(
                " let __bag = rustx_dom::state::keep_at(rustx_dom::state::Slot {{ file: file!(), line: {line}u32, column: {column}u32 }}, rustx_engine::task::Bag::default);"
            ),
        });
    }

    // A `let mut` nothing writes to is left exactly as it was written —
    // there is no state to keep — but the warning it earns names a
    // generated file, so it is silenced where it is generated. On the
    // same line, like every other edit here, because the line map has to
    // keep holding.
    for declaration in &component.unwritten {
        edits.push(Edit {
            span: Span {
                start: declaration.start,
                end: declaration.start,
            },
            text: "#[allow(unused_mut)] ".to_string(),
        });
    }

    if component.promoted.is_empty() {
        return edits;
    }

    for promoted in &component.promoted {
        let (line, column) = line_and_column(source, promoted.declaration.start);
        let initializer = opening(source, promoted);
        // A value the page declared is found by the type that names it;
        // a value this component declared is found by the place it was
        // written. Everything after this line is the same rewrite.
        let text = if promoted.shared {
            // Nothing outside a `keep`, an `effect` or a `task` uses it,
            // and what is inside one reaches it by name. A binding here
            // would be a binding nobody reads.
            if promoted.reads.is_empty()
                && promoted.mutations.is_empty()
                && promoted.captures.is_empty()
            {
                continue;
            }
            // The same, for a value only a future writes: the future
            // builds its own handle before the block, so a binding out
            // here is one `rustc` would warn about in a generated file.
            // A capture written on the screen is a read out here, even
            // though it is written in prose: without this the binding
            // was skipped and the screen read a name nothing had bound.
            let inside_a_future = |span: Span| {
                component
                    .remote_regions
                    .iter()
                    .any(|region| contains(*region, span))
            };
            let only_in_a_future = promoted.reads.is_empty()
                && promoted.captures.iter().copied().all(inside_a_future)
                && promoted
                    .mutations
                    .iter()
                    .all(|mutation| inside_a_future(mutation.span));
            if only_in_a_future {
                continue;
            }
            format!(
                "let {name} = rustx_dom::store::shared(\"{name}\", {initializer});",
                name = promoted.name,
            )
        } else {
            format!(
                "let {name} = rustx_dom::state::cell(rustx_dom::state::Slot {{ \
                 file: file!(), line: {line}u32, column: {column}u32 }}, {initializer});",
                name = promoted.name,
            )
        };
        edits.push(Edit {
            span: promoted.declaration,
            text,
        });
    }

    // A handler is rewritten whole: its mutations and its reads are
    // inside it, so editing them separately would collide with the edit
    // that wraps it.
    for handler in handlers_of(component) {
        if let Some(edit) = rewrite_handler(source, component, handler) {
            edits.push(edit);
        }
    }

    // The inline captures of a format string, which are reads the
    // rewrite cannot see: they live inside a literal.
    for promoted in &component.promoted {
        for edit in capture_edits(source, &promoted.name, component.body) {
            // A handler and a `keep` / `effect` / `task` are each
            // rewritten whole, so a capture inside one is that
            // rewrite's business. Pushing it here as well put two
            // edits over the same bytes, and the second replaced a
            // range whose end had moved -- the block came out with the
            // tail of a line still in it.
            let elsewhere = handlers_of(component)
                .iter()
                .any(|handler| contains(*handler, edit.span))
                || component
                    .calls
                    .iter()
                    .any(|call| contains(call.span, edit.span));
            if !elsewhere {
                edits.push(edit);
            }
        }
    }

    // Reads outside every handler — the ones the screen shows — and the
    // writes beside them.
    //
    // A write outside every handler is a write in a plain function: the
    // `send()` an `onClick` calls, with the work in it. It is rewritten
    // exactly as a write inside a handler is, bounded by the function's
    // body instead of the handler's braces, because that is where its
    // right-hand side ends. Without this the write was left as the
    // developer wrote it, against a binding this pass had just turned
    // into a `Shared<T>` — and rustc answered "expected `Shared<bool>`,
    // found `bool`", or "no method named `push` found for struct
    // `Shared<T>`", about a generated file nobody had opened.
    //
    // The reads are gathered before a single write is rewritten, for the
    // reason a handler gathers them first: `journal.push(brouillon)` is
    // one statement with a write and a read in it, and two edits over
    // the same bytes would each overwrite the other.
    let handlers = handlers_of(component);
    let elsewhere = |span: Span| {
        handlers.iter().any(|handler| contains(*handler, span))
            // A `keep`, an `effect` and a `task` are each rewritten
            // whole, so a use inside one belongs to that rewrite.
            || component
                .calls
                .iter()
                .any(|call| contains(call.span, span))
    };

    let mut reads: Vec<(&str, Edit)> = Vec::new();
    for promoted in &component.promoted {
        for read in &promoted.reads {
            if elsewhere(*read) {
                continue;
            }
            reads.push((
                promoted.name.as_str(),
                Edit {
                    span: *read,
                    text: read_text(source, *read, &promoted.name),
                },
            ));
        }
    }

    for promoted in &component.promoted {
        for mutation in &promoted.mutations {
            if elsewhere(mutation.span) {
                continue;
            }
            let inside: Vec<Edit> = reads
                .iter()
                .map(|(_, read)| Edit {
                    span: read.span,
                    text: read.text.clone(),
                })
                .collect();
            let edit = rewrite_mutation(source, &promoted.name, mutation, component.body, &inside);
            // A read the write copied into its own replacement must not
            // also be edited on its own: two edits over the same bytes
            // each overwrite the other.
            reads.retain(|(_, read)| !contains(edit.span, read.span));
            edits.push(edit);
        }
    }

    // What is left is read on its own, and a read that opens a `let` and
    // has something called on it needs the clone bound first — see
    // `hoisted`. Decided here, after the writes have taken theirs, so no
    // binding is left behind for a read that no longer exists.
    for (name, read) in reads {
        edits.extend(final_read(source, name, read));
    }

    edits
}

/// `keep(EXPR)`, `effect(WATCHED, RUN)` and `task(WORK)`, each given the
/// place it was written at.
///
/// The developer writes `keep(Camera::open())`. The slot is what makes
/// the value the same value on the next render, and only the compiler
/// knows where the call sits — so the compiler is what says it, exactly
/// as it does for a promoted `let mut`.
///
/// `task` is the one that carries the whole idea: it becomes a *kept*
/// token. Nothing else ties the thread to the component — the token is a
/// value the component holds, so it is dropped at unmount, so the task
/// stops.
/// `let answer = work().await;` without the waiting.
///
/// Two edits, one at each end of the statement, and nothing in between:
/// the expression stays exactly where it was written, so a read of state
/// inside it is rewritten by the same pass that rewrites every other
/// read. What the ends become is an ask that is remembered and a render
/// that draws nothing until the answer is there.
fn awaited_edits(source: &str, waited: &crate::promote::Awaited) -> Vec<Edit> {
    let slot_at = |at: usize| {
        let (line, column) = line_and_column(source, at);
        format!("rustx_dom::state::Slot {{ file: file!(), line: {line}u32, column: {column}u32 }}")
    };
    // Two places, because one slot holds one type: the cell the answer
    // lands in, and the memory of having asked.
    let held = slot_at(waited.prefix.start);
    let asked = slot_at(waited.suffix.start);
    let bound = if waited.mutable {
        format!("mut {}", waited.name)
    } else {
        waited.name.clone()
    };
    // The type the developer wrote is kept, around the `Option` the cell
    // holds, so inference has no more to do than it had before.
    let annotation = match &waited.annotation {
        Some(written) => format!(": Option<{written}>"),
        None => String::new(),
    };
    // The future is built on the render thread -- which is what lets the
    // expression read a cell -- and awaited on the runtime's. What the
    // developer wrote after the `.await` goes with it, because the
    // answer it works on only exists there.
    let tail = source[waited.suffix.start + ".await".len()..waited.suffix.end]
        .trim_end()
        .trim_end_matches(';');
    // The binding and the block exist for the tail: a
    // `.unwrap_or_default()` written after the `.await` runs on the
    // answer, over there, so it needs a future to be awaited inside.
    // With nothing written after the `.await` there is no tail to run
    // and the expression already *is* the future the runtime wants --
    // and `|| { let __work = e; async move { __work.await } }` is `|| e`
    // twice over, which clippy says twice over
    // (`redundant_async_block`, then `let_and_return`) about a file the
    // developer cannot edit.
    let binding = if tail.is_empty() { "" } else { "let __work = " };
    let opening = format!(
        "let Some({bound}){annotation} = rustx_engine::task::awaited( \
         {held}, {asked}, &rustx_engine::router::current(), \
         || {{ {binding}"
    );
    let closing = if tail.is_empty() {
        String::from(" }) else { return Element::Empty; };")
    } else {
        format!("; async move {{ __work.await{tail} }} }}) else {{ return Element::Empty; }};")
    };
    vec![
        Edit {
            span: waited.prefix,
            text: pad_to(opening, &source[waited.prefix.start..waited.prefix.end]),
        },
        Edit {
            span: waited.suffix,
            text: pad_to(closing, &source[waited.suffix.start..waited.suffix.end]),
        },
    ]
}

fn call_edit(source: &str, component: &Component, call: &crate::promote::Call) -> Edit {
    let (line, column) = line_and_column(source, call.span.start);
    let slot =
        format!("rustx_dom::state::Slot {{ file: file!(), line: {line}u32, column: {column}u32 }}");
    // A shared value written inside these arguments is reached by its
    // name, not by a handle: this code runs later, and on another
    // thread for a task, where a handle could not go. A future does not
    // want this rewrite -- it builds its own, through handles -- so the
    // pass is asked for, not done in advance.
    let patched = || patched_arguments(source, component, call);

    let text = match call.kind {
        CallKind::Keep => {
            let patched = patched();
            format!("rustx_dom::state::keep_at({slot}, || {})", patched.trim())
        }
        // A closure is a thread, an `async` block is a future, and the
        // first word of the argument is what says which. A future needs
        // its handles built before it, so it has a shape of its own.
        CallKind::Task
            if crate::promote::is_a_future(
                source[call.arguments.start..call.arguments.end].trim(),
            ) =>
        {
            future_task(source, component, call, &slot)
        }
        // A bare `async { … }`: already a future, by the only word that
        // could have made it one.
        CallKind::Async => future_task(source, component, call, &slot),
        CallKind::Task => {
            let patched = patched();
            format!(
                "rustx_dom::state::keep_at({slot}, || rustx_engine::task::spawn({}))",
                patched.trim()
            )
        }
        CallKind::Effect => {
            let patched = patched();
            let (watched, run) = split_first_argument(patched.trim());
            format!("rustx_dom::state::effect_at({slot}, {watched}, {run})")
        }
    };

    // What rustfmt does to a long argument puts the call across several
    // lines, and the replacement is one line. Plan 2's position map
    // rests on the line count, so the newlines the arguments had are
    // given back at the end of the call — after the closing bracket,
    // where they change nothing but the line numbering they preserve.
    let original = &source[call.span.start..call.span.end];
    let text = pad_to(text, original);

    Edit {
        span: call.span,
        text,
    }
}

/// `task(async { … })`, with its writes turned into remote writes.
///
/// Two halves. Before the block, on the render thread, a handle per
/// value the block writes — that is the only place a handle can be
/// built, because the cell and the store live here. Inside the block,
/// `n += 1` becomes `n.update(|__v| *__v += 1)`, which is the same shape
/// a handler gets; `Remote` answers to the same two names as `State` on
/// purpose, so the rewrite of a write does not have to know where it is.
fn future_task(
    source: &str,
    component: &Component,
    call: &crate::promote::Call,
    slot: &str,
) -> String {
    let (preamble, arguments, _) = future_parts(source, component, call.arguments);
    // The token every handle in the preamble shares with the `Task`.
    // Dropping the token cancels it, so a write this future had already
    // posted is refused rather than applied to the page that came next
    // -- the only thing that stops it for a value found by a name,
    // because a name outlives every page.
    format!(
        "rustx_dom::state::keep_at({slot}, || {{          let __cancel = rustx_dom::state::Cancel::new(); {preamble}         rustx_engine::task::spawn_future_until(__cancel, {arguments}) }})"
    )
}

/// The body of an `async fn` beside the page that reaches a page value.
///
/// The function runs on the runtime, and the page's values live on the
/// thread that draws, which is the only place a handle to one can be made.
/// So the body first asks that thread for the handles (`task::on_page`,
/// at the top of the next frame), then runs as the `async` block of a
/// component does: a read goes to where the value is, a write posts.
fn async_fn_edit(source: &str, component: &Component) -> Edit {
    let body = component.body;
    let inner = Span {
        start: body.start + 1,
        end: body.end - 1,
    };
    let (preamble, rewritten, _) = future_parts(source, component, inner);
    // Every handle the preamble binds, handed back as one tuple.
    let names: Vec<&str> = preamble
        .split("; ")
        .filter_map(|statement| statement.trim().strip_prefix("let "))
        .filter_map(|rest| rest.split(" = ").next())
        .collect();
    let tuple = format!("({},)", names.join(", "));
    let text = format!(
        "{{ let {tuple} = rustx_engine::task::on_page(move |__cancel: &rustx_dom::state::Cancel| \
         {{ let __cancel = __cancel.clone(); {preamble}{tuple} }}).await; {rewritten} }}"
    );
    Edit {
        span: body,
        text: pad_to(text, &source[body.start..body.end]),
    }
}

/// What a future needs around it: the handles it writes through (built before
/// it, on the thread that draws), its own text with the writes turned into
/// remote writes, and the names of the component's own values it uses.
fn future_parts(source: &str, component: &Component, span: Span) -> (String, String, Vec<String>) {
    let text = &source[span.start..span.end];
    let mut used: Vec<String> = Vec::new();
    let mut preamble = String::new();
    // Every read and every capture of every value, gathered before a
    // single write is rewritten. A write's right-hand side may name
    // another page value — `vus = lancements;` — and that read belongs
    // to the write's own text: rewritten on its own, it was applied
    // after the write instead of inside it, and what reached rustc was
    // `vus.set(lancements).get()`.
    let mut reads_and_captures: Vec<Edit> = Vec::new();
    let mut writes: Vec<(&str, crate::promote::Mutation)> = Vec::new();
    let mut edits = Vec::new();

    for promoted in &component.promoted {
        let (reads, mutations) = crate::promote::uses_in(source, &promoted.name, span, true);
        // The inline captures of a format string count as reads here
        // too: a loop that writes a file writes `format!("clics:
        // {clics}")`, and that is the line this whole mechanism exists
        // for.
        let captures = capture_edits(source, &promoted.name, span);
        // A value the block never names needs no handle, and a handle
        // per page value would be a line of preamble for nothing.
        if reads.is_empty() && mutations.is_empty() && captures.is_empty() {
            continue;
        }
        let name = promoted.name.as_str();
        // A read goes to where the value is; a write still posts. The
        // handle that can do both is asked for only when the block
        // actually reads, so a block that only writes keeps the handle
        // it has always had — and the stricter bound it does not need.
        let reaching = !reads.is_empty() || !captures.is_empty();
        let read_edits: Vec<Edit> = reads
            .iter()
            .map(|read| Edit {
                span: *read,
                text: format!("{name}.get()"),
            })
            .collect();
        let handle = if reaching {
            "reach_until"
        } else {
            "remote_until"
        };
        // A value the page declared is found by its name, wherever the
        // component is; a value this component declared is already bound
        // above, as a cell.
        if promoted.shared {
            let initializer = opening(source, promoted);
            preamble.push_str(&format!(
                "let {name} = rustx_dom::store::shared(\"{name}\", {initializer})\
                 .{handle}(&__cancel); "
            ));
        } else {
            preamble.push_str(&format!("let {name} = {name}.{handle}(&__cancel); "));
            used.push(name.to_string());
        }
        reads_and_captures.extend(read_edits);
        reads_and_captures.extend(captures);
        for mutation in mutations {
            writes.push((name, mutation));
        }
    }

    // The writes first, each with every read in hand; then the reads
    // and captures the writes did not swallow.
    let mut swallowed: Vec<Span> = Vec::new();
    for (name, mutation) in &writes {
        let edit = rewrite_mutation_for(
            source,
            name,
            mutation,
            span,
            &reads_and_captures,
            Owning::Moved,
        );
        swallowed.push(edit.span);
        edits.push(edit);
    }
    edits.extend(
        reads_and_captures
            .into_iter()
            .filter(|edit| !swallowed.iter().any(|write| contains(*write, edit.span))),
    );

    let calls = page_calls(source, span);
    if !calls.is_empty() {
        preamble.push_str("let __page = rustx_dom::state::page_until(&__cancel); ");
    }
    for call in calls {
        let name = &source[call.name.start..call.name.end];
        if call.arguments == 0 {
            edits.push(Edit {
                span: Span {
                    start: call.name.start,
                    end: call.close + 1,
                },
                text: format!("__page.run(move || {name}())"),
            });
            continue;
        }
        // The arguments are evaluated here, in the block, where they were
        // written; only the call itself travels.
        let fields: Vec<String> = (0..call.arguments)
            .map(|index| format!("__args.{index}"))
            .collect();
        edits.push(Edit {
            span: Span {
                start: call.name.start,
                end: call.open + 1,
            },
            text: String::from("{ let __args = ("),
        });
        edits.push(Edit {
            span: Span {
                start: call.close,
                end: call.close + 1,
            },
            text: format!(",); __page.run(move || {name}({})) }}", fields.join(", ")),
        });
    }

    let arguments = apply_relative(text, span.start, edits);
    (preamble, arguments.trim().to_string(), used)
}

thread_local! {
    /// The plain `fn`s of the page being rewritten that reach one of its
    /// values (see `promote_state`).
    static PAGE_FNS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A call, inside a future, to a plain `fn` of the page that reaches a
/// page value.
struct PageCall {
    name: Span,
    open: usize,
    close: usize,
    arguments: usize,
    /// Written as a statement, `f(…);` or a `match` arm, so nothing reads
    /// what it returns.
    statement: bool,
}

/// Such a `fn` binds the page's values where it runs, and in a future that
/// is a runtime worker, with a second, empty set of them: its writes were
/// lost without a word. So the call is posted to the thread that draws.
// shortcut: direct calls only -- a fn that reaches a page value through
// another fn is not seen; follow the calls when a page needs it.
fn page_calls(source: &str, future: Span) -> Vec<PageCall> {
    let names = PAGE_FNS.with(|held| held.borrow().clone());
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    for name in &names {
        for word in crate::promote::words_in(source, name, future) {
            if word.start > 0 && matches!(bytes[word.start - 1], b'.' | b':') {
                continue;
            }
            let open = skip_spaces(bytes, word.end);
            if bytes.get(open) != Some(&b'(') {
                continue;
            }
            let Some((_, arguments, tail)) = arguments_of(&source[word.start..future.end]) else {
                continue;
            };
            let close = future.end - tail.len() - 1;
            let before = source[..word.start].trim_end();
            let after = source[close + 1..].trim_start();
            let statement = (after.starts_with(';') && !before.ends_with(is_operator))
                || (before.ends_with("=>") && (after.starts_with(',') || after.starts_with('}')));
            found.push(PageCall {
                name: word,
                open,
                close,
                arguments: arguments.len(),
                statement,
            });
        }
    }
    found.sort_by_key(|call| call.name.start);
    found
}

fn is_operator(last: char) -> bool {
    "=(,+-*/%&|!<>[:?^".contains(last)
}

/// The arguments of a method call, as the text between its parentheses
/// split at the commas that belong to it.
///
/// Depth-aware, so `insert(k, f(a, b))` is two arguments and not three,
/// and quote-aware, so a comma inside a string is not a separator.
fn arguments_of(call: &str) -> Option<(&str, Vec<&str>, &str)> {
    let open = call.find('(')?;
    let bytes = call.as_bytes();
    let mut depth = 0usize;
    let mut inside: Option<u8> = None;
    let mut escaped = false;
    let mut close = None;
    let mut commas = Vec::new();
    for (index, byte) in bytes.iter().enumerate().skip(open) {
        if escaped {
            escaped = false;
            continue;
        }
        match (inside, byte) {
            (Some(_), b'\\') => escaped = true,
            (Some(quote), byte) if *byte == quote => inside = None,
            (Some(_), _) => {}
            (None, b'"') => inside = Some(b'"'),
            (None, b'\'') => inside = Some(b'\''),
            (None, b'(' | b'[' | b'{') => depth += 1,
            (None, b')' | b']' | b'}') => {
                depth -= 1;
                if depth == 0 {
                    close = Some(index);
                    break;
                }
            }
            (None, b',') if depth == 1 => commas.push(index),
            (None, _) => {}
        }
    }
    let close = close?;
    let mut arguments = Vec::new();
    let mut from = open + 1;
    for comma in commas {
        arguments.push(call[from..comma].trim());
        from = comma + 1;
    }
    let last = call[from..close].trim();
    if !last.is_empty() || !arguments.is_empty() {
        arguments.push(last);
    }
    Some((&call[..open], arguments, &call[close + 1..]))
}

/// A method write whose arguments are evaluated before the closure.
///
/// `rows.push(r.clone())` becomes
/// `{ let __a0 = r.clone(); rows.update(move |__v| { __v.push(__a0); }) }`
/// rather than `rows.update(move |__v| { __v.push(r.clone()); })`. Both are
/// `Send + 'static`, and only the first leaves `r` usable on the line
/// after: a `move` closure takes ownership of everything the expression
/// mentions, and the error it produced named a generated file for code
/// that would have compiled against a plain local.
///
/// One line, because plan 2's position map rests on the line count — a
/// braced block keeps it.
fn moved_method(name: &str, call: &str) -> Option<String> {
    let (before, arguments, after) = arguments_of(call)?;
    let mut bound = String::new();
    let mut passed = Vec::new();
    for (at, argument) in arguments.iter().enumerate() {
        if argument.is_empty() {
            continue;
        }
        bound.push_str(&format!("let __a{at} = {argument}; "));
        passed.push(format!("__a{at}"));
    }
    Some(format!(
        "{{ {bound}{name}.update(move |__v| {{ __v{before}({}){after}; }}) }}",
        passed.join(", ")
    ))
}
/// `text`, with as many trailing newlines as `original` has.
fn pad_to(text: String, original: &str) -> String {
    let wanted = original.matches('\n').count();
    let have = text.matches('\n').count();
    let mut text = text;
    for _ in have..wanted {
        text.push('\n');
    }
    text
}

/// `effect`'s two arguments, split at the comma between them.
///
/// The comma has to be the one at the top level: what is watched can be
/// a call or a tuple with commas of its own.
fn split_first_argument(arguments: &str) -> (&str, &str) {
    let bytes = arguments.as_bytes();
    let mut depth = 0_i32;
    let mut index = 0;

    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                index = crate::scan::skip_string(arguments, index).unwrap_or(index + 1);
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                return (arguments[..index].trim(), arguments[index + 1..].trim());
            }
            _ => {}
        }
        index += 1;
    }

    // One argument where two were expected. Leaving it as written puts
    // the complaint where the developer can act on it — `rustc` naming
    // the line — rather than inventing a second argument here.
    (arguments.trim(), "")
}

/// The `{…}` of every handler that touches a promoted local.
/// Every handler that touches a page value at all -- written, read, or
/// named inside a format string.
///
/// A read counts, and that was the bug: this used to collect the
/// handlers that hold a *mutation*, so a handler that only reads was
/// never rewritten and never got the `let n = n.clone();` that makes it
/// own its handle. One such handler compiled by luck; two did not, and
/// the second was `use of moved value` in a file the developer has
/// never opened:
///
/// ```text
/// <button onClick={move |_| show(names.len())}>a</button>
/// <button onClick={move |_| show(names.len() + 1)}>b</button>
/// ```
///
/// Both of those are ordinary, and the page was accepted and then
/// refused by rustc.
fn handlers_of(component: &Component) -> Vec<Span> {
    let mut spans: Vec<Span> = component
        .promoted
        .iter()
        .flat_map(|promoted| {
            promoted
                .mutations
                .iter()
                .map(|mutation| mutation.span)
                .chain(promoted.reads.iter().copied())
                .chain(promoted.captures.iter().copied())
        })
        .chain(component.handler_tasks.iter().map(|call| call.span))
        .filter_map(|span| component.handler_around(span))
        .collect();
    spans.sort_by_key(|span| span.start);
    spans.dedup_by_key(|span| span.start);
    spans
}

/// `{|| n += 1}` → `{{ let n = n.clone(); move |_| n.update(|v| *v += 1) }}`
fn rewrite_handler(source: &str, component: &Component, handler: Span) -> Option<Edit> {
    let inner = Span {
        start: handler.start + 1,
        end: handler.end - 1,
    };
    let text = &source[inner.start..inner.end];

    // The closure's parameter list. `onClick={|| …}` is the shape the
    // design document asks for, and a handler is handed an event, so a
    // closure that takes none is given one it ignores. That is the one
    // place the compiler touches a closure's own syntax, and it is the
    // difference between the document's example compiling and not.
    let bars = text.find('|')?;
    let after_params = text[bars + 1..].find('|')? + bars + 2;
    let params = text[bars..after_params].trim();
    let params = if params == "||" { "|_|" } else { params };

    let mut body = String::from(&text[after_params..]);
    let mut inner_edits = Vec::new();
    let mut captured: Vec<&str> = Vec::new();

    // A `task(async …)` written in the handler: started when the handler runs,
    // held by the component. What it uses is its own rewrite's business, so
    // the handler's pass leaves its bytes alone.
    let tasks: Vec<&crate::promote::Call> = component
        .handler_tasks
        .iter()
        .filter(|call| contains(handler, call.span))
        .collect();
    let in_a_task = |span: Span| tasks.iter().any(|call| contains(call.span, span));
    let mut task_names: Vec<String> = Vec::new();
    for call in &tasks {
        let (preamble, arguments, used) = future_parts(source, component, call.arguments);
        task_names.extend(used);
        inner_edits.push(Edit {
            span: call.span,
            text: format!(
                "{{ let __cancel = rustx_dom::state::Cancel::new(); {preamble}                 __bag.with(|bag| bag.hold(rustx_engine::task::spawn_future_until(__cancel, {arguments}))); }}"
            ),
        });
    }

    // Reads are gathered first, because a mutation's replacement copies
    // its own right-hand side out of the source and any read inside it
    // has to be applied to that copy. `n = n + 1` is one statement with
    // both: applying two edits over the same bytes would have each
    // overwrite the other and produce something that is not Rust.
    let mut reads: Vec<(&str, Edit)> = Vec::new();
    for promoted in &component.promoted {
        for read in &promoted.reads {
            if contains(handler, *read) && !in_a_task(*read) {
                reads.push((
                    promoted.name.as_str(),
                    Edit {
                        span: *read,
                        text: read_text(source, *read, &promoted.name),
                    },
                ));
            }
        }
    }

    for promoted in &component.promoted {
        let mut touched = false;
        for mutation in &promoted.mutations {
            if !contains(handler, mutation.span) || in_a_task(mutation.span) {
                continue;
            }
            touched = true;
            let inside: Vec<Edit> = reads
                .iter()
                .map(|(_, read)| Edit {
                    span: read.span,
                    text: read.text.clone(),
                })
                .collect();
            let edit = rewrite_mutation(source, promoted.name.as_str(), mutation, handler, &inside);
            reads.retain(|(_, read)| !contains(edit.span, read.span));
            inner_edits.push(edit);
        }
        if !touched && promoted.reads.iter().any(|read| contains(handler, *read)) {
            touched = true;
        }
        // A value only a task writes still has to be owned by the handler: the
        // task's handles are made from it.
        if task_names.iter().any(|name| name == &promoted.name) {
            touched = true;
        }
        if touched {
            captured.push(promoted.name.as_str());
        }
    }
    // A handler body is a block like any other, so a `let` in one that
    // borrows out of a page value needs the clone bound first, exactly
    // as it does out in the function — see `hoisted`.
    for (name, read) in reads {
        inner_edits.extend(final_read(source, name, read));
    }

    // And the captures of a format string written inside the handler,
    // which are reads too — just ones written in prose.
    for promoted in &component.promoted {
        let theirs: Vec<Edit> = capture_edits(source, &promoted.name, handler)
            .into_iter()
            .filter(|edit| !in_a_task(edit.span))
            .collect();
        if theirs.is_empty() {
            continue;
        }
        if !captured.contains(&promoted.name.as_str()) {
            captured.push(promoted.name.as_str());
        }
        inner_edits.extend(theirs);
    }

    if captured.is_empty() && tasks.is_empty() {
        return None;
    }

    // The edits are in source offsets; the body starts partway in.
    let body_start = inner.start + after_params;
    inner_edits.retain(|edit| edit.span.start >= body_start);
    body = apply_relative(&body, body_start, inner_edits);
    // A `move` closure inside the handler (a callback handed to
    // `menu::show`, a timer) would move the handler's own handle out of it,
    // and a handler is called more than once: it gets clones of its own.
    body = clone_into_nested_moves(&body, &captured);

    // A handler outlives the render that built it, so it owns clones of
    // the handles rather than borrowing the locals.
    let mut clones: String = captured
        .iter()
        .map(|name| format!("let {name} = {name}.clone(); "))
        .collect();
    if !tasks.is_empty() {
        clones.push_str("let __bag = __bag.clone(); ");
    }

    Some(Edit {
        span: handler,
        text: format!("{{{{ {clones}move {params}{body} }}}}"),
    })
}

/// Each `move |…|` closure in `body` that names one of `names` is given its
/// own clones: `move |id| n.set(id)` → `{ let n = n.clone(); move |id| n.set(id) }`.
/// A `move |` written inside a string or a comment is not a closure: the
/// search reads the body with those blanked. From the end back, so each edit
/// leaves the offsets before it as they were.
fn clone_into_nested_moves(body: &str, names: &[&str]) -> String {
    let code = crate::promote::blank_literals(body);
    let mut out = body.to_string();
    let mut limit = out.len();
    while let Some(start) = [code[..limit].rfind("move |"), code[..limit].rfind("move||")]
        .into_iter()
        .flatten()
        .max()
    {
        limit = start;
        let word_before = start > 0 && {
            let b = out.as_bytes()[start - 1];
            b.is_ascii_alphanumeric() || b == b'_'
        };
        if word_before {
            continue;
        }
        let Some(end) = closure_end(&out, start + "move ".len()) else {
            continue;
        };
        let text = &out[start..end];
        let used: String = names
            .iter()
            .filter(|name| mentions(text, name))
            .map(|name| format!("let {name} = {name}.clone(); "))
            .collect();
        if used.is_empty() {
            continue;
        }
        let wrapped = format!("{{ {used}{text} }}");
        out.replace_range(start..end, &wrapped);
    }
    out
}

/// Where the closure whose `|params|` start at `bars` ends: after its block,
/// or at the `,` `)` `]` `}` `;` that ends its expression.
fn closure_end(text: &str, bars: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = bars;
    if text[at..].starts_with("||") {
        at += 2;
    } else {
        at += 1 + text[at + 1..].find('|')? + 1;
    }
    let mut depth = 0i32;
    let mut in_string = false;
    while at < bytes.len() {
        let b = bytes[at];
        if in_string {
            if b == b'\\' {
                at += 1;
            } else if b == b'"' {
                in_string = false;
            }
        } else {
            match b {
                b'"' => in_string = true,
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' if depth == 0 => return Some(at),
                b')' | b']' | b'}' => depth -= 1,
                b',' | b';' if depth == 0 => return Some(at),
                _ => {}
            }
        }
        at += 1;
    }
    Some(bytes.len())
}

/// `name` as a whole word in `text`.
fn mentions(text: &str, name: &str) -> bool {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    text.match_indices(name).any(|(at, _)| {
        let before = at == 0 || !word(text.as_bytes()[at - 1]);
        let after = text
            .as_bytes()
            .get(at + name.len())
            .is_none_or(|b| !word(*b));
        before && after
    })
}

/// The end of the field path that follows a read: `store.cmd.len()` reads the field
/// `.cmd` of `store` and then calls `len` on it, so the path is `.cmd`.
///
/// A name followed by `(` is a method, and so is one followed by `::` (a turbofish):
/// the path stops before it. A tuple field (`.0`) is a field.
fn field_path_end(source: &str, read: Span) -> usize {
    let bytes = source.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut end = read.end;
    while bytes.get(end) == Some(&b'.') {
        let mut at = end + 1;
        while bytes.get(at).is_some_and(|b| word(*b)) {
            at += 1;
        }
        if at == end + 1 || bytes.get(at) == Some(&b'(') || source[at..].starts_with("::") {
            break;
        }
        end = at;
    }
    end
}

/// Names of methods that take `&mut self`, found in the application's own source (see
/// `build::mutating_methods`). A page value's method is called through the cell when it is
/// one of these: `let outcome = store.exec(line)` cannot be a call on a copy, because the
/// change would land on the copy and be lost.
static MUTATING: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Tell the rewrite which methods mutate. Names only ever accumulate.
pub fn declare_mutating(names: impl IntoIterator<Item = String>) {
    if let Ok(mut held) = MUTATING.lock() {
        held.extend(names);
    }
}

/// The names declared so far, one per line: part of what a page's
/// translation depends on (`build`'s cache key).
pub(crate) fn mutating_declared() -> String {
    MUTATING
        .lock()
        .map(|held| held.iter().map(|n| format!("{n}\n")).collect())
        .unwrap_or_default()
}

fn is_mutating(name: &str) -> bool {
    MUTATING.lock().is_ok_and(|held| held.contains(name))
}

/// `.method(` right after a read, and the end of that call's closing parenthesis.
fn mutating_call(source: &str, read: Span) -> Option<usize> {
    let bytes = source.as_bytes();
    if bytes.get(read.end) != Some(&b'.') {
        return None;
    }
    let mut at = read.end + 1;
    while bytes
        .get(at)
        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        at += 1;
    }
    if at == read.end + 1 || bytes.get(at) != Some(&b'(') || !is_mutating(&source[read.end + 1..at])
    {
        return None;
    }
    let mut depth = 0_i32;
    let mut index = at;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                index = crate::scan::skip_string(source, index).unwrap_or(index + 1);
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// A read of a page value as it is finally written: the whole value when the read is
/// the value, and only the field when it is `value.field`.
///
/// `store.wlevel` used to become `store.get().wlevel`, which copies the whole struct to
/// read one number: a page that reads a field 150 times copied the state 150 times.
/// `store.with(|__s| __s.wlevel.clone())` copies the field. A state that is a struct is
/// `Clone` (it had to be, for `get`), so all its fields are.
fn final_read(source: &str, name: &str, read: Edit) -> Vec<Edit> {
    if let Some(call_end) = mutating_call(source, read.span) {
        return vec![
            Edit {
                span: read.span,
                text: format!("{name}.update_with(|__v| __v"),
            },
            Edit {
                span: Span {
                    start: call_end,
                    end: call_end,
                },
                text: ")".into(),
            },
        ];
    }
    let end = field_path_end(source, read.span);
    let span = Span {
        start: read.span.start,
        end,
    };
    let value = if end > read.span.end {
        format!(
            "{name}.with(|__s| __s{}.clone())",
            &source[read.span.end..end]
        )
    } else {
        read.text.clone()
    };
    match hoisted(source, &value, span) {
        Some((hoist, bound)) => vec![hoist, Edit { span, text: bound }],
        None => vec![Edit { span, text: value }],
    }
}

/// What a read becomes when it opens a `let`, and what has to be bound
/// before that `let` for it to compile.
///
/// `get()` hands back the value, not a borrow of it, so a read is a
/// temporary — and `let agent = agents.get(0);` becomes
/// `let agent = agents.get().get(0);`, which borrows a temporary that
/// dies at the end of that very statement. rustc's answer, "temporary
/// value dropped while borrowed", named a generated file, and the only
/// `let` binding it could suggest was one the developer could not write
/// because the line it named was not theirs.
///
/// So the compiler writes it: the clone is bound first, under a name
/// nobody can spell, and the `let` reads that binding instead. Both on
/// the one line the `let` already occupied, because plan 2's position
/// map rests on the line count.
///
/// Only when the read *opens* the initializer and something is called on
/// it. Anywhere else it is an owned value used as an owned value, which
/// has always been fine; and opening the initializer is what makes
/// hoisting it change nothing — the expression was going to be evaluated
/// first in any case.
fn hoisted(source: &str, value: &str, read: Span) -> Option<(Edit, String)> {
    let bytes = source.as_bytes();
    // Something is called on the value, or read out of it. A read with
    // nothing after it is the value itself and needs no binding.
    if bytes.get(read.end) != Some(&b'.') {
        return None;
    }

    // Back over the whitespace to the `=` this initializer hangs off.
    let mut at = read.start;
    while at > 0 && bytes[at - 1].is_ascii_whitespace() && bytes[at - 1] != b'\n' {
        at -= 1;
    }
    if at == 0 || bytes[at - 1] != b'=' {
        return None;
    }
    // `==`, `>=`, `<=`, `!=`: a comparison, not a binding.
    let equals = at - 1;
    if equals > 0 && matches!(bytes[equals - 1], b'=' | b'!' | b'<' | b'>') {
        return None;
    }

    // And back over the pattern this `=` binds, as far as the statement
    // it belongs to begins — a `;`, a brace, a newline — and then the
    // first word of what was walked over has to be `let`. Anything else
    // (`self.field = …`, a struct literal's `field: value`) is not a
    // binding and gets nothing.
    let mut at = equals;
    while at > 0 && is_pattern_byte(bytes[at - 1]) {
        at -= 1;
    }
    let head = &source[at..equals];
    if !head.trim_start().starts_with("let ") {
        return None;
    }
    let at = at + (head.len() - head.trim_start().len());
    // The `let` has to be on the line the read is on: a hoist onto
    // another line would move every line below it away from plan 2's
    // position map.
    if source[at..read.start].contains('\n') {
        return None;
    }

    let bound = format!("__r{}", read.start);
    Some((
        Edit {
            span: Span { start: at, end: at },
            text: format!("let {bound} = {value}; "),
        },
        bound,
    ))
}

/// A byte that may appear in the pattern and type of a `let`.
///
/// `mut rows`, `row: Option<&Row>`, `[first, ..]`. A bracket is left
/// out on purpose — `(`, `)`, `{`, `}` and `;` all end the walk, so it
/// stops at whatever statement came before instead of running into a
/// call's arguments. A destructuring `let (a, b) = …` therefore gets no
/// binding, which is the conservative half of the answer: the read is
/// left exactly as it was before.
fn is_pattern_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'_' | b':' | b'<' | b'>' | b',' | b'&' | b'\'' | b'[' | b']' | b' ' | b'\t'
        )
}

fn rewrite_mutation(
    source: &str,
    name: &str,
    mutation: &crate::promote::Mutation,
    handler: Span,
    reads: &[Edit],
) -> Edit {
    rewrite_mutation_for(source, name, mutation, handler, reads, Owning::Borrowed)
}

/// Does the closure a write becomes own what it captures?
///
/// A handler runs on the thread that made it and may borrow what is
/// around it. A write posted from a future is a `FnOnce + Send +
/// 'static` that the frame runs later, so it owns everything it was
/// given — without this, `rows.push(step)` in an `async` block was a
/// closure borrowing a loop variable, and the error named a file the
/// developer had never opened.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Owning {
    Borrowed,
    Moved,
}

/// Does the text read the page value `name` (as the rewrite writes a read: `name.get()`)?
fn reads_it(text: &str, name: &str) -> bool {
    text.contains(&format!("{name}.get()"))
}

fn rewrite_mutation_for(
    source: &str,
    name: &str,
    mutation: &crate::promote::Mutation,
    handler: Span,
    reads: &[Edit],
    owning: Owning,
) -> Edit {
    let bytes = source.as_bytes();
    let after = skip_spaces(bytes, mutation.span.end);

    match mutation.kind {
        MutationKind::Assign => {
            let value = expression_after(source, after + 1, handler);
            Edit {
                span: Span {
                    start: mutation.span.start,
                    end: value.end,
                },
                text: format!("{name}.set({})", read_patched(source, value, reads)),
            }
        }
        MutationKind::Compound => {
            let operator_end = operator_end(bytes, after);
            let operator = &source[after..operator_end];
            let value = expression_after(source, operator_end, handler);
            Edit {
                span: Span {
                    start: mutation.span.start,
                    end: value.end,
                },
                text: match owning {
                    // The right-hand side first when it reads this very value: inside `update` the
                    // cell is borrowed for writing, and a `get()` in there panics ("already borrowed").
                    Owning::Borrowed if reads_it(&read_patched(source, value, reads), name) => {
                        format!(
                            "{{ let __a0 = {}; {name}.update(|__v| *__v {operator} __a0) }}",
                            read_patched(source, value, reads)
                        )
                    }
                    Owning::Borrowed => format!(
                        "{name}.update(|__v| *__v {operator} {})",
                        read_patched(source, value, reads)
                    ),
                    // The right-hand side first, so the closure owns a
                    // binding and not everything the expression named.
                    Owning::Moved => format!(
                        "{{ let __a0 = {}; {name}.update(move |__v| *__v {operator} __a0) }}",
                        read_patched(source, value, reads)
                    ),
                },
            }
        }
        MutationKind::Method => {
            let call = expression_after(source, mutation.span.end, handler);
            Edit {
                span: Span {
                    start: mutation.span.start,
                    end: call.end,
                },
                text: {
                    let patched = read_patched(source, call, reads);
                    match owning {
                        // `store.open = !store.open`: the read of `store` inside `update` would panic
                        // ("already borrowed"), so it reads a snapshot taken just before.
                        Owning::Borrowed if reads_it(&patched, name) => format!(
                            "{{ let __r = {name}.get(); {name}.update(|__v| {{ __v{}; }}) }}",
                            patched.replace(&format!("{name}.get()"), "__r")
                        ),
                        Owning::Borrowed => format!("{name}.update(|__v| {{ __v{patched}; }})"),
                        Owning::Moved => moved_method(name, &patched).unwrap_or_else(|| {
                            // Not a call this can take apart — then the
                            // blunt form, which is what it was before.
                            format!("{name}.update(move |__v| {{ __v{patched}; }})")
                        }),
                    }
                },
            }
        }
    }
}

/// How far an assignment's right-hand side runs.
///
/// To the `;` that ends the statement, or to the end of the closure's
/// body when there is none — `|| n += 1` has no semicolon at all. Two
/// things make this less obvious than it looks: a value can be a
/// `match` with braces and arms in it, so braces have to nest rather
/// than terminate; and the expression can sit inside a call the closure
/// did not open, as in `for_each(|x| n += x)`, so a closing bracket
/// that would take the depth below zero is the end too.
fn expression_after(source: &str, from: usize, handler: Span) -> Span {
    let bytes = source.as_bytes();
    let mut depth = 0_i32;
    let mut index = from;
    let limit = handler.end - 1;

    while index < limit {
        match bytes[index] {
            b'"' => {
                index = crate::scan::skip_string(source, index).unwrap_or(index + 1);
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            // Past our own nesting: this bracket belongs to whoever
            // called us, and the expression stopped before it.
            b')' | b']' | b'}' if depth == 0 => break,
            b')' | b']' | b'}' => depth -= 1,
            b';' if depth == 0 => break,
            // A comma out here separates things rather than belonging to
            // one: the arms of a `match`, the arguments of a call. A
            // comma *inside* the value — `vec![1, 2]`, `(a, b)`,
            // `Foo { a: 1, b: 2 }` — is behind a bracket and so at a
            // depth of its own. Reading past this one turned
            // `0 => dit = String::new(), _ => …` into
            // `dit.set(String::new(), _ => …)`, and the developer was
            // told their correct line did not parse.
            b',' if depth == 0 => break,
            _ => {}
        }
        index += 1;
    }
    Span {
        start: from,
        end: index,
    }
}

/// What `format!("clics: {clics}")` needs for `clics` to be the value
/// and not the handle.
///
/// Rust 2021 reads an inline capture from the environment, and the
/// environment holds a cell: the capture is inside a string literal, so
/// the rewrite — which reads names in code and not in prose — never saw
/// it, and `rustc` said `Shared<u64> doesn't implement Display` about a
/// line that is the most ordinary line in Rust.
///
/// The repair is a **named argument**: `format!("… {clics} …", clics =
/// clics.get())`. A named argument goes at the end of the list, which is
/// exactly where there is room for it — no positional argument moves,
/// nothing is reordered, and the capture now names the argument instead
/// of the environment.
fn capture_edits(source: &str, name: &str, within: Span) -> Vec<Edit> {
    crate::promote::format_captures(source, name, within)
        .into_iter()
        .map(|call| {
            // Before the closing delimiter, and after a comma only if
            // there is not one already: `format!("{x}",)` is written by
            // formatters and must not become `format!("{x}",,…)`.
            let last = source[call.arguments.start..call.arguments.end]
                .trim_end()
                .chars()
                .last()
                .unwrap_or(',');
            let separator = if last == ',' { "" } else { ", " };
            Edit {
                span: Span {
                    start: call.arguments.end,
                    end: call.arguments.end,
                },
                text: format!("{separator}{name} = {name}.get()"),
            }
        })
        .collect()
}

fn operator_end(bytes: &[u8], from: usize) -> usize {
    let mut index = from;
    while index < bytes.len() && bytes[index] != b'=' {
        index += 1;
    }
    index + 1
}

/// Apply edits to a slice that starts at `offset` in the original.
fn apply_relative(text: &str, offset: usize, edits: Vec<Edit>) -> String {
    let mut out = text.to_string();
    for edit in ordered(edits) {
        let start = edit.span.start - offset;
        let end = edit.span.end - offset;
        if start <= end && end <= out.len() {
            out.replace_range(start..end, &edit.text);
        }
    }
    out
}

/// The edits, applied to the source they were measured against.
///
/// This is the one place every edit of the pass goes through, so it is
/// the one place the pass's central promise can be kept: **an edit never
/// changes the line count of what it replaces.** The position map rests
/// on the two files having the same lines, and a replacement one line
/// shorter than the declaration it stands for moves every `rustc`
/// diagnostic below it further up the file, for ever and invisibly.
///
/// Padding here rather than at each of the eight places an edit is
/// built. Three of them remembered to pad and five did not, which is how
/// a `let mut` whose initializer was written over four lines came out on
/// one and took three lines off the page:
///
/// ```ignore
/// let mut agents: Vec<Agent> = vec![
///     Agent::new("scout"),
///     Agent::new("relay"),
/// ];
/// ```
///
/// The initializer is deliberately collapsed onto one line — it is also
/// copied to wherever a future reaches the value, and a newline inserted
/// there would move lines too — so the newlines it gave up are given
/// back at the end of the replacement, where they change nothing but the
/// numbering they preserve.
fn apply(source: &str, edits: Vec<Edit>) -> String {
    let mut out = source.to_string();
    for edit in ordered(edits) {
        let Some(replaced) = source.get(edit.span.start..edit.span.end) else {
            // A span that is not a span of this source, or that falls
            // inside a character rather than between two. Nothing in the
            // pass should produce one; applying it anyway would panic,
            // and guessing at a nearby boundary would corrupt the file.
            continue;
        };
        if out.get(edit.span.start..edit.span.end).is_none() {
            continue;
        }
        let text = pad_to(edit.text, replaced);
        out.replace_range(edit.span.start..edit.span.end, &text);
    }
    out
}

/// The edits in the order they can be applied in, and only the ones
/// that can be.
///
/// Back to front, so that an edit's offsets still mean what they meant
/// in the source when its turn comes. That only holds while no two
/// edits overlap: an edit *inside* another one is applied first, the
/// text around it changes length, and the outer edit then replaces a
/// range that has moved -- it cuts in the wrong place and leaves the
/// tail of what it meant to replace sitting after its own replacement.
/// The result is not Rust, and what the developer was shown was a
/// parse error on a line they had written correctly.
///
/// An enclosing edit's text is built from the source it encloses, with
/// the reads inside it already patched, so it is the one that is
/// right: the nested edit is dropped rather than applied into a range
/// that has stopped existing.
fn ordered(mut edits: Vec<Edit>) -> Vec<Edit> {
    // Widest first at a given start, so an enclosing edit is always
    // seen before anything it encloses.
    edits.sort_by(|one, two| {
        one.span
            .start
            .cmp(&two.span.start)
            .then(two.span.end.cmp(&one.span.end))
    });

    let mut kept: Vec<Edit> = Vec::with_capacity(edits.len());
    for edit in edits {
        // A zero-width insertion shares an offset with the edit it
        // belongs beside rather than overlapping it: `hoisted` puts one
        // in front of a `let` whose read it also replaces.
        let empty = edit.span.start == edit.span.end;
        let swallowed = kept.iter().any(|held| {
            held.span.start != held.span.end
                && edit.span.start >= held.span.start
                && edit.span.end <= held.span.end
                && !(empty && edit.span.start == held.span.start)
        });
        if !swallowed {
            kept.push(edit);
        }
    }

    kept.sort_by_key(|edit| std::cmp::Reverse(edit.span.start));
    kept
}

fn contains(outer: Span, inner: Span) -> bool {
    inner.start >= outer.start && inner.end <= outer.end
}

fn skip_spaces(bytes: &[u8], from: usize) -> usize {
    let mut index = from;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    index
}

fn line_and_column(source: &str, offset: usize) -> (usize, usize) {
    let before = &source[..offset];
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |index| index + 1);
    (line, source[line_start..offset].chars().count() + 1)
}

/// The source of `span`, with every read of a promoted local inside it
/// already turned into a read of the cell.
///
/// This is where `n = n + 1` is resolved: the right-hand side is copied
/// once, patched once, and placed once. Two edits over the same bytes
/// would each overwrite the other.
fn read_patched(source: &str, span: Span, reads: &[Edit]) -> String {
    let inside: Vec<Edit> = reads
        .iter()
        .filter(|read| contains(span, read.span))
        .map(|read| Edit {
            span: Span {
                start: read.span.start - span.start,
                end: read.span.end - span.start,
            },
            text: read.text.clone(),
        })
        .collect();
    apply_relative(&source[span.start..span.end], 0, inside)
        .trim()
        .to_string()
}

/// The closure that gives a value its first value.
///
/// `|| INIT`, and `|| -> TYPE { INIT }` when the developer wrote a type
/// on the declaration. The type has to travel: `Vec::new()`, `None` and
/// `Default::default()` all take theirs from the annotation, and
/// without it the store's `T` has nothing to be inferred from —
/// `let mut visites: Vec<String> = Vec::new();` came out as
/// `shared("visites", || Vec::new())`, and rustc answered "cannot infer
/// type of the type parameter `T`" against a generated line.
///
/// An annotation spread over several lines is left alone: this text is
/// inserted somewhere the declaration is not, and a newline inserted
/// there would move every line below it away from the position map.
///
/// And so is the initializer, for exactly the same reason — which is
/// why it is put on one line first. A declaration written over several
/// lines
///
/// ```ignore
/// let mut agents: Vec<Agent> = vec![
///     Agent { name: "scout".to_string() },
/// ];
/// ```
///
/// is relocated to wherever the value is reached, once per use, and it
/// brought its newlines with it: a page whose `keep` read that value
/// four times grew by sixteen lines, and every `rustc` diagnostic
/// below the declaration was reported sixteen lines further down than
/// the developer wrote it. Newlines between tokens mean nothing to
/// Rust, so collapsing them changes no program.
fn opening(source: &str, promoted: &crate::promote::Promoted) -> String {
    let initializer = &source[promoted.initializer.start..promoted.initializer.end];
    let flattened = one_line(initializer);
    let initializer: &str = flattened.as_deref().unwrap_or(initializer);
    match promoted.annotation {
        Some(span) => {
            let declared = &source[span.start..span.end];
            if declared.contains('\n') {
                format!("|| {initializer}")
            } else {
                format!("|| -> {declared} {{ {initializer} }}")
            }
        }
        None => format!("|| {initializer}"),
    }
}

/// The same Rust on one line, or `None` when it cannot be.
///
/// Only whitespace between tokens is touched. A newline inside a string
/// is part of the string's value, and a `//` comment swallows whatever
/// follows it on the line, so either one is a refusal rather than a
/// guess: the caller keeps the text as written and accepts the drift,
/// which is what it did for every initializer before this existed.
fn one_line(text: &str) -> Option<String> {
    if !text.contains('\n') {
        return None;
    }

    #[derive(PartialEq)]
    enum In {
        Code,
        Str,
        Char,
        Raw(usize),
        Block(usize),
    }

    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(text.len());
    let mut state = In::Code;
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        match state {
            In::Code => match byte {
                b'"' => {
                    // A raw string, whose hashes say where it ends, and
                    // which is allowed to hold a newline — so one that
                    // does is a refusal like any other literal.
                    let hashes = count_back(&out, b'#');
                    let raw = hashes > 0
                        && out
                            .get(..out.len() - hashes)
                            .is_some_and(|before| before.last() == Some(&b'r'));
                    state = if raw { In::Raw(hashes) } else { In::Str };
                    out.push(b'"');
                }
                b'\'' => {
                    // A lifetime is not a character literal: `&'a str`.
                    let lifetime = bytes
                        .get(at + 1)
                        .is_some_and(|next| next.is_ascii_alphabetic() || *next == b'_')
                        && bytes.get(at + 2) != Some(&b'\'');
                    if !lifetime {
                        state = In::Char;
                    }
                    out.push(b'\'');
                }
                b'/' if bytes.get(at + 1) == Some(&b'/') => return None,
                b'/' if bytes.get(at + 1) == Some(&b'*') => {
                    state = In::Block(1);
                    out.extend_from_slice(b"/*");
                    at += 2;
                    continue;
                }
                b'\n' | b'\r' | b'\t' => {
                    if out.last() != Some(&b' ') && !out.is_empty() {
                        out.push(b' ');
                    }
                }
                _ => out.push(byte),
            },
            In::Str | In::Char => {
                if byte == b'\n' {
                    return None;
                }
                out.push(byte);
                if byte == b'\\' {
                    // An escaped quote does not close the literal.
                    if let Some(next) = bytes.get(at + 1) {
                        out.push(*next);
                        at += 2;
                        continue;
                    }
                }
                if (state == In::Str && byte == b'"') || (state == In::Char && byte == b'\'') {
                    state = In::Code;
                }
            }
            In::Raw(hashes) => {
                if byte == b'\n' {
                    return None;
                }
                out.push(byte);
                if byte == b'"' && count_forward(bytes, at + 1, b'#') >= hashes {
                    state = In::Code;
                }
            }
            In::Block(depth) => {
                if byte == b'\n' || byte == b'\r' || byte == b'\t' {
                    out.push(b' ');
                } else {
                    out.push(byte);
                }
                if byte == b'*' && bytes.get(at + 1) == Some(&b'/') {
                    out.push(b'/');
                    state = if depth == 1 {
                        In::Code
                    } else {
                        In::Block(depth - 1)
                    };
                    at += 2;
                    continue;
                }
                if byte == b'/' && bytes.get(at + 1) == Some(&b'*') {
                    out.push(b'*');
                    state = In::Block(depth + 1);
                    at += 2;
                    continue;
                }
            }
        }
        at += 1;
    }

    // An unterminated literal is not something to put on one line.
    match state {
        In::Code => String::from_utf8(out).ok(),
        _ => None,
    }
}

/// How many `wanted` the text ends with.
fn count_back(text: &[u8], wanted: u8) -> usize {
    text.iter()
        .rev()
        .take_while(|byte| **byte == wanted)
        .count()
}

/// How many `wanted` start at `from`.
fn count_forward(bytes: &[u8], from: usize, wanted: u8) -> usize {
    bytes[from.min(bytes.len())..]
        .iter()
        .take_while(|byte| **byte == wanted)
        .count()
}

/// The arguments of a `keep`, `effect` or `task`, with every use of a
/// shared value rewritten to reach it by name.
///
/// A handler captures a handle, because a handler runs on this thread
/// with the render still in memory. These arguments do not: `task`'s
/// body is another thread's, and what it posts back has to be able to
/// cross on its own. A name crosses; an `Rc` does not.
fn patched_arguments(source: &str, component: &Component, call: &crate::promote::Call) -> String {
    let text = &source[call.arguments.start..call.arguments.end];
    let mut edits = Vec::new();

    for promoted in component.promoted.iter().filter(|promoted| promoted.shared) {
        let initializer = opening(source, promoted);
        let accessor = format!(
            "rustx_dom::store::shared(\"{name}\", {initializer})",
            name = promoted.name
        );
        let (reads, mutations) =
            crate::promote::uses_in(source, &promoted.name, call.arguments, false);

        let read_edits: Vec<Edit> = reads
            .iter()
            .map(|read| Edit {
                span: *read,
                text: format!("{accessor}.get()"),
            })
            .collect();

        for mutation in &mutations {
            edits.push(rewrite_mutation(
                source,
                &accessor,
                mutation,
                call.arguments,
                &read_edits,
            ));
        }
        edits.extend(read_edits);
    }

    apply_relative(text, call.arguments.start, edits)
}

#[cfg(test)]
mod nested_move_tests {
    use super::*;

    #[test]
    fn a_move_closure_inside_a_handler_gets_its_own_clones() {
        let body = " show(&items, at, move |id| n.set(id)); m.set(1) ";
        assert_eq!(
            clone_into_nested_moves(body, &["n", "m"]),
            " show(&items, at, { let n = n.clone(); move |id| n.set(id) }); m.set(1) "
        );
        // Nested twice, and a block body; a name it does not use is not cloned.
        let body = "a(move || { b(move |x| n.set(x)) })";
        assert_eq!(
            clone_into_nested_moves(body, &["n", "nn"]),
            "a({ let n = n.clone(); move || { b({ let n = n.clone(); move |x| n.set(x) }) } })"
        );
        assert_eq!(
            clone_into_nested_moves("remove |x| n", &["n"]),
            "remove |x| n"
        );
    }
}
