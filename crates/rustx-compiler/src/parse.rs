//! Reading a JSX region into a node tree.
//!
//! Everything the developer wrote is kept as it was written: text with its
//! punctuation, Rust with its braces and its closure bodies. The parser's
//! only job is to say which is which, and where each one started.

use crate::ast::{Attribute, AttributeSource, Node, TagNode};
use crate::emit::emit;
use crate::error::CompileError;
use crate::scan::{Span, find_jsx_range, opens_a_tag, skip_attribute_string, skip_braces};

/// How deep one region's tags may nest.
///
/// The parser is recursive descent, and so is the emission under it: a
/// tag inside a tag is a call inside a call, all the way down. Each
/// level costs about seven kilobytes of stack, so a tree a few hundred
/// deep overflows the thread it runs on — and a stack overflow is not a
/// refusal. The process dies, with no line, no message and no file name,
/// whether it is `cargo build` or the language server answering a
/// keystroke.
///
/// Sixty-four is far past anything a page is written with — a deeply
/// indented layout reaches a dozen — and far short of the hundred and
/// twenty-eight that kills a one-megabyte thread. What is past it is a
/// minified blob or a paste that went wrong, and either is better met by
/// a sentence.
pub const NESTING_LIMIT: usize = 64;

/// Parse one JSX region, as found by [`crate::scan::find_jsx`].
pub fn parse_jsx(source: &str, span: Span) -> Result<Node, CompileError> {
    parse_nested(source, span, 0)
}

/// The same, told how many tags already enclose this region.
///
/// A region written inside a `{…}` of another region is parsed by its
/// own call, so the count has to travel: without it, nesting through
/// braces was unbounded however low the limit was set.
fn parse_nested(source: &str, span: Span, depth: usize) -> Result<Node, CompileError> {
    let mut cursor = Cursor {
        source,
        index: span.start,
        end: span.end,
        depth,
    };
    let node = cursor.element()?;
    Ok(node)
}

struct Cursor<'a> {
    source: &'a str,
    index: usize,
    end: usize,
    /// How many tags enclose the one being read.
    depth: usize,
}

