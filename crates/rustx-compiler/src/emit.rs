//! The Rust a node tree becomes.
//!
//! The output is built as a token stream, never by pasting strings
//! together. Text written by the developer — a product name with a quote
//! in it, a price with a `<` — goes through `Literal::string`, which is
//! what makes it impossible for interface text to turn into source code.
//! Rust written by the developer is re-tokenised and passed through
//! untouched: the compiler never rewrites an expression, so what
//! `rust-analyzer` sees is what the developer typed.

use proc_macro2::{Literal, TokenStream};
use quote::quote;

use crate::ast::{Attribute, AttributeSource, Node, TagNode};
use crate::attributes::{dom_name, is_event, is_known, nearest};
use crate::error::CompileError;

/// What the file around a region knows: its components, and where a
/// byte offset falls in it.
///
/// A component call needs both. The parameter names decide which
/// argument a prop becomes, and the place the tag was written is the
/// call's identity across renders — the same thing a `let mut` gets
/// from the line it sits on.
pub struct Context<'a> {
    /// Every component declared in this file, parameters in order.
    pub components: &'a [(String, Vec<String>)],
    /// The whole `.rsx`, for turning an offset into a line and column.
    pub source: &'a str,
}

impl Context<'_> {
    fn parameters_of(&self, name: &str) -> Option<&[String]> {
        self.components
            .iter()
            .find(|(component, _)| component == name)
            .map(|(_, parameters)| parameters.as_slice())
    }

    fn line_and_column(&self, offset: usize) -> (u32, u32) {
        let before = &self.source[..offset.min(self.source.len())];
        let line = before.matches('\n').count() + 1;
        let start = before.rfind('\n').map_or(0, |index| index + 1);
        (
            line as u32,
            self.source[start..offset].chars().count() as u32 + 1,
        )
    }
}

/// The Rust expression that builds `node`.
pub fn emit(node: &Node, context: &Context<'_>) -> Result<String, CompileError> {
    Ok(expression(node, context)?.to_string())
}

