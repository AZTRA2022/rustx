//! What the keyed diff and a store cost at the sizes a real page reaches:
//! 1,000 keyed rows, 8,000 readers of one store. Measurements, not checks:
//! `cargo test --release -p rustx-dom --test costs -- --ignored --nocapture --test-threads 1`.

use std::time::Instant;

use rustx_dom::diff::diff;
use rustx_dom::state::{InstanceId, Scope, drop_instance, take_dirty};
use rustx_dom::store::{reset, store};
use rustx_dom::{AttributeValue, Element};

const ROWS: usize = 1_000;
const RUNS: u32 = 20;
const READERS: u64 = 8_000;

/// A row as a list page writes one: a key, a class, a label and a count.
fn row(key: usize, label: &str) -> Element {
    Element::tag("li")
        .key(key.to_string())
        .attribute("class", AttributeValue::Text("row".into()))
        .child(
            Element::tag("span")
                .child(Element::Text(label.into()))
                .build(),
        )
        .child(
            Element::tag("b")
                .child(Element::Text(key.to_string()))
                .build(),
        )
        .build()
}

fn list(order: &[usize]) -> Element {
    let mut ul = Element::tag("ul");
    for &key in order {
        ul = ul.child(row(key, &format!("row {key}")));
    }
    ul.build()
}

/// Mean time of one diff from `before` to `after`, and its patch count.
fn cost(before: &Element, after: &Element) -> (f64, usize) {
    let patches = diff(before, after).len();
    let started = Instant::now();
    for _ in 0..RUNS {
        std::hint::black_box(diff(before, after));
    }
    (started.elapsed().as_secs_f64() * 1e3 / RUNS as f64, patches)
}

#[test]
#[ignore = "a measurement, run by hand"]
fn keyed_diff() {
    let order: Vec<usize> = (0..ROWS).collect();
    let before = list(&order);

    let mut dragged = order.clone();
    let first = dragged.remove(0);
    dragged.push(first);
    let mut reversed = order.clone();
    reversed.reverse();
    let mut replaced = order.clone();
    replaced[ROWS / 2] = ROWS;

    for (what, after) in [
        ("a row dragged to the end", list(&dragged)),
        ("the list reversed", list(&reversed)),
        ("one row replaced", list(&replaced)),
        ("nothing changed", list(&order)),
    ] {
        let (ms, patches) = cost(&before, &after);
        println!(
            "diff, {ROWS} keyed rows, {what}: {ms:.2} ms, {patches} patch(es) (mean of {RUNS})"
        );
    }
}

#[test]
#[ignore = "a measurement, run by hand"]
fn store_readers() {
    reset();
    let started = Instant::now();
    for id in 1..=READERS {
        let _scope = Scope::enter(InstanceId(id));
        std::hint::black_box(store::<u64>().get());
    }
    let enrol = started.elapsed();

    let started = Instant::now();
    store::<u64>().set(1);
    let dirty = take_dirty();
    let write = started.elapsed();
    assert_eq!(dirty.len(), READERS as usize);

    let started = Instant::now();
    for id in 1..=READERS {
        drop_instance(InstanceId(id));
    }
    let unmount = started.elapsed();

    println!(
        "store, {READERS} readers: enrolling {:.2} ms, a write and take_dirty {:.2} ms, unmounting {:.2} ms",
        enrol.as_secs_f64() * 1e3,
        write.as_secs_f64() * 1e3,
        unmount.as_secs_f64() * 1e3,
    );
}
