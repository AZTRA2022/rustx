//! The page's JavaScript in a native window: a node handed to "React"
//! (here a tiny stand-in with the same `window.__rustx_react` contract) is
//! built through `js/dom.js` into the Blitz document, and a window event
//! reaches the listener the script put on it.
#![cfg(feature = "js")]

use blitz_dom::Document as _;
use serde_json::json;

const BRIDGE: &str = r#"
window.__rustx_react = {
  mount(name, container, props) {
    if (name !== "Hello") return false;
    const b = document.createElement("button");
    b.className = "big";
    b.style.color = "red";
    b.innerHTML = '<span class="l">' + props.label + '</span><!-- x --><svg viewBox="0 0 1 1"><path d="M0 0"/></svg>&amp;';
    b.addEventListener("click", () => { b.textContent = "clicked " + b.getBoundingClientRect().width + " " + getComputedStyle(b).color; });
    container.appendChild(b);
    fetch("data:text/plain,ok%21").then((r) => r.text()).then((t) => b.setAttribute("data-fetch", t), (e) => b.setAttribute("data-fetch", "ERR " + e));
    new IntersectionObserver((es) => b.setAttribute("data-seen", String(es[0].isIntersecting))).observe(b);
    // Traversal as Radix's focus scope does it, and React's ids.
    const tree = document.createElement("div");
    tree.innerHTML = '<a id=":r1:">x</a><span><button>y</button><i hidden>z</i></span><input>';
    container.appendChild(tree);
    const w = document.createTreeWalker(tree, NodeFilter.SHOW_ELEMENT, { acceptNode: (n) => n.hasAttribute("hidden") ? NodeFilter.FILTER_REJECT : n.localName === "span" ? NodeFilter.FILTER_SKIP : NodeFilter.FILTER_ACCEPT });
    const seen = [];
    while (w.nextNode()) seen.push(w.currentNode.localName);
    b.setAttribute("data-walk", seen.join(",") + "|" + (document.getElementById(":r1:") ? "id" : "no-id"));
    tree.remove();
    // Radix and React set values through the prototype's own accessor.
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    const field = document.createElement("input");
    setter.call(field, "via-proto");
    b.setAttribute("data-proto-value", field.value + "," + typeof Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "checked").set + "," + typeof Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").get);
    const canvas = document.createElement("canvas");
    canvas.width = 100; canvas.height = 100;
    container.appendChild(canvas);
    const g = canvas.getContext("2d");
    g.fillStyle = "red"; g.fillRect(0, 0, 50, 50);
    g.save(); g.translate(75, 75); g.beginPath(); g.arc(0, 0, 20, 0, Math.PI * 2); g.fillStyle = "rgb(0, 0, 255)"; g.fill(); g.restore();
    // Pixels back, a pixel replaced (straight alpha), a canvas drawn scaled into another.
    const read = g.getImageData(10, 10, 1, 1).data;
    g.putImageData(new ImageData(new Uint8ClampedArray([0, 128, 0, 128]), 1, 1), 30, 30);
    const back = g.getImageData(30, 30, 1, 1).data;
    const small = document.createElement("canvas");
    small.width = 10; small.height = 10;
    container.appendChild(small);
    const g2 = small.getContext("2d");
    g2.drawImage(canvas, 0, 0, 50, 50, 0, 0, 10, 10);
    const scaled = g2.getImageData(5, 5, 1, 1).data;
    b.setAttribute("data-pixels", [...read, ...back, ...scaled].join(","));
    b.setAttribute("data-webgl", String(canvas.getContext("webgl")));
    // React reads `"oninput" in document` to know the input event exists.
    b.setAttribute("data-oninput", String("oninput" in document && "onclick" in b));
    let handled = 0;
    b.onclick = () => { handled++; };
    b.onclick = () => { handled += 10; }; // replaces the first
    b.addEventListener("click", () => b.setAttribute("data-handled", String(handled)));
    const box = document.createElement("div");
    box.style.cssText = "height: 50px; overflow: auto";
    box.innerHTML = '<div style="height: 500px"></div>';
    container.appendChild(box);
    box.scrollTop = 120;
    b.setAttribute("data-scroll", box.scrollTop + "/" + box.scrollHeight + "/" + box.clientHeight + "/" + innerWidth);
    new ResizeObserver((entries) => { b.setAttribute("data-w", String(Math.round(entries[0].contentRect.width))); }).observe(b);
  },
  unmount(container) { container.textContent = ""; },
};
"#;

