//! A `.rsx` in, ordinary Rust out.
//!
//! Everything outside a JSX region is copied byte for byte. That is not
//! an optimisation — it is the contract: the developer's Rust is their
//! Rust, and a compiler that reformats it has started making decisions
//! nobody asked it to make.

use crate::emit::emit;
use crate::error::CompileError;
use crate::map::{Breakpoint, PositionMap};
use crate::parse::parse_jsx;
use crate::scan::find_jsx;

/// Generated Rust and the map back to the file it came from.
#[derive(Debug, Clone)]
pub struct Transpiled {
    pub rust: String,
    pub map: PositionMap,
}

/// A refusal measured against the rewritten text, put back where the
/// developer can act on it.
///
/// State promotion replaces a declaration in place and keeps the line it
/// was on — that is its contract, and `every_page_keeps_its_line_count`
/// is what holds it to it — so the **line** of a refusal is already the
/// line of the `.rsx`. Nothing else is: a line the rewrite rebuilt has
/// different characters on it, so a column counted in the rewritten text
/// names a different character, and the byte offset of a file that has
/// grown by a thousand characters can point past the end of the one the
/// developer has open. A caller that reads the `.rsx` and slices at that
/// offset — which is what a language server does to underline the
/// mistake — would be slicing at random.
///
/// So the line is kept, the column is kept only where the line is
/// untouched, and the offset is counted afresh in the written file.
fn as_written(error: CompileError, written: &str, rewritten: &[usize]) -> CompileError {
    let line = error.line;
    // A column on a rebuilt line has no counterpart; the start of the
    // line is the honest answer, and it is the one the map already gives
    // for the same reason.
    let column = if rewritten.contains(&line) {
        1
    } else {
        error.column
    };

    // The byte offset of (line, column) in the file that was written.
    // Each line with its own ending, so a file saved with `\r\n` counts
    // two bytes where `lines()` would have counted one.
    let mut offset = 0;
    for (at, whole) in written.split_inclusive('\n').enumerate() {
        if at + 1 == line {
            let text = whole.trim_end_matches(['\n', '\r']);
            offset += text
                .char_indices()
                .nth(column.saturating_sub(1))
                .map_or(text.len(), |(at, _)| at);
            break;
        }
        offset += whole.len();
    }

    CompileError {
        offset: offset.min(written.len()),
        line,
        column,
        ..error
    }
}

/// Translate one `.rsx` source.
///
/// The first mistake, when there are several: [`transpile_all`] gives
/// them all.
pub fn transpile(source: &str) -> Result<Transpiled, CompileError> {
    transpile_all(source).map_err(|mut errors| errors.swap_remove(0))
}

/// Translate one `.rsx` source, or say every mistake in it: one per
/// markup region (a region that fails is skipped, the next ones are still
/// read), so an editor underlines two independent mistakes at once. A
/// mistake in the Rust around the markup, or one that stops the scan
/// itself, is still the only one: what follows it cannot be read reliably.
/// Never empty when it is an error.
pub fn transpile_all(source: &str) -> Result<Transpiled, Vec<CompileError>> {
    // State promotion runs first: it rewrites Rust, never JSX, and it
    // never moves a line, so the scan below sees the same shape.
    let written = source;
    let source = &crate::rewrite::promote_state(source).map_err(|error| vec![error])?;
    // Which lines the rewrite rebuilt, read off the two files rather
    // than reported by the rewrite: every edit it makes stays on the
    // line it started on, so the two have the same lines, and a line
    // that differs is a line nobody wrote. A language server must not
    // offer a column on one of those.
    let rewritten: Vec<usize> = written
        .lines()
        .zip(source.lines())
        .enumerate()
        .filter(|(_, (before, after))| before != after)
        .map(|(at, _)| at + 1)
        .collect();

    // Every refusal below is raised against the *rewritten* text, which
    // is not the text the developer has open: state promotion makes a
    // `let mut n = 0;` into a hundred and twenty characters of cell, so
    // a column counted there names nothing, and a byte offset counted
    // there runs past the end of the file they wrote. `as_written` puts
    // each one back in their coordinates.
    let placed = |error: CompileError| as_written(error.resolve(source), written, &rewritten);

    let spans = find_jsx(source).map_err(|error| vec![placed(error)])?;
    let mut errors = Vec::new();
    let _pieces = crate::emit::pieces::begin();
    // Where the braced Rust landed: (byte in `rust`, byte in `source`, length).
    let mut copied: Vec<(usize, usize, usize)> = Vec::new();

    // What a capitalised tag needs to become a call: the components
    // this file declares, and their parameters in order.
    let components = crate::promote::component_signatures(source);
    let context = crate::emit::Context {
        components: &components,
        source,
    };

    let mut rust = String::with_capacity(source.len());
    let mut points = vec![Breakpoint {
        generated: 1,
        rsx: 1,
    }];
    let mut cursor = 0;
    // Where we are in each file, in one-based lines.
    let mut generated_line = 1;
    let mut rsx_line = 1;

    let mut regions = Vec::new();
    for span in spans {
        let plain = &source[cursor..span.start];
        rust.push_str(plain);
        let crossed = plain.matches('\n').count();
        generated_line += crossed;
        rsx_line += crossed;

        // Where the `<` sits on its line: everything before it is the
        // developer's own Rust and keeps its columns.
        let line_start = source[..span.start].rfind('\n').map_or(0, |at| at + 1);
        let column = source[line_start..span.start].chars().count() + 1;

        let code = match parse_jsx(source, span).and_then(|node| emit(&node, &context)) {
            Ok(code) => code,
            Err(error) => {
                // This region is skipped; the output is not used once
                // anything failed, so only the mistakes after it matter.
                errors.push(placed(error));
                cursor = span.end;
                continue;
            }
        };
        let (code, origins) = crate::emit::pieces::expand(&code);
        copied.extend(
            origins
                .into_iter()
                .map(|(at, from, length)| (rust.len() + at, from, length)),
        );
        // A region is one Rust expression however many lines it took to
        // write, so the newlines it swallowed are put back after it. That
        // keeps every later line of the generated file on the number it
        // has in the `.rsx` — which is what makes a `rustc` error land
        // where the developer is looking instead of drifting further away
        // with every region above it.
        //
        // Only the ones it actually swallowed, though. A `{…}` is copied
        // out of the `.rsx` byte for byte — that is the contract — so a
        // handler written over five lines brings its four newlines into
        // the emitted expression, and putting all five back again counted
        // them twice. Every line below a multi-line handler drifted by as
        // many lines as the handler had, and so did every `rustc` error
        // under it, which is the one thing this padding exists to stop.
        rust.push_str(&code);
        let produced = code.matches('\n').count();
        let swallowed = source[span.start..span.end].matches('\n').count();
        regions.push(crate::map::Region {
            first_line: rsx_line,
            column,
            last_line: rsx_line + swallowed,
        });
        // The region still spans `swallowed` lines of each file — what is
        // put back is only what the expression did not already carry.
        for _ in produced..swallowed {
            rust.push('\n');
        }
        generated_line += swallowed;
        rsx_line += swallowed;

        points.push(Breakpoint {
            generated: generated_line,
            rsx: rsx_line,
        });
        cursor = span.end;
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    rust.push_str(&source[cursor..]);

    let segments = crate::map::segments(&rust, source, written, &copied, &rewritten);
    Ok(Transpiled {
        rust,
        map: PositionMap::new(points)
            .with_shape(regions, rewritten)
            .with_segments(segments),
    })
}
