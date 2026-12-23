//! What a position in a `.rsx` is worth in the generated `.rs`.
//!
//! A line survives the transpilation — a region puts back the newlines
//! its expression swallowed — so the interesting question is the column,
//! and the honest answer is sometimes "there isn't one": a JSX region is
//! several lines of `.rsx` and one expression of Rust, and a rewritten
//! `let mut` is a line nobody wrote. A language server that guessed
//! there would complete the wrong word.

use rustx_compiler::map::PositionMap;
use rustx_compiler::transpile::transpile;

const PAGE: &str = "fn Page() -> Element {\n\
                    \x20   let mut n = 0;\n\
                    \x20   let title = \"bonjour\";\n\
                    \x20   return <button\n\
                    \x20       onClick={move |_| n += 1}\n\
                    \x20   >\n\
                    \x20       {n}\n\
                    \x20   </button>;\n\
                    }\n";

fn map_of(source: &str) -> PositionMap {
    transpile(source).expect("transpilable").map
}

#[test]
fn a_line_nothing_touched_keeps_its_columns() {
    // `let title = "bonjour";`: ordinary Rust, copied byte for byte, so
    // the cursor is where it was. This is the case that matters — it is
    // where a developer asks for completion.
    let map = map_of(PAGE);
    assert_eq!(map.to_generated_position(3, 9), Some((3, 9)));
    assert_eq!(map.to_rsx_position(3, 9), Some((3, 9)));
}

#[test]
fn inside_a_jsx_region_only_the_braced_rust_has_an_equivalent() {
    // The region starts at the `<` on line 4 and runs to line 8: five
    // lines of `.rsx` are one expression. The markup has no column there;
    // the Rust between braces is copied as written, so it does.
    let map = map_of(PAGE);
    assert_eq!(map.to_generated_position(4, 5), Some((4, 5)), "`return`");
    assert_eq!(map.to_generated_position(4, 13), None, "the tag's name");
    assert_eq!(map.to_generated_position(8, 5), None, "the closing tag");
    assert_eq!(map.to_generated_position(9, 1), Some((9, 1)), "after it");
    let at = map.to_generated_position(7, 10).expect("a child");
    assert_eq!(map.to_rsx_position(at.0, at.1), Some((7, 10)));
}

#[test]
fn every_run_is_the_same_text_in_both_files() {
    // What makes a hover land on the word under the cursor.
    let out = transpile(PAGE).expect("transpilable");
    let line = |text: &str, n: usize| {
        text.lines()
            .nth(n - 1)
            .unwrap_or("")
            .chars()
            .collect::<Vec<char>>()
    };
    assert!(out.map.segments().len() >= 3, "{:?}", out.map.segments());
    for s in out.map.segments() {
        let (a, b) = (line(PAGE, s.rsx.0), line(&out.rust, s.generated.0));
        let written: String = a[s.rsx.1 - 1..s.rsx.1 - 1 + s.length].iter().collect();
        let generated: String = b[s.generated.1 - 1..s.generated.1 - 1 + s.length]
            .iter()
            .collect();
        assert_eq!(written, generated, "{s:?}");
    }
    // `n += 1` in the handler, a line promotion rebuilt: the `n` and the
    // `+= 1` are still the developer's.
    let handler = PAGE.lines().nth(4).unwrap().find("n +=").unwrap() + 1;
    assert!(out.map.to_generated_position(5, handler).is_some());
}

#[test]
fn a_rewritten_line_has_no_equivalent() {
    // `let mut n = 0;` became a cell: the line in the generated file is
    // not the line that was written, and nothing on it lines up.
    let map = map_of(PAGE);
    assert_eq!(map.to_generated_position(2, 9), None);
    assert_eq!(map.to_rsx_position(2, 9), None);
}

#[test]
fn a_map_written_and_read_back_is_the_same_map() {
    let map = map_of(PAGE);
    assert_eq!(PositionMap::from_text(&map.to_text()), map);
}

#[test]
fn a_map_without_columns_still_reads() {
    // The short form is what the map has always written, and a build
    // that already has one on disk must keep working.
    let map = PositionMap::from_text("1:1\n12:30\n");
    assert_eq!(map.to_rsx(12), Some(30));
    // Nothing is known about regions or rewrites, so every position is
    // taken at face value.
    assert_eq!(map.to_generated_position(12, 4), Some((12, 4)));
}

/// A handler written over several lines.
///
/// The region puts back every newline its expression swallowed — but
/// the expression is copied out of the `.rsx` byte for byte, so a
/// handler written over five lines brings four of those newlines with
/// it and they were counted twice. Every line below drifted by four,
/// and every `rustc` error with them: the developer was pointed at a
/// line four short of the one they had broken, further off with each
/// multi-line handler above it.
#[test]
fn a_handler_written_over_several_lines_moves_no_line_below_it() {
    let source = "fn Page() -> Element {\n\
                  \x20   let mut n = 0;\n\
                  \x20   return <button onClick={move |_| {\n\
                  \x20       if n > 2 {\n\
                  \x20           n = 0;\n\
                  \x20       }\n\
                  \x20   }}>{n}</button>;\n\
                  }\n\
                  \n\
                  fn apres() -> usize { 7 }\n";
    let rust = transpile(source).expect("transpilable").rust;
    assert_eq!(
        rust.lines().count(),
        source.lines().count(),
        "the generated file gained or lost lines:\n{rust}"
    );
    assert_eq!(
        rust.lines().position(|line| line.starts_with("fn apres")),
        source.lines().position(|line| line.starts_with("fn apres")),
        "what comes after the region moved:\n{rust}"
    );
}