fn expression(node: &Node, context: &Context<'_>) -> Result<TokenStream, CompileError> {
    match node {
        Node::Text(text) => {
            let text = Literal::string(text);
            Ok(quote! { rustx_dom::Element::Text(#text.to_string()) })
        }
        Node::Expression { code, offset } => {
            // `{Device("Webcam".to_string())}` is how Rust calls a
            // function, and a reader of Rust will write it that way.
            // Called plainly it would run in the middle of its parent's
            // render, so its cells would be the parent's and two calls
            // would share one state. It is an instance, like the tag.
            if whole_call_to_a_component(code, context) {
                let (line, column) = context.line_and_column(*offset);
                // `{Navbar()}` hands over the function itself: `||
                // Navbar()` is a closure clippy asks the developer to
                // simplify, in a file they never wrote.
                let trimmed = code.trim();
                let body = match trimmed.strip_suffix("()") {
                    Some(name) if !name.trim_end().is_empty() => {
                        let name = rust(name.trim_end(), *offset)?;
                        quote! { #name }
                    }
                    _ => {
                        let call = rust(code, *offset)?;
                        quote! { || #call }
                    }
                };
                return Ok(quote! {
                    rustx_dom::state::component_at(
                        rustx_dom::state::Slot { file: file!(), line: #line, column: #column },
                        #body,
                    )
                });
            }

            // Verbatim. `{clicks}` is `clicks`, and `into_element` is what
            // spares the developer a conversion they should never have to
            // write.
            //
            // Braced, because what is between the braces of a tag may
            // hold statements: `{ let (visites, rang) = …;
            // format!(…) }` is ordinary Rust, and the braces of the tag
            // were being taken for the braces of the block. What came
            // out was `into_element(let … ; …)`, which nothing can
            // analyse. A block around an expression is still that
            // expression.
            let inner = rust(code, *offset)?;
            Ok(quote! { rustx_dom::into_element({ #inner }) })
        }
        Node::Tag(tag) if tag.is_fragment() => Ok(fragment(&tag.children, context)?),
        // A capitalised tag the page declares is the page's own
        // component. One it does not declare is a component off npm,
        // found by its name among the libraries the application
        // installed — no prefix, the way it is written in JSX. `js::`
        // and `module::Name` stay as the explicit forms, for a name two
        // libraries export or a name the page also declares.
        Node::Tag(tag) if tag.name.starts_with("js::") => foreign_expression(tag, context),
        Node::Tag(tag)
            if crate::tags::looks_like_a_component(&tag.name)
                && context.parameters_of(&tag.name).is_some() =>
        {
            component_expression(tag, context)
        }
        // The framework's own 3D surface, unless the page declares a
        // component of that name.
        Node::Tag(tag) if tag.name == crate::tags::VIEWPORT3D => {
            viewport3d_expression(tag, context)
        }
        Node::Tag(tag) if crate::tags::looks_like_a_component(&tag.name) => {
            foreign_expression(tag, context)
        }
        Node::Tag(tag) => tag_expression(tag, context),
    }
}

/// `<Viewport3D id="model" class="…" />` becomes `<rx-viewport3d>`, the
/// element the native engine draws the application's wgpu texture in. The
/// application finds it by its `id` (`rustx::viewport3d::on_frame("model",
/// …)`), so an `id` is required, and it holds nothing.
fn viewport3d_expression(
    tag: &TagNode,
    context: &Context<'_>,
) -> Result<TokenStream, CompileError> {
    if !tag.children.is_empty() {
        return Err(CompileError::flagged(
            tag.offset,
            "`<Viewport3D>` holds nothing: the application draws it (`rustx::viewport3d`).              Close it with `/>`."
                .to_string(),
        ));
    }
    if !tag.attributes.iter().any(|a| a.name == "id") {
        return Err(CompileError::flagged(
            tag.offset,
            "`<Viewport3D>` needs an `id`: it is the name the application draws it by              (`rustx::viewport3d::on_frame(\"model\", …)` for `id=\"model\"`)."
                .to_string(),
        ));
    }
    let element = TagNode {
        name: crate::tags::VIEWPORT3D_ELEMENT.to_string(),
        ..tag.clone()
    };
    tag_expression(&element, context)
}

/// The children of a region, as one expression.
fn fragment(children: &[Node], context: &Context<'_>) -> Result<TokenStream, CompileError> {
    let children = children
        .iter()
        .map(|child| expression(child, context))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(quote! { rustx_dom::Element::Fragment(vec![#(#children),*]) })
}

/// `<Row count={2} label={…} />` becomes `Row(…)`, rendered as a
/// component of its own.
///
/// The props are matched to parameters **by name**: an argument list has
/// an order, and the order is not something a reader of the `.rsx` can
/// see. Everything fails closed — a component this file does not
/// declare, a prop that names no parameter, a parameter nothing fills,
/// children handed to a component that takes none.
fn component_expression(tag: &TagNode, context: &Context<'_>) -> Result<TokenStream, CompileError> {
    let Some(parameters) = context.parameters_of(&tag.name) else {
        return Err(CompileError::flagged(
            tag.offset,
            format!(
                "`{}` is not a component declared in this file. A tag can only call a \
                 component written beside it — the order of its arguments comes from its \
                 declaration, so rustx has to be able to see it.",
                tag.name
            ),
        ));
    };

    for attribute in &tag.attributes {
        if crate::attributes::is_event(&attribute.name) {
            return Err(CompileError::flagged(
                attribute.offset,
                format!(
                    "`{}` is an event, and a component is not an element — give it a \
                     parameter and call it from inside.",
                    attribute.name
                ),
            ));
        }
        if !parameters.iter().any(|name| name == &attribute.name) {
            return Err(CompileError::flagged(
                attribute.offset,
                format!(
                    "`{}` takes no parameter called `{}`. It takes: {}.",
                    tag.name,
                    attribute.name,
                    if parameters.is_empty() {
                        "nothing".to_string()
                    } else {
                        parameters.join(", ")
                    }
                ),
            ));
        }
    }

    if !tag.children.is_empty() && !parameters.iter().any(|name| name == "children") {
        return Err(CompileError::flagged(
            tag.offset,
            format!(
                "`{}` takes no `children` parameter, so nothing can be written between \
                 its tags.",
                tag.name
            ),
        ));
    }

    let mut arguments = Vec::new();
    for parameter in parameters {
        if parameter == "children" {
            arguments.push(match tag.children.len() {
                0 => quote! { rustx_dom::Element::Empty },
                1 => expression(&tag.children[0], context)?,
                _ => fragment(&tag.children, context)?,
            });
            continue;
        }
        let Some(attribute) = tag
            .attributes
            .iter()
            .find(|attribute| &attribute.name == parameter)
        else {
            return Err(CompileError::flagged(
                tag.offset,
                format!(
                    "`{}` takes `{parameter}`, and this tag does not give it one.",
                    tag.name
                ),
            ));
        };
        arguments.push(argument(attribute)?);
    }

    let name = crate::emit::rust(&tag.name, tag.offset)?;
    let (line, column) = context.line_and_column(tag.offset);
    // A component with nothing to pass is handed over as the function
    // itself. `|| Nav()` would be a closure clippy asks the developer to
    // simplify, in a file they never wrote and cannot edit.
    let body = if arguments.is_empty() {
        quote! { #name }
    } else {
        quote! { || #name(#(#arguments),*) }
    };
    Ok(quote! {
        rustx_dom::state::component_at(
            rustx_dom::state::Slot { file: file!(), line: #line, column: #column },
            #body,
        )
    })
}

/// What one prop hands to the parameter it names.
fn argument(attribute: &Attribute) -> Result<TokenStream, CompileError> {
    match &attribute.value {
        AttributeSource::Expression(code) => rust(code, attribute.offset),
        AttributeSource::Literal(text) => {
            let text = Literal::string(text);
            Ok(quote! { #text.to_string() })
        }
        AttributeSource::Flag => Ok(quote! { true }),
    }
}

fn tag_expression(tag: &TagNode, context: &Context<'_>) -> Result<TokenStream, CompileError> {
    if !crate::tags::is_known(&tag.name) {
        return Err(unknown_tag(tag));
    }
    let name = Literal::string(&tag.name);
    let mut steps: Vec<TokenStream> = Vec::new();
    let mut key = None;

    for attribute in &tag.attributes {
        // `key` is not a DOM attribute and never reaches the page. It
        // identifies the row for the reconciler and the state inside it
        // — the same meaning React gives it, and §7.4 bis asks for both
        // from one word.
        if attribute.name == "key" {
            let AttributeSource::Expression(code) = &attribute.value else {
                let text = match &attribute.value {
                    AttributeSource::Literal(text) => text.clone(),
                    _ => String::new(),
                };
                key = Some(quote! { #text });
                continue;
            };
            key = Some(rust(code, attribute.offset)?);
            continue;
        }
        if !is_known(&attribute.name) {
            return Err(unknown_attribute(attribute));
        }
        steps.push(if is_event(&attribute.name) {
            event_step(attribute)?
        } else {
            attribute_step(attribute)?
        });
    }

    let children: Vec<TokenStream> = tag
        .children
        .iter()
        .map(|child| expression(child, context))
        .collect::<Result<_, _>>()?;

    // With a key, the whole row — its children and every component
    // inside them — is built under that key, so the state found there
    // is the state of this row and follows it when the list reorders.
    // Without one, nothing is wrapped and nothing costs anything.
    let Some(key) = key else {
        let steps = steps.iter();
        return Ok(quote! {
            rustx_dom::Element::tag(#name) #(#steps)* #(.child(#children))* .build()
        });
    };
    Ok(quote! {
        {
            let __key = (#key).to_string();
            // One owned string, and a `&str` handed to both calls.
            // `with_key` takes anything `Display` and `Key` is
            // `From<T: Display>`, so the shape of this line decides which
            // lint fires in a file the developer cannot edit: a key that
            // was already a `&str` made `__key.clone()` a call that does
            // nothing (`noop_method_call`, 88 of them across the
            // workspace), and writing `&__key` instead traded that for
            // 98 `needless_borrow`. A `&str` is neither.
            rustx_dom::state::with_key(__key.as_str(), || {
                rustx_dom::Element::tag(#name)
                    .key(__key.as_str())
                    #(#steps)*
                    #(.child(#children))*
                    .build()
            })
        }
    })
}

/// `onClick={…}` becomes a handler, not an attribute: a closure is code,
/// and code does not belong in a DOM attribute.
fn event_step(attribute: &Attribute) -> Result<TokenStream, CompileError> {
    let AttributeSource::Expression(code) = &attribute.value else {
        return Err(CompileError::flagged(
            attribute.offset,
            format!(
                "`{name}` is an event, so it takes a closure in braces: {name}={{|event| …}}",
                name = attribute.name
            ),
        ));
    };
    let written = Literal::string(&attribute.name);
    let body = rust(code, attribute.offset)?;
    Ok(quote! { .handler(#written, rustx_dom::Handler::new(#body)) })
}

fn attribute_step(attribute: &Attribute) -> Result<TokenStream, CompileError> {
    let in_dom = Literal::string(&dom_name(&attribute.name));

    // `style={{ … }}` is the one prop of React's dialect that cannot be
    // passed through: the DOM wants a declaration string and TSX writes
    // a JavaScript object. An expression that is not an object — a
    // string the developer built — is passed through as any other.
    if attribute.name == "style"
        && let AttributeSource::Expression(code) = &attribute.value
        && code.trim().starts_with('{')
    {
        let styles = crate::attributes::style_value(code)
            .map_err(|complaint| CompileError::flagged(attribute.offset, complaint))?;
        let declaration = match styles {
            crate::attributes::Styles::Text(text) => {
                let text = Literal::string(&text);
                quote! { #text.to_string() }
            }
            // A value that changes: the object was read into the
            // `format!` the developer would have written by hand, and
            // it is parsed here like any other expression so that a
            // mistake inside it is reported where they wrote it.
            crate::attributes::Styles::Computed(source) => rust(&source, attribute.offset)?,
        };
        return Ok(quote! {
            .attribute(#in_dom, rustx_dom::AttributeValue::Text(#declaration))
        });
    }

    let value = match &attribute.value {
        AttributeSource::Literal(text) => {
            let text = Literal::string(text);
            quote! { rustx_dom::AttributeValue::Text(#text.to_string()) }
        }
        AttributeSource::Flag => quote! { rustx_dom::AttributeValue::Flag(true) },
        AttributeSource::Expression(code) => {
            let inner = rust(code, attribute.offset)?;
            // A boolean attribute is presence, not text. HTML reads
            // `disabled="false"` as disabled, so `disabled={busy}` put
            // through `to_string()` produced a button that could not be
            // clicked for as long as it was not busy -- the opposite of
            // what was written. `Flag` is what the engine already knew
            // how to set bare and how to remove.
            match crate::attributes::is_boolean(&attribute.name) {
                true => quote! { rustx_dom::AttributeValue::Flag(#inner) },
                false => quote! { rustx_dom::AttributeValue::Text((#inner).to_string()) },
            }
        }
    };
    Ok(quote! { .attribute(#in_dom, #value) })
}

/// Re-tokenise the developer's own Rust, unchanged.
fn rust(code: &str, offset: usize) -> Result<TokenStream, CompileError> {
    let tokens = code.parse::<TokenStream>().map_err(|error| {
        CompileError::flagged(offset, format!("this Rust does not parse: {error}"))
    })?;
    Ok(pieces::stand_in(code, offset).unwrap_or(tokens))
}

/// The Rust written between braces, put back as it was written.
///
/// Emitting goes through tokens, and tokens print as `ask_list (& d , &
/// path)`: no column of the page survives, so a language server had
/// nothing to ask `rust-analyzer` about anywhere in the markup — which is
/// where most of a page's Rust is. While `transpile` runs, each braced
/// piece is emitted as a stand-in name instead, and the name is replaced
/// by the text afterwards, with the place it came from. The tokens are
/// the same ones; only their spacing is the developer's.
pub(crate) mod pieces {
    use std::cell::RefCell;

    use proc_macro2::{Ident, Span, TokenStream, TokenTree};

    /// Where the parts of a piece came from: (offset in the piece, offset
    /// in the source, length), in bytes. A piece that holds a nested tag
    /// has several parts, around what the tag emitted.
    pub type Origins = Vec<(usize, usize, usize)>;

    #[derive(Default)]
    struct Book {
        active: bool,
        /// Pieces the parser read: their text, where it starts, its parts.
        read: Vec<(String, usize, Origins)>,
        /// Pieces emitted as a stand-in, by number.
        given: Vec<(String, Origins)>,
    }

    thread_local! {
        static BOOK: RefCell<Book> = RefCell::new(Book::default());
    }

    const NAME: &str = "__rsx_piece_";

    /// Start keeping pieces; they are dropped when the guard is.
    pub fn begin() -> Guard {
        BOOK.with(|book| {
            *book.borrow_mut() = Book {
                active: true,
                ..Book::default()
            }
        });
        Guard
    }

    pub struct Guard;

    impl Drop for Guard {
        fn drop(&mut self) {
            BOOK.with(|book| *book.borrow_mut() = Book::default());
        }
    }

    /// The parser read `code` between braces opening at `from - 1`.
    pub fn read(code: &str, from: usize, origins: Origins) {
        BOOK.with(|book| {
            let mut book = book.borrow_mut();
            if book.active {
                book.read.push((code.to_string(), from, origins));
            }
        });
    }

    /// A stand-in for `code`, when it is a piece the parser read at or
    /// after `offset`.
    pub fn stand_in(code: &str, offset: usize) -> Option<TokenStream> {
        BOOK.with(|book| {
            let mut book = book.borrow_mut();
            if !book.active {
                return None;
            }
            let found = book
                .read
                .iter()
                .filter(|(text, from, _)| text == code && *from >= offset)
                .min_by_key(|(_, from, _)| *from)?
                .2
                .clone();
            let number = book.given.len();
            book.given.push((code.to_string(), found));
            Some(TokenStream::from(TokenTree::Ident(Ident::new(
                &format!("{NAME}{number}"),
                Span::call_site(),
            ))))
        })
    }

    /// `text` with every stand-in replaced by its piece, and where each
    /// copied part of the source landed: (offset in the result, offset in
    /// the source, length).
    pub fn expand(text: &str) -> (String, Origins) {
        let given = BOOK.with(|book| std::mem::take(&mut book.borrow_mut().given));
        let mut placed = Vec::new();
        let mut memo = Memo::new();
        let out = expanded(text, &given, &mut placed, 0, &mut memo);
        BOOK.with(|book| book.borrow_mut().given = given);
        (out, placed)
    }

    /// Each piece expanded once, with where its own nested parts landed
    /// (relative to the piece). Without it a piece was expanded three times
    /// per level it sat under (its text, its parts, its length), which is
    /// exponential in how deep tags nest inside braces (C6).
    type Memo = std::collections::HashMap<usize, (String, Origins)>;

    fn piece(
        n: usize,
        given: &[(String, Origins)],
        depth: usize,
        memo: &mut Memo,
    ) -> (String, Origins) {
        if let Some(hit) = memo.get(&n) {
            return hit.clone();
        }
        let mut nested = Vec::new();
        let text = expanded(&given[n].0, given, &mut nested, depth + 1, memo);
        memo.insert(n, (text.clone(), nested.clone()));
        (text, nested)
    }

    fn expanded(
        text: &str,
        given: &[(String, Origins)],
        placed: &mut Origins,
        depth: usize,
        memo: &mut Memo,
    ) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find(NAME) {
            out.push_str(&rest[..at]);
            let digits = rest[at + NAME.len()..]
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count();
            let number: Option<usize> =
                rest[at + NAME.len()..at + NAME.len() + digits].parse().ok();
            match number.filter(|n| *n < given.len()).filter(|_| depth < 64) {
                Some(n) => {
                    let (code, origins) = (&given[n].0, &given[n].1);
                    let base = out.len();
                    let (inner, nested) = piece(n, given, depth, memo);
                    // What the parts of `code` became once its own
                    // stand-ins grew: each part moves by what the
                    // stand-ins before it added.
                    let mut grown: Vec<(usize, isize)> = Vec::new();
                    let (mut from, mut shift) = (0usize, 0isize);
                    while let Some(found) = code[from..].find(NAME) {
                        let start = from + found;
                        let digits = code[start + NAME.len()..]
                            .bytes()
                            .take_while(u8::is_ascii_digit)
                            .count();
                        let end = start + NAME.len() + digits;
                        let sub: Option<usize> = code[start + NAME.len()..end].parse().ok();
                        let length = match sub.filter(|m| *m < given.len()) {
                            Some(m) => piece(m, given, depth + 1, memo).0.len(),
                            None => end - start,
                        };
                        shift += length as isize - (end - start) as isize;
                        grown.push((end, shift));
                        from = end;
                    }
                    for &(inside, source, length) in origins {
                        let moved = grown
                            .iter()
                            .rev()
                            .find(|(end, _)| *end <= inside)
                            .map_or(0, |(_, s)| *s);
                        placed.push((
                            (base as isize + inside as isize + moved) as usize,
                            source,
                            length,
                        ));
                    }
                    // The nested pieces place themselves too.
                    placed.extend(
                        nested
                            .into_iter()
                            .map(|(at, source, length)| (base + at, source, length)),
                    );
                    out.push_str(&inner);
                    rest = &rest[at + NAME.len() + digits..];
                }
                None => {
                    out.push_str(&rest[at..at + NAME.len()]);
                    rest = &rest[at + NAME.len()..];
                }
            }
        }
        out.push_str(rest);
        out
    }
}

fn unknown_tag(tag: &TagNode) -> CompileError {
    let message = if crate::tags::looks_like_a_component(&tag.name) {
        format!(
            "`{}` looks like a component, and components are not supported yet — \
             a tag has to be an HTML or SVG element for now",
            tag.name
        )
    } else {
        let mut message = format!("unknown tag `{}`", tag.name);
        if let Some(suggestion) = crate::tags::nearest(&tag.name) {
            message.push_str(&format!(" — did you mean `{suggestion}`?"));
        }
        message
    };
    CompileError::flagged(tag.offset, message)
}

fn unknown_attribute(attribute: &Attribute) -> CompileError {
    let mut message = format!("unknown attribute `{}`", attribute.name);
    if let Some(suggestion) = nearest(&attribute.name) {
        message.push_str(&format!(" — did you mean `{suggestion}`?"));
    }
    CompileError::flagged(attribute.offset, message)
}

/// Is this expression nothing but a call to a component of this file?
///
/// The whole shape has to match: `Name(…)` where `Name` is declared
/// here and where the closing parenthesis ends the expression. A call
/// buried in something larger — `vec![Row()]`, an `if` with a branch
/// each — is left alone, because what surrounds it may call it zero
/// times or ten and identity by the place it is written would stop
/// meaning anything.
fn whole_call_to_a_component(code: &str, context: &Context<'_>) -> bool {
    let code = code.trim();
    let Some(open) = code.find('(') else {
        return false;
    };
    let name = &code[..open];
    if !crate::tags::looks_like_a_component(name) || context.parameters_of(name).is_none() {
        return false;
    }

    // The call's own parenthesis has to be the last thing in the
    // expression: `Row().into()` is a call and then something else.
    let mut depth = 0_i32;
    for (at, character) in code.char_indices().skip(open) {
        match character {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return code[at + 1..].trim().is_empty();
                }
            }
            _ => {}
        }
    }
    false
}

/// `<js::Chart series={…} />` becomes the container React fills.
///
/// rustx says where the component goes and what its props are, and
/// stops there. So this is where the boundary's rules are enforced: no
/// children, because React owns what is inside and a child written here
/// could never be reconciled by either side; no events, because a
/// handler is a Rust closure and a closure does not cross; and no prop
/// that is not a value, because what crosses is copied in full and
/// nothing is borrowed.
fn foreign_expression(tag: &TagNode, context: &Context<'_>) -> Result<TokenStream, CompileError> {
    let node = foreign_node(tag, context)?;
    let (line, column) = context.line_and_column(tag.offset);
    let id = Literal::string(&format!("rustx-js-{line}-{column}"));
    Ok(quote! {
        rustx_dom::Element::Foreign {
            node: #node,
            id: #id.to_string(),
        }
    })
}

/// One component React owns, with its props and whatever is inside it.
fn foreign_node(tag: &TagNode, context: &Context<'_>) -> Result<TokenStream, CompileError> {
    let path = tag.name.strip_prefix("js::").unwrap_or(&tag.name);
    // The last segment is the export, whichever way the page spelled
    // the path: `recharts::LineChart`, `Dialog.Trigger`, or `LineChart`.
    let export = path
        .rsplit("::")
        .next()
        .unwrap_or(path)
        .rsplit('.')
        .next()
        .unwrap_or(path);
    // A known HTML or SVG tag is itself: inside a React tree, React
    // builds it from its name.
    if !crate::tags::looks_like_a_component(export) && !crate::tags::is_known(export) {
        let capitalised = format!(
            "{}{}",
            export
                .chars()
                .next()
                .map(|first| first.to_uppercase().to_string())
                .unwrap_or_default(),
            export.get(1..).unwrap_or("")
        );
        return Err(CompileError::flagged(
            tag.offset,
            format!(
                "`{}` names no React component. A React component is capitalised — \
                 write `{capitalised}`, the name the module exports.",
                tag.name
            ),
        ));
    }

    /// How many arguments the closure written for a callback takes.
    ///
    /// Counted in the text, because that is where the answer is: a
    /// closure says its parameters between two pipes, and `|| …` says
    /// it takes none. Anything that is not a closure literal — a
    /// function's name, a path — is called with one argument, which is
    /// what a library almost always passes and what this did for
    /// everything before.
    fn taken(code: &str) -> usize {
        let written = closure_head(code);
        let written = written.strip_prefix("move").unwrap_or(written).trim_start();
        let Some(rest) = written.strip_prefix('|') else {
            return 1;
        };
        // `||` with nothing between the pipes: no parameters at all.
        if let Some(after) = rest.strip_prefix('|') {
            let _ = after;
            return 0;
        }
        let mut depth = 0usize;
        let mut parameters = 1usize;
        for letter in rest.chars() {
            match letter {
                '(' | '[' | '{' | '<' => depth += 1,
                ')' | ']' | '}' | '>' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => parameters += 1,
                '|' if depth == 0 => return parameters,
                _ => {}
            }
        }
        // No closing pipe: not a closure after all.
        1
    }

    /// Is the first parameter written `: Event` or `: some::path::Event`?
    ///
    /// A developer who annotates it has said what they want, whatever the
    /// component is: `onClick={move |event: rustx_dom::Event| …}` on a
    /// library's `Textarea` was handed a `Value` and rustc refused it.
    fn annotated_event(code: &str) -> bool {
        first_parameter_type(code).is_some_and(|ty| ty.trim().rsplit("::").next() == Some("Event"))
    }

    /// The closure itself, from its `move` or its first pipe.
    ///
    /// A handler that writes a page value reaches the emitter as `{ let store =
    /// store.clone(); move |a, b| store.update(…) }`, because the state rewrite binds
    /// its handles in a block first. Read from the front, that is not a closure at
    /// all, so it was counted as taking one argument and never annotated: a closure of
    /// two parameters that wrote state was handed only the first, and one typed
    /// `|e: rustx::Event|` was handed a `Value`.
    fn closure_head(code: &str) -> &str {
        let written = code.trim();
        if written.starts_with('{')
            && let Some(at) = written.find("move |").or_else(|| written.find("move ||"))
        {
            return written[at..].trim();
        }
        written
    }

    /// The type written on the closure's first parameter, if one is.
    fn first_parameter_type(code: &str) -> Option<String> {
        let written = closure_head(code);
        let written = written.strip_prefix("move").unwrap_or(written).trim_start();
        let rest = written.strip_prefix('|')?;
        let mut depth = 0usize;
        let mut first = String::new();
        for letter in rest.chars() {
            match letter {
                '(' | '[' | '{' | '<' => depth += 1,
                ')' | ']' | '}' | '>' => depth = depth.saturating_sub(1),
                ',' | '|' if depth == 0 => break,
                _ => {}
            }
            first.push(letter);
        }
        first.split_once(':').map(|(_, ty)| ty.trim().to_string())
    }

    let mut props = Vec::new();
    let mut callbacks = Vec::new();
    for attribute in &tag.attributes {
        let name = Literal::string(&attribute.name);
        // `onValueChange={move |value| …}`: a prop a library calls when
        // something happens inside it. The closure stays in Rust — what
        // crosses is a function that calls it, built the way an
        // `onClick` on a DOM node is built.
        //
        // Any `on…` is one. The DOM's own list of events is not the
        // right question here: `onValueChange` is not an event, it is a
        // prop Radix calls, and no table of HTML will ever have it.
        if is_called(&attribute.name) {
            let AttributeSource::Expression(code) = &attribute.value else {
                return Err(CompileError::flagged(
                    attribute.offset,
                    format!(
                        "`{}` is something the library calls, so it takes a closure: \
                         `{}={{move |value| …}}`.",
                        attribute.name, attribute.name
                    ),
                ));
            };
            let inner = rust(code, attribute.offset)?;
            // As many arguments as the closure was written to take. A
            // library that calls `onChange(valeur, index)` is ordinary
            // — virtual lists, tables and range pickers all do — and a
            // closure of two parameters handed one argument does not
            // compile, with the error naming a generated file.
            // Une balise ordinaire ecrite dans un sous-arbre React
            // garde ses evenements : `<input onInput={…}>` donne un
            // `Event`, que React l'ait montee ou que le moteur l'ait
            // montee. Sinon le meme `.rsx` se comportait de deux
            // facons selon un ancetre -- et du cote React la closure
            // recevait `null`.
            //
            // Une prop d'un composant dont le nom est celui d'un
            // evenement du DOM (`onInput`, `onClick`, `onKeyDown`) est
            // lue de la meme facon : `<Input onInput={move |event|
            // event.value}>` est ce que tout le monde ecrit, et
            // `Event::from_value` ne refuse rien -- une chaine, un
            // nombre ou un booleen deviennent `value`. Une prop qui
            // n'est pas un evenement du DOM (`onValueChange`) reste une
            // valeur : ce qu'une bibliothèque y passe est ce qu'elle
            // veut. Et un type ecrit sur le premier parametre
            // (`|v: rustx::Value|`) l'emporte toujours sur le nom.
            let annotated = annotated_event(code);
            let other_type = first_parameter_type(code).is_some() && !annotated;
            let an_event =
                annotated || (!other_type && crate::attributes::is_event(&attribute.name));
            let given: Vec<proc_macro2::TokenStream> = (0..taken(code))
                .map(|at| {
                    let at = Literal::usize_suffixed(at);
                    if an_event && at.to_string() == "0usize" {
                        quote! {
                            rustx_dom::Event::from_value(
                                &rustx_dom::Callback::nth(__arguments, 0usize),
                            )
                        }
                    } else {
                        quote! { rustx_dom::Callback::nth(__arguments, #at) }
                    }
                })
                .collect();
            // Une closure dans un `let` est verifiee avant d'etre
            // appelee : sans attente, `event.value` ne se lit pas
            // encore. `taking_an_event` est cette attente, et elle rend
            // la closure telle quelle.
            let inner = if an_event && !annotated && taken(code) == 1 {
                quote! { rustx_dom::taking_an_event(#inner) }
            } else {
                inner
            };
            callbacks.push(quote! {
                (
                    #name.to_string(),
                    rustx_dom::Callback::new({
                        // `mut`, because a handler that writes an
                        // état is `FnMut` and a `FnMut` is called
                        // through a mutable binding. Without it,
                        // `onClick={move |_| ouvert = !ouvert}` on a
                        // library's component did not compile.
                        #[allow(unused_mut)]
                        let mut __called = #inner;
                        move |__arguments: &[rustx_dom::Value]| {
                            let _ = __arguments;
                            __called(#(#given),*)
                        }
                    }),
                )
            });
            continue;
        }
        let value = crossing_value(attribute)?;
        props.push(quote! { (#name.to_string(), #value) });
    }

    let mut children = Vec::new();
    for child in &tag.children {
        children.push(foreign_child(child, context)?);
    }

    let component = Literal::string(path);
    Ok(quote! {
        rustx_dom::ForeignNode {
            component: #component.to_string(),
            props: vec![#(#props),*],
            callbacks: vec![#(#callbacks),*],
            children: vec![#(#children),*],
        }
    })
}

/// What may be written inside a component React owns: another of its
/// own, or text.
fn foreign_child(child: &Node, context: &Context<'_>) -> Result<TokenStream, CompileError> {
    match child {
        // A capitalised tag, by the same rule as the tag around it: the
        // library's own components, written inside one another.
        Node::Tag(tag)
            if tag.name.starts_with("js::") || crate::tags::looks_like_a_component(&tag.name) =>
        {
            let node = foreign_node(tag, context)?;
            Ok(quote! { rustx_dom::ForeignChild::Node(#node) })
        }
        Node::Text(text) => {
            let text = Literal::string(text);
            Ok(quote! { rustx_dom::ForeignChild::Text(#text.to_string()) })
        }
        // A plain tag inside a React tree is React's to build: it goes
        // over as its own name, and `createElement` takes a string for
        // exactly this. Nothing is given away — rustx never touches what
        // is inside the boundary, so a `<div>` there is not a node it
        // thinks it owns. A `<p>` is how anyone wraps the inside of a
        // dialog, and refusing it meant a library's components could
        // only ever be written beside one another.
        Node::Tag(tag) if crate::tags::is_known(&tag.name) => {
            let node = foreign_node(tag, context)?;
            Ok(quote! { rustx_dom::ForeignChild::Node(#node) })
        }
        Node::Tag(tag) => Err(unknown_tag(tag)),
        // `{content}` inside a library's component. React renders a
        // string, a number or a list of them as children, so a value
        // crosses the way a prop does — and a component of the page
        // crosses as the tree it is, described the way a native tag
        // below the boundary is already described. Which of the two it
        // is is decided by the type the developer wrote, not by a guess
        // here: `into_foreign_child` takes either.
        Node::Expression { code, offset } => {
            let inner = rust(code, *offset)?;
            Ok(quote! {
                rustx_dom::into_foreign_child({ #inner })
            })
        }
    }
}

/// What one prop of a React component crosses as.
///
/// The compiler does not know the types of the developer's Rust, so the
/// refusal is on what it can see: a literal, a number, a boolean, or an
/// expression that ends in `.to_string()` or `.into()`. Anything else is
/// refused by name rather than compiled into a `rustc` error about a
/// `Value` the developer never wrote.
fn crossing_value(attribute: &Attribute) -> Result<TokenStream, CompileError> {
    match &attribute.value {
        AttributeSource::Flag => Ok(quote! { rustx_dom::Value::Bool(true) }),
        AttributeSource::Literal(text) => {
            let text = Literal::string(text);
            Ok(quote! { rustx_dom::Value::String(#text.to_string()) })
        }
        // Whatever the page wrote, crossing through `ToValue`.
        //
        // The compiler used to guess from what was written — a literal,
        // something ending in `.to_string()`, something ending in
        // `as f64` — and refuse the rest. That refused `data={points}`,
        // which is the one prop a chart actually takes. `ToValue` is
        // what says a type can cross, so a type that cannot is refused
        // by `rustc`, at the line of the `.rsx` that wrote it.
        AttributeSource::Expression(code) => {
            let inner = rust(code, attribute.offset)?;
            Ok(quote! { rustx_dom::value::ToValue::to_value(&(#inner)) })
        }
    }
}

/// Is this the name of a prop a library calls?
///
/// `on` and then a capital, which is the whole convention in JSX. The
/// DOM's own list of events is the wrong question for a library: Radix
/// calls `onValueChange`, a table calls `onRowClick`, and no table of
/// HTML attributes will ever have either.
fn is_called(name: &str) -> bool {
    name.strip_prefix("on")
        .and_then(|rest| rest.chars().next())
        .is_some_and(|first| first.is_uppercase())
}
