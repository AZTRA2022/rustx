//! The route table, read from the directory the pages live in.
//!
//! `app/page.rsx` is `/`, `app/device/page.rsx` is `/device`, and
//! `app/device/[id]/page.rsx` is `/device/[id]` — the folder names are
//! the URL, which is the comfort of Next.js and costs nothing at
//! runtime: the table is generated at build time and is a `static`.
//!
//! A `layout.rsx` wraps every page below it, outermost first. That is
//! the whole nesting rule.
//!
//! Each page is included in a module of its own, because two pages both
//! declaring `fn Page` must not collide, and each module opens with
//! `use super::*;` so that what the application's `main.rs` brought into
//! scope — `Element`, its own types — is in scope in the page too.

use std::path::{Path, PathBuf};

use crate::error::CompileError;
use crate::promote::component_signatures;

/// One page, and the layouts that enclose it.
struct Page {
    /// Index into the loading list: the `loading.rsx` nearest above
    /// this page, if there is one.
    loading: Option<usize>,
    /// And the `error.rsx` nearest above it.
    failed: Option<usize>,
    /// `/device/[id]`, as the matcher will see it.
    pattern: String,
    /// The generated `.rs` to include, relative to the table.
    include: String,
    /// The parameters `fn Page` declared, in order.
    parameters: Vec<String>,
    /// Every component this file declares that takes nothing, which
    /// is every component React could be given the name of.
    components: Vec<String>,
    /// The values declared at the top of this page that a report line
    /// could carry: a number, a string, a boolean.
    shown: Vec<(String, String)>,
    /// Indices into the layout list, outermost first.
    layouts: Vec<usize>,
}

