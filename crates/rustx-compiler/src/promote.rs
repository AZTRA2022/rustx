//! Deciding which locals become state. Only deciding.
//!
//! The rule: a local **mutated from an event handler's closure**
//! becomes a persistent cell. Everything else stays an ordinary `let`,
//! recomputed each render, costing nothing.
//!
//! The reading half used to count too — §7.4 of the design document
//! asked for a local both shown and written. It was dropped because a
//! local written by a handler and shown nowhere has no second meaning
//! to fall back on: a handler is stored as an `Rc<dyn Fn>`, so a
//! closure that assigns to a captured local does not compile at all,
//! and the developer read a borrow-check error about a file in a
//! temporary directory. Promoting it costs one cell and makes the
//! sentence in the documentation true as written — a `let mut`, and
//! its place says its scope.
//!
//! The rewrite lives next door, in `rewrite.rs`. Keeping the decision
//! here means it can be tested by asking what was decided, rather than by
//! reading generated Rust and inferring.

use crate::error::CompileError;
use crate::scan::{Span, find_jsx_range, is_word_byte, skip_braces};

/// A `fn … -> Element`, and what its body does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    pub name: String,
    /// The body, braces included.
    pub body: Span,
    /// The JSX regions the body returns.
    pub returns_jsx: Vec<Span>,
    /// The `{…}` of every `on*` attribute in those regions.
    pub handlers: Vec<Span>,
    /// The arguments of every `task(async … )`, which run on another
    /// thread. A write in one is state, like a write in a handler, and
    /// it is rewritten to go through a handle that may cross a thread.
    pub remote_regions: Vec<Span>,
    pub promoted: Vec<Promoted>,
    /// The `keep`, `effect` and `task` calls written in the body.
    pub calls: Vec<Call>,
    /// The `task(async …)` calls written inside an event handler: they start
    /// when the handler runs, and the component holds them (`task::Bag`).
    pub handler_tasks: Vec<Call>,
    /// The `let mut` declarations nothing writes to, which stay plain
    /// locals. Half-written state: the value is there, the handler that
    /// will change it is not typed yet.
    pub unwritten: Vec<Span>,
    /// The `let`s whose value is awaited, which are asked for once and
    /// read on every render after.
    pub awaited: Vec<Awaited>,
}

/// A `let` in a component whose value is awaited.
///
/// A component is asked for the screen as it is now, so the waiting
/// cannot happen in it. What is kept here is where the statement begins
/// and where it ends -- the expression between the two is left exactly
/// where it was written, so a read of state inside it is rewritten like
/// any other, and only the two ends change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Awaited {
    /// `let [mut] NAME [: TYPE] =`, the `=` included.
    pub prefix: Span,
    /// From the `.` of `.await` through the `;`.
    pub suffix: Span,
    pub name: String,
    pub mutable: bool,
    /// The type as written, when one was.
    pub annotation: Option<String>,
}

/// A call to one of the three names a component is given.
///
/// They are found here rather than in the rewrite for the same reason
/// promotion is: what was decided can be asked about, instead of being
/// inferred from generated Rust.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Call {
    pub kind: CallKind,
    /// The whole call, parentheses included.
    pub span: Span,
    /// What is between the parentheses.
    pub arguments: Span,
}

/// Which of the three it is. Nothing else is touched: `keep` outside a
/// `fn … -> Element` is an ordinary name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallKind {
    /// `keep(EXPR)` — a value built once.
    Keep,
    /// `effect(WATCHED, RUN)` — work that happens again when `WATCHED`
    /// changes.
    Effect,
    /// `task(WORK)` — a thread that stops when the component goes.
    Task,
    /// A bare `async { … }` written as a statement of a component: the
    /// same thing as `task(async { … })`, without the wrapper. JSX asks
    /// for none, and the `async` already said everything `task` said.
    Async,
}

/// A local that became state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Promoted {
    pub name: String,
    /// Whether it was declared at the top of the page rather than in
    /// this component. A shared value is bound at the start of the
    /// body instead of where it was written, and everything after is
    /// the same rewrite a component's own state gets.
    pub shared: bool,
    /// `let mut n = 0;`, the whole statement.
    pub declaration: Span,
    /// `0` — what the cell starts at.
    pub initializer: Span,
    /// The type the declaration named, if it named one. `Vec::new()`
    /// says nothing about what is in the vector; `: Vec<String>` does.
    pub annotation: Option<Span>,
    /// Every occurrence that only looks.
    pub reads: Vec<Span>,
    pub mutations: Vec<Mutation>,
    /// The `format!` calls that read the value by writing its name
    /// inside the string. A read nothing else counts: the name is in
    /// prose, so no occurrence of it is found in the code, and a value
    /// a future writes and the screen only captures was left with no
    /// handle to read from.
    pub captures: Vec<Span>,
}

/// One place a promoted local is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mutation {
    /// The name itself; the rewrite grows the span from here.
    pub span: Span,
    pub kind: MutationKind,
}

/// How it is written, which decides what it is rewritten into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutationKind {
    /// `n = 5` → `set`
    Assign,
    /// `n += 1` → `update`
    Compound,
    /// `items.push(1);` → `update`
    Method,
}