impl Cursor<'_> {
    fn bytes(&self) -> &[u8] {
        self.source.as_bytes()
    }

    fn peek(&self) -> Option<u8> {
        if self.index < self.end {
            Some(self.bytes()[self.index])
        } else {
            None
        }
    }

    fn skip_whitespace(&mut self) {
        while self.index < self.end && self.bytes()[self.index].is_ascii_whitespace() {
            self.index += 1;
        }
    }

    /// Les espaces, et les commentaires qui sont entre eux.
    ///
    /// Dans une balise il n'y a pas de prose : tout ce qui n'est pas un
    /// attribut est un commentaire, et un `//` y est un `//` de Rust.
    fn skip_space_and_comments(&mut self) {
        loop {
            self.skip_whitespace();
            match comment_at(self.bytes(), self.index, self.end) {
                Some(after) => self.index = after,
                None => return,
            }
        }
    }

    fn error(&self, offset: usize, message: impl Into<String>) -> CompileError {
        CompileError::at(self.source, offset, message)
    }

    /// One `<tag …>…</tag>`, `<tag … />` or `<>…</>`.
    fn element(&mut self) -> Result<Node, CompileError> {
        let offset = self.index;
        if self.peek() != Some(b'<') {
            return Err(self.error(offset, "expected a tag"));
        }
        // The scanner counts the same depth and refuses first, which is
        // what keeps a ten-thousand-deep document from costing a frame.
        // This catches what the scanner cannot see: nesting through the
        // `{…}` of an expression, where each level is a region of its
        // own found by a separate scan.
        if self.depth >= NESTING_LIMIT {
            return Err(self.error(offset, crate::scan::nesting_refusal()));
        }
        self.index += 1;

        let name = self.name();
        let attributes = self.attributes()?;

        // `/>` — nothing inside.
        if self.peek() == Some(b'/') {
            self.index += 1;
            self.expect(b'>', offset)?;
            return Ok(Node::Tag(TagNode {
                name,
                attributes,
                children: Vec::new(),
                offset,
            }));
        }
        self.expect(b'>', offset)?;

        // What is inside this tag is one level deeper than this tag is.
        self.depth += 1;
        let children = self.children();
        self.depth -= 1;
        let children = children?;

        // The closing tag.
        self.expect(b'<', offset)?;
        self.expect(b'/', offset)?;
        let closing_at = self.index;
        let closing = self.name();
        if closing != name {
            let opened = display_name(&name);
            let closed = display_name(&closing);
            return Err(self.error(closing_at, format!("{opened} is closed by {closed}")));
        }
        self.skip_whitespace();
        self.expect(b'>', offset)?;

        Ok(Node::Tag(TagNode {
            name,
            attributes,
            children,
            offset,
        }))
    }

    /// Children, up to this element's own closing tag.
    fn children(&mut self) -> Result<Vec<Node>, CompileError> {
        let mut children = Vec::new();
        while self.index < self.end {
            match self.peek() {
                Some(b'<') if self.bytes().get(self.index + 1) == Some(&b'/') => break,
                Some(b'<') if opens_a_tag(self.bytes(), self.index) => {
                    children.push(self.element()?);
                }
                Some(b'{') => {
                    let offset = self.index;
                    let code = self.braced_rust(None)?;
                    // `{/* … */}` est la forme de JSX, et des accolades
                    // qui ne tiennent qu'un commentaire ne tiennent
                    // aucune expression : il n'y a rien a dessiner, et
                    // `into_element({ /* … */ })` ne compilerait pas.
                    if !is_only_comments(&code) {
                        children.push(Node::Expression { code, offset });
                    }
                }
                Some(_) => {
                    if let Some(text) = self.text() {
                        children.push(Node::Text(text));
                    }
                }
                None => break,
            }
        }
        Ok(children)
    }

    /// Text up to the next tag or `{`. A `<` that does not open a tag —
    /// "10 < 20" — is text like any other character.
    ///
    /// A comment is not part of it. It begins a line — `// …` in the
    /// middle of a sentence *is* the sentence, and a web address holds
    /// one — or it sits between `/*` and `*/`, wherever that is. What
    /// surrounds it stays text, and what is inside it never reaches the
    /// screen: that is what the laboratory saw, a line of comment
    /// written out in full in its own title bar.
    fn text(&mut self) -> Option<String> {
        let mut kept = String::new();
        let mut from = self.index;
        // True for as long as this line has shown nothing but spaces,
        // which is the one condition for a `//` to be a comment.
        let mut starting = true;
        while self.index < self.end {
            let byte = self.bytes()[self.index];
            if byte == b'{' {
                break;
            }
            if byte == b'<'
                && (self.bytes().get(self.index + 1) == Some(&b'/')
                    || opens_a_tag(self.bytes(), self.index))
            {
                break;
            }
            let a_line_comment =
                starting && byte == b'/' && self.bytes().get(self.index + 1) == Some(&b'/');
            let a_block_comment = byte == b'/' && self.bytes().get(self.index + 1) == Some(&b'*');
            if (a_line_comment || a_block_comment)
                && let Some(after) = comment_at(self.bytes(), self.index, self.end)
            {
                kept.push_str(&self.source[from..self.index]);
                self.index = after;
                from = self.index;
                // A line comment stops before the newline, which it
                // leaves: the next line starts afresh.
                starting = !a_block_comment;
                continue;
            }
            if byte == b'\n' {
                starting = true;
            } else if !byte.is_ascii_whitespace() {
                starting = false;
            }
            self.index += 1;
        }
        kept.push_str(&self.source[from..self.index]);
        collapse(&kept).map(|text| decode_entities(&text))
    }

    fn attributes(&mut self) -> Result<Vec<Attribute>, CompileError> {
        let mut attributes = Vec::new();
        loop {
            self.skip_space_and_comments();
            match self.peek() {
                Some(b'>') | Some(b'/') | None => return Ok(attributes),
                _ => {}
            }

            let offset = self.index;
            let name = self.name();
            if name.is_empty() {
                return Err(self.error(offset, "expected an attribute name"));
            }
            self.skip_whitespace();

            let value = if self.peek() == Some(b'=') {
                self.index += 1;
                self.skip_whitespace();
                match self.peek() {
                    Some(b'"') => {
                        let open = self.index;
                        self.index = skip_attribute_string(self.source, open)?;
                        AttributeSource::Literal(decode_entities(
                            &self.source[open + 1..self.index - 1],
                        ))
                    }
                    Some(b'{') => AttributeSource::Expression(self.braced_rust(
                        crate::attributes::is_event(&name).then_some(name.as_str()),
                    )?),
                    _ => {
                        return Err(self.error(
                            self.index,
                            format!("{name} needs a value in quotes or in braces"),
                        ));
                    }
                }
            } else {
                AttributeSource::Flag
            };

            attributes.push(Attribute {
                name,
                value,
                offset,
            });
        }
    }

    /// The Rust between a `{` and its matching `}`, with any JSX inside
    /// it already turned into Rust.
    ///
    /// `{items.iter().map(|name| <li>{name}</li>).collect::<Vec<_>>()}`
    /// is a Rust expression that happens to build elements, and a list is
    /// written that way in TSX too. The substitution happens here, where
    /// offsets are still offsets into the real file, so that an error
    /// inside a nested tag lands on the line it was written on.
    /// `event` names the event, when these braces hold a handler: a
    /// handler runs between renders, so a component written inside one
    /// has no render to belong to and is refused here rather than
    /// panicking under the developer's finger.
    fn braced_rust(&mut self, event: Option<&str>) -> Result<String, CompileError> {
        let open = self.index;
        self.index = skip_braces(self.source, open)?;
        let (from, to) = (open + 1, self.index - 1);

        let mut code = String::new();
        let mut cursor = from;
        // Where each part of `code` was written, for the language server.
        let mut origins = Vec::new();
        for span in find_jsx_range(self.source, from, to)? {
            origins.push((code.len(), cursor, span.start - cursor));
            code.push_str(&self.source[cursor..span.start]);
            // One level deeper: these braces are inside the tag being
            // read, so a region in them is inside it too.
            let node = parse_nested(self.source, span, self.depth + 1)?;
            // A region written inside a handler sees the same
            // components as the one around it: they are the file's.
            let components = crate::promote::component_signatures(self.source);
            if let Some(event) = event
                && let Some(component) = component_in(&node)
            {
                return Err(CompileError::flagged(
                    span.start,
                    format!(
                        "`<{component} />` is written inside `{event}`, and a handler runs \
                         between two renders — there is no render for the component to \
                         belong to. Put it in what the component returns, and let the \
                         handler change the state it reads."
                    ),
                ));
            }
            let context = crate::emit::Context {
                components: &components,
                source: self.source,
            };
            code.push_str(&emit(&node, &context)?);
            cursor = span.end;
        }
        origins.push((code.len(), cursor, to - cursor));
        code.push_str(&self.source[cursor..to]);
        crate::emit::pieces::read(&code, from, origins);
        Ok(code)
    }

    /// A tag or attribute name, possibly empty — a fragment has none.
    fn name(&mut self) -> String {
        let start = self.index;
        while self.index < self.end {
            let byte = self.bytes()[self.index];
            if byte.is_ascii_alphanumeric()
                || byte == b'_'
                || byte == b'-'
                || byte == b':'
                || byte == b'.'
            {
                self.index += 1;
            } else {
                break;
            }
        }
        self.source[start..self.index].to_string()
    }

    fn expect(&mut self, byte: u8, _opened_at: usize) -> Result<(), CompileError> {
        if self.peek() == Some(byte) {
            self.index += 1;
            Ok(())
        } else {
            Err(self.error(
                self.index.min(self.end),
                format!("expected `{}` in the tag opened here", byte as char),
            ))
        }
    }
}