/// The text of the `routes.rs` for the pages under `from`.
pub fn table_for(from: &Path) -> Result<String, CompileError> {
    let mut sources = Vec::new();
    collect(from, &mut sources)?;
    // Sorted, so the table is the same whatever order the filesystem
    // hands the entries over in: §7.3 asks for a deterministic
    // transpilation and a route table is part of it.
    sources.sort();
    let texts: Vec<(PathBuf, String)> = sources
        .iter()
        .map(|path| {
            (
                path.clone(),
                std::fs::read_to_string(path).unwrap_or_default(),
            )
        })
        .collect();
    if let Some(conflict) = shared_type_conflict(&texts) {
        return Err(conflict);
    }

    // Outermost first, by how deep the folder is — not by name. Sorted
    // alphabetically, `device/layout.rsx` comes before `layout.rsx`,
    // which both inverts the nesting and moves the root layout from
    // index 0 under `/` to index 1 under `/device`. The router keys a
    // layout by its depth, so a layout whose index changed between two
    // pages was released and rebuilt on navigation — the opposite of
    // what a layout is for.
    let mut layouts: Vec<PathBuf> = sources
        .iter()
        .filter(|path| file_name(path) == "layout.rsx")
        .cloned()
        .collect();
    layouts.sort_by_key(|path| (path.components().count(), path.clone()));
    // What each layout takes after `children`: the dynamic segments of
    // its own folder, in the order it wrote them.
    let mut layout_parameters: Vec<Vec<String>> = Vec::new();
    for layout in &layouts {
        // A layout is a component that wraps what is below it, so it
        // has to take it. Reading the parameters and discarding them
        // sent the developer a `rustc` arity error about a call written
        // in `OUT_DIR` — a file they never wrote.
        let parameters = declares(layout, "Layout")?;
        if parameters.first().map(String::as_str) != Some("children") {
            return Err(flag(
                layout,
                format!(
                    "`fn Layout` takes `children: Element` first — it takes {}. \
                     A layout wraps the screens below it, and `children` is what it wraps.",
                    if parameters.is_empty() {
                        "nothing".to_string()
                    } else {
                        parameters.join(", ")
                    }
                ),
            ));
        }
        // And then, if it wants them, the parameters of its own folder.
        // Not those of the pages below: a layout of `/depots` is the
        // frame of every repository, so it cannot be handed one.
        let directory = layout
            .strip_prefix(from)
            .unwrap_or(layout)
            .parent()
            .unwrap_or(Path::new(""))
            .to_path_buf();
        let pattern = pattern_of_directory(&directory);
        let rest: Vec<String> = parameters.into_iter().skip(1).collect();
        for parameter in &rest {
            if !declares_segment(&pattern, parameter) {
                return Err(flag(
                    layout,
                    format!(
                        "`fn Layout` takes `{parameter}`, and its folder — `{pattern}` — has no \
                         `[{parameter}]` segment to fill it from. A layout may take the dynamic \
                         segments of its own folder, and only those: the screens below it may \
                         have more, and it is the frame of all of them."
                    ),
                ));
            }
        }
        layout_parameters.push(rest);
    }

    // The waiting screens, and which folder each one covers.
    let mut loadings: Vec<PathBuf> = sources
        .iter()
        .filter(|path| file_name(path) == "loading.rsx")
        .cloned()
        .collect();
    // Outermost first, by how deep the folder is — the same order the
    // layouts are in, so that reading the generated file, `loading_0`
    // is the outermost one and the numbers mean something.
    loadings.sort_by_key(|path| (path.components().count(), path.clone()));
    // And the error boundaries, the same way.
    let mut failures: Vec<PathBuf> = sources
        .iter()
        .filter(|path| file_name(path) == "error.rsx")
        .cloned()
        .collect();
    failures.sort_by_key(|path| (path.components().count(), path.clone()));
    for failure in &failures {
        let parameters = declares(failure, "Error")?;
        if parameters.len() != 1 {
            return Err(flag(
                failure,
                format!(
                    "`fn Error` takes one argument -- the reason, as a `String` -- and it takes \
                     {}. A frontier that says \"something happened\" is a frontier nobody can \
                     act on: name it `pourquoi`, or whatever you like, and show it.",
                    if parameters.is_empty() {
                        "nothing".to_string()
                    } else {
                        parameters.join(", ")
                    }
                ),
            ));
        }
    }

    for loading in &loadings {
        let parameters = declares(loading, "Loading")?;
        if !parameters.is_empty() {
            return Err(flag(
                loading,
                format!(
                    "`fn Loading` takes nothing — it takes {}. It is shown while the page \
                     below has nothing to show, which is before anything is known.",
                    parameters.join(", ")
                ),
            ));
        }
    }

    let mut pages = Vec::new();
    for source in sources.iter().filter(|path| file_name(path) == "page.rsx") {
        let parameters = declares(source, "Page")?;
        let relative = source.strip_prefix(from).unwrap_or(source);
        let pattern = pattern_of(relative);

        for parameter in &parameters {
            if !declares_segment(&pattern, parameter) {
                return Err(flag(
                    source,
                    format!(
                        "`fn Page` takes `{parameter}`, and `{pattern}` has no `[{parameter}]` \
                         segment to fill it from. A page's parameters are its dynamic segments."
                    ),
                ));
            }
        }

        let directory = relative.parent().unwrap_or(Path::new(""));
        let enclosing = layouts
            .iter()
            .enumerate()
            .filter(|(_, layout)| {
                let layout_directory = layout
                    .strip_prefix(from)
                    .unwrap_or(layout)
                    .parent()
                    .unwrap_or(Path::new(""))
                    .to_path_buf();
                // The system pages (install, update, ...) are the framework's
                // contract with the OS, not screens of the application: its
                // layouts never wrap them.
                directory.starts_with(&layout_directory) && !directory.starts_with("__system")
            })
            .map(|(at, _)| at)
            .collect();

        let components = component_signatures(&std::fs::read_to_string(source).unwrap_or_default())
            .into_iter()
            .filter(|(_, parameters)| parameters.is_empty())
            .map(|(name, _)| name)
            .collect();

        // The nearest waiting screen above this page: the deepest
        // folder that is a prefix of this one. One, not all — a page
        // waits in one place.
        let loading = loadings
            .iter()
            .enumerate()
            .filter(|(_, loading)| {
                let folder = loading
                    .strip_prefix(from)
                    .unwrap_or(loading)
                    .parent()
                    .unwrap_or(Path::new(""))
                    .to_path_buf();
                directory.starts_with(&folder)
            })
            .max_by_key(|(_, loading)| loading.components().count())
            .map(|(at, _)| at);

        let failed = failures
            .iter()
            .enumerate()
            .filter(|(_, failure)| {
                let folder = failure
                    .strip_prefix(from)
                    .unwrap_or(failure)
                    .parent()
                    .unwrap_or(Path::new(""))
                    .to_path_buf();
                directory.starts_with(&folder)
            })
            .max_by_key(|(_, failure)| failure.components().count())
            .map(|(at, _)| at);

        pages.push(Page {
            loading,
            failed,
            pattern,
            include: include_path(relative),
            parameters,
            components,
            shown: shown_by(source),
            layouts: enclosing,
        });
    }

    // A bar above every screen counts the seconds, and the value it
    // counts is written at the top of the `layout.rsx`. Where a value
    // lives is the application's business: asked for by name, it answers
    // whether a page or a layout declared it.
    let layout_shown: Vec<Vec<(String, String)>> = layouts.iter().map(shown_by).collect();

    Ok(render(
        &pages,
        &layouts,
        &layout_parameters,
        &loadings,
        &failures,
        &layout_shown,
        from,
    ))
}

