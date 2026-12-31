//! A whole file in, a whole file out, and the positions kept.

use rustx_compiler::transpile::transpile;

#[test]
fn rust_outside_jsx_is_copied_through_untouched() {
    let source = "use std::fmt;\n\nfn helper(x: u8) -> u8 { x + 1 }\n";
    assert_eq!(transpile(source).unwrap().rust, source);
}

#[test]
fn every_rsx_line_maps_to_the_line_it_generated() {
    // Review Focus 3: a rustc error must point at the .rsx line.
    let source =
        "fn App() -> Element {\n    let name = missing_fn();\n    return <div>{name}</div>;\n}\n";
    let out = transpile(source).unwrap();

    let generated = out
        .rust
        .lines()
        .position(|l| l.contains("missing_fn"))
        .unwrap()
        + 1;
    assert_eq!(out.map.to_rsx(generated), Some(2));
}

#[test]
fn the_mapping_holds_after_jsx_that_expands_over_several_lines() {
    let source = "fn App() -> Element {\n    return <ul>\n        <li>a</li>\n    </ul>;\n}\nfn after() -> u8 { 7 }\n";
    let out = transpile(source).unwrap();

    let generated = out
        .rust
        .lines()
        .position(|l| l.contains("fn after"))
        .unwrap()
        + 1;
    assert_eq!(out.map.to_rsx(generated), Some(6));
}

#[test]
fn transpiling_is_deterministic() {
    let source = "fn App() -> Element { return <div><span>a</span><b>c</b></div>; }";
    assert_eq!(
        transpile(source).unwrap().rust,
        transpile(source).unwrap().rust
    );
}

#[test]
fn a_line_inside_a_region_maps_to_the_start_of_that_region() {
    // A region used to collapse onto one generated line and everything
    // after it slid up, so a line inside the region resolved to the line
    // of its *closing* tag — for a 60-line page, up to 60 lines past the
    // mistake. It now resolves to the line the region opened on, which is
    // where the developer can see the whole thing at once.
    //
    // Landing on the exact line inside a region would mean placing each
    // emitted child on the line its source started on; the region is one
    // expression today: a `for` is a statement, and `.map(…).collect()`
    // is the idiom that fits where an expression is wanted.
    let source =
        "fn App() -> Element {\n    return <ul>\n        <li>{bad()}</li>\n    </ul>;\n}\n";
    let out = transpile(source).unwrap();

    let generated = out.rust.lines().position(|l| l.contains("bad")).unwrap() + 1;
    assert_eq!(out.map.to_rsx(generated), Some(2));
}

#[test]
fn every_line_of_the_generated_file_lines_up_with_the_one_it_came_from() {
    let source = "fn App() -> Element {\n    return <ul>\n        <li>a</li>\n    </ul>;\n}\nfn after() -> u8 { 7 }\n";
    let out = transpile(source).unwrap();

    assert_eq!(
        out.rust.lines().count(),
        source.lines().count(),
        "the two files no longer have the same number of lines:\n{}",
        out.rust
    );
    for line in 1..=source.lines().count() {
        assert_eq!(out.map.to_rsx(line), Some(line), "line {line}");
    }
}

#[test]
fn a_line_inside_a_region_resolves_forwards_too() {
    let source = "fn App() -> Element {\n    return <ul>\n        <li>a</li>\n    </ul>;\n}\n";
    let out = transpile(source).unwrap();
    assert_eq!(out.map.to_generated(3), Some(3));
}

#[test]
fn an_async_component_is_refused_in_words() {
    // Typing `async` in front of a component is a reasonable guess —
    // work that waits is what `task` is for — and the compiler used to
    // let it through, so what the developer got was rustc refusing to
    // cast a future to a function in a file they had never seen.
    let source = "async fn Page() -> Element {\n    return <p>bonjour</p>;\n}\n";
    let error = rustx_compiler::transpile::transpile(source).expect_err("refused");
    assert_eq!(error.line, 1, "{error:?}");
    assert!(
        error.message.contains("async") && error.message.contains("task"),
        "an unhelpful refusal: {}",
        error.message
    );
}

