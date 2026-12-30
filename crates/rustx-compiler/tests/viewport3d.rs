//! `<Viewport3D id="…" />` — the framework's own wgpu surface.

use rustx_compiler::transpile::transpile;

fn rewrite_one(source: &str) -> String {
    transpile(source).expect("transpilable").rust
}

fn refusal(source: &str) -> String {
    transpile(source).expect_err("should be refused").message
}

#[test]
fn a_viewport3d_becomes_its_element() {
    let rust = rewrite_one(
        "fn P() -> Element {\n    return <Viewport3D id=\"model\" class=\"w-full h-96\" />;\n}",
    );
    assert!(rust.contains("\"rx-viewport3d\""), "got {rust}");
    assert!(rust.contains("\"model\""), "got {rust}");
    assert!(!rust.contains("Foreign"), "not an npm component: {rust}");
}

#[test]
fn a_viewport3d_needs_an_id() {
    let message = refusal("fn P() -> Element {\n    return <Viewport3D class=\"w-full\" />;\n}");
    assert!(message.contains("needs an `id`"), "got {message}");
}

#[test]
fn a_viewport3d_holds_nothing() {
    let message =
        refusal("fn P() -> Element {\n    return <Viewport3D id=\"m\"><p>x</p></Viewport3D>;\n}");
    assert!(message.contains("holds nothing"), "got {message}");
}

#[test]
fn a_page_s_own_viewport3d_component_wins() {
    let rust = rewrite_one(
        "fn Viewport3D() -> Element {\n    return <p>mine</p>;\n}\n\
         fn P() -> Element {\n    return <Viewport3D />;\n}",
    );
    assert!(!rust.contains("rx-viewport3d"), "got {rust}");
}