/// Every component in a `.rsx`, with its promotion decided.
pub fn analyse(source: &str) -> Result<Vec<Component>, CompileError> {
    let mut components = Vec::new();
    // The page's own values, read once: each component and helper used
    // to read the whole file again for them.
    let shared = shared_of(source);
    for (name, body) in components_of(source) {
        if let Some(at) = async_before(source, body.start) {
            return Err(CompileError::flagged(
                at,
                format!(
                    "`{name}` is declared `async`. A component is asked for the screen as \
                     it is now, so it cannot wait — give the waiting to `task(…)`, which \
                     runs it beside the component and stops when the component goes."
                ),
            )
            .resolve(source));
        }
        let returns_jsx = find_jsx_range(source, body.start, body.end)?;
        let handlers = handler_closures(source, &returns_jsx);
        let parameters = parameter_names(source, body.start);

        let in_code = code_spans(source, body, &returns_jsx);
        // The three calls are rewritten whole, arguments included, so a
        // use of a value inside one belongs to that rewrite. Editing it
        // twice would leave the call half replaced.
        let calls = calls_of(source, body, &in_code, &handlers)?;
        let handler_tasks = handler_tasks_of(source, body, &in_code, &handlers);
        let inside_a_call = |span: &Span| {
            calls.iter().any(|call| contains(call.span, *span))
                || handler_tasks.iter().any(|call| contains(call.span, *span))
        };

        // A `let mut` written inside a handler, a block or a `keep` /
        // `effect` / `task` belongs to that closure and not to the
        // component. It is the memory of a loop, a counter, a buffer:
        // nobody else sees it, it survives nothing, and it has no
        // reason to be a cell. Promoting it made state out of a loop
        // counter and then refused it to the very block that had
        // written it -- a refusal that is right for a cell and absurd
        // for a local, and whose only way round was to declare the
        // thing at the top of the page.
        let locals: Vec<Local> = locals_of(source, body)
            .into_iter()
            .filter(|local| {
                !handlers
                    .iter()
                    .any(|handler| contains(*handler, local.declaration))
                    && !inside_a_call(&local.declaration)
            })
            .collect();
        // Shadowing is idiomatic Rust, and matching occurrences by name
        // cannot tell two `n`s apart: both would claim the same spans
        // and the edits would overwrite each other. Refusing is the
        // honest answer until the rewrite understands scopes.
        if let Some(second) = shadowed(&locals) {
            return Err(CompileError::flagged(
                second.declaration.start,
                format!(
                    "`{}` is declared twice in this component. rustx cannot yet tell \
                     two locals of the same name apart when one of them holds state — \
                     give the second one a different name.",
                    second.name
                )
                .to_string(),
            )
            .resolve(source));
        }

        // `task(async move { … })`. What decides is the first word of
        // the argument, exactly as it decides which spawn is emitted.
        let remote_regions: Vec<Span> = calls
            .iter()
            .chain(handler_tasks.iter())
            .filter(|call| matches!(call.kind, CallKind::Task | CallKind::Async))
            .filter(|call| is_a_future(&source[call.arguments.start..call.arguments.end]))
            .map(|call| call.arguments)
            .collect();
        let writes_from = |name: &str| -> Vec<Mutation> {
            let in_a_handler = handlers
                .iter()
                .flat_map(|handler| mutations_in(source, name, *handler, &in_code, true));
            // A handler is one of the braced regions `in_code` holds, so
            // it is found there. The arguments of a call are inside one
            // of those regions rather than being one, so the region is
            // its own code — the same thing `uses_in` does for exactly
            // this reason.
            let in_a_future = remote_regions
                .iter()
                .flat_map(|region| mutations_in(source, name, *region, &[*region], true));
            // A write inside a task inside a handler is in both regions: once.
            let mut all: Vec<Mutation> = in_a_handler.chain(in_a_future).collect();
            all.sort_by_key(|mutation| mutation.span.start);
            all.dedup_by_key(|mutation| mutation.span.start);
            all
        };

        let awaited = awaited_of(source, body, &in_code, &handlers, &calls)?;

        let mut promoted = Vec::new();
        let mut unwritten = Vec::new();
        for local in &locals {
            if parameters.contains(&local.name) {
                continue;
            }
            let mutations: Vec<Mutation> = writes_from(&local.name);

            // A value that comes from a future is bound again on every
            // render, out of the cell the answer landed in. It cannot
            // also *be* that cell: there would be two declarations of
            // one name on one line, each written by a different half of
            // the compiler.
            if let Some(waited) = awaited
                .iter()
                .find(|waited| waited.prefix.start == local.declaration.start)
            {
                if mutations.is_empty() {
                    continue;
                }
                return Err(CompileError::flagged(
                    waited.prefix.start,
                    format!(
                        "`{name}` is awaited and also written from a handler. A value that \
                         comes from a future is read again on every render, so it cannot be \
                         the thing a handler changes -- await it into a value of its own, \
                         and keep what the handler changes in a `let mut` beside it.",
                        name = waited.name
                    ),
                )
                .resolve(source));
            }

            if mutations.is_empty() {
                // Nothing writes to it, so there is nothing to keep
                // across renders and it stays what it was written as —
                // a plain local, which `rustc` then warns is mutable
                // for no reason, pointing at a file in a temporary
                // directory the developer has never seen.
                unwritten.push(local.declaration);
                continue;
            }

            // Everywhere the name appears without writing to it — the
            // rewrite turns each into a read of the cell.
            // The code after the declaration -- which is a *part* of a
            // span and not a choice between spans. The body's code up to
            // the JSX is one span that begins before the declaration, so
            // dropping it whole dropped every read written between the
            // `let mut` and the `return`: `let double = n * 2;` came out
            // naming the cell itself, and rustc complained about a line
            // the developer had written correctly.
            let after_declaration: Vec<Span> = in_code
                .iter()
                .filter(|span| span.end > local.declaration.end)
                .map(|span| Span {
                    start: span.start.max(local.declaration.end),
                    end: span.end,
                })
                .collect();
            let reads = names_used(source, &local.name, &after_declaration)
                .into_iter()
                .filter(|span| !mutations.iter().any(|mutation| mutation.span == *span))
                .filter(|span| !inside_a_call(span))
                .collect();
            promoted.push(Promoted {
                name: local.name.clone(),
                shared: false,
                declaration: local.declaration,
                initializer: local.initializer,
                annotation: local.annotation,
                reads,
                mutations,
                captures: format_captures(source, &local.name, body)
                    .into_iter()
                    .map(|call| call.span)
                    .filter(|span| span.start >= local.declaration.end)
                    .collect(),
            });
        }

        // And the values the page declared above every component. A
        // component that declares its own `points` is talking about its
        // own: the local wins, and nothing it writes reaches the shared
        // one.
        for declaration in shared.iter().cloned() {
            if locals.iter().any(|local| local.name == declaration.name)
                || parameters.contains(&declaration.name)
            {
                continue;
            }
            let mutations: Vec<Mutation> = writes_from(&declaration.name);
            let every_use = names_used(source, &declaration.name, &in_code);
            let reads: Vec<Span> = every_use
                .iter()
                .copied()
                .filter(|span| !mutations.iter().any(|mutation| mutation.span == *span))
                .filter(|span| !inside_a_call(span))
                .collect();
            // A use inside a `keep`, an `effect` or a `task` counts as
            // one. That code runs later, on another thread for a task,
            // so it reaches the value by name rather than through a
            // handle — but a component credited with no use at all was
            // never asked to reach it, and the name was left bare, in a
            // scope that had nothing of that name in it.
            let in_a_call = every_use.iter().any(inside_a_call);
            // And a value that is only ever captured inline by a format
            // string is used too — the use is written in prose, which is
            // exactly why nothing above found it.
            let captures: Vec<Span> = format_captures(source, &declaration.name, body)
                .into_iter()
                .map(|call| call.span)
                .collect();
            let captured = !captures.is_empty();
            if reads.is_empty() && mutations.is_empty() && !in_a_call && !captured {
                continue;
            }
            promoted.push(Promoted {
                name: declaration.name,
                shared: true,
                // Bound at the top of the body, because that is where a
                // value the component did not declare has to come into
                // scope. The span is empty: this is an insertion.
                declaration: Span {
                    start: body.start + 1,
                    end: body.start + 1,
                },
                initializer: declaration.initializer,
                annotation: declaration.annotation,
                reads,
                mutations,
                captures,
            });
        }

        // A write to state in the body itself — typically in a loop
        // before the `return`, which is where it was found. Nothing
        // rewrites it, so what reaches rustc is an assignment to a copy
        // in a generated file; and rewriting it would be worse, because
        // a write during a render asks for another render, which would
        // write it again. Refused where it was written instead.
        for held in &promoted {
            let written = mutations_in(source, &held.name, body, &in_code, false);
            if let Some(mutation) = written.iter().find(|mutation| {
                !handlers
                    .iter()
                    .any(|handler| contains(*handler, mutation.span))
                    && !inside_a_call(&mutation.span)
                    // `let mut n = 0;` is an assignment too, and it is
                    // the one write that is not a write to state: it is
                    // what declares it.
                    && !locals
                        .iter()
                        .any(|local| contains(local.declaration, mutation.span))
            }) {
                return Err(CompileError::flagged(
                    mutation.span.start,
                    format!(
                        "`{}` is written while `{name}` is being drawn. A component is asked \
                         for the screen as it is now, so a write here would ask for another \
                         render, which would write it again — write it in a handler \
                         (`onClick={{…}}`), in an `effect(…)`, or in a `task(…)`.",
                        held.name
                    ),
                )
                .resolve(source));
            }
        }

        // A write through a mutable borrow of state: `clips.get_mut(i)`,
        // `rows.iter_mut()`, `seen.entry(k)`. Nothing above reads those
        // as writes -- they are not assignments, and they are not
        // statements whose value is thrown away, because the borrow is
        // bound by the `if let` or the `let` around it. So the read
        // rewrite applied, and the generated file called `get_mut` on
        // the copy `get()` hands back:
        //
        //     if let Some(clip) = clips.get().get_mut(index) { … }
        //
        // which compiles, borrows a temporary that is dropped at the end
        // of the statement, and changes nothing. The page ran, the
        // handler fired, and the screen never moved. A silent no-op is
        // the one answer a compiler must not give, so it is refused
        // where it is written, with the shape that does work.
        for held in &promoted {
            let Some((read, method)) = promoted_mut_borrow(source, &held.name, body, &in_code)
            else {
                continue;
            };
            return Err(CompileError::flagged(
                read,
                format!(
                    "`{name}.{method}(…)` borrows `{name}` to change it, and a value \
                     of the page is not reached that way: what is read here is a copy, \
                     so the change would be made to the copy and thrown away. Take the \
                     copy by name, change it, and put it back -- \
                     `let mut held = {name}.clone();`, then `held.{method}(…)`, then \
                     `{name} = held;`.",
                    name = held.name,
                ),
            )
            .resolve(source));
        }

        // A read of state inside an `async` block. The cell is an `Rc`
        // on the render thread and the block runs on another, so there
        // is nothing to read from there — and leaving it would hand the
        // developer a type error about a generated file. Refused where
        // it was written, with the way out.
        // What is written after an `.await` runs when the answer does, on
        // the runtime's threads -- so a value of the page cannot be read
        // there, for the same reason it cannot be read inside an `async`
        // block. Said where it was written.
        for held in &promoted {
            for waited in &awaited {
                let (reads, _) = uses_in(source, &held.name, waited.suffix, false);
                if let Some(read) = reads.first() {
                    return Err(CompileError::flagged(
                        read.start,
                        format!(
                            "`{}` is read after an `.await`. What follows the await runs when the answer \
                             does, beside the window rather than on it, so there is no cell \
                             there to read -- read it before the await, or do the reading \
                             once the answer is bound.",
                            held.name
                        ),
                    )
                    .resolve(source));
                }
            }
        }

        // A value the page declared is reached from a block as it is
        // written: it lives in one place both the thread that draws and
        // a future get to, so there is nothing to refuse and nothing to
        // write by hand.
        //
        // A cell this component declared is another matter. It belongs
        // to an instance, on the thread that draws, and an instance is
        // what goes when the component does — so there is still no
        // reading it from beside the window.
        for held in promoted.iter().filter(|held| !held.shared) {
            for region in &remote_regions {
                let (reads, _) = uses_in(source, &held.name, *region, true);
                if let Some(read) = reads.first() {
                    return Err(CompileError::flagged(
                        read.start,
                        format!(
                            "`{}` is this component's own cell, and it is read inside an \
                             `async` block. A cell belongs to the instance that is drawing, \
                             on the thread that draws -- read it before the block and move \
                             the copy in, or declare it at the top of the page, which is \
                             where a value a future reads belongs.",
                            held.name
                        ),
                    )
                    .resolve(source));
                }
            }
        }

        components.push(Component {
            handlers,
            remote_regions,
            name,
            body,
            returns_jsx,
            promoted,
            calls,
            handler_tasks,
            unwritten,
            awaited,
        });
    }

    // And the helpers. A page value has a name, and the one thing a
    // developer expects of a name is that it works where it is
    // written: `fn combien() -> usize { journal.len() }` is ordinary
    // Rust and was answered with "cannot find value `journal` in this
    // scope", together with the suggestion to call the component
    // `Journal` instead. A helper is rewritten exactly like a
    // component with no markup -- the value is bound at the top of the
    // body, the reads become `get`, the writes become `set`.
    for (name, body) in helpers_of(source) {
        let in_code = code_spans(source, body, &[]);
        let locals = locals_of(source, body);
        let parameters = parameter_names(source, body.start);
        let mut promoted = Vec::new();
        for declaration in shared.iter().cloned() {
            if locals.iter().any(|local| local.name == declaration.name)
                || parameters.contains(&declaration.name)
            {
                continue;
            }
            let mutations = mutations_in(source, &declaration.name, body, &in_code, false);
            let reads: Vec<Span> = names_used(source, &declaration.name, &in_code)
                .into_iter()
                .filter(|span| !mutations.iter().any(|mutation| mutation.span == *span))
                .collect();
            let captures: Vec<Span> = format_captures(source, &declaration.name, body)
                .into_iter()
                .map(|call| call.span)
                .collect();
            if reads.is_empty() && mutations.is_empty() && captures.is_empty() {
                continue;
            }
            promoted.push(Promoted {
                name: declaration.name,
                shared: true,
                declaration: Span {
                    start: body.start + 1,
                    end: body.start + 1,
                },
                initializer: declaration.initializer,
                annotation: declaration.annotation,
                reads,
                mutations,
                captures,
            });
        }
        if promoted.is_empty() {
            continue;
        }
        // A write through a mutable borrow, in a helper rather than in a
        // component. The same silent no-op, and the place it was
        // actually found: `apps/multitask-hub`'s `toggle_done` and
        // `toggle_blocked` were `projects.get_mut(i)`, so every tick of
        // every checkbox in that application changed a copy and threw
        // it away.
        for held in &promoted {
            let Some((read, method)) = promoted_mut_borrow(source, &held.name, body, &in_code)
            else {
                continue;
            };
            return Err(CompileError::flagged(
                read,
                format!(
                    "`{name}.{method}(…)` borrows `{name}` to change it, and a value of the                      page is not reached that way: what is read here is a copy, so the                      change would be made to the copy and thrown away. Take the copy by                      name, change it, and put it back --                      `let mut held = {name}.clone();`, then `held.{method}(…)`, then                      `{name} = held;`.",
                    name = held.name,
                ),
            )
            .resolve(source));
        }

        // Except when the runtime is the one who runs it. A page value
        // lives on the thread that draws, and an `async fn` is handed
        // to the runtime, which runs it wherever it likes: binding the
        // value there would build a second, empty one on that thread
        // and read it instead -- the right answer to a wrong question,
        // silently. Refused where it is written, with both ways out
        // named.
        if let Some(at) = async_before(source, body.start) {
            let held = &promoted[0].name;
            return Err(CompileError::flagged(
                at,
                format!(
                    "`{name}` is declared `async` and reaches `{held}`, a value of the \
                     page. A page value lives on the thread that draws, and the runtime \
                     runs an `async fn` elsewhere -- write this work inside the `async` \
                     block of a component, where the page's values are reached for you, \
                     or hand `{held}` in as a parameter."
                ),
            )
            .resolve(source));
        }
        components.push(Component {
            name,
            body,
            returns_jsx: Vec::new(),
            handlers: Vec::new(),
            remote_regions: Vec::new(),
            promoted,
            calls: Vec::new(),
            handler_tasks: Vec::new(),
            unwritten: Vec::new(),
            awaited: Vec::new(),
        });
    }
    Ok(components)
}

/// `task(async …)` written inside an event handler. The handler runs long after
/// the render, so the work is started then, and the component holds it: it
/// stops when the component goes, exactly as a `task` written in the body.
fn handler_tasks_of(source: &str, body: Span, in_code: &[Span], handlers: &[Span]) -> Vec<Call> {
    let bytes = source.as_bytes();
    let nested = nested_functions(source, body);
    let mut found = Vec::new();
    for span in occurrences(source, "task", in_code) {
        if !handlers.iter().any(|handler| contains(*handler, span)) {
            continue;
        }
        if nested.iter().any(|inner| contains(*inner, span)) {
            continue;
        }
        if span.start > 0 && matches!(bytes[span.start - 1], b'.' | b':') {
            continue;
        }
        let open = skip_spaces(bytes, span.end);
        if bytes.get(open) != Some(&b'(') {
            continue;
        }
        let Some(close) = matching(bytes, open, b'(', b')') else {
            continue;
        };
        let arguments = Span {
            start: open + 1,
            end: close,
        };
        if !is_a_future(source[arguments.start..arguments.end].trim()) {
            continue;
        }
        found.push(Call {
            kind: CallKind::Task,
            span: Span {
                start: span.start,
                end: close + 1,
            },
            arguments,
        });
    }
    found.sort_by_key(|call| call.span.start);
    found
}

