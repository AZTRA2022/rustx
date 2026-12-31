//! What a promoted local turns into.

use rustx_compiler::transpile::transpile;

const COUNTER: &str = "fn Counter() -> Element {\n    let mut n = 0;\n    return <button onClick={|| n += 1}>{n}</button>;\n}\n";

fn rewrite_one(source: &str) -> String {
    transpile(source).expect("transpilable").rust
}

#[test]
fn the_declaration_becomes_a_cell_identified_by_its_place_in_the_code() {
    let rust = rewrite_one(COUNTER);
    assert!(has(&rust, "rustx_dom::state::cell"), "got {rust}");
    assert!(has(&rust, "Slot"), "got {rust}");
    assert!(
        !has(&rust, "let mut n = 0"),
        "the plain local survived: {rust}"
    );
}

#[test]
fn a_compound_mutation_in_a_handler_becomes_an_update() {
    let rust = rewrite_one(COUNTER);
    assert!(has(&rust, "update"), "got {rust}");
    assert!(!has(&rust, "n += 1"), "the raw mutation survived: {rust}");
}

#[test]
fn a_handler_closure_owns_its_handles() {
    // The handler outlives the render that built it, so it cannot borrow.
    let rust = rewrite_one(COUNTER);
    assert!(has(&rust, "move |"), "got {rust}");
    assert!(has(&rust, "clone"), "got {rust}");
}

#[test]
fn a_read_in_the_jsx_becomes_a_read_of_the_cell() {
    // The developer writes `{n}` and nothing else; the conversion is the
    // compiler's. It is a read of the cell, not a copy of the handle:
    // `into_element` takes its argument by value, so handing it the
    // handle would move it.
    let rust = rewrite_one(COUNTER);
    assert!(has(&rust, "n . get ()"), "got {rust}");
}

#[test]
fn the_same_cell_can_be_read_twice_in_one_tree() {
    let source = "fn C() -> Element {\n    let mut n = 0;\n    return <div onClick={|| n += 1}>{n}{n}</div>;\n}";
    let rust = rewrite_one(source);
    assert_eq!(count(&rust, "n . get ()"), 2, "got {rust}");
}

#[test]
fn a_plain_assignment_becomes_a_set() {
    let source = "fn C() -> Element {\n    let mut n = 0;\n    return <button onClick={|| n = 5}>{n}</button>;\n}";
    let rust = rewrite_one(source);
    assert!(has(&rust, "set"), "got {rust}");
}

#[test]
fn a_method_mutation_goes_through_update_not_through_a_copy() {
    let source = "fn C() -> Element {\n    let mut items: Vec<u8> = Vec::new();\n    return <button onClick={|| { items.push(1); }}>{items.len()}</button>;\n}";
    let rust = rewrite_one(source);
    assert!(has(&rust, "update"), "got {rust}");
    assert!(
        !has(&rust, "get () . push"),
        "the push went to a copy: {rust}"
    );
}

#[test]
fn an_untouched_component_is_left_exactly_as_it_was() {
    let source = "fn C() -> Element {\n    let title = \"hi\";\n    return <h1>{title}</h1>;\n}\n";
    let rust = rewrite_one(source);
    assert!(!has(&rust, "state::cell"), "got {rust}");
    assert!(has(&rust, "let title = \"hi\""), "got {rust}");
}

#[test]
fn the_rewrite_keeps_the_file_the_same_length() {
    // The line map of plan 2 still has to hold: a rewrite that moved
    // lines would put every rustc error back where it was.
    let out = transpile(COUNTER).unwrap();
    assert_eq!(
        out.rust.lines().count(),
        COUNTER.lines().count(),
        "{}",
        out.rust
    );
}

