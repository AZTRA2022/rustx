//! What a screen reader is told: `role` and `aria-label` written in a page
//! reach the AccessKit tree (`a11y` feature).
#![cfg(feature = "a11y")]

use accesskit::Role;
use blitz_dom::Document as _;
use rustx_dom::{AttributeValue, Element};

#[test]
fn a_role_and_an_aria_label_reach_the_accessibility_tree() {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><body><div id=app></div></body></html>",
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    rustx_runtime::engine::ready(vec!["app".into()]);
    rustx_runtime::render::mount_app(
        || {
            Element::tag("div")
                .child(
                    Element::tag("button")
                        .attribute("aria-label", AttributeValue::Text("Close the panel".into()))
                        .child(Element::Text("×".into()))
                        .build(),
                )
                .child(
                    Element::tag("div")
                        .attribute("role", AttributeValue::Text("slider".into()))
                        .attribute("aria-label", AttributeValue::Text("Zoom".into()))
                        .build(),
                )
                .build()
        },
        "app",
    )
    .expect("mounted");
    doc.apply(&rustx_runtime::engine::take_ops());
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    let tree = doc.inner().build_accessibility_tree();
    let find = |label: &str| {
        tree.nodes
            .iter()
            .find(|(_, n)| n.label() == Some(label))
            .map(|(_, n)| n.role())
    };
    assert_eq!(find("Close the panel"), Some(Role::Button));
    assert_eq!(find("Zoom"), Some(Role::Slider));
}