/// C3: two independent mistakes in two markup regions are both reported,
/// each on its own line; `transpile` still gives the first.
#[test]
fn two_mistakes_in_two_regions_are_both_reported() {
    let source = "fn A() -> Element {\n    return <div title=5>a</div>;\n}\n\nfn B() -> Element {\n    return <p>ok</p>;\n}\n\nfn C() -> Element {\n    return <ul hidden=x>b</ul>;\n}\n";
    let errors = rustx_compiler::transpile::transpile_all(source).unwrap_err();
    let lines: Vec<usize> = errors.iter().map(|e| e.line).collect();
    assert_eq!(lines, vec![2, 10], "{errors:?}");
    assert_eq!(transpile(source).unwrap_err().line, 2);
    // A page with no mistake is unchanged.
    let fine = "fn B() -> Element {\n    return <p>ok</p>;\n}\n";
    assert_eq!(
        rustx_compiler::transpile::transpile_all(fine).unwrap().rust,
        transpile(fine).unwrap().rust
    );
}

/// A page of `n` components, each with its state, a handler and markup in
/// braces: about 20 lines each.
fn synthetic_page(n: usize) -> String {
    let mut page = String::from("let mut shared: i32 = 0;\n\n");
    for i in 0..n {
        page.push_str(&format!(
            "fn Card{i}(label: String) -> Element {{\n\
             \x20   let mut count = 0;\n\
             \x20   let mut open = false;\n\
             \x20   let doubled = count * 2;\n\
             \x20   return <div class=\"card\">\n\
             \x20       <h2>{{label.clone()}}</h2>\n\
             \x20       <button onClick={{move |_| {{ count += 1; shared += 1; }}}}>{{count}}</button>\n\
             \x20       <button onClick={{move |_| open = !open}}>toggle</button>\n\
             \x20       {{if open {{\n\
             \x20           <ul>\n\
             \x20               <li>{{doubled}}</li>\n\
             \x20               <li>{{shared}}</li>\n\
             \x20               <li>{{format!(\"{{}} items\", count)}}</li>\n\
             \x20           </ul>\n\
             \x20       }} else {{\n\
             \x20           <p>closed</p>\n\
             \x20       }}}}\n\
             \x20   </div>;\n\
             }}\n\n"
        ));
    }
    page
}

/// `cargo test --release -p rustx-compiler --test transpile -- --ignored --nocapture`:
/// C1's guard, a 2 000-line page under 100 ms.
#[test]
#[ignore = "a measurement, run in release"]
fn a_two_thousand_line_page_transpiles_in_under_100_ms() {
    let page = synthetic_page(100);
    assert!(
        page.lines().count() >= 2000,
        "{} lines",
        page.lines().count()
    );
    transpile(&page).expect("the page compiles");
    let mut times: Vec<f64> = (0..5)
        .map(|_| {
            let t = std::time::Instant::now();
            transpile(&page).expect("the page compiles");
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    times.sort_by(f64::total_cmp);
    eprintln!("{} lines: median {:.1} ms", page.lines().count(), times[2]);
    assert!(times[2] < 100.0, "{:.1} ms", times[2]);
}

#[test]
fn an_error_in_a_file_saved_with_crlf_points_at_what_was_written() {
    // `\r\n` is two bytes; counting one per line put the offset of an
    // error further down a little earlier for every line above it.
    let lf = "let mut n = 0;\n\nfn Page() -> Element {\n    return <p class=>{n}</p>;\n}\n";
    let crlf = lf.replace('\n', "\r\n");
    let at = |source: &str| {
        let error = transpile(source).expect_err("`class` has no value");
        (
            error.line,
            source[error.offset..].chars().take(8).collect::<String>(),
        )
    };
    assert_eq!(at(&crlf), at(lf), "the same place in both files");
}

#[test]
fn tags_nested_twenty_deep_in_braces_transpile_at_once() {
    // Each piece was expanded three times per level it sat under: 12
    // levels took 58 ms, 20 would have taken minutes (C6). Expanded once
    // each, it is linear; the bound is generous for a loaded CI machine.
    let mut inner = String::from("<p>{n}</p>");
    for _ in 0..20 {
        inner = format!("<div>{{ if n > 0 {{ {inner} }} else {{ <span/> }} }}</div>");
    }
    let source = format!("let mut n = 1;\n\nfn Page() -> Element {{\n    return {inner};\n}}\n");
    let started = std::time::Instant::now();
    transpile(&source).expect("twenty levels transpile");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
}
