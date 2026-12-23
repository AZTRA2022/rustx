//! Keeping the generated file's lines tied to the ones that were written.
//!
//! A JSX region takes several lines in the `.rsx` and one line in the
//! `.rs`, so from the first region onwards the two files drift apart. A
//! `rustc` error names a line of the `.rs`; without this map the developer
//! is handed a line number for a file they never wrote, in a directory
//! they have no reason to know about, and the gap grows with the file.
//!
//! The map is a list of breakpoints — one at the start, one after each
//! region — and between two breakpoints the correspondence is a constant
//! translation, because nothing in between changes the line count.

/// One point where the two files agree, in one-based line numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Breakpoint {
    pub generated: usize,
    pub rsx: usize,
}

/// A JSX region, in one-based lines and columns of the `.rsx`.
///
/// From its `<` to its last line, several lines of `.rsx` are one Rust
/// expression. A column in there has no equivalent, and a language
/// server that invented one would complete the wrong word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub first_line: usize,
    /// Where the `<` is on that first line. What precedes it — a
    /// `return`, a `let x =` — is the developer's own Rust, untouched.
    pub column: usize,
    pub last_line: usize,
}

/// Which `.rsx` line a `.rs` line came from, and back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PositionMap {
    points: Vec<Breakpoint>,
    /// The regions, in order.
    regions: Vec<Region>,
    /// The lines state promotion rebuilt, in order. A `let mut` that
    /// became a cell is a line nobody wrote.
    rewritten: Vec<usize>,
    /// Runs of characters that are the same in both files, column for
    /// column: the Rust between braces, and what promotion left of a line
    /// it rebuilt.
    segments: Vec<Segment>,
}

/// A run of `length` characters at a one-based line and column of each file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub rsx: (usize, usize),
    pub generated: (usize, usize),
    pub length: usize,
}

impl PositionMap {
    pub(crate) fn new(points: Vec<Breakpoint>) -> Self {
        Self {
            points,
            regions: Vec::new(),
            rewritten: Vec::new(),
            segments: Vec::new(),
        }
    }

    pub(crate) fn with_segments(mut self, segments: Vec<Segment>) -> Self {
        self.segments = segments;
        self
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    pub(crate) fn with_shape(mut self, regions: Vec<Region>, rewritten: Vec<usize>) -> Self {
        self.regions = regions;
        self.rewritten = rewritten;
        self
    }

    /// The regions this file holds.
    pub fn regions(&self) -> &[Region] {
        &self.regions
    }

    /// Where a position of the `.rsx` is in the generated Rust.
    ///
    /// `None` when it is nowhere: inside a region, or on a line the
    /// rewrite rebuilt. Lines are one-based, and so are columns.
    pub fn to_generated_position(&self, line: usize, column: usize) -> Option<(usize, usize)> {
        // A run that holds the column, else one that ends on it: the
        // cursor after the last letter of a word is still on that word.
        let run = |s: &&Segment| s.rsx.0 == line && column >= s.rsx.1;
        if let Some(s) = self
            .segments
            .iter()
            .filter(run)
            .find(|s| column < s.rsx.1 + s.length)
            .or_else(|| {
                self.segments
                    .iter()
                    .filter(run)
                    .find(|s| column == s.rsx.1 + s.length)
            })
        {
            return Some((s.generated.0, s.generated.1 + column - s.rsx.1));
        }
        if self.opaque(line, column) {
            return None;
        }
        Some((self.to_generated(line)?, column))
    }

    /// Where a position of the generated Rust is in the `.rsx`.
    pub fn to_rsx_position(&self, line: usize, column: usize) -> Option<(usize, usize)> {
        let run = |s: &&Segment| s.generated.0 == line && column >= s.generated.1;
        if let Some(s) = self
            .segments
            .iter()
            .filter(run)
            .find(|s| column < s.generated.1 + s.length)
            .or_else(|| {
                self.segments
                    .iter()
                    .filter(run)
                    .find(|s| column == s.generated.1 + s.length)
            })
        {
            return Some((s.rsx.0, s.rsx.1 + column - s.generated.1));
        }
        let rsx_line = self.to_rsx(line)?;
        if self.opaque(rsx_line, column) {
            return None;
        }
        Some((rsx_line, column))
    }

    /// Whether this position of the `.rsx` has no counterpart.
    fn opaque(&self, line: usize, column: usize) -> bool {
        if self.rewritten.contains(&line) {
            return true;
        }
        self.regions.iter().any(|region| {
            if line == region.first_line {
                column >= region.column
            } else {
                line > region.first_line && line <= region.last_line
            }
        })
    }

    /// The `.rsx` line that produced this line of generated Rust.
    pub fn to_rsx(&self, generated_line: usize) -> Option<usize> {
        let point = self
            .points
            .iter()
            .rev()
            .find(|point| point.generated <= generated_line)?;
        Some(point.rsx + (generated_line - point.generated))
    }

    /// Where a `.rsx` line ended up.
    ///
    /// The two files have the same number of lines — a region puts back
    /// the newlines its expression swallowed — so this is the identity
    /// today. It stays here because the day a region places its children
    /// on their own lines, it will not be.
    pub fn to_generated(&self, rsx_line: usize) -> Option<usize> {
        let point = self
            .points
            .iter()
            .rev()
            .find(|point| point.rsx <= rsx_line)?;
        Some(point.generated + (rsx_line - point.rsx))
    }

    pub fn breakpoints(&self) -> &[Breakpoint] {
        &self.points
    }

    /// The map as it is written next to the generated file: one
    /// `generated:rsx` pair per line, in order.
    /// The regions and the rewritten lines follow the breakpoints, each
    /// on a line of its own under a name: a reader that does not know
    /// them skips them, which is what the old short form needs.
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        for point in &self.points {
            text.push_str(&format!("{}:{}\n", point.generated, point.rsx));
        }
        for region in &self.regions {
            text.push_str(&format!(
                "region {} {} {}\n",
                region.first_line, region.column, region.last_line
            ));
        }
        for line in &self.rewritten {
            text.push_str(&format!("rewrote {line}\n"));
        }
        for s in &self.segments {
            text.push_str(&format!(
                "run {} {} {} {} {}\n",
                s.rsx.0, s.rsx.1, s.generated.0, s.generated.1, s.length
            ));
        }
        text
    }