#[test]
fn react_nodes_are_built_in_the_window_and_get_its_events() {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head></head><body><div id=app></div></body></html>",
        Default::default(),
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    {
        use blitz_dom::Document as _;
        doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
            window_size: (800, 600),
            ..Default::default()
        });
    }
    doc.set_scripts(vec![BRIDGE.to_string()]);
    doc.apply(&[
        json!(["by", 1, "app"]),
        json!(["fm", 1, "Hello", {"label": "Hi"}, []]),
    ]);
    doc.run_js();
    let text = |doc: &rustx_native::NativeDoc| {
        let inner = doc.inner();
        let app = inner.get_element_by_id("app").unwrap();
        inner.get_node(app).unwrap().text_content()
    };
    assert_eq!(text(&doc), "Hi&");
    doc.run_js(); // the next frame: the observer has seen the button's size
    assert!(
        doc.id_of_selector("button[data-w]").is_some(),
        "ResizeObserver never called back"
    );
    let scroll = {
        use blitz_dom::Document as _;
        let inner = doc.inner();
        let id = inner.query_selector("button").ok().flatten().unwrap();
        inner.get_node(id).and_then(|n| {
            n.attr(blitz_dom::LocalName::from("data-scroll"))
                .map(String::from)
        })
    };
    assert_eq!(
        scroll.as_deref(),
        Some("120/500/50/800"),
        "scrollTop, scrollHeight, clientHeight, innerWidth"
    );
    {
        // The canvas: red square top left, blue disc centred at (75, 75), nothing between.
        use blitz_dom::Document as _;
        let inner = doc.inner();
        let canvas = inner
            .query_selector("canvas")
            .ok()
            .flatten()
            .expect("a canvas");
        let image = inner
            .get_node(canvas)
            .and_then(|n| n.element_data())
            .and_then(|e| e.raster_image_data())
            .expect("the canvas was painted");
        assert_eq!((image.width, image.height), (100, 100));
        let px = |x: usize, y: usize| {
            let i = (y * 100 + x) * 4;
            image.data.data()[i..i + 4].to_vec()
        };
        assert_eq!(px(10, 10), [255, 0, 0, 255], "red square");
        assert_eq!(px(75, 75), [0, 0, 255, 255], "blue disc");
        assert_eq!(px(75, 20)[3], 0, "transparent elsewhere");
    }
    {
        use blitz_dom::Document as _;
        let inner = doc.inner();
        let id = inner.query_selector("button").ok().flatten().unwrap();
        let pixels: Vec<i32> = inner
            .get_node(id)
            .and_then(|n| {
                n.attr(blitz_dom::LocalName::from("data-pixels"))
                    .map(String::from)
            })
            .unwrap_or_default()
            .split(',')
            .filter_map(|v| v.parse().ok())
            .collect();
        let want = [255, 0, 0, 255, 0, 128, 0, 128, 255, 0, 0, 255];
        assert!(
            pixels.len() == 12 && pixels.iter().zip(want).all(|(a, b)| (a - b).abs() <= 2),
            "getImageData, putImageData, drawImage: {pixels:?}"
        );
    }
    assert!(
        doc.id_of_selector("button[data-webgl=null]").is_some(),
        "no WebGL: getContext answers null"
    );
    assert!(
        doc.id_of_selector("button[data-oninput=true]").is_some(),
        "on* handler properties exist"
    );
    assert!(
        doc.id_of_selector("button[data-proto-value='via-proto,function,function']")
            .is_some(),
        "value and checked are the controls' own accessors"
    );
    assert!(
        doc.id_of_selector("button[data-walk='a,button,input|id']")
            .is_some(),
        "TreeWalker: skip enters, reject does not; ids with ':': {:?}",
        {
            use blitz_dom::Document as _;
            let inner = doc.inner();
            let id = inner.query_selector("button.big").ok().flatten().unwrap();
            inner.get_node(id).and_then(|n| {
                n.attr(blitz_dom::LocalName::from("data-walk"))
                    .map(String::from)
            })
        }
    );
    assert!(
        doc.id_of_selector("button[data-seen=true]").is_some(),
        "IntersectionObserver never called back"
    );
    assert!(
        doc.id_of_selector("button[data-fetch='ok!']").is_some(),
        "fetch of a data: URL failed: {:?}",
        {
            use blitz_dom::Document as _;
            let inner = doc.inner();
            let id = inner.query_selector("button").ok().flatten().unwrap();
            inner.get_node(id).and_then(|n| {
                n.attr(blitz_dom::LocalName::from("data-fetch"))
                    .map(String::from)
            })
        }
    );
    assert!(
        doc.id_of_selector("button span.l").is_some()
            && doc.id_of_selector("button svg path").is_some()
    );
    {
        let inner = doc.inner();
        let button = inner
            .query_selector("button.big")
            .unwrap()
            .expect("the button is in the Blitz document");
        assert_eq!(
            inner
                .get_node(button)
                .unwrap()
                .attr(blitz_dom::local_name!("style")),
            Some("color:red")
        );
    }
    // A click the window found on the button.
    let button_id = doc.id_of_selector("button.big").unwrap();
    doc.push_js_event(button_id, "click", json!({"x": 1, "y": 1, "button": 0}));
    doc.run_js();
    assert!(
        doc.id_of_selector("button[data-handled='10']").is_some(),
        "onclick set twice runs the second only"
    );
    assert!(
        text(&doc).starts_with("clicked ") && text(&doc).contains("rgb(255, 0, 0)"),
        "{}",
        text(&doc)
    );
    // Given back: React's cleanup empties it.
    doc.apply(&[json!(["fu", 1])]);
    doc.run_js();
    assert_eq!(text(&doc), "");
}

