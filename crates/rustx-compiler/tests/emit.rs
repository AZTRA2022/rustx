//! The Rust a JSX region becomes.

use rustx_compiler::emit::{Context, emit};
use rustx_compiler::parse::parse_jsx;
use rustx_compiler::{CompileError, scan::find_jsx};

fn node(source: &str) -> rustx_compiler::ast::Node {
    let span = find_jsx(source).expect("scannable")[0];
    parse_jsx(source, span).expect("parsable")
}

/// A file with no components of its own, which is what these tests are
/// about: the elements.
fn context(source: &str) -> Context<'_> {
    Context {
        components: &[],
        source,
    }
}

fn emit_one(source: &str) -> String {
    emit(&node(source), &context(source)).expect("emittable")
}

fn emit_one_err(source: &str) -> CompileError {
    emit(&node(source), &context(source)).expect_err("should refuse")
}

#[test]
fn a_tag_becomes_a_chain_of_constructors() {
    let rust = emit_one(r#"<div className="row">hi</div>"#);
    assert!(
        rust.contains(r#"Element :: tag ("div")"#) || rust.contains(r#"Element::tag("div")"#),
        "got {rust}"
    );
    assert!(
        rust.contains(r#"attribute ("class""#),
        "className should reach the DOM as class: {rust}"
    );
    assert!(rust.contains("hi"), "got {rust}");
}

#[test]
fn an_event_attribute_becomes_a_handler_not_an_attribute() {
    let rust = emit_one("<button onClick={|_| ()}>go</button>");
    assert!(rust.contains("handler"), "got {rust}");
    assert!(!rust.contains("attribute (\"onClick\""), "got {rust}");
}

#[test]
fn an_unknown_attribute_is_refused_by_name() {
    // Review Focus 4: a typo must not be silently dropped.
    let error = emit_one_err(r#"<div classname="row" />"#);
    assert!(error.message.contains("classname"), "got {}", error.message);
    assert!(
        error.message.contains("className"),
        "a suggestion is expected: {}",
        error.message
    );
}

#[test]
fn text_is_emitted_as_a_string_literal_not_as_code() {
    // Review Focus 2, the other half: text must never become source.
    let rust = emit_one(r#"<p>{"}"} and " and \</p>"#);
    assert!(
        rust.contains("Element :: Text") || rust.contains("Element::Text"),
        "got {rust}"
    );
}

#[test]
fn an_expression_child_needs_no_conversion_from_the_developer() {
    // `{clicks}`, never `{clicks.to_string()}`.
    let rust = emit_one("<p>{count}</p>");
    assert!(rust.contains("into_element"), "got {rust}");
    assert!(
        !rust.contains("to_string"),
        "the developer's expression was rewritten: {rust}"
    );
}

#[test]
fn an_unknown_tag_is_refused_by_name() {
    // Props fail closed; tags must too. `<dvi>` becomes an inert
    // HTMLUnknownElement and a blank area on screen — silence is exactly
    // what the document forbids.
    let error = emit_one_err(r#"<dvi className="x"></dvi>"#);
    assert!(error.message.contains("dvi"), "got {}", error.message);
    assert!(
        error.message.contains("div"),
        "no suggestion: {}",
        error.message
    );
}

#[test]
fn a_component_tag_is_a_library_component() {
    // Every TSX author writes `<Card />` on the first day, and that is
    // now what it means: a component off npm, found by its name in the
    // page among the libraries the application installed.
    let rust = emit_one("<Card />");
    assert!(rust.contains("Element :: Foreign"), "got {rust}");
    assert!(rust.contains("\"Card\""), "got {rust}");
}

#[test]
fn an_icon_can_be_drawn() {
    // No SVG attributes meant no icon could be drawn at all.
    let rust = emit_one(
        r#"<svg viewBox="0 0 16 16" xmlns="http://www.w3.org/2000/svg"><path d="M1 1 L8 8" stroke="currentColor" fill="none" /></svg>"#,
    );
    assert!(rust.contains("viewBox"), "got {rust}");
    assert!(rust.contains("stroke"), "got {rust}");
}

#[test]
fn a_suggestion_is_only_offered_when_it_is_plausible() {
    // `bar` once suggested `dir`, which helps nobody.
    let error = emit_one_err(r#"<div bar="1"></div>"#);
    assert!(
        !error.message.contains("did you mean"),
        "noise instead of silence: {}",
        error.message
    );
}

#[test]
fn a_boolean_attribute_is_presence_and_not_the_word_false() {
    // `disabled={busy}` as `disabled="false"` is a button that cannot
    // be clicked for as long as it is not busy -- the opposite of what
    // was written, on the line the documentation recommends. HTML never
    // looks at a boolean attribute's value.
    let rust = emit_one("<button disabled={busy}>go</button>");
    assert!(
        rust.contains("Flag (busy)") || rust.contains("Flag(busy)"),
        "a boolean attribute has to be a flag: {rust}"
    );
    assert!(
        !rust.contains("busy) . to_string") && !rust.contains("(busy).to_string"),
        "a bool must not be stringified: {rust}"
    );
}

#[test]
fn an_attribute_that_is_not_boolean_is_still_the_text_it_displays_as() {
    let rust = emit_one("<progress value={done} />");
    assert!(rust.contains("to_string"), "got {rust}");
    assert!(!rust.contains("Flag"), "got {rust}");
}

#[test]
fn a_bare_boolean_attribute_is_still_a_flag() {
    let rust = emit_one("<input required />");
    assert!(rust.contains("Flag"), "got {rust}");
}

/// Every handler shape the glass-notes report named: the region must end
/// at the tag's real end, and what it becomes must be one Rust expression.
#[test]
fn handlers_with_blocks_closures_matches_strings_and_comments_stay_one_expression() {
    let shapes = [
        "<button onClick={move |_| count += 1} />",
        "<input onInput={move |event| note = event.value} />",
        "<button onClick={move |_| {\n    if condition {\n        action();\n    }\n}} />",
        "<button onClick={move |_| {\n    items.iter().for_each(|item| {\n        process(item);\n    });\n}} />",
        "<button onClick={move |_| {\n    match state {\n        0 => first(),\n        1 => second(),\n        _ => fallback(),\n    }\n}} />",
        "<input\n    onInput={move |event| value = event.value}\n    onChange={move |_| validate()}\n    onKeyDown={move |event| handle_key(event)}\n/>",
        // Braces in a string, a raw string, a line comment and a nested
        // block comment: none of them closes the attribute.
        "<button onClick={move |_| {\n    // a } in a comment\n    let s = \"a } {\";\n    let r = r#\"raw } {\"#;\n    /* outer /* inner } */ still { */\n    note = format!(\"{s}{r}\");\n}}>go</button>",
        // The glass-notes shape: closing braces at the left margin.
        "<button aria-label={label} onClick={move |_| {\n        match which.as_str() {\n            \"bold\" => bold = !bold,\n        other => align = other.to_string(),\n}\n}}>{Glyph(path)}</button>",
        "<div className={if on { \"a\" } else { \"b\" }} style={{ color: \"red\" }}><svg viewBox=\"0 0 1 1\"><path d={d} onClick={move |_| go()} /></svg></div>",
    ];
    for source in shapes {
        let spans = find_jsx(source).expect("scannable");
        assert_eq!(spans.len(), 1, "one region in {source}");
        assert_eq!(
            spans[0].end,
            source.len(),
            "the region ends at the tag's end: {source}"
        );
        let rust = emit_one(source);
        assert!(rust.contains("handler"), "got {rust}");
        syn::parse_str::<syn::Expr>(&rust)
            .unwrap_or_else(|error| panic!("{error} in the Rust of {source}:\n{rust}"));
    }
}

#[test]
fn a_line_comment_naming_a_tag_between_children_is_only_a_comment() {
    // uniform_app: "unclosed tag <div>" for a `//` line that names a tag.
    let source = "<div>\n    <p>a</p>\n    // Blitz draws <select> without its options: buttons instead.\n    <p>b</p>\n</div>";
    let rust = emit_one(source);
    assert!(
        !rust.contains("select"),
        "the comment reached the page: {rust}"
    );
    assert!(
        rust.contains("\"a\"") && rust.contains("\"b\""),
        "got {rust}"
    );
}