/// The three calls, wherever they are written in a component's code.
///
/// A call inside an event handler is left alone: a handler runs long
/// after the render returned, where none of the three mean anything, and
/// the handler is rewritten whole — an edit inside it would collide with
/// that one.
fn calls_of(
    source: &str,
    body: Span,
    in_code: &[Span],
    handlers: &[Span],
) -> Result<Vec<Call>, CompileError> {
    let bytes = source.as_bytes();
    let mut calls = Vec::new();
    // A nested `fn` is not a component. Its `keep` has no instance to
    // belong to, and attaching it to whichever component happens to be
    // rendering would be worse than leaving it as the error it is.
    let nested = nested_functions(source, body);

    for (name, kind) in [
        ("keep", CallKind::Keep),
        ("effect", CallKind::Effect),
        ("task", CallKind::Task),
    ] {
        for span in occurrences(source, name, in_code) {
            if handlers.iter().any(|handler| contains(*handler, span)) {
                continue;
            }
            if nested.iter().any(|inner| contains(*inner, span)) {
                continue;
            }
            // `camera.keep(…)`, `Self::keep(…)` and `devices::keep(…)`
            // are somebody else's.
            if span.start > 0 && matches!(bytes[span.start - 1], b'.' | b':') {
                continue;
            }
            let open = skip_spaces(bytes, span.end);
            if bytes.get(open) != Some(&b'(') {
                continue;
            }
            let Some(close) = matching(bytes, open, b'(', b')') else {
                continue;
            };
            calls.push(Call {
                kind,
                span: Span {
                    start: span.start,
                    end: close + 1,
                },
                arguments: Span {
                    start: open + 1,
                    end: close,
                },
            });
        }
    }

    // A bare `async` block written as a statement is work to run beside
    // the render. Nothing in JSX needs a wrapper to say "do this", and
    // `task(…)` around an `async` block said nothing the `async` had not
    // already said -- so the wrapper is optional, not required. A block
    // that is a *value* (`let held = async { … };`, or an argument) is
    // left alone: what the component does with a future it holds is its
    // own business.
    for span in occurrences(source, "async", in_code) {
        if handlers.iter().any(|handler| contains(*handler, span)) {
            continue;
        }
        if nested.iter().any(|inner| contains(*inner, span)) {
            continue;
        }
        if calls.iter().any(|call| contains(call.arguments, span)) {
            continue;
        }
        if !starts_a_statement(source, body, span.start) {
            continue;
        }
        // `async move { … }` as well as `async { … }`.
        let mut open = skip_spaces(bytes, span.end);
        if source[open..].starts_with("move") {
            open = skip_spaces(bytes, open + "move".len());
        }
        if bytes.get(open) != Some(&b'{') {
            continue;
        }
        let Some(close) = matching(bytes, open, b'{', b'}') else {
            continue;
        };
        // The block is both the call and its argument: there are no
        // parentheses, so the thing to spawn is the thing that was
        // written.
        let whole = Span {
            start: span.start,
            end: close + 1,
        };
        calls.push(Call {
            kind: CallKind::Async,
            span: whole,
            arguments: whole,
        });
    }

    calls.sort_by_key(|call| call.span.start);

    // Two edits over the same bytes shred each other: the inner one is
    // applied first, and the outer one then replaces a range whose end
    // has moved. A correct nested rewrite is an expression-tree walk
    // this file is not built for, so the honest answer is a sentence.
    if let Some((outer, inner)) = nested_pair(&calls) {
        return Err(CompileError::flagged(
            outer.span.start,
            format!(
                "rustx cannot yet see a `{}` written inside a `{}`. \
                 Give the inner one a `let` of its own on the line above, \
                 and pass that.",
                name_of(inner.kind),
                name_of(outer.kind)
            ),
        )
        .resolve(source));
    }

    // The three names belong to the framework inside a component. A
    // component that declares one of them *and* calls it would have its
    // own call rewritten into the framework's, which is a bug nobody
    // could see in their own source.
    if let Some(call) = calls
        .iter()
        .find(|call| declares_local(source, body, name_of(call.kind)))
    {
        return Err(CompileError::flagged(
            call.span.start,
            format!(
                "this component declares a local named `{name}` and also calls `{name}`. \
                 Inside a component, `{name}` is the framework's — rename the local.",
                name = name_of(call.kind)
            ),
        )
        .resolve(source));
    }

    Ok(calls)
}

/// Every `let` of this body whose value is awaited.
///
/// And a sentence for every other `.await`: one that is not the value of
/// a `let` has nowhere for its answer to land, so there is nothing
/// honest to turn it into.
fn awaited_of(
    source: &str,
    body: Span,
    in_code: &[Span],
    handlers: &[Span],
    calls: &[Call],
) -> Result<Vec<Awaited>, CompileError> {
    let bytes = source.as_bytes();
    let nested = nested_functions(source, body);
    // A handler runs long after the render returned, a nested `fn` may
    // be `async` itself, and an `async` block is the one place in a
    // component where waiting is exactly right.
    let elsewhere = |span: Span| {
        handlers.iter().any(|handler| contains(*handler, span))
            || nested.iter().any(|inner| contains(*inner, span))
            || calls.iter().any(|call| contains(call.span, span))
    };

    let mut found: Vec<Awaited> = Vec::new();
    for span in occurrences(source, "let", in_code) {
        if elsewhere(span) || !starts_a_statement(source, body, span.start) {
            continue;
        }
        let Some(semicolon) = statement_end(source, span.start, body.end) else {
            continue;
        };
        let Some((first, after_first)) = word_after(source, span.end) else {
            continue;
        };
        let (name, mutable, after) = if first == "mut" {
            match word_after(source, after_first) {
                Some((name, after)) => (name, true, after),
                None => continue,
            }
        } else {
            (first, false, after_first)
        };
        if name.is_empty() {
            continue;
        }
        let Some(equals) = assignment_in(source, after, semicolon) else {
            continue;
        };
        // The `.await` of the value itself, and not one buried in an
        // argument: `f(g().await)` waits for `g` before `f` is even
        // called, which is a wait on the render thread whatever is done
        // with it afterwards.
        let Some(dot) = await_at(source, equals + 1, semicolon) else {
            continue;
        };
        // What sits between the name and the `=` is either nothing or
        // the type the developer wrote.
        let between = source[after..equals].trim();
        let annotation = match between.strip_prefix(':') {
            Some(written) => Some(written.trim().to_string()),
            None if between.is_empty() => None,
            // A pattern rather than a name: `let (a, b) = …`. Left
            // unclaimed, so the sentence below explains it.
            None => continue,
        };
        found.push(Awaited {
            prefix: Span {
                start: span.start,
                end: equals + 1,
            },
            suffix: Span {
                start: dot,
                end: semicolon + 1,
            },
            name,
            mutable,
            annotation,
        });
    }

    for span in occurrences(source, "await", in_code) {
        let before = skip_spaces_back(bytes, span.start);
        if before == 0 || bytes[before - 1] != b'.' {
            continue;
        }
        if elsewhere(span) || found.iter().any(|waited| contains(waited.suffix, span)) {
            continue;
        }
        return Err(CompileError::flagged(
            span.start,
            "this `.await` would stop the render. rustx takes `let answer = work().await;` \
             off the render thread by itself -- the first frame draws nothing and the frame \
             after the answer lands draws it -- but the await has to be the value's own, \
             not one inside an argument or a closure. Anything else belongs in an `async { \
             … }` block, whose writes are posted back to the page."
                .to_string(),
        )
        .resolve(source));
    }

    Ok(found)
}

