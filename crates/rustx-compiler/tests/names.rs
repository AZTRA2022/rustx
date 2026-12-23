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
    assert!(!text.contains("path.get():"), "a field name is not a read: {text}");
    assert!(text.contains("path.get()"), "the read is still a read");
}