/// The real thing: React 19, the framework's runtime and an application's
/// bundle in QuickJS, a component mounted into the Blitz document.
/// `RUSTX_BUNDLE=.../rustx-bundle.js RUSTX_COMPONENT=Button cargo test -- --ignored real_react`
#[test]
#[ignore]
fn real_react() {
    let bundle =
        std::fs::read_to_string(std::env::var("RUSTX_BUNDLE").expect("RUSTX_BUNDLE")).unwrap();
    let runtime = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../rustx/assets/runtime.js"
    ))
    .unwrap();
    let name = std::env::var("RUSTX_COMPONENT").unwrap_or_else(|_| "Button".into());
    let props: serde_json::Value =
        serde_json::from_str(&std::env::var("RUSTX_PROPS").unwrap_or_else(|_| "{}".into()))
            .unwrap();
    let children: serde_json::Value = serde_json::from_str(
        &std::env::var("RUSTX_CHILDREN").unwrap_or_else(|_| "[\"Hello\"]".into()),
    )
    .unwrap();
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head></head><body><div id=app></div></body></html>",
        Default::default(),
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.set_scripts(vec![runtime, bundle]);
    let t = std::time::Instant::now();
    doc.apply(&[
        json!(["by", 1, "app"]),
        json!(["fm", 1, name, props, children]),
    ]);
    doc.run_js();
    eprintln!("start + mount: {} ms", t.elapsed().as_millis());
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        doc.run_js();
    }
    if let Ok(selector) = std::env::var("RUSTX_CLICK") {
        let target = doc
            .id_of_selector(&selector)
            .expect("RUSTX_CLICK matches nothing");
        for kind in ["pointerdown", "mousedown", "pointerup", "mouseup", "click"] {
            doc.push_js_event(
                target,
                kind,
                json!({"x": 5, "y": 5, "button": 0, "local_x": 1, "local_y": 1}),
            );
            doc.run_js();
        }
        for _ in 0..5 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            doc.run_js();
        }
        eprintln!("-- after a click on {selector}");
    }
    let inner = doc.inner();
    let app = inner.get_element_by_id("app").unwrap();
    let mut out = String::new();
    dump(&inner, app, 0, &mut out);
    eprintln!("{out}");
    if let Some(bytes) = doc.js_memory() {
        eprintln!("QuickJS memory: {} KB", bytes / 1024);
    }
    assert!(
        !inner.get_node(app).unwrap().children.is_empty(),
        "React rendered nothing"
    );
}