/// The `.` of the `.await` this value waits on, at its own depth.
///
/// Its own depth, because the answer has to be the whole value: an
/// `.await` inside an argument or inside a closure is a wait somewhere
/// this cannot move.
fn await_at(source: &str, from: usize, limit: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut index = from;
    let mut depth = 0_i32;
    while index < limit.min(bytes.len()) {
        match bytes[index] {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b'{' => index = skip_braces(source, index).ok()? - 1,
            b'"' => index = crate::scan::skip_string(source, index).ok()? - 1,
            b'.' if depth == 0 => {
                let word = skip_spaces(bytes, index + 1);
                if source[word..].starts_with("await")
                    && !bytes
                        .get(word + "await".len())
                        .is_some_and(|byte| is_word_byte(*byte))
                {
                    return Some(index);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// The `=` of an assignment between `from` and `limit`, skipping `==`.
fn assignment_in(source: &str, from: usize, limit: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut index = from;
    while index < limit.min(bytes.len()) {
        if bytes[index] == b'='
            && bytes.get(index + 1) != Some(&b'=')
            && (index == 0 || bytes[index - 1] != b'=')
        {
            return Some(index);
        }
        index += 1;
    }
    None
}

/// The first pair where one call is written inside another's arguments.
fn nested_pair(calls: &[Call]) -> Option<(&Call, &Call)> {
    calls.iter().find_map(|outer| {
        calls
            .iter()
            .find(|inner| inner.span != outer.span && contains(outer.arguments, inner.span))
            .map(|inner| (outer, inner))
    })
}

/// What the developer wrote, for a message that quotes them.
fn name_of(kind: CallKind) -> &'static str {
    match kind {
        CallKind::Keep => "keep",
        CallKind::Effect => "effect",
        CallKind::Task => "task",
        CallKind::Async => "async",
    }
}

/// Does this body declare a local called `name`?
fn declares_local(source: &str, body: Span, name: &str) -> bool {
    let bytes = source.as_bytes();
    let mut index = body.start;
    while let Some(at) = find_word(source, "let", index) {
        if at >= body.end {
            break;
        }
        index = at + 3;
        let Some(first) = word_after(source, index) else {
            continue;
        };
        let declared = if first.0 == "mut" {
            word_after(source, first.1)
        } else {
            Some(first)
        };
        if declared.is_some_and(|(declared, _)| declared == name) {
            return true;
        }
        let _ = bytes;
    }
    false
}

/// The bodies of the `fn`s written inside this body.
fn nested_functions(source: &str, body: Span) -> Vec<Span> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    let mut index = body.start;

    while let Some(at) = find_word(source, "fn", index) {
        if at >= body.end {
            break;
        }
        index = at + 2;
        let Some(brace) = next_byte(bytes, index, b'{') else {
            break;
        };
        if brace >= body.end {
            break;
        }
        let Ok(end) = skip_braces(source, brace) else {
            break;
        };
        found.push(Span { start: at, end });
        index = end;
    }
    found
}

/// A local declared `let mut` at the top level of a component's body.
struct Local {
    name: String,
    declaration: Span,
    initializer: Span,
    /// The `Vec<String>` of `let mut visites: Vec<String> = Vec::new();`
    ///
    /// Kept because the initializer alone does not always say what the
    /// value is: `Vec::new()`, `None` and `Default::default()` are the
    /// three most ordinary ways to start a value in Rust, and all three
    /// take their type from the annotation. Dropping it emitted
    /// `shared("visites", || Vec::new())` and rustc said it could not
    /// infer `T` — about a declaration that was perfectly explicit.
    annotation: Option<Span>,
}

/// `fn NAME(…) -> Element {`, and the span of its body.
/// Every component this file declares, with the names of its
/// parameters in the order they were written.
///
/// What a `<Row count={2} label={…} />` needs in order to become a
/// call: the props are written by name, the arguments go by position,
/// and only the declaration knows which position a name has. A
/// component from another file is therefore not callable as a tag.
///
/// Kept for the next call on the same text: the parser asks once per
/// region written inside braces, and a long page has hundreds (C1).
pub fn component_signatures(source: &str) -> Vec<(String, Vec<String>)> {
    type Signatures = Vec<(String, Vec<String>)>;
    thread_local! {
        static LAST: std::cell::RefCell<Option<(String, Signatures)>> =
            const { std::cell::RefCell::new(None) };
    }
    LAST.with(|last| {
        if let Some((text, found)) = last.borrow().as_ref()
            && text == source
        {
            return found.clone();
        }
        let found: Signatures = components_of(source)
            .into_iter()
            .map(|(name, body)| (name, parameter_names(source, body.start)))
            .collect();
        *last.borrow_mut() = Some((source.to_string(), found.clone()));
        found
    })
}

/// Where the `async` of an `async fn … -> Element` sits, if it has one.
///
/// `async` in front of a component is a reasonable guess — work that
/// waits is exactly what a page needs — and the answer is `task`, not a
/// future the renderer would have to await. Caught here, the developer
/// reads it on the line they wrote; left alone, rustc refuses to cast a
/// future to a function in a generated file they have never seen.
fn async_before(source: &str, body_start: usize) -> Option<usize> {
    let declaration = &source[..body_start];
    let at = declaration.rfind("fn")?;
    let before = declaration[..at].trim_end();
    before
        .ends_with("async")
        .then(|| before.len() - "async".len())
}

/// The body of every `fn` in the file, component or not.
///
/// Outermost only: a `fn` written inside another is inside the first
/// one's body, and a span that contains it contains it.
fn function_bodies(source: &str) -> Vec<Span> {
    let bytes = source.as_bytes();
    let mut found: Vec<Span> = Vec::new();
    let mut index = 0;

    while let Some(at) = find_word(source, "fn", index) {
        index = at + 2;
        // A `fn` inside a body already found is that body's business.
        if found.iter().any(|body| body.start < at && at < body.end) {
            continue;
        }
        let Some((_, after_name)) = word_after(source, index) else {
            continue;
        };
        let Some(open) = next_byte(bytes, after_name, b'(') else {
            continue;
        };
        let Some(close) = matching(bytes, open, b'(', b')') else {
            continue;
        };
        let Some(brace) = next_byte(bytes, close, b'{') else {
            continue;
        };
        let Ok(end) = skip_braces(source, brace) else {
            continue;
        };
        found.push(Span { start: brace, end });
        index = end;
    }
    found
}

fn components_of(source: &str) -> Vec<(String, Span)> {
    functions_of(source)
        .into_iter()
        .filter(|(_, _, element)| *element)
        .map(|(name, body, _)| (name, body))
        .collect()
}

/// Every `fn` the page writes that is not a component: a helper, a
/// formatter, a worker. Outermost only, like the components.
fn helpers_of(source: &str) -> Vec<(String, Span)> {
    functions_of(source)
        .into_iter()
        .filter(|(_, _, element)| !*element)
        .map(|(name, body, _)| (name, body))
        .collect()
}

/// Every outermost `fn` of the file: its name, its body braces
/// included, and whether it gives back an `Element` — which is the
/// marker that makes it a component.
fn functions_of(source: &str) -> Vec<(String, Span, bool)> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    let mut index = 0;

    while let Some(at) = find_word(source, "fn", index) {
        index = at + 2;
        let Some(name) = word_after(source, index) else {
            continue;
        };
        let after_name = name.1;
        // The parameter list, then the return type, then the body.
        let Some(open_paren) = next_byte(bytes, after_name, b'(') else {
            continue;
        };
        let Some(close_paren) = matching(bytes, open_paren, b'(', b')') else {
            continue;
        };
        let Some(brace) = next_byte(bytes, close_paren, b'{') else {
            continue;
        };
        // The marker the document already uses: a component returns an
        // Element.
        let element = source[close_paren..brace].contains("Element");
        let Ok(end) = skip_braces(source, brace) else {
            continue;
        };
        found.push((name.0, Span { start: brace, end }, element));
        index = end;
    }
    found
}

/// The names of a component's parameters. Never promoted: a prop is
/// handed in afresh at every render, and freezing it in a cell would make
/// a changing prop stop changing.
fn parameter_names(source: &str, body_start: usize) -> Vec<String> {
    let bytes = source.as_bytes();
    let Some(close) = source[..body_start].rfind(')') else {
        return Vec::new();
    };
    let Some(open) = matching_back(bytes, close) else {
        return Vec::new();
    };
    source[open + 1..close]
        .split(',')
        .filter_map(|parameter| parameter.split(':').next())
        .map(|name| name.trim().trim_start_matches("mut ").trim().to_string())
        .filter(|name| !name.is_empty())
        .collect()
}

/// Every comment in the file, `//` and `/* */` alike, and every string
/// literal: text that looks like code and is not. Kept for the next call
/// on the same text: each component asks for the whole file's (C1).
fn comments(source: &str) -> std::rc::Rc<Vec<Span>> {
    type Found = std::rc::Rc<Vec<Span>>;
    thread_local! {
        static LAST: std::cell::RefCell<Option<(String, Found)>> =
            const { std::cell::RefCell::new(None) };
    }
    LAST.with(|last| {
        if let Some((text, found)) = last.borrow().as_ref()
            && text == source
        {
            return found.clone();
        }
        let found: Found = std::rc::Rc::new(comments_in(source));
        *last.borrow_mut() = Some((source.to_string(), found.clone()));
        found
    })
}

fn comments_in(source: &str) -> Vec<Span> {
    let bytes = source.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if let Some(after) = crate::scan::skip_comment(bytes, index) {
            spans.push(Span {
                start: index,
                end: after,
            });
            index = after;
            continue;
        }
        if bytes[index] == b'"' {
            match crate::scan::skip_string(source, index) {
                Ok(after) => {
                    spans.push(Span {
                        start: index,
                        end: after,
                    });
                    index = after;
                    continue;
                }
                Err(_) => break,
            }
        }
        index += 1;
    }
    spans
}

/// `let mut NAME = INIT;` statements of this body.
fn locals_of(source: &str, body: Span) -> Vec<Local> {
    let bytes = source.as_bytes();
    let mut locals = Vec::new();
    let mut index = body.start;
    let commented = comments(source);

    while let Some(at) = find_word(source, "let", index) {
        if at >= body.end {
            break;
        }
        index = at + 3;
        // A page documents itself, and a page about state documents
        // `let mut n = 0;`. Read as a declaration, it was blanked out of
        // the comment it was written in — leaving `/// One ``,` — and
        // published as a value of the application under the name `n`.
        if commented
            .iter()
            .any(|span| span.start <= at && at < span.end)
        {
            continue;
        }
        let Some(keyword) = word_after(source, index) else {
            continue;
        };
        if keyword.0 != "mut" {
            continue;
        }
        let Some(name) = word_after(source, keyword.1) else {
            continue;
        };
        // `let mut n: u8 = 0;` — step over an annotation if there is one.
        let mut cursor = skip_spaces(bytes, name.1);
        let mut annotation = None;
        if bytes.get(cursor) == Some(&b':') {
            let from = skip_spaces(bytes, cursor + 1);
            while cursor < body.end && bytes[cursor] != b'=' {
                cursor += 1;
            }
            let until = source[from..cursor.min(source.len())].trim_end().len() + from;
            if until > from {
                annotation = Some(Span {
                    start: from,
                    end: until,
                });
            }
        }
        if bytes.get(cursor) != Some(&b'=') {
            continue;
        }
        let initializer_start = skip_spaces(bytes, cursor + 1);
        let Some(semicolon) = statement_end(source, initializer_start, body.end) else {
            continue;
        };

        locals.push(Local {
            name: name.0,
            declaration: Span {
                start: at,
                end: semicolon + 1,
            },
            initializer: Span {
                start: initializer_start,
                end: semicolon,
            },
            annotation,
        });
        index = semicolon;
    }
    locals
}

/// The body of every `on*={…}` closure inside these JSX regions.
fn handler_closures(source: &str, regions: &[Span]) -> Vec<Span> {
    let bytes = source.as_bytes();
    let mut handlers = Vec::new();

    for region in regions {
        let mut index = region.start;
        while index < region.end {
            // `on` followed by a capital is an event attribute.
            if bytes[index] == b'o'
                && bytes.get(index + 1) == Some(&b'n')
                && bytes
                    .get(index + 2)
                    .is_some_and(|byte| byte.is_ascii_uppercase())
                && (index == 0 || !is_word_byte(bytes[index - 1]))
            {
                let mut cursor = index + 2;
                while cursor < region.end && is_word_byte(bytes[cursor]) {
                    cursor += 1;
                }
                cursor = skip_spaces(bytes, cursor);
                if bytes.get(cursor) == Some(&b'=') {
                    cursor = skip_spaces(bytes, cursor + 1);
                    if bytes.get(cursor) == Some(&b'{')
                        && let Ok(end) = skip_braces(source, cursor)
                    {
                        handlers.push(Span { start: cursor, end });
                        index = end;
                        continue;
                    }
                }
            }
            index += 1;
        }
    }
    handlers
}

/// Every occurrence of `name` as a word inside these spans, counting
/// only the ones that are code.
///
/// A name is a name in Rust and a word everywhere else. `count` can be
/// the state, the CSS class in `className="count"`, and a word in the
/// sentence `{count} count` — all three on one line. Rewriting the last
/// two ships a corrupted interface, so string literals, comments and
/// JSX text are not searched at all.
/// Every `name` written as code inside `span`: no string, no comment.
pub(crate) fn words_in(source: &str, name: &str, span: Span) -> Vec<Span> {
    occurrences(source, name, &code_spans(source, span, &[]))
}

fn occurrences(source: &str, name: &str, spans: &[Span]) -> Vec<Span> {
    let mut found = Vec::new();
    for span in spans {
        let mut index = span.start;
        // Searched within the span only: past its end the search used to
        // run on to the next match anywhere in the file, once per span,
        // per name, per component (3 s for a 1 700-line page).
        while let Some(at) = find_word_before(source, name, index, span.end) {
            found.push(Span {
                start: at,
                end: at + name.len(),
            });
            index = at + name.len();
        }
    }
    found
}

/// Is this name a field or a method of something else?
///
/// `autre.dit()` names a method somebody else wrote, and `Echec::dit` a
/// path into their type. Neither is the page's `dit`, and reading them
/// as one emitted `dit.set(pourquoi.dit.get()())` — an edit that then
/// landed on top of itself, because the read sat inside the span of the
/// write.
///
/// A range ends in dots too, and `0..combien` *is* a read: two dots are
/// a range and one is an access, which is the whole of the rule.
/// The macros whose string is a format string.
///
/// Named rather than guessed: a macro that is not one of these may hold
/// a string with braces in it that means something else entirely, and
/// appending an argument to it would break a line that worked.
const FORMATTING: [&str; 11] = [
    "format",
    "format_args",
    "print",
    "println",
    "eprint",
    "eprintln",
    "write",
    "writeln",
    "panic",
    "assert",
    "debug_assert",
];

/// One call of a formatting macro, and where its arguments are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatCall {
    /// `format!(…)`, the whole of it.
    pub span: Span,
    /// What is between the delimiters, ends exclusive — so appending an
    /// argument is an insertion at `arguments.end`.
    pub arguments: Span,
}