#[test]
fn a_name_that_appears_in_interface_text_is_not_rewritten() {
    // The state is called `count` and so is a CSS class, and so is a
    // word in the sentence. Only the code may be touched.
    let source = "fn C() -> Element {\n    let mut count = 0;\n    return <div onClick={|| count += 1}><span className=\"count\">{count} count</span></div>;\n}";
    let rust = rewrite_one(source);
    assert!(
        has(&rust, r#""count""#),
        "the class name was rewritten: {rust}"
    );
    assert!(
        !has(&rust, "count.get() count"),
        "the sentence was rewritten: {rust}"
    );
    assert!(
        has(&rust, "count . get ()"),
        "the real read was missed: {rust}"
    );
}

#[test]
fn a_name_inside_a_string_literal_is_left_alone() {
    let source = "fn C() -> Element {\n    let mut n = 0;\n    return <p title=\"n is here\" onClick={|| n += 1}>{n}</p>;\n}";
    let rust = rewrite_one(source);
    assert!(has(&rust, r#""n is here""#), "got {rust}");
}

#[test]
fn reading_and_writing_in_one_statement_does_not_corrupt_the_source() {
    // `n = n + 1` is the most natural way to write the document's own
    // example. Two edits used to overlap and produce unparseable Rust.
    let source = "fn C() -> Element {\n    let mut n = 0;\n    return <button onClick={|| n = n + 1}>{n}</button>;\n}";
    let rust = rewrite_one(source);
    assert!(!has(&rust, ")() +"), "edits overlapped: {rust}");
    assert!(has(&rust, "n . set (n . get () + 1)"), "got {rust}");
}

#[test]
fn a_shadowed_local_is_refused_rather_than_mangled() {
    // Shadowing is idiomatic Rust. Matching occurrences by name alone
    // cannot tell the two apart, so the honest answer is to say so.
    let source = "fn C() -> Element {\n    let mut n = 0;\n    let mut n = 5;\n    return <p onClick={|| n += 1}>{n}</p>;\n}";
    let error = transpile(source).expect_err("shadowing should be refused");
    assert!(error.message.contains("twice"), "got {}", error.message);
    assert_eq!(error.line, 3, "the second declaration should be named");
}

#[test]
fn an_assignment_whose_value_is_a_match_keeps_its_arms() {
    let source = "fn C() -> Element {\n    let mut n = 0;\n    return <p onClick={|| n = match n { 0 => 1, _ => 0 }}>{n}</p>;\n}";
    let rust = rewrite_one(source);
    assert!(!has(&rust, "=> 0 } }}"), "the match leaked out: {rust}");
}

#[test]
fn a_mutation_inside_a_nested_closure_keeps_its_punctuation() {
    let source = "fn C() -> Element {\n    let mut n = 0;\n    return <p onClick={|| { [1].iter().for_each(|x| n += x); }}>{n}</p>;\n}";
    let rust = rewrite_one(source);
    assert!(!has(&rust, "; })"), "the `)` and `;` were swapped: {rust}");
    assert!(has(&rust, "* __v += x)"), "got {rust}");
}

#[test]
fn a_field_assignment_is_recognised_or_refused_but_never_ignored() {
    // `p.x = 1` used to promote nothing, so the handler borrowed a local
    // that dies with the render and the developer met a borrow error
    // against code they never wrote.
    let source = "fn C() -> Element {\n    let mut p = Point::new();\n    return <p onClick={|| p.x = 1}>{p.x}</p>;\n}";
    match transpile(source) {
        Ok(out) => assert!(has(&out.rust, "update"), "silently ignored: {}", out.rust),
        Err(error) => assert!(
            error.message.contains("field"),
            "an unhelpful refusal: {}",
            error.message
        ),
    }
}

#[test]
fn a_method_mutation_that_is_the_whole_handler_still_goes_through_update() {
    // `|| items.push(1)` with no braces and no semicolon: a handler
    // returns nothing, so its body's value is thrown away and the call
    // is a mutation like any other. Read as an expression instead, it
    // became `items.get().push(1)` — a push onto a copy, which compiles
    // and does nothing, and a list that never reordered on screen.
    let source = "fn C() -> Element {\n    let mut items: Vec<u8> = Vec::new();\n    return <button onClick={move |_| items.push(1)}>{items.len()}</button>;\n}";
    let rust = rewrite_one(source);
    assert!(has(&rust, "update"), "got {rust}");
    assert!(!has(&rust, "get().push"), "the push went to a copy: {rust}");
    assert!(
        !has(&rust, "get () . push"),
        "the push went to a copy: {rust}"
    );
}

#[test]
fn a_method_mutation_alone_in_a_braced_handler_goes_through_update() {
    let source = "fn C() -> Element {\n    let mut items: Vec<u8> = Vec::new();\n    return <button onClick={move |_| { items.push(1) }}>{items.len()}</button>;\n}";
    let rust = rewrite_one(source);
    assert!(has(&rust, "update"), "got {rust}");
    assert!(
        !has(&rust, "get () . push"),
        "the push went to a copy: {rust}"
    );
}

#[test]
fn a_let_mut_nothing_writes_to_warns_about_nothing() {
    // Half-written state: the value is shown, the button that will
    // change it has not been typed yet. Nothing writes to it, so there
    // is nothing to keep across renders and it stays a plain local —
    // but a plain `let mut` nobody writes to makes `rustc` warn, and the
    // warning points at a generated file in a temporary directory,
    // which is a path the developer has never seen. The framework is
    // what generated it, so the framework is what silences it.
    let source = "fn Page() -> Element {\n    let mut x = 0;\n    return <p>{x}</p>;\n}\n";
    let rust = rewrite_one(source);
    assert!(
        has(&rust, "allow (unused_mut)") || has(&rust, "allow(unused_mut)"),
        "got {rust}"
    );
}

#[test]
fn a_write_in_an_async_block_promotes_the_local() {
    // The spec names the asynchronous block beside the handler: a local
    // written from one is state, for the same reason and in the same
    // words.
    let rust = rewrite_one(
        "fn C() -> Element {\n    let mut n = 0;\n    task(async move { n += 1; });\n    return <p>{n}</p>;\n}",
    );
    assert!(
        has(&rust, "rustx_dom::state::cell"),
        "the local stayed a plain local: {rust}"
    );
}

#[test]
fn a_write_in_an_async_block_goes_through_the_remote() {
    // A cell is an `Rc<RefCell<…>>` on the render thread, and a future
    // runs on the runtime's threads. What crosses is a handle that says
    // where the cell is, and the write lands on a frame.
    let rust = rewrite_one(
        "fn C() -> Element {\n    let mut n = 0;\n    task(async move { n += 1; });\n    return <p>{n}</p>;\n}",
    );
    assert!(has(&rust, "n.remote_until(&__cancel)"), "got {rust}");
    assert!(has(&rust, "spawn_future"), "got {rust}");
    assert!(
        has(&rust, "n.update("),
        "the write did not become an update: {rust}"
    );
    assert!(
        !has(&rust, "n += 1"),
        "a bare write to state survived into the future: {rust}"
    );
}

#[test]
fn a_shared_value_written_in_an_async_block_is_bound_before_the_block() {
    // `let mut rows = …` at the top of a page. The handle is built on
    // the render thread, where the store lives, and moved in.
    let rust = rewrite_one(
        "let mut rows = 0;\n\nfn C() -> Element {\n    task(async move { rows += 1; });\n    return <p>{rows}</p>;\n}",
    );
    assert!(
        has(
            &rust,
            "rustx_dom::store::shared(\"rows\", || 0).remote_until(&__cancel)"
        ),
        "got {rust}"
    );
    assert!(has(&rust, "rows.update("), "got {rust}");
}

#[test]
fn a_read_of_state_in_an_async_block_is_refused_in_words() {
    // A cell cannot be read from another thread, and pretending
    // otherwise would hand the developer a borrow error about a
    // generated file. Refused where it was written, with the way out.
    let said = transpile(
        "fn C() -> Element {\n    let mut n = 0;\n    task(async move { let copy = n; n += copy; });\n    return <p>{n}</p>;\n}",
    )
    .expect_err("should refuse");
    let said = format!("{said:?}");
    assert!(said.contains("read"), "got {said}");
    assert!(
        said.contains("async") || said.contains("task"),
        "the refusal does not say where the read is: {said}"
    );
}

#[test]
fn an_async_task_that_writes_keeps_the_line_count() {
    let source = "fn C() -> Element {\n    let mut n = 0;\n    task(async move {\n        n += 1;\n    });\n    return <p>{n}</p>;\n}";
    let rust = rewrite_one(source);
    assert_eq!(
        rust.matches('\n').count(),
        source.matches('\n').count(),
        "got {rust}"
    );
}

#[test]
fn a_write_with_no_semicolon_in_an_async_block_is_a_write_and_not_a_read() {
    // `uses_in` hardcoded `tail_discarded = false`, so a method write
    // that ends the block without a semicolon was classified as a read
    // and the file was refused -- telling the developer to move a read
    // that does not exist. `spawn_future` wants `Output = ()`, so an
    // async block's tail value is discarded by construction.
    let rust = rewrite_one(
        "let mut rows = Vec::<u32>::new();\n\nfn C() -> Element {\n    task(async move { rows.push(1) });\n    return <p>{rows.len()}</p>;\n}",
    );
    assert!(has(&rust, "rows.update("), "got {rust}");
}

#[test]
fn a_write_in_an_async_block_leaves_what_it_used_borrowable_afterwards() {
    // `move |__v| __v.push(reponse)` took ownership of everything the
    // expression mentioned, so a line after it that used the same value
    // was a use-after-move -- reported against a generated file, for
    // code that would have compiled had the target been a plain local.
    // The value is bound first and only the binding is moved.
    let rust = rewrite_one(
        "let mut lignes = Vec::<String>::new();\n\nfn C() -> Element {\n    task(async move { let r = charger().await; lignes.push(r.clone()); journal(&r); });\n    return <p>{lignes.len()}</p>;\n}",
    );
    assert!(
        has(&rust, "let __a0 = r.clone();"),
        "the argument was not bound before the closure: {rust}"
    );
    assert!(
        has(&rust, "__v.push(__a0)"),
        "the closure did not take the binding: {rust}"
    );
    assert!(has(&rust, "journal(&r)"), "got {rust}");
}

#[test]
fn an_async_task_binds_a_token_its_writes_are_refused_by() {
    // Abandoning a future stops it making new writes. The ones already
    // posted are refused by a token the handles share with the `Task`.
    let rust = rewrite_one(
        "let mut rows = Vec::<u32>::new();\n\nfn C() -> Element {\n    task(async move { rows.push(1); });\n    return <p>{rows.len()}</p>;\n}",
    );
    assert!(has(&rust, "Cancel::new()"), "got {rust}");
    assert!(has(&rust, ".remote_until(&"), "got {rust}");
    assert!(has(&rust, "spawn_future_until("), "got {rust}");
}

// --- Anything a crate's macro writes, inside a page -----------------
//
// "It should work for any crate that uses a macro or whatever." A page
// is Rust, so a page may call a macro, derive a trait, or carry an
// attribute — and the `.rsx` compiler scans braces to find the JSX, so
// a macro with a brace body is exactly where a brace scanner goes wrong.

#[test]
fn a_macro_with_a_brace_body_inside_an_async_block_is_left_alone() {
    // `tokio::select! { … => … }`. The arms are braces that are not JSX
    // and not a closure, inside an argument the compiler rewrites.
    let source = "let mut n = 0;\n\nfn C() -> Element {\n    task(async move {\n        rustx::tokio::select! {\n            _ = tick() => { n += 1; }\n            _ = stop() => {}\n        }\n    });\n    return <p>{n}</p>;\n}";
    let rust = rewrite_one(source);
    assert!(has(&rust, "select!"), "the macro call was mangled: {rust}");
    assert!(
        has(&rust, "n.update("),
        "the write inside an arm was missed: {rust}"
    );
    assert_eq!(
        rust.matches('\n').count(),
        source.matches('\n').count(),
        "got {rust}"
    );
}

#[test]
fn a_derive_and_an_attribute_in_a_page_survive() {
    let source = "#[derive(Debug, Clone, PartialEq)]\npub struct Point {\n    pub at: f64,\n}\n\n#[allow(dead_code)]\nfn aside() -> u8 { 1 }\n\nfn C() -> Element {\n    return <p>ok</p>;\n}";
    let rust = rewrite_one(source);
    assert!(
        has(&rust, "#[derive(Debug, Clone, PartialEq)]"),
        "got {rust}"
    );
    assert!(has(&rust, "#[allow(dead_code)]"), "got {rust}");
}

#[test]
fn a_macro_that_takes_braces_in_the_body_of_a_component_is_left_alone() {
    // `vec![]`, `format!` with its own braces, and a declarative macro
    // whose body is a block — all before the `return`.
    let source = "fn C() -> Element {\n    let rows = vec![1, 2, 3];\n    let said = format!(\"{} rows\", rows.len());\n    let _held = matches!(rows.len(), 3);\n    return <p>{said}</p>;\n}";
    let rust = rewrite_one(source);
    assert!(has(&rust, "vec![1, 2, 3]"), "got {rust}");
    assert!(has(&rust, "format!(\"{} rows\""), "got {rust}");
}

#[test]
fn an_applications_own_async_fn_is_awaited_from_a_page() {
    // An `async fn` written anywhere in the crate, awaited in a page.
    // Nothing about it is the framework's business — which is the claim.
    let source = "let mut charge = 0;\n\nfn C() -> Element {\n    task(async move {\n        let got = crate::charger().await;\n        charge += got;\n    });\n    return <p>{charge}</p>;\n}";
    let rust = rewrite_one(source);
    assert!(has(&rust, "crate::charger().await"), "got {rust}");
    assert!(has(&rust, "charge.update("), "got {rust}");
}

#[test]
fn a_bare_async_block_in_a_component_is_a_task() {
    // JSX asks for no wrapper, so neither does this: an `async` block
    // written as a statement of a component is work that runs beside
    // the render, and `task(...)` around it said nothing the `async`
    // did not.
    let source = "let mut n = 0;\n\nfn C() -> Element {\n    async move {\n        n += 1;\n    };\n    return <p>{n}</p>;\n}";
    let rust = rewrite_one(source);
    assert!(
        has(&rust, "spawn_future_until("),
        "the block was not spawned: {rust}"
    );
    assert!(
        has(&rust, ".remote_until(&__cancel)"),
        "no handle was built for it: {rust}"
    );
    assert!(
        has(&rust, "n.update("),
        "the write inside it was missed: {rust}"
    );
    assert_eq!(
        rust.matches('\n').count(),
        source.matches('\n').count(),
        "got {rust}"
    );
}

#[test]
fn an_async_block_that_is_a_value_is_left_alone() {
    // `let held = async { … };` is a future the component holds, and
    // whatever it does with it is its business. Only a block written as
    // a statement is work to run.
    let source = "fn C() -> Element {\n    let held = async { 1u8 };\n    let _ = held;\n    return <p>ok</p>;\n}";
    let rust = rewrite_one(source);
    assert!(
        !has(&rust, "spawn_future"),
        "a future the component holds was spawned behind its back: {rust}"
    );
    assert!(has(&rust, "let held = async { 1u8 };"), "got {rust}");
}

#[test]
fn an_async_block_passed_to_something_is_left_alone() {
    let source = "fn C() -> Element {\n    let _ = taken(async { 1u8 });\n    return <p>ok</p>;\n}";
    let rust = rewrite_one(source);
    assert!(
        !has(&rust, "spawn_future"),
        "an argument was spawned: {rust}"
    );
}

#[test]
fn task_around_an_async_block_still_means_the_same_thing() {
    // The explicit form keeps working, and spawns once -- not twice.
    let source = "let mut n = 0;\n\nfn C() -> Element {\n    task(async move {\n        n += 1;\n    });\n    return <p>{n}</p>;\n}";
    let rust = rewrite_one(source);
    assert_eq!(count(&rust, "spawn_future_until("), 1, "got {rust}");
}

#[test]
fn a_bare_async_block_behind_a_comment_is_still_a_statement() {
    // What sits in front of a block is almost always a line saying what
    // it is for. Reading only the whitespace back made every explained
    // block look like the middle of an expression.
    let source = "let mut n = 0;\n\nfn C() -> Element {\n    // What this does, and the url \"http://example\" in it.\n    async move {\n        n += 1;\n    };\n    return <p>{n}</p>;\n}";
    let rust = rewrite_one(source);
    assert!(has(&rust, "spawn_future_until("), "got {rust}");
}

#[test]
fn an_await_before_the_return_does_not_block_the_render() {
    // A component is asked for the screen as it is now. What it waits
    // for, it waits for beside the render: the first frame gets nothing
    // and draws nothing, the frame after the future lands gets the
    // value, and the window never stopped.
    let source =
        "fn C() -> Element {\n    let greeting = fetch().await;\n    return <p>{greeting}</p>;\n}";
    let rust = rewrite_one(source);
    assert!(
        has(&rust, "rustx_engine::task::awaited("),
        "the await was left on the render thread: {rust}"
    );
    assert!(has(&rust, "let Some(greeting)"), "got {rust}");
    assert!(has(&rust, "else { return Element::Empty; }"), "got {rust}");
    assert!(has(&rust, "fetch()"), "the expression was lost: {rust}");
    // The future is built on the render thread and handed over to be
    // awaited elsewhere; the component itself stayed synchronous. With
    // nothing written after the `.await` the future is handed over as
    // it is -- `async move { __work.await }` is the same value as
    // `__work`, and emitting the block earned a
    // `clippy::redundant_async_block` in a file the developer cannot
    // edit. The block comes back as soon as there is a tail to run on
    // the answer, which the next test checks.
    assert!(
        has(&rust, "fetch() })"),
        "the future was not handed over as it is: {rust}"
    );
    assert!(
        !has(&rust, "async move { __work.await }"),
        "nothing follows the await, so the block is redundant: {rust}"
    );
    assert_eq!(
        rust.matches('\n').count(),
        source.matches('\n').count(),
        "got {rust}"
    );
}

#[test]
fn an_awaited_value_that_is_mutable_stays_mutable() {
    let source = "fn C() -> Element {\n    let mut rows = load().await;\n    rows.push(1);\n    return <p>{rows.len()}</p>;\n}";
    let rust = rewrite_one(source);
    assert!(has(&rust, "let Some(mut rows)"), "got {rust}");
}

#[test]
fn an_awaited_value_keeps_the_type_it_was_written_with() {
    let source =
        "fn C() -> Element {\n    let name: String = ask().await;\n    return <p>{name}</p>;\n}";
    let rust = rewrite_one(source);
    assert!(has(&rust, "let Some(name): Option<String>"), "got {rust}");
}

#[test]
fn an_awaited_expression_can_read_state() {
    // `fetch(id)` where `id` is a cell: the expression is left where it
    // was written, so the read in it is rewritten like any other.
    let source = "let mut id = 0;\n\nfn C() -> Element {\n    let got = fetch(id).await;\n    return <p onClick={move |_| id += 1}>{got}</p>;\n}";
    let rust = rewrite_one(source);
    assert!(has(&rust, "fetch(id.get())"), "the read was missed: {rust}");
    assert!(has(&rust, "rustx_engine::task::awaited("), "got {rust}");
}

#[test]
fn an_await_inside_an_async_block_is_left_alone() {
    let source = "let mut n = 0;\n\nfn C() -> Element {\n    async move {\n        tick().await;\n        n += 1;\n    };\n    return <p>{n}</p>;\n}";
    let rust = rewrite_one(source);
    assert!(has(&rust, "tick().await"), "got {rust}");
    assert!(!has(&rust, "task::awaited("), "got {rust}");
}

#[test]
fn an_await_that_is_not_the_value_of_a_let_is_refused_in_words() {
    let source = "fn C() -> Element {\n    ping().await;\n    return <p>ok</p>;\n}";
    let error = rustx_compiler::transpile::transpile(source).expect_err("refused");
    assert!(
        error.message.contains("await") && error.message.contains("async"),
        "got {error:?}"
    );
}

#[test]
fn work_after_the_await_goes_with_it() {
    // `.await.unwrap_or_else(…)` and `.await.ok()` are how anybody
    // writes this. The tail runs on the answer, which only exists
    // beside the window -- so it travels with the future rather than
    // being left on the render thread.
    let source = "fn C() -> Element {
    let texte = read(\"x\").await.unwrap_or_default();
    return <p>{texte}</p>;
}";
    let rust = rewrite_one(source);
    assert!(
        has(&rust, "async move { __work.await.unwrap_or_default() }"),
        "got {rust}"
    );
    assert!(has(&rust, "let Some(texte)"), "got {rust}");
    assert_eq!(
        rust.matches('\n').count(),
        source.matches('\n').count(),
        "got {rust}"
    );
}

#[test]
fn an_await_buried_in_an_argument_is_refused_in_words() {
    // `f(g().await)` waits for `g` before `f` is called, which is a wait
    // on the render thread whatever is done with the result.
    let source = "fn C() -> Element {
    let got = wrap(inner().await);
    return <p>{got}</p>;
}";
    let error = rustx_compiler::transpile::transpile(source).expect_err("refused");
    assert!(error.message.contains("await"), "got {error:?}");
}

#[test]
fn a_read_of_state_after_the_await_is_refused_in_words() {
    // What follows the await runs beside the window. A cell is not
    // there, so this is the same refusal an `async` block gets.
    let source = "let mut n = 0;

fn C() -> Element {
    let got = load().await.max(n);
    return <p onClick={move |_| n += 1}>{got}</p>;
}";
    let error = rustx_compiler::transpile::transpile(source).expect_err("refused");
    assert!(error.message.contains("after an `.await`"), "got {error:?}");
}

#[test]
fn an_accent_in_front_of_a_block_is_not_cut_in_half() {
    // The offsets here are bytes and the text is French: a comment
    // ending on an accented word put a slice boundary inside a
    // character, and the compiler panicked instead of compiling.
    let source = "let mut n = 0;

fn C() -> Element {
    // Le `async` le disait déjà.
    async move {
        n += 1;
    };
    return <p>{n}</p>;
}";
    let rust = rewrite_one(source);
    assert!(has(&rust, "spawn_future_until("), "got {rust}");
}

#[test]
fn a_refusal_is_one_sentence_of_prose_and_not_a_wall_of_spaces() {
    // A refusal is read by a developer in a terminal. A line continued
    // in the source carries a `\` or the indentation of the next line
    // lands in the message itself, and what they read is
    // "A value that            comes from a future".
    let walls = [
        "fn C() -> Element {\n    ping().await;\n    return <p>ok</p>;\n}",
        "fn C() -> Element {
    let mut compte = load().await;
    return <p onClick={move |_| compte += 1}>{compte}</p>;
}",
    ];
    for source in walls {
        let error = rustx_compiler::transpile::transpile(source).expect_err("refused");
        assert!(
            !error.message.contains("  "),
            "two spaces in a row: {:?}",
            error.message
        );
    }
}

#[test]
fn a_page_value_read_in_an_async_block_is_read_where_it_is() {
    // This is what an `Arc<Mutex<String>>` beside the page used to be
    // for: the block wants to know what the page says. The handle it
    // gets reads as well as writes, and the read happens where the
    // value is -- no copy is published, and no clone is added to a
    // write.
    let source = "let mut clicks = 0;

fn Page() -> Element {
    async move {
        let texte = format!(\"clics: {}\", clicks);
        envoyer(texte).await;
    };
    return <p onClick={move |_| clicks += 1}>{clicks}</p>;
}";
    let rust = rewrite_one(source);
    assert!(
        has(&rust, "reach_until(&__cancel)"),
        "the block did not ask for a handle it can read: {rust}"
    );
    assert!(
        has(&rust, "clicks.get()"),
        "the read was not rewritten: {rust}"
    );
    assert_eq!(
        rust.matches('\n').count(),
        source.matches('\n').count(),
        "got {rust}"
    );
}

#[test]
fn a_block_that_only_writes_keeps_the_handle_it_had() {
    // A write does not need to read, and a handle that reads asks more
    // of the type than a write does. A block that only writes must not
    // pay for a bound it has no use for.
    let source = "let mut compte = 0;

fn Page() -> Element {
    async move {
        compte += 1;
    };
    return <p>ok</p>;
}";
    let rust = rewrite_one(source);
    assert!(
        has(&rust, "remote_until(&__cancel)"),
        "a writing block changed handle: {rust}"
    );
    assert!(
        !has(&rust, "reach_until"),
        "a writing block asked to read: {rust}"
    );
}

#[test]
fn a_component_s_own_cell_read_in_an_async_block_is_still_refused() {
    // A page value lives in one place both sides reach. A cell belongs
    // to the instance that is drawing, and the instance is what goes
    // when the component does -- so this one keeps its refusal, and the
    // refusal says where the value belongs instead.
    let source = "fn Page() -> Element {
    let mut compte = 0;
    async move {
        let texte = format!(\"{}\", compte);
        envoyer(texte).await;
    };
    return <p onClick={move |_| compte += 1}>{compte}</p>;
}";
    let error = rustx_compiler::transpile::transpile(source).expect_err("refused");
    assert!(
        error.message.contains("own cell") && error.message.contains("top of the page"),
        "got {error:?}"
    );
}

#[test]
fn an_assignment_in_a_match_arm_stops_at_the_arm_and_not_at_the_next_one() {
    // What a developer writes the first time they answer a `Result` in a
    // handler. The end of the written value is the comma: an assignment
    // that read past it swallowed the arms that followed and emitted
    // `dit.set(String::new(), _ => dit = …)` -- which is not Rust, and
    // which the developer was told about as « this Rust does not parse »
    // on a line they had written correctly.
    let source = "fn Page() -> Element {\n    \
        let mut dit = String::new();\n    \
        return <button onClick={move |_| {\n        \
            match dit.len() {\n            \
                0 => dit = String::new(),\n            \
                _ => dit = String::from(\"autre\"),\n        \
            };\n    \
        }}>x</button>;\n}\n";

    let rust = transpile(source)
        .expect("a match in a handler is ordinary Rust")
        .rust;
    assert!(
        has(&rust, "set"),
        "neither arm was rewritten into a write: {rust}"
    );
    // The arms keep their arrows, so what is asserted is the thing that
    // actually broke: what comes out is Rust.
    assert!(
        syn::parse_file(&rust).is_ok(),
        "what came out does not parse: {rust}"
    );
}

#[test]
fn an_assignment_in_an_argument_list_stops_at_the_comma() {
    // The same rule, where it also matters: a comma that separates
    // arguments is not part of the value being written.
    let source = "fn Page() -> Element {\n    \
        let mut dit = String::new();\n    \
        return <button onClick={move |_| { \
            std::mem::drop((dit = String::new(), 1)); \
        }}>x</button>;\n}\n";

    let rust = transpile(source).expect("transpilable").rust;
    assert!(has(&rust, "set"), "the write was not rewritten: {rust}");
}

#[test]
fn a_name_in_a_comment_inside_an_async_block_is_left_alone() {
    // Everywhere else in the compiler, a name is looked for in the code
    // and not in the prose: `push_code` drops strings and comments
    // first. An `async` block was the one region looked at raw, so a
    // comment that mentioned the value came out rewritten -- the
    // developer's sentence about `compteur` became a sentence about
    // `compteur.get()`.
    let source = "let mut compteur = 0;\n\n\
        fn Page() -> Element {\n    \
            async move {\n        \
                // Ce que `compteur` vaut est lu plus bas.\n        \
                let dit = \"compteur\";\n        \
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;\n        \
                compteur += 1;\n        \
                drop(dit);\n    \
            };\n\n    \
            return <p>{compteur}</p>;\n}\n";

    let rust = transpile(source).expect("transpilable").rust;
    assert!(
        has(&rust, "Ce que `compteur` vaut"),
        "the comment was rewritten: {rust}"
    );
    assert!(
        has(&rust, "\"compteur\""),
        "the string literal was rewritten: {rust}"
    );
}

#[test]
fn a_method_of_that_name_on_something_else_is_not_a_read_of_the_state() {
    // `dit` is a value of the page, and `Echec::dit()` is a method
    // somebody else wrote. Reading the second as the first emitted
    // `dit.set(pourquoi.dit.get()())`, and then applied the same edit
    // twice over itself.
    let source = "let mut dit = String::new();\n\n\
        fn Page() -> Element {\n    \
            return <button onClick={move |_| { dit = autre().dit(); }}>x</button>;\n}\n\n\
        struct Autre;\n\
        impl Autre { fn dit(&self) -> String { String::new() } }\n\
        fn autre() -> Autre { Autre }\n";

    let rust = transpile(source).expect("transpilable").rust;
    assert!(
        has(&rust, "dit.set") || has(&rust, "dit . set"),
        "the write was not rewritten: {rust}"
    );
    assert!(
        !has(&rust, "dit.get()()") && !has(&rust, "dit . get () ()"),
        "a method name was read as the state: {rust}"
    );
}

#[test]
fn a_name_after_a_range_is_still_a_read() {
    // The rule above looks at the byte before the name, and a range
    // ends in a dot too: `0..combien` reads `combien`, and refusing it
    // would be a cure worse than the disease.
    let source = "fn Page() -> Element {\n    \
        let mut combien = 3;\n    \
        let total: usize = (0..combien).sum();\n    \
        return <button onClick={move |_| combien += 1}>{total}</button>;\n}\n";

    let rust = transpile(source).expect("transpilable").rust;
    assert!(
        has(&rust, "0 .. combien . get ()") || has(&rust, "0..combien.get()"),
        "a read at the end of a range was dropped: {rust}"
    );
}

#[test]
fn a_local_of_the_async_block_belongs_to_the_future() {
    // The memory of a loop: what it saw last time round. Nobody else
    // sees it, it survives nothing, and it has no reason to be state.
    // It was promoted to a cell of the component all the same, and then
    // refused to the block by the rule that protects cells -- a refusal
    // that is right for a cell and absurd for a local. The way round
    // was to declare it at the top of the page, which makes shared
    // state out of a loop counter.
    let source = "let mut terme = String::new();\n\n\
        fn Page() -> Element {\n    \
            async move {\n        \
                let mut dernier_vu = String::new();\n        \
                loop {\n            \
                    tokio::time::sleep(std::time::Duration::from_millis(1)).await;\n            \
                    if terme != dernier_vu {\n                \
                        dernier_vu = terme.clone();\n            \
                    }\n        \
                }\n    \
            };\n\n    \
            return <p>{terme}</p>;\n\
        }\n";

    let rust = transpile(source)
        .expect("a local of the block is not state")
        .rust;
    assert!(
        has(&rust, "let mut dernier_vu = String::new()"),
        "the block's own local was promoted: {rust}"
    );
    assert!(
        !has(&rust, "shared(\"dernier_vu\"") && !has(&rust, "dernier_vu.set"),
        "the block's own local became state: {rust}"
    );
    // And the page's value, which the block really does read, still is.
    assert!(
        has(&rust, "terme.get()"),
        "the page's value stopped being read where it is: {rust}"
    );
}

#[test]
fn a_local_of_a_handler_belongs_to_the_handler() {
    let source = "fn Page() -> Element {\n    \
        let mut total = 0;\n    \
        return <button onClick={move |_| {\n        \
            let mut pas = 0;\n        \
            while pas < 3 { pas += 1; total += pas; }\n    \
        }}>{total}</button>;\n}\n";

    let rust = transpile(source).expect("transpilable").rust;
    assert!(
        has(&rust, "let mut pas = 0"),
        "the handler's own local was promoted: {rust}"
    );
    assert!(
        has(&rust, "total.update") || has(&rust, "total . update"),
        "the component's own state stopped being written: {rust}"
    );
}

#[test]
fn an_inline_capture_of_a_format_string_reads_the_value() {
    // The most ordinary line in Rust since 2021, and the framework
    // required the style from before it: an inline capture lives inside
    // a literal, the rewrite reads names in code and not in prose, so
    // the capture took the handle and `rustc` said
    // `Shared<u64> doesn't implement Display`.
    let source = "fn Page() -> Element {\n    \
        let mut clics = 0;\n    \
        let dit = format!(\"clics: {clics}\");\n    \
        return <button onClick={move |_| clics += 1}>{dit}</button>;\n}\n";

    let rust = transpile(source).expect("transpilable").rust;
    assert!(
        has(&rust, "clics = clics.get()"),
        "the capture was left reading the handle: {rust}"
    );
    assert!(
        syn::parse_file(&rust).is_ok(),
        "what came out does not parse: {rust}"
    );
}

#[test]
fn an_inline_capture_in_an_async_block_reads_the_page() {
    // Where it matters most: the loop that writes a file.
    let source = "let mut clics = 0;\nlet mut ecrits = 0;\n\n\
        fn Page() -> Element {\n    \
            async move {\n        \
                let texte = format!(\"clics: {clics}\");\n        \
                if tokio::fs::write(\"x\", texte).await.is_ok() { ecrits += 1; }\n    \
            };\n\n    \
            return <p>{ecrits}</p>;\n\
        }\n";

    let rust = transpile(source).expect("transpilable").rust;
    assert!(
        has(&rust, "clics = clics.get()"),
        "the capture never reached the page value: {rust}"
    );
    assert!(
        has(&rust, "reach_until"),
        "the block was not given a handle that reads: {rust}"
    );
}

#[test]
fn a_capture_of_something_else_is_left_alone() {
    // Only the names that became state. A capture of a plain local is
    // already right, and a second argument for it would be a mistake.
    let source = "fn Page() -> Element {\n    \
        let mut clics = 0;\n    \
        let nom = \"labo\";\n    \
        let dit = format!(\"{nom}: {clics}\");\n    \
        return <button onClick={move |_| clics += 1}>{dit}</button>;\n}\n";

    let rust = transpile(source).expect("transpilable").rust;
    assert!(
        !has(&rust, "nom = nom.get()"),
        "a plain local was touched: {rust}"
    );
    assert!(
        has(&rust, "clics = clics.get()"),
        "the state was not read: {rust}"
    );
}

#[test]
fn an_escaped_brace_is_not_a_capture() {
    let source = "fn Page() -> Element {\n    \
        let mut clics = 0;\n    \
        let dit = format!(\"{{clics}} vaut {clics}\");\n    \
        return <button onClick={move |_| clics += 1}>{dit}</button>;\n}\n";

    let rust = transpile(source).expect("transpilable").rust;
    // One capture, so one argument — the escaped pair is text.
    assert_eq!(
        count(&rust, "clics = clics.get()"),
        1,
        "an escaped brace was counted as a capture: {rust}"
    );
}

#[test]
fn a_macro_that_is_not_a_format_is_left_alone() {
    // `vec!` has no format string, and a brace in a string it holds
    // means whatever the developer meant by it.
    let source = "fn Page() -> Element {\n    \
        let mut clics = 0;\n    \
        let noms = vec![\"{clics}\"];\n    \
        return <button onClick={move |_| clics += 1}>{noms.len()}</button>;\n}\n";

    let rust = transpile(source).expect("transpilable").rust;
    assert!(
        !has(&rust, "clics = clics.get()"),
        "an argument was appended to a macro that takes none: {rust}"
    );
}

#[test]
fn a_method_that_gives_something_back_still_leaves_the_closure_at_nothing() {
    // `battements.remove(0)` became `update(move |__v| __v.remove(__a0))`,
    // and `remove` gives back the element it removed: rustc answered
    // "expected `()`, found `Battement`" against a generated line, for
    // a method the developer is entitled to call.
    let source = "fn Page() -> Element {\n    \
         let mut battements: Vec<u32> = Vec::new();\n    \
         return <button onClick={move |_| battements.remove(0)}>x</button>;\n}\n";
    let rust = rewrite_one(source);
    assert!(
        has(&rust, "{ __v . remove (0) ; }") || has(&rust, "{ __v.remove(0); }"),
        "the closure's body should be a statement: {rust}"
    );
}

// ---------------------------------------------------------------------
// A write that something harmless sits in front of.
//
// `items.push(x)` is a write when it is a statement of its own, and a
// read when it feeds something else — so what decides is what comes
// before it. The test walked back over spaces and nothing else, so a
// comment line above the write made it a read: the emitted Rust was
// `items.get().push(x)`, which pushes into a copy and throws it away.
// Nothing failed to compile, nothing was logged, and the screen simply
// never changed. It is the worst failure a rewrite can have, and the
// laboratory's chart found it.
// ---------------------------------------------------------------------

const SHARED: &str = "let mut rows: Vec<String> = Vec::new();\nlet mut seconds = 0_u32;\n\n";

/// A page whose `async` block holds `body`.
fn in_an_async_block(body: &str) -> String {
    format!(
        "{SHARED}fn Page() -> Element {{\n    async move {{\n{body}\n    }};\n    return <p>{{rows.len()}}</p>;\n}}\n"
    )
}

fn pushes_into_the_state(rust: &str) -> bool {
    has(rust, "rows.update") && !has(rust, "rows.get().push")
}

#[test]
fn a_line_comment_before_a_write_does_not_turn_it_into_a_read() {
    let rust = rewrite_one(&in_an_async_block(
        "        // what the next line does\n        rows.push(String::new());",
    ));
    assert!(pushes_into_the_state(&rust), "got {rust}");
}

#[test]
fn a_block_comment_before_a_write_does_not_turn_it_into_a_read() {
    let rust = rewrite_one(&in_an_async_block(
        "        /* what the next line does */\n        rows.push(String::new());",
    ));
    assert!(pushes_into_the_state(&rust), "got {rust}");
}

#[test]
fn a_comment_on_the_same_line_as_the_statement_before_hides_nothing() {
    let rust = rewrite_one(&in_an_async_block(
        "        seconds += 1;   // one more\n        rows.push(String::new());",
    ));
    assert!(pushes_into_the_state(&rust), "got {rust}");
}

#[test]
fn a_block_that_closed_on_the_line_before_is_the_end_of_a_statement() {
    let rust = rewrite_one(&in_an_async_block(
        "        if seconds > 2 {\n            seconds = 0;\n        }\n        rows.push(String::new());",
    ));
    assert!(pushes_into_the_state(&rust), "got {rust}");
}

#[test]
fn two_slashes_inside_a_string_are_not_a_comment() {
    let rust = rewrite_one(&in_an_async_block(
        "        let url = \"https://example.com\";\n        rows.push(url);",
    ));
    assert!(pushes_into_the_state(&rust), "got {rust}");
}

#[test]
fn a_comment_before_a_read_leaves_it_a_read() {
    // The other direction, which is what the statement test is for:
    // `rows.len()` feeding something else must not become an update,
    // comment or no comment.
    let rust = rewrite_one(&in_an_async_block(
        "        // how many are there\n        let how_many = rows.len();\n        seconds = how_many as u32;",
    ));
    assert!(!has(&rust, "rows.update"), "a read became a write: {rust}");
}

/// A cell read in the component's own body, between the declaration and
/// the `return`.
///
/// Item 4 of the log of gaps, which had no test of its
/// own: reads in the markup and in handlers were rewritten and reads in
/// the body were not, which is the most natural of the three to write.
/// The code after the declaration was chosen by whole spans
/// (`span.start >= declaration.end`), and the span covering the body
/// begins *before* the declaration — so it was discarded entire, with
/// every read in it. `rustc` then refused a correct line with a message
/// about a type the developer never wrote.
#[test]
fn a_cell_read_in_the_body_of_its_component_is_rewritten() {
    let source = "fn Page() -> Element {\n    \
         let mut n = 0;\n    \
         let double = n * 2;\n    \
         return <button onClick={move |_| n += 1}>{double}</button>;\n\
         }\n";
    let rust = rewrite_one(source);
    let tight: String = rust.chars().filter(|each| !each.is_whitespace()).collect();
    assert!(
        tight.contains("letdouble=n.get()*2"),
        "the read in the body was left naming the cell:\n{rust}"
    );
}

/// The same for a page value, and for a read that is not the whole
/// initializer.
#[test]
fn a_page_value_read_in_the_body_of_a_component_is_rewritten() {
    let source = "let mut total = 0_usize;\n\n\
         fn Page() -> Element {\n    \
         let half = total / 2;\n    \
         return <button onClick={move |_| total += 1}>{half}</button>;\n\
         }\n";
    let rust = rewrite_one(source);
    let tight: String = rust.chars().filter(|each| !each.is_whitespace()).collect();
    assert!(
        tight.contains("lethalf=total.get()/2"),
        "the read in the body was left naming the handle:\n{rust}"
    );
}

/// Every refusal this crate can produce is prose, not a wall of spaces.
///
/// The existing test of that law names two sources. This one asks the
/// same question of every refusal the suite can reach, including the
/// ones added since — a refusal written with a `\` continuation whose
/// indentation leaks into the message is invisible to an assertion that
/// only looks for a fragment.
#[test]
fn no_refusal_this_crate_can_produce_is_a_wall_of_spaces() {
    let refused = [
        // A tag nested past the limit.
        format!(
            "fn Page() -> Element {{ return {}{}; }}",
            "<div>".repeat(rustx_compiler::parse::NESTING_LIMIT + 1),
            "</div>".repeat(rustx_compiler::parse::NESTING_LIMIT + 1)
        ),
        // A tag opened inside an expression and closed outside it.
        "fn Page() -> Element { return <p>{ vec![<br] }</p>; }".to_string(),
        // An `async` component.
        "async fn Page() -> Element { return <p>x</p>; }".to_string(),
        // A name declared twice.
        "fn Page() -> Element { let mut n = 0; let mut n = 1; return <button onClick={move |_| n += 1}>{n}</button>; }".to_string(),
        // A `keep` inside a `keep`.
        "fn Page() -> Element { keep(keep(1)); return <p>x</p>; }".to_string(),
        // A component written inside a handler.
        "fn Row() -> Element { return <p>r</p>; }\nfn Page() -> Element { return <button onClick={|_| { let _ = <Row />; }}>x</button>; }".to_string(),
        // An unknown tag, and an unknown attribute.
        "fn Page() -> Element { return <dvi>x</dvi>; }".to_string(),
        "fn Page() -> Element { return <div classname=\"a\">x</div>; }".to_string(),
        // A style object with a computed value, and one with a number.
        "fn Page() -> Element { let n = 1; return <div style={{ width: n }}>x</div>; }".to_string(),
        "fn Page() -> Element { return <div style={{ width: 20 }}>x</div>; }".to_string(),
        // A `.await` that is not the value of a `let`.
        "fn Page() -> Element { ping().await; return <p>ok</p>; }".to_string(),
        // An unclosed tag.
        "fn Page() -> Element { return <div>oops; }".to_string(),
    ];
    let mut seen = 0;
    for source in &refused {
        let Err(error) = rustx_compiler::transpile::transpile(source) else {
            continue;
        };
        seen += 1;
        assert!(
            !error.message.contains("  "),
            "two spaces in a row: {:?}",
            error.message
        );
        assert!(
            !error.message.contains('\n'),
            "a newline in a refusal: {:?}",
            error.message
        );
        assert!(!error.message.is_empty(), "an empty refusal for {source:?}");
    }
    assert!(seen >= 8, "only {seen} of these sources were refused");
}

// ------------------------------------------------- read-only handlers

#[test]
fn a_handler_that_only_reads_a_page_value_still_owns_its_handle() {
    // Two handlers, both of which only read. Each closure is `move`, so
    // the first takes the handle whole and the second is a use after
    // move -- a page that is accepted and then refused by rustc, in a
    // generated file nobody opened. The handler rewrite was reached
    // only from a *mutation*, so a handler that reads was left as it
    // was written, without the clone that makes it own its handle.
    let source = "let mut names: Vec<String> = Vec::new();\n\nfn C() -> Element {\n    return <div>\n        <button onClick={move |_| { show(names.len()); }}>a</button>\n        <button onClick={move |_| { show(names.len() + 1); }}>b</button>\n    </div>;\n}\n\nfn show(_n: usize) {}\n";
    let rust = rewrite_one(source);
    assert_eq!(
        count(&rust, "let names = names . clone ()"),
        2,
        "each handler needs its own handle: {rust}"
    );
    assert_eq!(
        count(&rust, "names . get () . len ()"),
        2,
        "both reads still go through the store: {rust}"
    );
}

#[test]
fn a_page_value_read_in_a_handler_and_on_the_screen_is_read_once_in_each() {
    let source = "let mut n: usize = 0;\n\nfn C() -> Element {\n    return <button onClick={move |_| { show(n); }}>{n}</button>;\n}\n\nfn show(_n: usize) {}\n";
    let rust = rewrite_one(source);
    assert_eq!(count(&rust, "n . get ()"), 2, "got {rust}");
    assert_eq!(count(&rust, "let n = n . clone ()"), 1, "got {rust}");
}

#[test]
fn a_task_started_by_a_handler_writes_through_remote_handles_and_is_held_by_the_component() {
    let rust = rewrite_one(
        "fn Saver() -> Element {\n    let mut said = String::new();\n    return <button onClick={move |_| {\n        task(async move {\n            said = \"saved\".to_string();\n        });\n    }}>{said.clone()}</button>;\n}\n",
    );
    assert!(has(&rust, "__bag"), "{rust}");
    assert!(has(&rust, "spawn_future_until"), "{rust}");
    assert!(has(&rust, "remote_until"), "{rust}");
    assert!(!has(&rust, "task ("), "the call survived: {rust}");
}

#[test]
fn a_task_in_a_handler_that_reads_a_local_first_is_still_a_task() {
    let rust = rewrite_one(
        "let mut said: String = String::new();\nlet mut secret: String = String::new();\nfn Saver() -> Element {\n    return <button onClick={move |_| {\n        let kept = secret.clone();\n        task(async move {\n            said = kept;\n        });\n    }}>{said.clone()}</button>;\n}\n",
    );
    assert!(!has(&rust, "task ("), "the call survived: {rust}");
    assert!(has(&rust, "__bag"), "{rust}");
}

#[test]
fn a_write_before_a_task_in_an_else_if_branch_is_a_write() {
    // The settings screen hit this: `busy = true;` right before `task(async move …)` in an
    // `else if` of a click handler came out as `busy.get() = true`.
    let source = r#"let mut news: String = String::new();
let mut found: bool = false;
let mut busy: bool = false;
let mut percent: u32 = 0;
let mut updated: bool = false;

fn Page() -> Element {
    return <main>{if updated {
    <button disabled={busy} onClick={move |_| {
        if updated {
            let _ = rustx::setup::restart();
        } else if found {
            busy = true;
            task(async move {
                match rustx::setup::install_update(|done| { percent = done as u32; news = format!("{}%", percent); }) {
                    Ok(()) => { updated = true; news = "ok".to_string(); }
                    Err(why) => news = why,
                }
                busy = false;
            });
        } else {
            busy = true;
            news = "Checking".to_string();
            task(async move {
                busy = false;
            });
        }
    }}>x</button>
    } else {
        <div></div>
    }}</main>;
}
"#;
    let rust = rewrite_one(source).replace(" . ", ".").replace(" (", "(");
    assert!(
        !has(&rust, "busy.get() = true"),
        "a write became a read:\n{rust}"
    );
}

// BUG.md: `store.field` copied the whole `store` to read one field.
const FIELDS: &str = "#[derive(Clone)]\nstruct Store { level: i32, name: String }\nlet mut store: Store = Store { level: 1, name: String::new() };\n\nfn Page() -> Element {\n    let n = store.level;\n    let shown = store.name.len();\n    return <div onClick={move |_| store.level = 2}>{n}{shown}{store.name.clone()}</div>;\n}\n";

#[test]
fn reading_a_field_of_a_page_value_copies_the_field_and_not_the_whole_value() {
    let rust = rewrite_one(FIELDS);
    assert!(
        has(&rust, "with (| __s | __s . level . clone ())")
            || has(&rust, "with(|__s| __s.level.clone())"),
        "{rust}"
    );
    assert!(
        has(&rust, "__s . name . clone ()") || has(&rust, "__s.name.clone()"),
        "{rust}"
    );
    assert!(
        !has(&rust, "store . get () . level") && !has(&rust, "store.get().level"),
        "the whole value was still copied: {rust}"
    );
}

#[test]
fn a_method_called_on_a_page_value_still_reads_the_whole_value() {
    let rust = rewrite_one(
        "#[derive(Clone)]\nstruct S { a: i32 }\nimpl S { fn double(&self) -> i32 { self.a * 2 } }\nlet mut s: S = S { a: 1 };\n\nfn Page() -> Element {\n    let d = s.double();\n    return <div>{d}</div>;\n}\n",
    );
    assert!(has(&rust, "get ()") || has(&rust, "get()"), "{rust}");
    assert!(
        !has(&rust, "__s . double") && !has(&rust, "__s.double"),
        "a method is not a field: {rust}"
    );
}

// BUG.md: `let outcome = store.exec(line)` where `exec` takes `&mut self` was E0596.
#[test]
fn a_method_that_takes_mut_self_is_called_through_the_cell_not_on_a_copy() {
    let dir = std::env::temp_dir().join(format!("rustx-mutating-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(
        dir.join("src").join("store.rs"),
        "impl Store {\n    pub fn bump_and_report(&mut self, by: i32) -> String { self.level += by; format!(\"{}\", self.level) }\n    pub fn peek_level(&self) -> i32 { self.level }\n}\n",
    )
    .unwrap();
    let found = rustx_compiler::build::mutating_methods(&dir.join("app"));
    assert!(
        found.contains(&"bump_and_report".to_string()),
        "the `&mut self` method is found"
    );
    assert!(
        !found.contains(&"peek_level".to_string()),
        "a `&self` method is not"
    );
    rustx_compiler::rewrite::declare_mutating(found);
    let rust = rewrite_one(
        "#[derive(Clone)]\nstruct Store { level: i32 }\nlet mut store: Store = Store { level: 1 };\n\nfn Page() -> Element {\n    return <button onClick={move |_| { let said = store.bump_and_report(2); drop(said); }}>go</button>;\n}\n",
    );
    assert!(has(&rust, "update_with"), "{rust}");
    assert!(
        !has(&rust, "store.get().bump_and_report")
            && !has(&rust, "store . get () . bump_and_report"),
        "{rust}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// BUG.md: `store.open = !store.open` read `store` inside the write borrow of `update`: a panic ("already borrowed"), on a click.
#[test]
fn an_assignment_that_reads_the_value_it_writes_reads_a_snapshot_taken_before() {
    let rust = rewrite_one(
        "#[derive(Clone)]\nstruct S { open: bool }\nlet mut s: S = S { open: false };\n\nfn Page() -> Element {\n    return <button onClick={move |_| s.open = !s.open}>go</button>;\n}\n",
    );
    assert!(
        has(&rust, "let __r = s . get ()") || has(&rust, "let __r = s.get()"),
        "{rust}"
    );
    assert!(
        !has(&rust, "update (| __v | { __v . open = ! s . get ()")
            && !has(&rust, "update(|__v| { __v.open = !s.get()"),
        "the read is still inside the write borrow: {rust}"
    );
    let compound = rewrite_one(
        "fn Page() -> Element {\n    let mut n = 1;\n    return <button onClick={move |_| n += n}>{n}</button>;\n}\n",
    );
    assert!(
        compound.contains("let __a0 = ") && compound.contains("__a0"),
        "{compound}"
    );
}

/// Whether `piece` is in `rust`, spacing aside: Rust between braces is
/// copied as written, and what the compiler adds prints as tokens.
fn has(rust: &str, piece: &str) -> bool {
    let squash = |text: &str| {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
    };
    squash(rust).contains(&squash(piece))
}

/// How many times `piece` is in `rust`, spacing aside.
fn count(rust: &str, piece: &str) -> usize {
    let squash = |text: &str| {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
    };
    squash(rust).matches(&squash(piece)).count()
}

// BUG.md (mnemo): a `get(&mut self)` of the application's own made every
// `HashMap::get` read in a render a write during the render.
#[test]
fn a_get_that_takes_mut_self_does_not_make_every_get_a_write() {
    let dir = std::env::temp_dir().join(format!("rustx-get-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(
        dir.join("src").join("cache.rs"),
        "impl Cache {\n    pub fn get(&mut self, key: &str) -> Option<String> { self.hits += 1; None }\n    pub fn refresh(&mut self) {}\n}\n",
    )
    .unwrap();
    let found = rustx_compiler::build::mutating_methods(&dir.join("app"));
    assert!(!found.contains(&"get".to_string()), "{found:?}");
    assert!(found.contains(&"refresh".to_string()), "{found:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

// BUG.md (mnemo): the `=>` of a match arm guarded by `a || flag` was read
// as `flag = …`, a write during the render.
#[test]
fn a_page_value_at_the_end_of_a_match_guard_is_read_not_written() {
    let rust = rewrite_one(
        "let mut dash_present = false;\nlet mut cond = false;\n\nfn Page() -> Element {\n    let r: Result<i32, ()> = Ok(1);\n    let t = match r {\n        Ok(p) if cond || dash_present => p,\n        _ => 0,\n    };\n    return <div>{t}</div>;\n}\n",
    );
    assert!(
        has(&rust, "dash_present.get()") || has(&rust, "dash_present . get ()"),
        "{rust}"
    );
    let rust = rewrite_one(
        "let mut dash_present = false;\n\nfn Page() -> Element {\n    let t = match if dash_present { 1 } else { 2 } {\n        1 => 3,\n        _ => 0,\n    };\n    return <div>{t}</div>;\n}\n",
    );
    assert!(has(&rust, "dash_present.get()"), "{rust}");
}

#[test]
fn a_page_fn_called_from_an_async_loop_runs_on_the_thread_that_draws() {
    // Found building an application: `helper` wrote `seen`, the loop
    // called it, and the write never showed -- on a runtime worker the
    // fn bound a second, empty `seen` of that thread's own.
    let rust = rewrite_one(
        "let mut seen = 0;\n\nfn helper(by: u32) { seen += by; }\n\nfn C() -> Element {\n    task(async move { loop { helper(2); tick(); } });\n    return <p>{seen}</p>;\n}",
    );
    assert!(
        has(&rust, "rustx_dom::state::page_until(&__cancel)"),
        "got {rust}"
    );
    assert!(
        has(
            &rust,
            "{ let __args = (2,); __page.run(move || helper(__args.0)) }"
        ),
        "got {rust}"
    );
    assert!(
        has(&rust, "tick();"),
        "a call to another fn was touched: {rust}"
    );
}

#[test]
fn a_page_fn_whose_result_an_async_block_reads_is_refused_in_words() {
    let said = transpile(
        "let mut seen = 0;\n\nfn count() -> u32 { seen }\n\nfn C() -> Element {\n    task(async move { let n = count(); });\n    return <p>{seen}</p>;\n}",
    )
    .expect_err("should refuse");
    let said = format!("{said:?}");
    assert!(said.contains("`count`"), "got {said}");
    assert!(said.contains("statement"), "got {said}");
}