/// The values declared at the top of this file that a line of text
/// could carry.
fn shown_by(source: &PathBuf) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(source).unwrap_or_default();
    crate::promote::shared_of(&text)
        .into_iter()
        .filter(|declaration| {
            showable(&text[declaration.initializer.start..declaration.initializer.end])
        })
        .map(|declaration| {
            (
                declaration.name,
                text[declaration.initializer.start..declaration.initializer.end].to_string(),
            )
        })
        .collect()
}

/// Every shared value of one file, as the table's entries.
fn shown_entries(shown: &[(String, String)]) -> Vec<String> {
    shown
        .iter()
        .map(|(name, initializer)| {
            format!(
                "(\"{name}\", (|| rustx_dom::store::shared(\"{name}\", \
                 || {initializer}).with(|value| value.to_string())) as fn() -> String)"
            )
        })
        .collect()
}

/// The generated file, as text.
fn render(
    pages: &[Page],
    layouts: &[PathBuf],
    layout_parameters: &[Vec<String>],
    loadings: &[PathBuf],
    failures: &[PathBuf],
    layout_shown: &[Vec<(String, String)>],
    from: &Path,
) -> String {
    let mut out = String::from(
        "// Generated by rustx from the pages in `app/`. Nobody edits this file.\n\
         // Each page is a module of its own so that two `fn Page`s cannot collide,\n\
         // and every module opens on the application's own scope.\n\n",
    );

    // Each file gets a module, and each module one entry point of its
    // own: the components a `.rsx` declares are private to it, so the
    // call has to be written inside the module that can see them.
    for (at, layout) in layouts.iter().enumerate() {
        let relative = layout.strip_prefix(from).unwrap_or(layout);
        // Two lints are allowed on every generated module, and both are
        // about the generator rather than about the page: the layout of an
        // `else` in machine-written text, and the number of arguments a
        // component takes -- a component's props *are* its arguments, which
        // is the design, not a smell. Written on the module the page is
        // included into, so each allowance covers that page and nothing
        // else.
        //
        // What this layout takes after `children`, read out of the
        // params the matcher captured.
        let arguments: Vec<String> = layout_parameters
            .get(at)
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .map(|parameter| format!(", params.get(\"{parameter}\").to_string()"))
            .collect();
        out.push_str(&format!(
            "#[allow(clippy::suspicious_else_formatting, clippy::too_many_arguments, clippy::clone_on_copy)]\nmod layout_{at}_file {{\n    use super::*;\n    include!(\"{}\");\n\n\
             \x20   pub(super) fn frame(children: rustx_dom::Element, \
             params: &rustx_dom::route::Params) -> rustx_dom::Element {{\n\
             \x20       let _ = params;\n        Layout(children{})\n    }}\n\n\
             \x20   pub(super) fn shared_values() -> Vec<(&'static str, fn() -> String)> \
             {{\n        vec![{}]\n    }}\n}}\n\n\
             fn layout_{at}(children: rustx_dom::Element, \
             params: &rustx_dom::route::Params) -> rustx_dom::Element {{\n\
             \x20   layout_{at}_file::frame(children, params)\n}}\n\n",
            include_path(relative),
            arguments.join(""),
            shown_entries(layout_shown.get(at).map(Vec::as_slice).unwrap_or(&[])).join(", ")
        ));
    }

    // The waiting screens, each in a module of its own, like everything
    // else a `.rsx` declares.
    for (at, loading) in loadings.iter().enumerate() {
        let relative = loading.strip_prefix(from).unwrap_or(loading);
        out.push_str(&format!(
            "#[allow(clippy::suspicious_else_formatting, clippy::too_many_arguments, clippy::clone_on_copy)]\nmod loading_{at}_file {{\n    use super::*;\n    include!(\"{}\");\n\n\
             \x20   pub(super) fn screen() -> rustx_dom::Element {{\n\
             \x20       Loading()\n    }}\n}}\n\n\
             fn loading_{at}() -> rustx_dom::Element {{\n\
             \x20   loading_{at}_file::screen()\n}}\n\n",
            include_path(relative),
        ));
    }

    // The error boundaries, likewise. Each takes the reason, which is
    // what the panic said.
    for (at, failure) in failures.iter().enumerate() {
        let relative = failure.strip_prefix(from).unwrap_or(failure);
        out.push_str(&format!(
            "#[allow(clippy::suspicious_else_formatting, clippy::too_many_arguments, clippy::clone_on_copy)]\nmod error_{at}_file {{\n    use super::*;\n    include!(\"{}\");\n\n\
             \x20   pub(super) fn screen(pourquoi: String) -> rustx_dom::Element {{\n\
             \x20       Error(pourquoi)\n    }}\n}}\n\n\
             fn error_{at}(pourquoi: String) -> rustx_dom::Element {{\n\
             \x20   error_{at}_file::screen(pourquoi)\n}}\n\n",
            include_path(relative),
        ));
    }

    for (at, page) in pages.iter().enumerate() {
        let arguments: Vec<String> = page
            .parameters
            .iter()
            .map(|parameter| format!("params.get(\"{parameter}\").to_string()"))
            .collect();
        let components: Vec<String> = page
            .components
            .iter()
            .map(|name| format!("(\"{name}\", {name} as fn() -> rustx_dom::Element)"))
            .collect();
        // Each one carries the initializer it was written with, because
        // a scenario may be the first thing that ever asks for it.
        let shown = shown_entries(&page.shown);
        out.push_str(&format!(
            "#[allow(clippy::suspicious_else_formatting, clippy::too_many_arguments, clippy::clone_on_copy)]\nmod page_{at} {{\n    use super::*;\n    include!(\"{}\");\n\n\
             \x20   pub(super) fn screen(params: &rustx_dom::route::Params) \
             -> rustx_dom::Element {{\n\
             \x20       let _ = params;\n        Page({})\n    }}\n\n\
             \x20   pub(super) fn components() -> Vec<(&'static str, fn() -> rustx_dom::Element)> \
             {{\n        vec![{}]\n    }}\n\n\
             \x20   pub(super) fn shared_values() -> Vec<(&'static str, fn() -> String)> \
             {{\n        vec![{}]\n    }}\n}}\n\n",
            page.include,
            arguments.join(", "),
            components.join(", "),
            shown.join(", ")
        ));
    }

    out.push_str(
        "/// Every route this application has, in the order the matcher\n\
         /// should try them.\n\
         pub fn route_table() -> &'static [rustx_dom::route::Route] {\n    &[\n",
    );
    for (at, page) in pages.iter().enumerate() {
        let enclosing: Vec<String> = page
            .layouts
            .iter()
            .map(|at| format!("layout_{at}"))
            .collect();
        let waiting = match page.loading {
            Some(which) => format!("Some(loading_{which})"),
            None => "None".to_string(),
        };
        let fallen = match page.failed {
            Some(which) => format!("Some(error_{which})"),
            None => "None".to_string(),
        };
        out.push_str(&format!(
            "        rustx_dom::route::Route {{\n            pattern: \"{}\",\n\
             \x20           render: page_{at}::screen,\n\
             \x20           layouts: &[{}],\n\
             \x20           loading: {waiting},\n\
             \x20           failed: {fallen},\n        }},\n",
            page.pattern,
            enclosing.join(", ")
        ));
    }
    out.push_str("    ]\n}\n\n");

    // Every component the application declares, by name. An application
    // does not say which ones React may mount: a component written in
    // `app/` is a component, and a name nobody wrote is an error React
    // can catch.
    out.push_str(
        "/// Every component of this application that takes nothing, by name.\n\
         pub fn component_table() -> Vec<(&'static str, fn() -> rustx_dom::Element)> {\n\
         \x20   let mut all = Vec::new();\n",
    );
    for at in 0..pages.len() {
        out.push_str(&format!("    all.extend(page_{at}::components());\n"));
    }
    out.push_str("    all\n}\n\n");

    // And the values the pages declared at their top, by name. A
    // scenario reads them without the application writing a native of
    // its own to look at its own state.
    out.push_str(
        "/// Every value the pages share, by the name it was written with.\n\
         pub fn shared_values() -> Vec<(&'static str, fn() -> String)> {\n\
         \x20   let mut all = Vec::new();\n",
    );
    for at in 0..layouts.len() {
        out.push_str(&format!(
            "    all.extend(layout_{at}_file::shared_values());\n"
        ));
    }
    for at in 0..pages.len() {
        out.push_str(&format!("    all.extend(page_{at}::shared_values());\n"));
    }
    out.push_str("    all\n}\n");
    out
}