/// Every formatting macro in here whose string captures `name` inline.
///
/// Rust 2021 reads `{nom}` from the environment, and the environment
/// holds a cell. The capture is inside a string literal, so a rewrite
/// that reads names in code and not in prose never saw it: `rustc` said
/// `Shared<u64> doesn't implement Display` about the most ordinary line
/// in Rust.
///
/// This is analysis and not rewriting, because a value that is captured
/// and nothing else is still a value the component uses — and a
/// component credited with no use at all is never given a handle.
pub fn format_captures(source: &str, name: &str, within: Span) -> Vec<FormatCall> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    let mut index = within.start;

    while index < within.end && index < bytes.len() {
        if bytes[index] != b'!' {
            index += 1;
            continue;
        }
        let Some(called) = word_ending_at(source, index) else {
            index += 1;
            continue;
        };
        if !FORMATTING.contains(&called.as_str()) {
            index += 1;
            continue;
        }
        let open = skip_spaces(bytes, index + 1);
        let closing = match bytes.get(open) {
            Some(b'(') => b')',
            Some(b'[') => b']',
            Some(b'{') => b'}',
            _ => {
                index += 1;
                continue;
            }
        };
        let Some(close) = delimiter_matching(source, open, bytes[open], closing) else {
            index += 1;
            continue;
        };

        let arguments = Span {
            start: open + 1,
            end: close,
        };
        if captures_inline(source, name, arguments) {
            found.push(FormatCall {
                span: Span {
                    start: index - called.len(),
                    end: close + 1,
                },
                arguments,
            });
        }
        index = close + 1;
    }
    found
}

/// The delimiter that closes the one at `open`, with the strings in
/// between left out of the count: `format!("a )")` holds a bracket that
/// closes nothing.
fn delimiter_matching(source: &str, open: usize, opener: u8, closer: u8) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0_i32;
    let mut index = open;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                index = crate::scan::skip_string(source, index).ok()?;
                continue;
            }
            b'\'' => {
                index = crate::scan::skip_char_or_lifetime(bytes, index);
                continue;
            }
            byte if byte == opener => depth += 1,
            byte if byte == closer => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// Does a string literal in here capture `name` inline?
fn captures_inline(source: &str, name: &str, arguments: Span) -> bool {
    let bytes = source.as_bytes();
    let mut index = arguments.start;
    while index < arguments.end && index < bytes.len() {
        if bytes[index] != b'"' {
            index += 1;
            continue;
        }
        let Ok(after) = crate::scan::skip_string(source, index) else {
            break;
        };
        let inside = Span {
            start: index + 1,
            end: after.saturating_sub(1).max(index + 1),
        };
        if literal_captures(&source[inside.start..inside.end], name) {
            return true;
        }
        index = after;
    }
    false
}

/// `"… {nom} …"` or `"… {nom:>5} …"`, and never `"{{nom}}"`.
fn literal_captures(literal: &str, name: &str) -> bool {
    let bytes = literal.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'{' {
            index += 1;
            continue;
        }
        // `{{` is a brace the string shows, not a capture.
        if bytes.get(index + 1) == Some(&b'{') {
            index += 2;
            continue;
        }
        let mut end = index + 1;
        while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
            end += 1;
        }
        let closed = matches!(bytes.get(end), Some(b'}') | Some(b':'));
        if closed && &literal[index + 1..end] == name {
            return true;
        }
        index = end.max(index + 1);
    }
    false
}

/// The identifier that ends right before `at`.
fn word_ending_at(source: &str, at: usize) -> Option<String> {
    let bytes = source.as_bytes();
    let mut start = at;
    while start > 0 && is_word_byte(bytes[start - 1]) {
        start -= 1;
    }
    (start < at).then(|| source[start..at].to_string())
}

/// Every place this name is used as a name of its own.
///
/// `occurrences` finds the word; this drops the ones that belong to
/// somebody else. It is the reads that need it and not every scan:
/// `.await` is a word that is always preceded by a dot, so a filter
/// inside `occurrences` would have made every awaited let invisible.
fn names_used(source: &str, name: &str, spans: &[Span]) -> Vec<Span> {
    occurrences(source, name, spans)
        .into_iter()
        .filter(|span| !reaches_into_something_else(source.as_bytes(), span.start))
        .filter(|span| !bound_by_a_let(source, span.start))
        .filter(|span| !names_a_field(source.as_bytes(), *span))
        .filter(|span| !shadowed_by_a_let(source, name, span.start))
        .collect()
}

/// Is the name at `at` a local that a `let` inside a function bound earlier
/// in this block or one around it? `let picked = …; d.kind = picked;` in a
/// handler reads the local, not the page value of that name (B-078). The
/// page's own `let mut picked` sits outside every brace and does not count.
/// Braces and names inside strings and comments are not code: the scan reads
/// the source with them blanked.
/// shortcut: a closure parameter of the name is not seen; a page that needs
/// it renames the local.
fn shadowed_by_a_let(source: &str, name: &str, at: usize) -> bool {
    let blanked = blanked(source);
    let bytes = blanked.0.as_bytes();
    let depth_at = i64::from(blanked.1[at]);
    // `inner`: braces closed between here and the scan (a block that ended);
    // `outer`: blocks this one sits in, passed on the way back.
    let (mut inner, mut outer) = (0i64, 0i64);
    let mut index = at;
    while index > 0 {
        index -= 1;
        match bytes[index] {
            b'}' => inner += 1,
            b'{' if inner > 0 => inner -= 1,
            b'{' => outer += 1,
            _ if inner == 0
                && bytes[index..].starts_with(name.as_bytes())
                && (index == 0 || !is_word_byte(bytes[index - 1]))
                && !bytes.get(index + name.len()).is_some_and(|b| is_word_byte(*b))
                && depth_at - outer >= 1
                // A `let mut` right in a component's body is that component's state.
                && (depth_at - outer >= 2 || !source[..index].trim_end().ends_with("let mut"))
                && bound_by_a_let(source, index) =>
            {
                return true;
            }
            _ => {}
        }
        if depth_at - outer < 1 {
            return false;
        }
    }
    false
}

/// `source` with the string and character literals and the comments of its
/// Rust turned to spaces, byte for byte; JSX text and tags are left as they
/// are, the Rust between their braces is blanked too.
pub(crate) fn blank_literals(source: &str) -> String {
    fn runs(source: &str, body: Span, regions: &[Span], out: &mut [u8]) {
        let mut cursor = body.start;
        for region in regions {
            let rust = Span {
                start: cursor,
                end: region.start.max(cursor),
            };
            crate::scan::blank_literals_in(source, rust, out);
            for braced in braced_spans(source, *region) {
                let inner = crate::scan::find_jsx_range(source, braced.start, braced.end)
                    .unwrap_or_default();
                runs(source, braced, &inner, out);
            }
            cursor = region.end;
        }
        let rust = Span {
            start: cursor,
            end: body.end.max(cursor),
        };
        crate::scan::blank_literals_in(source, rust, out);
    }
    let mut out = source.as_bytes().to_vec();
    let regions = crate::scan::find_jsx(source).unwrap_or_default();
    let all = Span {
        start: 0,
        end: source.len(),
    };
    runs(source, all, &regions, &mut out);
    // Every span filled starts and ends on an ASCII byte: still UTF-8.
    String::from_utf8(out).unwrap_or_else(|_| source.to_string())
}

/// `source` with its literals and comments blanked (`blank_literals`), and
/// the brace depth before each byte of it; kept for the next call on the
/// same text: a page asks once per read, and counting from the start at
/// each read made a long page quadratic (C1).
fn blanked(source: &str) -> std::rc::Rc<(String, Vec<i32>)> {
    type Blank = std::rc::Rc<(String, Vec<i32>)>;
    thread_local! {
        static LAST: std::cell::RefCell<Option<(String, Blank)>> =
            const { std::cell::RefCell::new(None) };
    }
    LAST.with(|last| {
        let mut last = last.borrow_mut();
        if let Some((text, blank)) = last.as_ref()
            && text == source
        {
            return blank.clone();
        }
        let text = blank_literals(source);
        let mut depth = Vec::with_capacity(text.len() + 1);
        let mut d = 0i32;
        depth.push(d);
        for b in text.bytes() {
            d += match b {
                b'{' => 1,
                b'}' => -1,
                _ => 0,
            };
            depth.push(d);
        }
        let blank: Blank = std::rc::Rc::new((text, depth));
        *last = Some((source.to_string(), blank.clone()));
        blank
    })
}

/// Is this occurrence the field of a struct, as `Entry { path: p }`
/// builds it or `Done::Listed { path: at, .. }` takes it apart? It is
/// then the struct's name for a field, not the page's value: rewritten
/// as a read it gave `{ path.get(): at }`, which is not Rust. A typed
/// parameter (`|a, path: &str|`) passes the same test, and is not a
/// read either.
fn names_a_field(bytes: &[u8], span: Span) -> bool {
    let after = skip_spaces(bytes, span.end);
    let one_colon = bytes.get(after) == Some(&b':') && bytes.get(after + 1) != Some(&b':');
    if !one_colon {
        return false;
    }
    let mut before = span.start;
    while before > 0 && bytes[before - 1].is_ascii_whitespace() {
        before -= 1;
    }
    before > 0 && matches!(bytes[before - 1], b'{' | b',' | b'|' | b'(')
}