/// JSX's whitespace rule, which is not "trim".
///
/// Whitespace that crosses a newline is layout: the developer indented
/// their tree, and that indentation must not be printed. Whitespace that
/// does not is content: in `a <b>bold</b> word` the two spaces are the
/// only thing keeping the words apart, and dropping them renders
/// "aboldword".
///
/// So: lines are trimmed and joined with one space, and a run of
/// whitespace at either edge becomes a single space when it stayed on
/// one line and nothing when it crossed a newline.
/// Un pas apres le commentaire qui commence ici, s'il en commence un.
///
/// `//` va jusqu'au saut de ligne, qu'il laisse : c'est la fin de la
/// ligne et non du commentaire. `/*` va jusqu'a `*/`, et jusqu'au bout
/// de la region s'il n'est jamais referme — un commentaire ouvert est
/// une erreur que le compilateur Rust dira mieux que nous.
fn comment_at(bytes: &[u8], at: usize, end: usize) -> Option<usize> {
    if at + 1 >= end || bytes[at] != b'/' {
        return None;
    }
    match bytes[at + 1] {
        b'/' => {
            let mut index = at + 2;
            while index < end && bytes[index] != b'\n' {
                index += 1;
            }
            Some(index)
        }
        b'*' => {
            let mut index = at + 2;
            while index + 1 < end {
                if bytes[index] == b'*' && bytes[index + 1] == b'/' {
                    return Some(index + 2);
                }
                index += 1;
            }
            Some(end)
        }
        _ => None,
    }
}

/// Ce code n'est-il que des commentaires et des espaces ?
fn is_only_comments(code: &str) -> bool {
    let bytes = code.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_whitespace() {
            index += 1;
            continue;
        }
        match comment_at(bytes, index, bytes.len()) {
            Some(after) if after > index => index = after,
            _ => return false,
        }
    }
    true
}