    /// Read back what [`PositionMap::to_text`] wrote. Unreadable lines are
    /// skipped: a damaged map should degrade into worse line numbers, not
    /// into a build that refuses to run.
    pub fn from_text(text: &str) -> Self {
        let numbers = |line: &str, name: &str| -> Option<Vec<usize>> {
            let rest = line.strip_prefix(name)?;
            rest.split_whitespace()
                .map(|word| word.parse().ok())
                .collect()
        };
        let mut regions = Vec::new();
        let mut rewritten = Vec::new();
        let mut segments = Vec::new();
        for line in text.lines() {
            if let Some(found) = numbers(line, "region ")
                && let [first_line, column, last_line] = found[..]
            {
                regions.push(Region {
                    first_line,
                    column,
                    last_line,
                });
            }
            if let Some(found) = numbers(line, "run ")
                && let [l, c, gl, gc, length] = found[..]
            {
                segments.push(Segment {
                    rsx: (l, c),
                    generated: (gl, gc),
                    length,
                });
            }
            if let Some(found) = numbers(line, "rewrote ")
                && let [at] = found[..]
            {
                rewritten.push(at);
            }
        }

        let points = text
            .lines()
            .filter_map(|line| line.split_once(':'))
            .filter_map(|(generated, rsx)| {
                Some(Breakpoint {
                    generated: generated.trim().parse().ok()?,
                    rsx: rsx.trim().parse().ok()?,
                })
            })
            .collect();
        Self {
            points,
            regions,
            rewritten,
            segments,
        }
    }
}

/// One-based line and column (in characters) of each byte offset asked,
/// asked in increasing order.
fn places(text: &str) -> impl Fn(usize) -> (usize, usize) + '_ {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    move |at: usize| {
        let line = starts.partition_point(|&s| s <= at);
        let start = starts[line - 1];
        (line, text[start..at].chars().count() + 1)
    }
}

/// Which characters of a rebuilt line are still the developer's: runs of
/// (column written, column rebuilt, length), by the longest common
/// subsequence of the two lines' characters.
fn kept(written: &str, rebuilt: &str) -> Vec<(usize, usize, usize)> {
    let (a, b): (Vec<char>, Vec<char>) = (written.chars().collect(), rebuilt.chars().collect());
    if a.len() * b.len() > 4_000_000 {
        return Vec::new();
    }
    let mut table = vec![vec![0u16; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            table[i][j] = if a[i] == b[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    let mut runs: Vec<(usize, usize, usize)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            match runs.last_mut() {
                Some(run) if run.0 + run.2 == i + 1 && run.1 + run.2 == j + 1 => run.2 += 1,
                _ => runs.push((i + 1, j + 1, 1)),
            }
            i += 1;
            j += 1;
        } else if table[i + 1][j] >= table[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    runs
}

/// The runs a language server can cross: each piece of braced Rust,
/// copied from the rebuilt `source` into `rust`, and what promotion kept
/// of the lines it rebuilt, both put back in the columns of `written`.
pub(crate) fn segments(
    rust: &str,
    source: &str,
    written: &str,
    copied: &[(usize, usize, usize)],
    rewritten: &[usize],
) -> Vec<Segment> {
    let (in_rust, in_source) = (places(rust), places(source));
    let written_lines: Vec<&str> = written.lines().collect();
    let source_lines: Vec<&str> = source.lines().collect();
    // Rebuilt column to written column, for a rebuilt line.
    let mut alignments: std::collections::HashMap<usize, Vec<(usize, usize, usize)>> =
        std::collections::HashMap::new();
    let mut to_written =
        |line: usize, column: usize, length: usize| -> Vec<(usize, usize, usize)> {
            if !rewritten.contains(&line) {
                return vec![(column, column, length)];
            }
            let runs = alignments.entry(line).or_insert_with(|| {
                kept(
                    written_lines.get(line - 1).unwrap_or(&""),
                    source_lines.get(line - 1).unwrap_or(&""),
                )
            });
            // The parts of [column, column + length) that are runs kept:
            // (rebuilt column, written column, length).
            runs.iter()
                .filter_map(|&(w, r, n)| {
                    let (start, end) = (column.max(r), (column + length).min(r + n));
                    (start < end).then(|| (start, w + start - r, end - start))
                })
                .collect()
        };
    let mut out = Vec::new();
    for &(at, from, length) in copied {
        // A piece may cross lines: one run per line.
        let text = &source[from..from + length];
        let mut offset = 0;
        for part in text.split('\n') {
            if !part.is_empty() {
                let (rust_line, rust_column) = in_rust(at + offset);
                let (line, column) = in_source(from + offset);
                for (rebuilt, column_written, n) in to_written(line, column, part.chars().count()) {
                    out.push(Segment {
                        rsx: (line, column_written),
                        generated: (rust_line, rust_column + rebuilt - column),
                        length: n,
                    });
                }
            }
            offset += part.len() + 1;
        }
    }
    out
}