/// Is this occurrence a name a `let` is **binding**, rather than a
/// name being read?
///
/// `let (rang, total) = …` declares a `rang`; it does not read the page
/// value of that name. Rewritten as a read it gave
/// `let (rang.get(), total) = …`, which nothing can analyse — found by
/// a layout that reads the navigation stack into two names.
///
/// Decided by looking backwards for the `let` that would own it: a
/// pattern runs from `let` to the `=` that follows, and nothing else
/// may be between the two. A `;`, a brace or an `=` first means this
/// occurrence is somewhere else entirely.
fn bound_by_a_let(source: &str, at: usize) -> bool {
    let bytes = source.as_bytes();
    let mut index = at;
    while index > 0 {
        index -= 1;
        match bytes[index] {
            // The end of whatever came before: no `let` owns this.
            b';' | b'{' | b'}' => return false,
            // `=` before a `let` means we are on the value's side.
            // `==`, `!=`, `<=`, `>=` are comparisons and not that, and
            // `=>` is a match arm.
            b'=' => {
                let doubled = index > 0 && matches!(bytes[index - 1], b'=' | b'!' | b'<' | b'>')
                    || bytes.get(index + 1) == Some(&b'=')
                    || bytes.get(index + 1) == Some(&b'>');
                if !doubled {
                    return false;
                }
            }
            // `let`, as a word and not the tail of `violet`.
            b't' if index >= 2 && &bytes[index - 2..=index] == b"let" => {
                let before = index.checked_sub(3).map(|at| bytes[at]);
                let word = before.is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
                if !word {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// The byte before, and not the last byte that was not a space: a
/// comment ends in a full stop, and `// … pendant qu'on dessine.`
/// followed by `effect((), …)` on the next line made the call look like
/// somebody's field. `a . b` is legal Rust that nobody writes; a
/// sentence that ends in a full stop is written every day.
fn reaches_into_something_else(bytes: &[u8], at: usize) -> bool {
    if at == 0 {
        return false;
    }
    match bytes[at - 1] {
        b'.' => !(at >= 2 && bytes[at - 2] == b'.'),
        b':' => at >= 2 && bytes[at - 2] == b':',
        _ => false,
    }
}

/// The parts of a component's body that are Rust, as opposed to the
/// text and tag syntax of its JSX.
///
/// Outside a JSX region everything is code, minus strings and comments.
/// Inside one, only what is between braces is: an expression child or an
/// attribute's value. `<span className="count">{count} count</span>`
/// contributes exactly one span, the one holding `count`.
fn code_spans(source: &str, body: Span, regions: &[Span]) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut cursor = body.start;

    for region in regions {
        push_code(
            source,
            Span {
                start: cursor,
                end: region.start,
            },
            &mut spans,
        );
        // A `{…}` may hold markup of its own (`{if a { <section/> } …}`):
        // its tag and attribute names are not the page's names, so that
        // markup is skipped the same way, down to its own braces.
        for braced in braced_spans(source, *region) {
            let inner =
                crate::scan::find_jsx_range(source, braced.start, braced.end).unwrap_or_default();
            spans.extend(code_spans(source, braced, &inner));
        }
        cursor = region.end;
    }
    push_code(
        source,
        Span {
            start: cursor,
            end: body.end,
        },
        &mut spans,
    );
    spans
}

/// The `{…}` of a region, at its top level — nested braces belong to the
/// expression that opened them.
fn braced_spans(source: &str, region: Span) -> Vec<Span> {
    let bytes = source.as_bytes();
    let mut spans = Vec::new();
    let mut index = region.start;
    while index < region.end {
        if bytes[index] == b'"' {
            // An attribute's quotes are HTML's: no escapes, ends at the
            // next quote.
            index = source[index + 1..region.end]
                .find('"')
                .map_or(region.end, |offset| index + offset + 2);
            continue;
        }
        if bytes[index] == b'{' {
            match skip_braces(source, index) {
                Ok(end) => {
                    spans.push(Span {
                        start: index + 1,
                        end: end - 1,
                    });
                    index = end;
                    continue;
                }
                Err(_) => break,
            }
        }
        index += 1;
    }
    spans
}

/// Split a run of Rust around its string literals and comments, so that
/// nothing inside either is ever searched.
fn push_code(source: &str, span: Span, into: &mut Vec<Span>) {
    if span.start >= span.end {
        return;
    }
    let bytes = source.as_bytes();
    let mut start = span.start;
    let mut index = span.start;

    while index < span.end {
        let skipped = if let Ok(Some(after)) = crate::scan::skip_raw_string(source, index) {
            Some(after)
        } else if bytes[index] == b'"' {
            crate::scan::skip_string(source, index).ok()
        } else if bytes[index] == b'\'' {
            Some(crate::scan::skip_char_or_lifetime(bytes, index))
        } else {
            crate::scan::skip_comment(bytes, index)
        };

        match skipped {
            Some(after) if after > index => {
                if index > start {
                    into.push(Span { start, end: index });
                }
                index = after.min(span.end);
                start = index;
            }
            _ => index += 1,
        }
    }
    if span.end > start {
        into.push(Span {
            start,
            end: span.end,
        });
    }
}

/// Every occurrence of `name` inside this handler that writes to it.
/// The methods that hand out a mutable borrow. A page value reached
/// through one of them is a write the rewrite cannot see, and a copy it
/// would silently throw away.
const MUT_BORROWS: [&str; 10] = [
    "get_mut",
    "iter_mut",
    "first_mut",
    "last_mut",
    "front_mut",
    "back_mut",
    "values_mut",
    "as_mut",
    "as_mut_slice",
    "entry",
];

/// The first place a page value is borrowed mutably without the rewrite
/// being able to see it as a write, with the method that did it.
///
/// A use that the mutation pass already claimed is not one of these: in
/// statement position `rows.iter_mut().for_each(…)` is a `Method`
/// mutation and becomes an `update`, which is correct. What is left is
/// the borrow that is *bound* -- by an `if let`, a `let … else`, a
/// `match`, a plain `let` -- and that is what used to compile into a
/// change made to a temporary.
fn promoted_mut_borrow(
    source: &str,
    name: &str,
    body: Span,
    in_code: &[Span],
) -> Option<(usize, &'static str)> {
    let bytes = source.as_bytes();
    let mutations = mutations_in(source, name, body, in_code, false);
    let inside: Vec<Span> = in_code
        .iter()
        .filter(|span| contains(body, **span))
        .copied()
        .collect();
    for span in occurrences(source, name, &inside) {
        if mutations.iter().any(|mutation| mutation.span == span) {
            continue;
        }
        let after = skip_spaces(bytes, span.end);
        if bytes.get(after) != Some(&b'.') {
            continue;
        }
        let start = skip_spaces(bytes, after + 1);
        let mut end = start;
        while end < source.len() && is_word_byte(bytes[end]) {
            end += 1;
        }
        let called = &source[start..end];
        if let Some(method) = MUT_BORROWS.iter().find(|known| **known == called) {
            return Some((span.start, method));
        }
    }
    None
}

fn mutations_in(
    source: &str,
    name: &str,
    handler: Span,
    in_code: &[Span],
    tail_discarded: bool,
) -> Vec<Mutation> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();

    // Clipped to the handler, not filtered by it: a handler written inside `{if … { <b onClick={…}> }}`
    // sits inside a code span that is larger than the handler, and dropping that span lost its writes.
    let inside: Vec<Span> = in_code
        .iter()
        .filter_map(|span| {
            let (start, end) = (span.start.max(handler.start), span.end.min(handler.end));
            (start < end).then_some(Span { start, end })
        })
        .collect();
    for span in occurrences(source, name, &inside) {
        // `let picked = …` in a handler binds a local of that name: no write
        // to the page value (it became `let picked.set(…)`).
        if bound_by_a_let(source, span.start) || shadowed_by_a_let(source, name, span.start) {
            continue;
        }
        let after = skip_spaces(bytes, span.end);
        let kind = match bytes.get(after) {
            // `n = 5`, but not `n == 5`, nor the arm of
            // `Ok(p) if a || n => …` (mnemo: read as a write of `n`).
            Some(b'=') if !matches!(bytes.get(after + 1), Some(b'=' | b'>')) => {
                Some(MutationKind::Assign)
            }
            // `n += 1` and the rest of the compound family.
            Some(&byte)
                if matches!(byte, b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^')
                    && bytes.get(after + 1) == Some(&b'=') =>
            {
                Some(MutationKind::Compound)
            }
            Some(&byte) if matches!(byte, b'<' | b'>') && shift_assign(bytes, after) => {
                Some(MutationKind::Compound)
            }
            // `items.push(1);` as a statement of its own. In expression
            // position it is a read — `items.len()` must not become an
            // update — so the test is what surrounds it. `p.x = 1` and
            // `v[0] = 1` land here too: they are writes through the
            // local, and `update` is exactly the right shape for them.
            // `p.x = 1`, `v[0] = 1`: a write through the local. There is
            // no ambiguity in an assignment, so it does not need the
            // statement-position test that a method call needs.
            Some(b'.') | Some(b'[') if assigns_through_path(bytes, span.end) => {
                Some(MutationKind::Method)
            }
            Some(b'.') if is_statement(source, span, handler, tail_discarded) => {
                Some(MutationKind::Method)
            }
            _ => None,
        };
        if let Some(kind) = kind {
            found.push(Mutation { span, kind });
        }
    }
    found
}

fn shift_assign(bytes: &[u8], at: usize) -> bool {
    bytes.get(at + 1) == bytes.get(at) && bytes.get(at + 2) == Some(&b'=')
}

/// Is this occurrence the start of a statement whose whole value is
/// thrown away? That is what tells `items.push(1);` from `items.len()`.
///
/// `tail_discarded` says whether the closure's last expression counts as
/// one too. In a handler it does: a handler returns nothing, so
/// `move |_| items.push(1)` — no braces, no semicolon — throws its value
/// away exactly like a statement would. Read as an expression instead,
/// it became a call on a copy: it compiled, did nothing, and the list on
/// screen never reordered. In the argument of a `keep` or a `task` it
/// does not: there the last expression is the value being computed.
fn is_statement(source: &str, span: Span, handler: Span, tail_discarded: bool) -> bool {
    let bytes = source.as_bytes();
    let before = back_over_space_and_comments(bytes, span.start, handler.start);
    let opens = before == handler.start
        // `}`: the statement before was a block — an `if`, a `for`, a
        // `match` — and a block needs no semicolon to have ended.
        || matches!(bytes.get(before - 1), Some(b'{') | Some(b';') | Some(b'}'))
        || opens_a_closure_body(bytes, handler, before);
    if !opens {
        return false;
    }
    // …and it ends at a `;`, rather than feeding something else.
    let mut depth = 0_i32;
    let mut index = span.end;
    while index < handler.end {
        match bytes[index] {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b';' if depth == 0 => return true,
            // A brace that closes the body this is the last expression
            // of. Which body, though: the handler's own, or a block
            // nested inside it.
            //
            // The handler's own is the caller's business. A nested one
            // is decided by what follows it, because that is what says
            // whether the block is a statement or a value:
            //
            //     items.push(Item { label: if short { a() } else { b.clone() } });
            //
            // `b.clone()` is the last expression of the `else`, and the
            // `else` is the value of the field. Counting only brackets
            // made that closing brace look like the handler's own, so
            // `.clone()` was read as a write and rewritten to
            // `b.update(|__v| { __v.clone(); })` -- which mutates
            // nothing, hands back nothing, and sat nested inside the
            // rewrite of the `push` around it, mangling it into
            // something that did not parse.
            b'}' if depth == 0 => {
                if index + 1 >= handler.end {
                    return tail_discarded;
                }
                // Decided by what is *in front of* the block, not by
                // what follows it. What follows told the two apart
                // wrongly: a statement block takes no semicolon in Rust,
                // so a `};` is almost always a `let` whose value is a
                // block —
                //
                //     let found: Vec<_> = if needle.is_empty() {
                //         Vec::new()
                //     } else {
                //         departments.iter().filter(…).collect()
                //     };
                //
                // and reading that `;` as "the block was a statement"
                // made `.collect()` a write to `departments`. The page
                // was then refused with "`departments` is written while
                // `Page` is being drawn" — a sentence about a line that
                // only ever reads.
                return block_in_statement_position(source, index, handler, tail_discarded);
            }
            b'{' if depth == 0 => return false,
            _ => {}
        }
        index += 1;
    }
    tail_discarded
}

/// Is the block whose `}` sits at `close` in statement position?
///
/// Asked when the expression being judged is the **last** one in a
/// block: the expression's value is the block's value, so the expression
/// is a statement exactly when the block is one.
///
/// And what says whether a block is a statement is the head of the
/// statement it sits in — everything from where that statement begins up
/// to the block's own `{`:
///
/// | the head                       | the block is              |
/// |--------------------------------|---------------------------|
/// | nothing                        | the first thing in a block: a statement |
/// | `if …`, `match …`, `for …`, …  | a construct, whose own position decides — and the head is that position |
/// | `let x =`, `x =`, `return`     | a value                   |
/// | `f(`, `vec![`, `a +`           | a value                   |
/// | `… =>`                         | a match arm's value, which is the match's value: ask again one level out |
/// | `… |x|`                        | a closure body, whose tail its caller discards or does not |
///
/// Reading the head rather than walking backwards over single bytes is
/// what makes the `else` of a `let` land where it belongs: the head is
/// the whole `let people: Vec<_> = if … {…} else`, and the `=` in it is
/// unmistakable.
fn block_in_statement_position(
    source: &str,
    close: usize,
    handler: Span,
    tail_discarded: bool,
) -> bool {
    let bytes = source.as_bytes();
    let floor = handler.start;
    let mut close = close;

    // One pass per block out. Each pass moves `close` strictly outwards,
    // so this terminates; the count is a belt as well as braces.
    for _ in 0..64 {
        // The handler's own closing brace. Whether its tail counts is
        // the caller's convention, which is what `tail_discarded` says.
        if close + 1 >= handler.end {
            return tail_discarded;
        }
        let Some(open) = brace_back(bytes, close, floor) else {
            return tail_discarded;
        };
        let start = statement_start(source, floor, open);
        let head = source[start.min(open)..open].trim();

        // A closure body. Its caller decides, and `tail_discarded` is
        // what the caller said.
        if head.ends_with('|') {
            return tail_discarded;
        }
        // A match arm: its value *is* the match's value, always. So the
        // question moves to the match's own block.
        if head.ends_with("=>") {
            let Some(arms) = enclosing_brace(bytes, open, floor) else {
                return tail_discarded;
            };
            let Ok(after) = skip_braces(source, arms) else {
                return tail_discarded;
            };
            close = after - 1;
            continue;
        }
        // `let x =`, `x =`, `return`, `f(`, `a +`: the block is a value,
        // so its tail expression is one.
        let a_construct = head.is_empty()
            || first_word(head).is_some_and(|word| {
                matches!(
                    word,
                    "if" | "match" | "while" | "loop" | "for" | "unsafe" | "else"
                )
            });
        if !a_construct {
            return false;
        }

        // The block belongs to a construct that *begins* a statement at
        // the level it is on. That is not the end of the question: the
        // level itself may be an expression. `{if n.is_empty() { … }
        // else { … }}` written in markup is a tag's expression, and the
        // `if` in it begins the only statement of a block whose value is
        // drawn on the screen.
        //
        // So: if anything follows the construct, its value is thrown
        // away and this is a statement. If nothing does — the next token
        // is the closing brace of the block around it — then the
        // construct hands its value outwards, and the same question is
        // asked one level out.
        //
        // "Follows the construct", not "follows the block": an `else` is
        // the same `if` carrying on, and the chain's value is handed out
        // at its end. `{if ready { status.clone() } else { … }}` written
        // in a tag is one expression, and reading the `else` as the next
        // statement made the `.clone()` a write.
        let tail = end_of_chain(source, close + 1, handler.end);
        match next_token_at(bytes, tail, handler.end) {
            None => return tail_discarded,
            Some((at, b'}')) => close = at,
            // A `<` after the block is markup carrying on, so the block
            // was a tag's expression and its value is what is drawn.
            // Nothing in Rust follows a block with a `<`, which is what
            // makes this safe to read as markup.
            //
            // This was a page refused for a line that only ever reads:
            // `{facts.iter().map(…).collect::<Vec<_>>()}` as the last
            // child of a tag, with a sibling expression before it, was
            // read as a write to `facts` and answered with "`facts` is
            // written while `Page` is being drawn". Found on
            // `apps/ops-monitor/app/services/[name]/settings/page.rsx`,
            // where the line had been commented out of the screen it
            // belongs on rather than diagnosed.
            Some((_, b'<')) => return false,
            Some(_) => return true,
        }
    }
    tail_discarded
}

/// Where the statement enclosing `at` begins.
///
/// Scanned forwards from `floor`, which is the one direction in which a
/// string literal and a comment can be stepped over without guessing:
/// backwards, `"a;b"` and `// a;` are indistinguishable from code until
/// the line they are on has been read from its start.
///
/// A statement begins after the `{` of the block it is in, or after the
/// `;` that ended the one before it. A `;` only counts at the bracket
/// depth its own block opened at, so the `a;` of `f(|| { a; b })` begins
/// a statement of the closure's body and not of the call's.
fn statement_start(source: &str, floor: usize, at: usize) -> usize {
    let bytes = source.as_bytes();
    // One entry per open brace: where the statement in it begins, and
    // the bracket depth that brace was opened at.
    let mut levels: Vec<(usize, i32)> = vec![(floor, 0)];
    let mut brackets = 0_i32;
    let mut index = floor;

    while index < at && index < bytes.len() {
        let skipped = if let Ok(Some(after)) = crate::scan::skip_raw_string(source, index) {
            Some(after)
        } else if bytes[index] == b'"' {
            crate::scan::skip_string(source, index).ok()
        } else if bytes[index] == b'\'' {
            Some(crate::scan::skip_char_or_lifetime(bytes, index))
        } else {
            crate::scan::skip_comment(bytes, index)
        };
        if let Some(after) = skipped
            && after > index
        {
            index = after;
            continue;
        }

        match bytes[index] {
            b'{' => levels.push((index + 1, brackets)),
            b'}' => {
                if levels.len() > 1 {
                    levels.pop();
                }
                // A block ends a statement without a `;` — `if c { … }`
                // and `match x { … }` both do. But only when nothing
                // carries on from it: an `else`, a `.`, a `?`, a `,` or
                // an operator all mean the expression is still going.
                //
                // Without this, the head of `match rows.len()` came out
                // as `if … { … } match rows.len()`, whose first word is
                // `if` — the right answer for the wrong statement, which
                // is the kind of accident that holds until it does not.
                if ends_a_statement(bytes, index + 1)
                    && let Some(level) = levels.last_mut()
                    && level.1 == brackets
                {
                    level.0 = index + 1;
                }
            }
            b'(' | b'[' => brackets += 1,
            b')' | b']' => brackets -= 1,
            b';' => {
                if let Some(level) = levels.last_mut()
                    && level.1 == brackets
                {
                    level.0 = index + 1;
                }
            }
            _ => {}
        }
        index += 1;
    }
    levels.last().map_or(floor, |level| level.0)
}

/// Where an `if … {…} else if … {…} else {…}` chain ends.
///
/// Given the offset just past one of its blocks, this is the offset just
/// past the last one. An `if` without an `else` ends where it was, so
/// the answer is `after` and the caller is none the wiser.
fn end_of_chain(source: &str, after: usize, ceiling: usize) -> usize {
    let bytes = source.as_bytes();
    let mut after = after;
    // Each round steps past one more block, and there are no infinite
    // `else` chains; the bound is a guard against a malformed file.
    for _ in 0..64 {
        let Some((at, _)) = next_token_at(bytes, after, ceiling) else {
            return after;
        };
        let mut end = at;
        while end < bytes.len() && is_word_byte(bytes[end]) {
            end += 1;
        }
        if &bytes[at..end] != b"else" {
            return after;
        }
        // `else { … }`, or `else if … { … }` — either way the next `{`
        // opens the block. A condition cannot hold a bare `{`: Rust
        // demands parentheses around a struct literal written in one.
        let Some(brace) = (end..ceiling.min(bytes.len())).find(|at| bytes[*at] == b'{') else {
            return after;
        };
        let Ok(past) = skip_braces(source, brace) else {
            return after;
        };
        after = past;
    }
    after
}

/// Does the block that ends at `after` end the statement it is in?
///
/// Read off what follows it, which is where Rust puts the answer: an
/// `else` continues the `if`, a `.` or a `?` carries on the expression,
/// and a `,`, a `)` or an operator means the block was handed to
/// something. A word, a `#` or another `{` means the next statement has
/// begun.
fn ends_a_statement(bytes: &[u8], after: usize) -> bool {
    let Some((at, byte)) = next_token_at(bytes, after, bytes.len()) else {
        // Nothing follows: the block was the last thing in whatever
        // holds it, and the question of what came after does not arise.
        return false;
    };
    if matches!(
        byte,
        b'.' | b'?'
            | b','
            | b')'
            | b']'
            | b'}'
            | b';'
            | b'='
            | b'+'
            | b'-'
            | b'*'
            | b'/'
            | b'%'
            | b'&'
            | b'|'
            | b'^'
            | b'<'
            | b'>'
            | b'!'
            | b':'
    ) {
        return false;
    }
    // `} else {` is one `if`, not two statements.
    let mut end = at;
    while end < bytes.len() && is_word_byte(bytes[end]) {
        end += 1;
    }
    &bytes[at..end] != b"else"
}

/// The next byte from `at` that is neither whitespace nor a comment,
/// with where it is.
fn next_token_at(bytes: &[u8], at: usize, ceiling: usize) -> Option<(usize, u8)> {
    let ceiling = ceiling.min(bytes.len());
    let mut at = at;
    loop {
        while at < ceiling && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at >= ceiling {
            return None;
        }
        if bytes[at] == b'/' && bytes.get(at + 1) == Some(&b'/') {
            while at < ceiling && bytes[at] != b'\n' {
                at += 1;
            }
            continue;
        }
        if bytes[at] == b'/' && bytes.get(at + 1) == Some(&b'*') {
            at += 2;
            while at + 1 < ceiling && &bytes[at..at + 2] != b"*/" {
                at += 1;
            }
            at = (at + 2).min(ceiling);
            continue;
        }
        return Some((at, bytes[at]));
    }
}

/// The first word of this text, when it begins with one.
fn first_word(head: &str) -> Option<&str> {
    let word = head
        .split(|letter: char| !(letter.is_alphanumeric() || letter == '_'))
        .next()?;
    (!word.is_empty()).then_some(word)
}

/// The `{` the `}` at `close` matches, counting only braces.
///
/// Braces only: the `}` it starts from was reached by the forward scan
/// of [`is_statement`], which reads code, so what lies between it and
/// its `{` is the block's own body.
fn brace_back(bytes: &[u8], close: usize, floor: usize) -> Option<usize> {
    let mut depth = 0_i32;
    let mut index = close + 1;
    while index > floor {
        index -= 1;
        match bytes[index] {
            b'}' => depth += 1,
            b'{' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

/// The nearest `{` that is still open at `at`.
fn enclosing_brace(bytes: &[u8], at: usize, floor: usize) -> Option<usize> {
    let mut depth = 0_i32;
    let mut index = at;
    while index > floor {
        index -= 1;
        match bytes[index] {
            b'}' => depth += 1,
            b'{' => {
                if depth == 0 {
                    return Some(index);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

/// Back from `at` over whitespace and comments, down to `floor`.
///
/// What is in front of a method call is what says whether the call is a
/// statement — a write — or an expression feeding something else — a
/// read. Walking back over spaces alone made a **comment** the thing in
/// front: `rows.push(row)` under a line explaining it was read as a
/// read, emitted as `rows.get().push(row)`, and pushed into a copy that
/// was thrown away. Nothing failed to compile and the screen never
/// changed.
///
/// A comment is not a token. This steps over the three forms a comment
/// takes, as many times as they are stacked.
fn back_over_space_and_comments(bytes: &[u8], at: usize, floor: usize) -> usize {
    let mut at = at;
    loop {
        while at > floor && bytes[at - 1].is_ascii_whitespace() {
            at -= 1;
        }
        // `/* … */`, however many lines it spans.
        if at >= floor + 2 && &bytes[at - 2..at] == b"*/" {
            let mut index = at - 2;
            while index > floor + 1 {
                if &bytes[index - 2..index] == b"/*" {
                    at = index - 2;
                    break;
                }
                index -= 1;
            }
            if index <= floor + 1 {
                return floor;
            }
            continue;
        }
        // `// …` to the end of its line, wherever on the line it began.
        match line_comment_before(bytes, at, floor) {
            Some(begins) => at = begins,
            None => return at,
        }
    }
}

/// Where the line comment that ends at `at` began, if there is one.
///
/// Only a `//` that is not inside a string: `let url = "https://…";` is
/// a statement and not a comment, and reading it as one would hide the
/// write on the line after it — the very thing this exists to stop.
fn line_comment_before(bytes: &[u8], at: usize, floor: usize) -> Option<usize> {
    let mut start = at;
    while start > floor && bytes[start - 1] != b'\n' {
        start -= 1;
    }
    let mut index = start;
    let mut in_string = false;
    while index + 1 < at {
        match bytes[index] {
            b'\\' if in_string => index += 1,
            b'"' => in_string = !in_string,
            b'/' if !in_string && bytes[index + 1] == b'/' => return Some(index),
            _ => {}
        }
        index += 1;
    }
    None
}

/// Is `at` the first thing in the body of the closure the handler is?
///
/// `onClick={move |_| items.push(1)}`: what comes before `items` is the
/// closure's parameter list, not a `{` or a `;`, and that is as much the
/// start of a statement as either of them.
fn opens_a_closure_body(bytes: &[u8], handler: Span, at: usize) -> bool {
    if at == 0 || bytes.get(at - 1) != Some(&b'|') {
        return false;
    }
    // Back over the parameter list to the `|` that opened it.
    let mut index = at - 1;
    while index > handler.start && bytes[index - 1] != b'|' {
        index -= 1;
    }
    if index == handler.start {
        return false;
    }
    index -= 1;
    // …and over an optional `move`, to the brace the attribute opened.
    index = skip_spaces_back(bytes, index);
    if index >= 4 && &bytes[index - 4..index] == b"move" {
        index = skip_spaces_back(bytes, index - 4);
    }
    index == handler.start + 1
}

/// Is what sits at `at` the first thing of a statement?
///
/// What decides is the byte before it: a `;` ends the statement before,
/// a `{` opens the block, and a `}` closes a statement that was a block.
/// Anything else -- `=`, `(`, `,`, `=>`, `return` -- means the thing at
/// `at` is a value somebody is being given, not work to do.
fn starts_a_statement(source: &str, body: Span, at: usize) -> bool {
    let before = skip_trivia_back(source, at);
    if before <= body.start {
        return true;
    }
    matches!(source.as_bytes()[before - 1], b';' | b'{' | b'}')
}

/// The first offset at or before `from` that is neither whitespace nor
/// a comment.
///
/// Written because what sits in front of a statement is almost always a
/// line explaining it: reading only the whitespace back made every
/// commented block look like the middle of an expression.
fn skip_trivia_back(source: &str, from: usize) -> usize {
    let bytes = source.as_bytes();
    let mut index = skip_spaces_back(bytes, from);
    loop {
        if index == 0 {
            return 0;
        }
        // Bytes, and the text may be French: a boundary two bytes back
        // can sit inside a character, and slicing there is a panic.
        if index >= 2 && source.is_char_boundary(index - 2) && &source[index - 2..index] == "*/" {
            match source[..index - 2].rfind("/*") {
                Some(open) => {
                    index = skip_spaces_back(bytes, open);
                    continue;
                }
                None => return index,
            }
        }
        let line_start = source[..index].rfind('\n').map_or(0, |at| at + 1);
        match line_comment_in(&source[line_start..index]) {
            Some(at) => {
                index = skip_spaces_back(bytes, line_start + at);
            }
            None => return index,
        }
    }
}

/// Where a line comment starts in one line of code, if one does.
///
/// Quote-aware, so the `//` of `"http://example"` is not a comment and
/// the line before a statement is read for what it is.
fn line_comment_in(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut inside: Option<u8> = None;
    let mut escaped = false;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if escaped {
            escaped = false;
        } else if let Some(quote) = inside {
            match byte {
                b'\\' => escaped = true,
                _ if byte == quote => inside = None,
                _ => {}
            }
        } else {
            match byte {
                b'"' | b'\'' => inside = Some(byte),
                b'/' if bytes.get(index + 1) == Some(&b'/') => return Some(index),
                _ => {}
            }
        }
        index += 1;
    }
    None
}

fn skip_spaces_back(bytes: &[u8], from: usize) -> usize {
    let mut index = from;
    while index > 0 && bytes[index - 1].is_ascii_whitespace() {
        index -= 1;
    }
    index
}

/// The `;` ending a statement that starts at `from`, ignoring the ones
/// inside brackets, braces and strings.
fn statement_end(source: &str, from: usize, limit: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut index = from;
    let mut depth = 0_i32;
    while index < limit.min(bytes.len()) {
        match bytes[index] {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b'{' => index = skip_braces(source, index).ok()? - 1,
            b'"' => index = crate::scan::skip_string(source, index).ok()? - 1,
            b';' if depth == 0 => return Some(index),
            _ => {}
        }
        index += 1;
    }
    None
}

fn find_word(source: &str, word: &str, from: usize) -> Option<usize> {
    find_word_before(source, word, from, source.len())
}

/// [`find_word`], for a word that starts and ends before `limit`. Whether
/// it is a whole word is still judged on the whole source.
fn find_word_before(source: &str, word: &str, from: usize, limit: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let limit = limit.min(source.len());
    let mut index = from;
    while let Some(offset) = source.get(index..limit)?.find(word) {
        let at = index + offset;
        let before_ok = at == 0 || !is_word_byte(bytes[at - 1]);
        let after_ok = bytes
            .get(at + word.len())
            .is_none_or(|byte| !is_word_byte(*byte));
        if before_ok && after_ok {
            return Some(at);
        }
        index = at + word.len();
    }
    None
}

/// The next word after `from`, and where it ends.
fn word_after(source: &str, from: usize) -> Option<(String, usize)> {
    let bytes = source.as_bytes();
    let start = skip_spaces(bytes, from);
    let mut end = start;
    while end < bytes.len() && is_word_byte(bytes[end]) {
        end += 1;
    }
    (end > start).then(|| (source[start..end].to_string(), end))
}

fn skip_spaces(bytes: &[u8], from: usize) -> usize {
    let mut index = from;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    index
}

fn next_byte(bytes: &[u8], from: usize, wanted: u8) -> Option<usize> {
    (from..bytes.len()).find(|index| bytes[*index] == wanted)
}

fn matching(bytes: &[u8], open: usize, opener: u8, closer: u8) -> Option<usize> {
    let mut depth = 0_i32;
    for (offset, byte) in bytes[open..].iter().enumerate() {
        if *byte == opener {
            depth += 1;
        } else if *byte == closer {
            depth -= 1;
            if depth == 0 {
                return Some(open + offset);
            }
        }
    }
    None
}

fn matching_back(bytes: &[u8], close: usize) -> Option<usize> {
    let mut depth = 0_i32;
    for index in (0..=close).rev() {
        if bytes[index] == b')' {
            depth += 1;
        } else if bytes[index] == b'(' {
            depth -= 1;
            if depth == 0 {
                return Some(index);
            }
        }
    }
    None
}

fn contains(outer: Span, inner: Span) -> bool {
    inner.start >= outer.start && inner.end <= outer.end
}

impl Component {
    /// The handler whose braces enclose `span`, if any.
    pub fn handler_around(&self, span: Span) -> Option<Span> {
        self.handlers
            .iter()
            .copied()
            .find(|handler| contains(*handler, span))
    }
}

/// The second declaration of a name already declared in this component.
fn shadowed(locals: &[Local]) -> Option<&Local> {
    locals
        .iter()
        .enumerate()
        .find(|(at, local)| {
            locals[..*at]
                .iter()
                .any(|earlier| earlier.name == local.name)
        })
        .map(|(_, local)| local)
}

/// Does a path starting here end in an assignment?
///
/// `p.x = 1` and `v[0].y = 2` are writes through the local. A method
/// call in the middle — `v.get(0).x = 1` — is not something that can be
/// assigned to in Rust, so a `(` ends the walk and the answer is no.
fn assigns_through_path(bytes: &[u8], from: usize) -> bool {
    let mut index = from;
    while index < bytes.len() {
        match bytes[index] {
            b'.' => index += 1,
            b'[' => {
                let mut depth = 0_i32;
                while index < bytes.len() {
                    match bytes[index] {
                        b'[' => depth += 1,
                        b']' => {
                            depth -= 1;
                            if depth == 0 {
                                index += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    index += 1;
                }
            }
            byte if is_word_byte(byte) => index += 1,
            b' ' | b'\t' => index += 1,
            // A plain `=`: not `==`, and not the `=>` of a match arm
            // (`Ok(p) if a || flag => …` wrote nothing to `flag`).
            b'=' => return !matches!(bytes.get(index + 1), Some(b'=' | b'>')),
            _ => return false,
        }
    }
    false
}

/// A value declared at the top of a page: shared by every component of
/// that page, owned by none of them.
///
/// The same sentence as a component's own state, written one level out.
/// `let mut n = 0;` inside a component is that component's; the same
/// line outside one is the page's, and two components that read it see
/// one value without either having been handed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedDeclaration {
    pub name: String,
    /// `let mut points = 0;`, the whole statement.
    pub declaration: Span,
    /// `0` — what it starts at, the first time anything asks.
    pub initializer: Span,
    /// The type the declaration named, if it named one.
    pub annotation: Option<Span>,
}

/// Every `let mut` written outside a component.
///
/// A page is the unit: two files that each declare `points` declare two
/// values, the way two modules declaring the same `static` do. Sharing
/// across files is not this; it is what a parameter or a route is for.
pub fn shared_of(source: &str) -> Vec<SharedDeclaration> {
    // Every function's body, and not only every component's. A page is
    // allowed to hold plain Rust beside its components -- a function
    // that cuts a path into segments, a method on a type of its own --
    // and those locals are theirs. Reading "at the top level" as "not
    // inside a component" made a `let mut` in such a function a value
    // of the page: its declaration was blanked where it stood, bound
    // again at the top of every component, and the function came out
    // naming something that was no longer there.
    let mut bodies: Vec<Span> = function_bodies(source);

    // And everything inside a tag. A page that shows code to its reader
    // writes `let mut` in its own interface: that is text, like any
    // other text, and it declares nothing.
    if let Ok(regions) = crate::scan::find_jsx(source) {
        bodies.extend(regions);
    }

    // `locals_of` over the whole file, minus everything inside a
    // component — which is exactly "written at the top level".
    locals_of(
        source,
        Span {
            start: 0,
            end: source.len(),
        },
    )
    .into_iter()
    .filter(|local| !bodies.iter().any(|body| contains(*body, local.declaration)))
    .map(|local| SharedDeclaration {
        name: local.name,
        declaration: local.declaration,
        initializer: local.initializer,
        annotation: local.annotation,
    })
    .collect()
}

/// What a region of code does to `name`: every write, and every read.
///
/// For the arguments of `keep`, `effect` and `task`, which are code
/// that runs later — on the next render, or on another thread — and so
/// cannot hold a handle the way a handler can.
/// Is this `task(…)` argument a `Future` rather than a closure?
///
/// Read off the first word, because that is the whole difference a
/// developer writes. One definition, called by the promotion that
/// decides a region is remote and by the emission that spawns it: two
/// copies one edit apart would let promotion treat a region as remote
/// while emission spawned a thread, which is a `Send` error about a
/// file nobody wrote.
pub fn is_a_future(arguments: &str) -> bool {
    let Some(rest) = arguments.trim_start().strip_prefix("async") else {
        return false;
    };
    // `asyncwork()` is a name that begins with those five letters and is
    // not a block.
    !rest.starts_with(|letter: char| letter.is_alphanumeric() || letter == '_')
}

/// Every use of `name` inside `region`, split into reads and writes.
///
/// `tail_discarded` says whether an expression that ends the region
/// with no semicolon is a statement. For an `async` block it is:
/// `spawn_future` wants `Output = ()`, so the tail value is thrown away
/// by construction, and `rows.push(1)` with no semicolon is a write. For
/// a `keep` argument it is not: the tail *is* the value.
pub fn uses_in(
    source: &str,
    name: &str,
    region: Span,
    tail_discarded: bool,
) -> (Vec<Span>, Vec<Mutation>) {
    // The code of the region, which is not the region: everywhere else
    // the compiler looks for a name through `push_code`, so that a
    // string literal and a comment are prose rather than code. An
    // `async` block was the one place looked at raw, and a developer's
    // sentence about `compteur` came out rewritten into one about
    // `compteur.get()`.
    let mut code = Vec::new();
    push_code(source, region, &mut code);

    let mutations = mutations_in(source, name, region, &code, tail_discarded);
    let reads = names_used(source, name, &code)
        .into_iter()
        .filter(|span| !mutations.iter().any(|mutation| mutation.span == *span))
        .collect();
    (reads, mutations)
}