/// `device/[id]/page.rsx` → `/device/[id]`, and `page.rsx` → `/`.
///
/// A folder in parentheses is a **group**: it carries a layout and
/// nothing else, so it is not a segment of the URL. That is what lets
/// one layout cover several screens without adding a word to each of
/// their addresses.
fn pattern_of(relative: &Path) -> String {
    let segments: Vec<String> = relative
        .parent()
        .unwrap_or(Path::new(""))
        .components()
        .map(|component| component.as_os_str().to_string_lossy().to_string())
        .filter(|segment| !segment.is_empty())
        .filter(|segment| !is_a_group(segment))
        .collect();
    if segments.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", segments.join("/"))
    }
}

/// How the generated table reaches a page's `.rs`, which sits beside it
/// under the same relative path. `include!` resolves relatively to the
/// file that writes it, so one `include!` in `main.rs` is enough for an
/// application.
fn include_path(relative: &Path) -> String {
    relative
        .with_extension("rs")
        .to_string_lossy()
        .replace('\\', "/")
}

/// The parameters of the component `wanted`, or a complaint naming the
/// declaration the file is missing.
fn declares(path: &Path, wanted: &str) -> Result<Vec<String>, CompileError> {
    let source = std::fs::read_to_string(path).map_err(|error| flag(path, error.to_string()))?;
    component_signatures(&source)
        .into_iter()
        .find(|(name, _)| name == wanted)
        .map(|(_, parameters)| parameters)
        .ok_or_else(|| {
            flag(
                path,
                format!(
                    "a `{}` has to declare `fn {wanted}`: that is what the route table calls.",
                    file_name(path)
                ),
            )
        })
}