fn dump(doc: &blitz_dom::BaseDocument, node: blitz_dom::NodeId, depth: usize, out: &mut String) {
    let n = doc.get_node(node).unwrap();
    if depth > 8 {
        return;
    }
    let pad = "  ".repeat(depth);
    if let Some(el) = n.element_data() {
        let class = el.attr(blitz_dom::local_name!("class")).unwrap_or("");
        let state = el
            .attr(blitz_dom::LocalName::from("data-state"))
            .map(|s| format!(" data-state={s}"))
            .unwrap_or_default();
        let aria = el
            .attr(blitz_dom::LocalName::from("aria-checked"))
            .map(|s| format!(" aria-checked={s}"))
            .unwrap_or_default();
        out.push_str(&format!(
            "{pad}<{}{state}{aria} class=\"{}\">\n",
            el.name.local,
            &class[..class.len().min(40)]
        ));
    } else if let blitz_dom::NodeData::Text(t) = &n.data {
        out.push_str(&format!("{pad}{:?}\n", t.content));
    }
    for c in n.children.iter() {
        dump(doc, *c, depth + 1, out);
    }
}

/// `element.animate()` as motion drives it: the page sets the start value,
/// the animation moves it with time, and at its end `onfinish` writes the
/// final value and cancels: the final value stays.
#[test]
fn web_animations_run_and_leave_the_final_value() {
    const ANIMATE: &str = r#"
window.__rustx_react = {
  mount(name, container) {
    const el = document.createElement("div");
    el.id = "fade";
    el.style.opacity = "0";
    container.appendChild(el);
    const a = el.animate({ opacity: [0, 1], transform: ["translateY(8px)", "none"] }, { duration: 60, easing: "linear(0, 0.5, 1)", fill: "both" });
    el.setAttribute("data-state", a.playState);
    a.onfinish = () => {
      a.onfinish = null;
      el.style.opacity = "1";
      a.cancel();
      el.setAttribute("data-done", el.style.opacity + "|" + el.style.transform + "|" + el.getAnimations().length);
    };
    a.finished.then(() => el.setAttribute("data-finished", "yes"));
  },
  unmount(container) { container.textContent = ""; },
};
"#;
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head></head><body><div id=app></div></body></html>",
        Default::default(),
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.set_scripts(vec![ANIMATE.to_string()]);
    doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "Fade", {}, []])]);
    doc.run_js();
    let attr = |doc: &rustx_native::NativeDoc, name: &str| {
        let inner = doc.inner();
        let id = inner.get_element_by_id("fade").unwrap();
        inner
            .get_node(id)
            .and_then(|n| n.attr(blitz_dom::LocalName::from(name)).map(String::from))
    };
    assert_eq!(attr(&doc, "data-state").as_deref(), Some("running"));
    let started = std::time::Instant::now();
    let mut mid = None;
    while attr(&doc, "data-done").is_none() && started.elapsed().as_millis() < 2000 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        doc.run_js();
        let style = attr(&doc, "style").unwrap_or_default();
        if mid.is_none() && style.contains("translateY(") && !style.contains("translateY(8px)") {
            mid = Some(style);
        }
    }
    assert!(mid.is_some(), "no frame between the first and the last");
    assert_eq!(
        attr(&doc, "data-done").as_deref(),
        Some("1||0"),
        "final value kept, animated transform removed"
    );
    doc.run_js();
    assert_eq!(attr(&doc, "data-finished").as_deref(), Some("yes"));
}
