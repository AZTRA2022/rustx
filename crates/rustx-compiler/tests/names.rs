//! A page's state may share its name with a tag or an attribute: markup
//! nested in a `{…}` is markup, not a read of that state.

#[test]
fn a_state_named_like_a_tag_leaves_nested_markup_alone() {
    let page = "let mut section: String = String::new();\nlet mut title: String = String::new();\n\
fn A() -> Element {\n    return <div>{if section.is_empty() { <section title=\"x\"><h2>{title.clone()}</h2></section> } else { <span></span> }}</div>;\n}\n";
    let built = rustx_compiler::transpile::transpile(page).expect("the page compiles");
    let text = format!("{built:?}");
    assert!(text.contains("section"), "the tag is still there");
}

#[test]
fn a_state_named_like_a_field_leaves_the_field_alone() {
    let page = "let mut path: String = String::new();\n\
fn A() -> Element {\n    let e = Entry { path: path.clone(), size: 1 };\n    let shown = match e { Entry { path: at, .. } => at };\n    return <div onClick={move |_| { path = shown.clone(); }}>{e.size.to_string()}</div>;\n}\n";
    let built = rustx_compiler::transpile::transpile(page).expect("the page compiles");
    let text = format!("{built:?}");
    assert!(
        !text.contains("path.get():"),
        "a field name is not a read: {text}"
    );
    assert!(text.contains("path.get()"), "the read is still a read");
}

#[test]
fn a_let_in_a_handler_that_shadows_a_state_is_a_local() {
    // B-078: it became `let picked.set(…)`.
    let page = "let mut picked: String = String::new();\nlet mut kind: String = String::new();\n\
fn A() -> Element {\n    return <div onClick={move |_| { let picked = \"x\".to_string(); kind = picked; }}>{\"a\"}</div>;\n}\n";
    let built = rustx_compiler::transpile::transpile(page).expect("the page compiles");
    let text = format!("{built:?}");
    assert!(
        !text.contains("picked . set") && !text.contains("picked.set"),
        "a binding is no write: {text}"
    );
    assert!(
        text.contains("kind . set (picked)") || text.contains("kind.set(picked)"),
        "the write is still a write: {text}"
    );
}