/// `(boutique)` — a folder that carries a layout and no segment.
fn is_a_group(segment: &str) -> bool {
    segment.starts_with('(') && segment.ends_with(')') && segment.len() > 2
}

/// Does this pattern declare a segment called `name`?
///
/// `[name]`, `[...name]` and `[[...name]]` all do: the three are a
/// parameter a page may take, and only the brackets differ.
fn declares_segment(pattern: &str, name: &str) -> bool {
    pattern
        .split('/')
        .any(|segment| segment_name(segment).is_some_and(|declared| declared == name))
}

/// The name a dynamic segment declares, whichever of the three forms it
/// was written in.
fn segment_name(segment: &str) -> Option<&str> {
    let inner = segment
        .strip_prefix("[[...")
        .and_then(|rest| rest.strip_suffix("]]"))
        .or_else(|| {
            segment
                .strip_prefix("[...")
                .and_then(|rest| rest.strip_suffix(']'))
        })
        .or_else(|| {
            segment
                .strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'))
        })?;
    (!inner.is_empty()).then_some(inner)
}

/// The pattern a folder is at, groups dropped — what a layout in it may
/// ask for.
fn pattern_of_directory(directory: &Path) -> String {
    let segments: Vec<String> = directory
        .components()
        .map(|component| component.as_os_str().to_string_lossy().to_string())
        .filter(|segment| !segment.is_empty())
        .filter(|segment| !is_a_group(segment))
        .collect();
    format!("/{}", segments.join("/"))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn flag(path: &Path, message: String) -> CompileError {
    CompileError {
        offset: 0,
        file: path.to_path_buf(),
        line: 1,
        column: 1,
        message,
    }
}

/// A value declared at the top of two files is one value (the store finds
/// it by name), so both must be of one type. Where both types can be read
/// from what was written (an annotation, or a plain literal) and they
/// differ, the build stops here instead of the application at its start.
fn shared_type_conflict(files: &[(PathBuf, String)]) -> Option<CompileError> {
    let mut seen: std::collections::HashMap<String, (String, &Path)> = Default::default();
    for (path, text) in files {
        for declaration in crate::promote::shared_of(text) {
            let written = match declaration.annotation {
                Some(span) => text[span.start..span.end].split_whitespace().collect(),
                None => match literal_type(
                    &text[declaration.initializer.start..declaration.initializer.end],
                ) {
                    Some(kind) => kind.to_string(),
                    None => continue,
                },
            };
            match seen.get(&declaration.name) {
                Some((first, other)) if *first != written => {
                    return Some(
                        CompileError::at(
                            text,
                            declaration.declaration.start,
                            format!(
                                "`{name}` is a `{written}` here and a `{first}` in {other}. A value \
                                 declared at the top of two pages is the same value, so it has one \
                                 type: write the same type in both (`let mut {name}: {first} = …`), \
                                 or rename one.",
                                name = declaration.name,
                                other = other.display(),
                            ),
                        )
                        .in_file(path),
                    );
                }
                Some(_) => {}
                None => {
                    seen.insert(declaration.name, (written, path));
                }
            }
        }
    }
    None
}

/// The type Rust gives a literal written alone, when it is one.
fn literal_type(initializer: &str) -> Option<&str> {
    let written = initializer.trim();
    let number = written.strip_prefix('-').unwrap_or(written);
    if let Some(at) = number.find(|c: char| c.is_ascii_alphabetic()) {
        let (digits, suffix) = number.split_at(at);
        let known = [
            "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize",
            "f32", "f64",
        ];
        if !digits.is_empty()
            && digits
                .chars()
                .all(|c| c.is_ascii_digit() || c == '_' || c == '.')
            && known.contains(&suffix)
        {
            return known.iter().copied().find(|k| *k == suffix);
        }
    } else if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit() || c == '_') {
        return Some("i32");
    } else if !number.is_empty()
        && number
            .chars()
            .all(|c| c.is_ascii_digit() || c == '_' || c == '.')
        && number.matches('.').count() == 1
    {
        return Some("f64");
    }
    match written {
        "true" | "false" => Some("bool"),
        "String::new()" => Some("String"),
        _ if written.starts_with('"') && written.ends_with(".to_string()") => Some("String"),
        _ if written.starts_with("String::from(") => Some("String"),
        _ if written.len() >= 2 && written.starts_with('"') && written.ends_with('"') => {
            Some("&str")
        }
        _ => None,
    }
}