/// JSX text decodes HTML entities (`&amp;`, `&nbsp;`, `&#8217;`), as React
/// does; a `&` that starts none stays a `&` ("Dupont & Fils").
/// The named ones are HTML 4's 252 and `&apos;`, which is what pages write;
/// HTML5's other 2 000 (`&NotNestedGreaterGreater;`) would cost 30 kB here.
/// shortcut: HTML 4's table only, add a name from HTML5's when a page needs it.
fn decode_entities(text: &str) -> String {
    // Sorted by name, for a binary search.
    #[rustfmt::skip]
    const NAMED: &[(&str, u32)] = &[
        ("AElig", 198), ("Aacute", 193), ("Acirc", 194), ("Agrave", 192), ("Alpha", 913),
        ("Aring", 197), ("Atilde", 195), ("Auml", 196), ("Beta", 914), ("Ccedil", 199),
        ("Chi", 935), ("Dagger", 8225), ("Delta", 916), ("ETH", 208), ("Eacute", 201),
        ("Ecirc", 202), ("Egrave", 200), ("Epsilon", 917), ("Eta", 919), ("Euml", 203),
        ("Gamma", 915), ("Iacute", 205), ("Icirc", 206), ("Igrave", 204), ("Iota", 921),
        ("Iuml", 207), ("Kappa", 922), ("Lambda", 923), ("Mu", 924), ("Ntilde", 209), ("Nu", 925),
        ("OElig", 338), ("Oacute", 211), ("Ocirc", 212), ("Ograve", 210), ("Omega", 937),
        ("Omicron", 927), ("Oslash", 216), ("Otilde", 213), ("Ouml", 214), ("Phi", 934),
        ("Pi", 928), ("Prime", 8243), ("Psi", 936), ("Rho", 929), ("Scaron", 352), ("Sigma", 931),
        ("THORN", 222), ("Tau", 932), ("Theta", 920), ("Uacute", 218), ("Ucirc", 219),
        ("Ugrave", 217), ("Upsilon", 933), ("Uuml", 220), ("Xi", 926), ("Yacute", 221),
        ("Yuml", 376), ("Zeta", 918), ("aacute", 225), ("acirc", 226), ("acute", 180),
        ("aelig", 230), ("agrave", 224), ("alefsym", 8501), ("alpha", 945), ("amp", 38),
        ("and", 8743), ("ang", 8736), ("apos", 39), ("aring", 229), ("asymp", 8776),
        ("atilde", 227), ("auml", 228), ("bdquo", 8222), ("beta", 946), ("brvbar", 166),
        ("bull", 8226), ("cap", 8745), ("ccedil", 231), ("cedil", 184), ("cent", 162), ("chi", 967),
        ("circ", 710), ("clubs", 9827), ("cong", 8773), ("copy", 169), ("crarr", 8629),
        ("cup", 8746), ("curren", 164), ("dArr", 8659), ("dagger", 8224), ("darr", 8595),
        ("deg", 176), ("delta", 948), ("diams", 9830), ("divide", 247), ("eacute", 233),
        ("ecirc", 234), ("egrave", 232), ("empty", 8709), ("emsp", 8195), ("ensp", 8194),
        ("epsilon", 949), ("equiv", 8801), ("eta", 951), ("eth", 240), ("euml", 235),
        ("euro", 8364), ("exist", 8707), ("fnof", 402), ("forall", 8704), ("frac12", 189),
        ("frac14", 188), ("frac34", 190), ("frasl", 8260), ("gamma", 947), ("ge", 8805), ("gt", 62),
        ("hArr", 8660), ("harr", 8596), ("hearts", 9829), ("hellip", 8230), ("iacute", 237),
        ("icirc", 238), ("iexcl", 161), ("igrave", 236), ("image", 8465), ("infin", 8734),
        ("int", 8747), ("iota", 953), ("iquest", 191), ("isin", 8712), ("iuml", 239),
        ("kappa", 954), ("lArr", 8656), ("lambda", 955), ("lang", 9001), ("laquo", 171),
        ("larr", 8592), ("lceil", 8968), ("ldquo", 8220), ("le", 8804), ("lfloor", 8970),
        ("lowast", 8727), ("loz", 9674), ("lrm", 8206), ("lsaquo", 8249), ("lsquo", 8216),
        ("lt", 60), ("macr", 175), ("mdash", 8212), ("micro", 181), ("middot", 183),
        ("minus", 8722), ("mu", 956), ("nabla", 8711), ("nbsp", 160), ("ndash", 8211), ("ne", 8800),
        ("ni", 8715), ("not", 172), ("notin", 8713), ("nsub", 8836), ("ntilde", 241), ("nu", 957),
        ("oacute", 243), ("ocirc", 244), ("oelig", 339), ("ograve", 242), ("oline", 8254),
        ("omega", 969), ("omicron", 959), ("oplus", 8853), ("or", 8744), ("ordf", 170),
        ("ordm", 186), ("oslash", 248), ("otilde", 245), ("otimes", 8855), ("ouml", 246),
        ("para", 182), ("part", 8706), ("permil", 8240), ("perp", 8869), ("phi", 966), ("pi", 960),
        ("piv", 982), ("plusmn", 177), ("pound", 163), ("prime", 8242), ("prod", 8719),
        ("prop", 8733), ("psi", 968), ("quot", 34), ("rArr", 8658), ("radic", 8730), ("rang", 9002),
        ("raquo", 187), ("rarr", 8594), ("rceil", 8969), ("rdquo", 8221), ("real", 8476),
        ("reg", 174), ("rfloor", 8971), ("rho", 961), ("rlm", 8207), ("rsaquo", 8250),
        ("rsquo", 8217), ("sbquo", 8218), ("scaron", 353), ("sdot", 8901), ("sect", 167),
        ("shy", 173), ("sigma", 963), ("sigmaf", 962), ("sim", 8764), ("spades", 9824),
        ("sub", 8834), ("sube", 8838), ("sum", 8721), ("sup", 8835), ("sup1", 185), ("sup2", 178),
        ("sup3", 179), ("supe", 8839), ("szlig", 223), ("tau", 964), ("there4", 8756),
        ("theta", 952), ("thetasym", 977), ("thinsp", 8201), ("thorn", 254), ("tilde", 732),
        ("times", 215), ("trade", 8482), ("uArr", 8657), ("uacute", 250), ("uarr", 8593),
        ("ucirc", 251), ("ugrave", 249), ("uml", 168), ("upsih", 978), ("upsilon", 965),
        ("uuml", 252), ("weierp", 8472), ("xi", 958), ("yacute", 253), ("yen", 165), ("yuml", 255),
        ("zeta", 950), ("zwj", 8205), ("zwnj", 8204),
    ];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest[1..]
            .find(';')
            .filter(|end| *end <= 10)
            .and_then(|end| {
                let name = &rest[1..1 + end];
                let character = match name.strip_prefix('#') {
                    Some(hex) if hex.starts_with(['x', 'X']) => u32::from_str_radix(&hex[1..], 16)
                        .ok()
                        .and_then(char::from_u32),
                    Some(decimal) => decimal.parse().ok().and_then(char::from_u32),
                    None => NAMED
                        .binary_search_by_key(&name, |(n, _)| n)
                        .ok()
                        .and_then(|i| char::from_u32(NAMED[i].1)),
                };
                character.map(|c| (c, end + 2))
            });
        match decoded {
            Some((character, length)) => {
                out.push(character);
                rest = &rest[length..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn collapse(text: &str) -> Option<String> {
    if text.trim().is_empty() {
        return None;
    }

    let leading = edge_space(text.chars().take_while(|c| c.is_whitespace()));
    let trailing = edge_space(text.chars().rev().take_while(|c| c.is_whitespace()));

    let mut collapsed = String::with_capacity(text.len());
    collapsed.push_str(leading);
    let mut first = true;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if !first {
            collapsed.push(' ');
        }
        collapsed.push_str(line);
        first = false;
    }
    collapsed.push_str(trailing);
    Some(collapsed)
}

/// What a run of edge whitespace is worth: a space if it stayed on one
/// line, nothing if it crossed a newline.
fn edge_space(run: impl Iterator<Item = char>) -> &'static str {
    let mut seen = false;
    for character in run {
        if character == '\n' {
            return "";
        }
        seen = true;
    }
    if seen { " " } else { "" }
}

fn display_name(name: &str) -> String {
    if name.is_empty() {
        "the fragment <>".to_string()
    } else {
        format!("<{name}>")
    }
}

/// The first component tag in this region, however deep: a component
/// written inside a plain element inside a handler is still a component
/// inside a handler.
fn component_in(node: &Node) -> Option<String> {
    match node {
        Node::Tag(tag) => {
            if crate::tags::looks_like_a_component(&tag.name) {
                return Some(tag.name.clone());
            }
            tag.children.iter().find_map(component_in)
        }
        _ => None,
    }
}