fn collect(directory: &Path, into: &mut Vec<PathBuf>) -> Result<(), CompileError> {
    let entries =
        std::fs::read_dir(directory).map_err(|error| flag(directory, error.to_string()))?;
    for entry in entries {
        let entry = entry.map_err(|error| flag(directory, error.to_string()))?;
        let path = entry.path();
        if path.is_dir() {
            collect(&path, into)?;
        } else if path.extension().is_some_and(|extension| extension == "rsx") {
            into.push(path);
        }
    }
    Ok(())
}

/// Can a value written like this be put in a line of text?
///
/// Decided on what was written, not on the type, because the generator
/// does not know types. A number, a string, a boolean: those are what a
/// report line can carry, and publishing anything else would mean
/// generating a `to_string()` that does not compile for the sake of a
/// test nobody asked for.
fn showable(initializer: &str) -> bool {
    let written = initializer.trim();
    written.parse::<f64>().is_ok()
        || written == "true"
        || written == "false"
        || (written.starts_with('"') && written.ends_with('"'))
        || written.ends_with(".to_string()")
}

#[cfg(test)]
mod shared_type_tests {
    use super::*;

    fn conflict(a: &str, b: &str) -> Option<String> {
        shared_type_conflict(&[
            (PathBuf::from("app/a/page.rsx"), a.to_string()),
            (PathBuf::from("app/b/page.rsx"), b.to_string()),
        ])
        .map(|error| error.message)
    }

    #[test]
    fn a_literal_and_another_annotation_is_a_build_error() {
        let message = conflict("let mut seen = 0;\n", "let mut seen: usize = 0;\n").unwrap();
        assert!(
            message.contains("`seen` is a `usize` here and a `i32`"),
            "{message}"
        );
    }

    #[test]
    fn the_same_type_written_two_ways_is_fine() {
        assert_eq!(
            conflict("let mut n: usize = 0;\n", "let mut n = 0usize;\n"),
            None
        );
        assert_eq!(
            conflict(
                "let mut s = String::new();\n",
                "let mut s: String = \"x\".to_string();\n"
            ),
            None
        );
        assert_eq!(
            conflict(
                "let mut v: Vec<u8> = Vec::new();\n",
                "let mut v = Vec::new();\n"
            ),
            None
        );
        assert_eq!(conflict("let mut a = 1;\n", "let mut b: u8 = 1;\n"), None);
    }

    #[test]
    fn literals_have_the_type_rust_gives_them() {
        assert_eq!(literal_type(" 42 "), Some("i32"));
        assert_eq!(literal_type("-1_000"), Some("i32"));
        assert_eq!(literal_type("0.5"), Some("f64"));
        assert_eq!(literal_type("3u8"), Some("u8"));
        assert_eq!(literal_type("1.5f32"), Some("f32"));
        assert_eq!(literal_type("\"hi\""), Some("&str"));
        assert_eq!(literal_type("true"), Some("bool"));
        assert_eq!(literal_type("compute()"), None);
        assert_eq!(literal_type("1e3"), None);
    }
}
