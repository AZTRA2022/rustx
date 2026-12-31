//! The tree styled (`css`, `style`), laid out (Taffy, Parley for text) and
//! drawn (an anyrender scene, rasterised by Vello on the CPU).
//!
//! A layout keeps its Taffy tree: scrolling only places the boxes again,
//! and a frame where nothing changed draws nothing.

use std::borrow::Cow;
use std::collections::HashMap;

use anyrender::{AntiAliasing, NonUniformRoundedRect, NonUniformRoundedRectRadii, PaintScene};
use kurbo::{Affine, BezPath, Rect, RoundedRect, Stroke, Vec2};
use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontStyle, FontWeight, LayoutContext,
    LineHeight, PositionedLayoutItem, StyleProperty,
};
use peniko::{Color, Fill};
use taffy::prelude::*;

use crate::css::{Sheet, State};
use crate::style::{self, Align, BorderStyle, Computed, Inherited, LineHeight as Lh, Transform};
use crate::tree::{Id, Tree};

/// A text brush: the run's color, and the element events go to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ink {
    pub color: Color,
    pub node: Id,
}

impl Default for Ink {
    fn default() -> Self {
        Self {
            color: Color::BLACK,
            node: 0,
        }
    }
}

/// A piece of text in one style, inside a block of text.
#[derive(Clone)]
struct Run {
    text: String,
    style: Inherited,
    node: Id,
}

/// What a Taffy leaf holds.
enum Leaf {
    Text {
        runs: Vec<Run>,
        align: Align,
        nowrap: bool,
    },
    Field {
        runs: Vec<Run>,
        multiline: bool,
    },
    Svg,
    Check,
    /// An image, with its size in pixels when it could be read.
    Image(Option<(f32, f32)>),
    /// A rich text editor (`<rx-editor>`), its document in `View::rich`.
    Rich {
        node: Id,
        base: Inherited,
    },
}

/// The field being typed in, and where its caret is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit {
    pub node: Id,
    /// Byte offsets into the field's value.
    pub caret: usize,
    pub anchor: usize,
    /// How far the text is pushed left so the caret stays in view.
    pub shift: f64,
}

impl Edit {
    pub fn selection(&self) -> std::ops::Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Content {
    /// Its background and borders only.
    Box,
    /// The text of leaf `0`, its content box at `1`.
    Text(usize, Rect),
    /// A field's text (leaf `0`); its box is painted too.
    Field(usize, Rect),
    Svg,
    Check,
    Image,
    /// A rich text editor, its content box at `0`.
    Rich(Rect),
}

/// One drawn box, in window coordinates.
pub struct Placed {
    pub node: Id,
    pub rect: Rect,
    /// Where it may draw: the clipping boxes above it, intersected.
    pub clip: Option<Rect>,
    pub alpha: f32,
    pub content: Content,
    /// Anonymous text: the element's text without its box.
    pub anonymous: bool,
    pub marker: Option<usize>,
    /// Its `transform` and its ancestors', and the one its clip is in.
    pub xf: Affine,
    pub clip_xf: Affine,
    order: (i32, u8),
    /// The scroll boxes it moves with (an index in `View::chains`).
    chain: usize,
    /// Its clip in two parts: the clips from outside its nearest scroll box
    /// (and that box's own), which stay when it scrolls, and those inside,
    /// which move with it.
    clip_outer: Option<Rect>,
    clip_inner: Option<Rect>,
}

/// Two clips intersected; `None` clips nothing.
fn meet(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.intersect(b)),
        (a, None) => a,
        (None, b) => b,
    }
}

/// No scroll box: the end of a chain.
const NO_CHAIN: usize = usize::MAX;

pub struct View {
    fonts: FontContext,
    layouts: LayoutContext<Ink>,
    pub sheet: Sheet,
    pub state: State,
    pub dark: bool,
    pub viewport: (f32, f32),
    /// Each element's style, by node id; `None` for text and hidden nodes.
    pub styles: Vec<Option<Computed>>,
    pub placed: Vec<Placed>,
    /// Scroll offsets, and how far each scroll box can go.
    pub scroll: HashMap<Id, Vec2>,
    pub scroll_max: HashMap<Id, Vec2>,
    pub edit: Option<Edit>,
    /// Each `<rx-editor>`'s document, laid out.
    pub rich: HashMap<Id, crate::rich::Rich>,
    taffy: TaffyTree<usize>,
    root: Option<NodeId>,
    owners: HashMap<NodeId, (Id, bool)>,
    leaves: Vec<Leaf>,
    texts: Vec<Option<(f32, parley::Layout<Ink>)>>,
    /// Each text leaf's runs, as a key: a leaf whose runs did not change
    /// since the last layout takes its shaped text from `shaped`.
    keys: Vec<String>,
    shaped: HashMap<String, parley::Layout<Ink>>,
    markers: Vec<parley::Layout<Ink>>,
    /// Scroll boxes as linked lists: each with the one it is in.
    chains: Vec<(Id, usize)>,
    /// Each distinct marker (its label and style) shaped once, by key.
    #[allow(clippy::type_complexity)]
    marker_keys: HashMap<(String, Id, [u8; 4], u32, u32, bool), usize>,
    fixed: Vec<NodeId>,
    pub background: Color,
    /// `Config::transparent`: the canvas, `html` and `body` let the desktop
    /// show through; the page's own boxes still paint.
    pub transparent: bool,
    /// `Config::background`: the canvas where the page gives `html` and
    /// `body` no background, from the first frame on.
    pub canvas: Option<Color>,
    /// `Config::tint`: a colour under the whole page, over what shows through.
    pub tint: Option<Color>,
    /// `Config::corner_radius`, in CSS pixels: the window's corners, which
    /// clip everything the page paints.
    pub corner_radius: f64,
    /// The caret's half of its blink.
    pub caret_on: bool,
    /// Where `<img src="/x.png">` is read from.
    pub root_dir: std::path::PathBuf,
    images: Images,
    /// An open `<select>`'s list.
    pub menu: Option<Menu>,
    /// Each element's matched declarations as (address, length): the same
    /// list as last time, from an unchanged parent, is the same style.
    sigs: Vec<Vec<(usize, usize)>>,
    /// The style clock when an element's style, or one under it, last changed.
    style_under: Vec<u64>,
    style_clock: u64,
    /// The tree's stamp, the inputs and the pointer and focus of the last
    /// restyle: a change since is what a restyle redoes.
    styled: Option<(u64, Restyled, State)>,
    /// What each element's last build made, reused while nothing at or under
    /// it changed since.
    built: Vec<Option<Built>>,
    built_pass: u64,
    free_leaves: Vec<usize>,
    /// The Taffy nodes and leaves the element being built has made so far,
    /// and whether it must be built again next time.
    making: (Vec<NodeId>, Vec<usize>, bool),
}

/// Sheet generation, viewport, dark, transparent: any change restyles all.
type Restyled = (u64, (f32, f32), bool, bool);

/// An element's Taffy nodes from its last build.
struct Built {
    node: NodeId,
    /// The nodes its build made itself (its own, its lines, its text leaves),
    /// not those of the elements under it.
    made: Vec<NodeId>,
    leaves: Vec<usize>,
    /// The tree's stamp and the style clock when it was built.
    stamp: u64,
    styled: u64,
    /// Built again at each layout: an image (its file may change), an editor
    /// (its document), a fixed box (the root holds it), an ellipsis (cut to
    /// the width placed).
    volatile: bool,
    /// The last layout that built or kept it: older ones are gone from the page.
    pass: u64,
}

/// How many bytes of decoded pixels the image cache keeps of images the
/// last layout did not use: 256 MiB.
pub const IMAGE_BYTES: usize = 256 << 20;

/// Decoded images by `src`, each with the file's size and modification
/// time when read: a file written again (or one that was missing) is read
/// again. Images the last layout did not use go, least recently used
/// first, once the pixels pass `cap` bytes. Read and decoded on a thread of
/// their own: the window draws without an image until it lands.
struct Images {
    map: HashMap<String, Cached>,
    bytes: usize,
    /// The layout running now; an entry's `used` is the last one that drew it.
    generation: u64,
    cap: usize,
    /// Asked of the worker and not back yet, with the stamp asked for.
    pending: HashMap<String, Stamp>,
    jobs: Option<std::sync::mpsc::Sender<Job>>,
    landed: (
        std::sync::mpsc::Sender<Landed>,
        std::sync::mpsc::Receiver<Landed>,
    ),
}

/// A file's size and modification time; a URL's is fixed (read once).
type Stamp = Option<(u64, std::time::SystemTime)>;
type Landed = (String, Stamp, Option<peniko::ImageData>);

/// Where an image's bytes are.
enum Source {
    File(std::path::PathBuf),
    /// `data:`, or `http(s):`: read from `src` itself.
    Url,
}

struct Job {
    src: String,
    source: Source,
    stamp: Stamp,
}

/// An image's bytes: a file, a `data:` URL, or the network.
// shortcut: network images are fetched at each start, with no disk cache
// (rustx-native keeps one); add it when an app shows many remote images.
fn image_bytes_of(src: &str, source: &Source) -> Option<Vec<u8>> {
    match source {
        Source::File(file) => std::fs::read(file).ok(),
        Source::Url if src.starts_with("data:") => data_url(src),
        Source::Url => rustx_os::net::get(src, "rustx-view").ok(),
    }
}

/// The bytes of `data:[type][;base64],payload`.
fn data_url(href: &str) -> Option<Vec<u8>> {
    let (head, payload) = href.strip_prefix("data:")?.split_once(',')?;
    if !head.ends_with(";base64") {
        let mut out = Vec::with_capacity(payload.len());
        let b = payload.as_bytes();
        let mut i = 0;
        while i < b.len() {
            match payload.get(i + 1..i + 3).filter(|_| b[i] == b'%') {
                Some(hex) if u8::from_str_radix(hex, 16).is_ok() => {
                    out.push(u8::from_str_radix(hex, 16).ok()?);
                    i += 3;
                }
                _ => {
                    out.push(b[i]);
                    i += 1;
                }
            }
        }
        return Some(out);
    }
    let mut out = Vec::with_capacity(payload.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in payload.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        } as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

struct Cached {
    data: Option<peniko::ImageData>,
    stamp: Option<(u64, std::time::SystemTime)>,
    used: u64,
}

fn image_bytes(data: &Option<peniko::ImageData>) -> usize {
    data.as_ref().map_or(0, |d| d.data.len())
}

impl Images {
    fn new() -> Images {
        Images {
            map: HashMap::new(),
            bytes: 0,
            generation: 0,
            cap: IMAGE_BYTES,
            pending: HashMap::new(),
            jobs: None,
            landed: std::sync::mpsc::channel(),
        }
    }

    fn get(&self, src: &str) -> Option<&peniko::ImageData> {
        self.map.get(src)?.data.as_ref()
    }

    /// What `src` shows now; a file changed since (or not read yet) is
    /// asked of the worker, and the old picture stays until the new lands.
    fn load(&mut self, src: &str, source: Source) -> Option<&peniko::ImageData> {
        let stamp = match &source {
            Source::File(file) => std::fs::metadata(file)
                .ok()
                .and_then(|m| Some((m.len(), m.modified().ok()?))),
            Source::Url => Some((0, std::time::SystemTime::UNIX_EPOCH)),
        };
        let fresh = self
            .map
            .get(src)
            .is_some_and(|c| c.stamp == stamp && (stamp.is_some() || c.data.is_none()));
        if !fresh && self.pending.get(src) != Some(&stamp) {
            self.pending.insert(src.to_string(), stamp);
            let job = Job {
                src: src.to_string(),
                source,
                stamp,
            };
            if let Err(lost) = self.worker().send(job) {
                // The worker is gone (it panicked): read here, as before it.
                let job = lost.0;
                let data = image_bytes_of(&job.src, &job.source).and_then(|b| decode_image(&b));
                self.land((job.src, job.stamp, data));
            }
        }
        let c = self.map.get_mut(src)?;
        c.used = self.generation;
        c.data.as_ref()
    }

    /// The thread that reads and decodes, started with the first image.
    fn worker(&mut self) -> &std::sync::mpsc::Sender<Job> {
        let back = self.landed.0.clone();
        self.jobs.get_or_insert_with(|| {
            let (jobs, queue) = std::sync::mpsc::channel::<Job>();
            let _ = std::thread::Builder::new()
                .name("rustx-view images".into())
                .spawn(move || {
                    for job in queue {
                        let data =
                            image_bytes_of(&job.src, &job.source).and_then(|b| decode_image(&b));
                        if back.send((job.src, job.stamp, data)).is_err() {
                            return;
                        }
                        rustx_runtime::host::wake();
                    }
                });
            jobs
        })
    }

    fn land(&mut self, (src, stamp, data): Landed) {
        if self.pending.get(&src) == Some(&stamp) {
            self.pending.remove(&src);
        }
        self.bytes += image_bytes(&data);
        let cached = Cached {
            data,
            stamp,
            used: self.generation,
        };
        if let Some(old) = self.map.insert(src, cached) {
            self.bytes -= image_bytes(&old.data);
        }
    }

    /// Take in what the worker decoded; whether anything landed.
    fn take_landed(&mut self) -> bool {
        let mut any = false;
        while let Ok(landed) = self.landed.1.try_recv() {
            self.land(landed);
            any = true;
        }
        any
    }

    /// Wait for every image asked for; whether any landed.
    fn wait(&mut self) -> bool {
        let mut any = self.take_landed();
        while !self.pending.is_empty() {
            match self.landed.1.recv() {
                Ok(landed) => self.land(landed),
                Err(_) => break,
            }
            any = true;
        }
        any
    }

    /// Past the cap, drop the images this layout did not use, the longest
    /// unused first.
    fn trim(&mut self) {
        if self.bytes <= self.cap {
            return;
        }
        let mut old: Vec<(u64, String)> = self
            .map
            .iter()
            .filter(|(_, c)| c.used < self.generation)
            .map(|(k, c)| (c.used, k.clone()))
            .collect();
        old.sort();
        for (_, src) in old {
            if self.bytes <= self.cap {
                break;
            }
            if let Some(c) = self.map.remove(&src) {
                self.bytes -= image_bytes(&c.data);
            }
        }
    }
}

/// A `<select>`'s options, drawn over the page while it is open.
pub struct Menu {
    pub select: Id,
    /// Each option's value and whether it is disabled.
    pub options: Vec<(String, bool)>,
    labels: Vec<parley::Layout<Ink>>,
    pub rect: Rect,
    pub row: f64,
    pub hover: Option<usize>,
    pub chosen: Option<usize>,
    pub scroll: f64,
}

/// An image file's pixels, straight RGBA: PNG or JPEG.
pub fn decode_image(bytes: &[u8]) -> Option<peniko::ImageData> {
    let (width, height, rgba) = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().ok()?;
        let mut buf = vec![0; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut buf).ok()?;
        buf.truncate(info.buffer_size());
        let rgba: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => buf,
            png::ColorType::Rgb => buf
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
            png::ColorType::GrayscaleAlpha => buf
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[0], p[0], p[1]])
                .collect(),
            png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            png::ColorType::Indexed => return None,
        };
        (info.width, info.height, rgba)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        let options = zune_core::options::DecoderOptions::default()
            .jpeg_set_out_colorspace(zune_core::colorspace::ColorSpace::RGBA);
        let mut decoder = zune_jpeg::JpegDecoder::new_with_options(
            zune_core::bytestream::ZCursor::new(bytes),
            options,
        );
        let rgba = decoder.decode().ok()?;
        let (w, h) = decoder.dimensions()?;
        (w as u32, h as u32, rgba)
    } else {
        return None;
    };
    (rgba.len() == (width * height * 4) as usize).then(|| peniko::ImageData {
        data: peniko::Blob::from(rgba),
        format: peniko::ImageFormat::Rgba8,
        alpha_type: peniko::ImageAlphaType::Alpha,
        width,
        height,
    })
}

impl Default for View {
    fn default() -> Self {
        Self::new()
    }
}

/// The user-agent sheet's rules that are not element defaults in `style`.
const UA: &str = "body{margin:8px} html{color:var(--rx-fg,#000)}";

fn text_layout(
    fonts: &mut FontContext,
    layouts: &mut LayoutContext<Ink>,
    runs: &[Run],
    width: Option<f32>,
    align: Align,
) -> parley::Layout<Ink> {
    let text: String = runs.iter().map(|r| r.text.as_str()).collect();
    let mut b = layouts.ranged_builder(fonts, &text, 1.0, true);
    if let Some(r) = runs.first() {
        push_style(&mut b, &r.style, r.node, None);
    }
    let mut at = 0;
    for r in runs {
        let range = at..at + r.text.len();
        push_style(&mut b, &r.style, r.node, Some(range));
        at += r.text.len();
    }
    let mut layout = b.build(&text);
    layout.set_alignment(to_parley(align), AlignmentOptions::default());
    layout.break_all_lines(width);
    layout
}

/// Everything `text_layout` reads from runs, as one string.
fn shape_key(runs: &[Run]) -> String {
    use std::fmt::Write;
    let mut k = String::new();
    for r in runs {
        let s = &r.style;
        let _ = write!(
            k,
            "{}\u{1}{}|{:?}|{}|{}|{}|{:?}|{}|{}|{}|{}|{}|{}|{}|{}\u{2}",
            r.text,
            r.node,
            s.color,
            s.font_size,
            s.font_weight,
            s.font_family,
            s.line_height,
            s.letter_spacing,
            s.monospace,
            s.italic,
            s.underline,
            s.strike,
            s.invisible,
            s.tabular,
            s.upper
        );
    }
    k
}

fn to_parley(align: Align) -> Alignment {
    match align {
        Align::Start => Alignment::Start,
        Align::Center => Alignment::Center,
        Align::End => Alignment::End,
    }
}

fn push_style(
    b: &mut parley::RangedBuilder<'_, Ink>,
    s: &Inherited,
    node: Id,
    range: Option<std::ops::Range<usize>>,
) {
    let family = if s.monospace {
        "ui-monospace, \"DejaVu Sans Mono\", monospace".to_string()
    } else {
        s.font_family.clone()
    };
    let props: [StyleProperty<'static, Ink>; 9] = [
        StyleProperty::FontFamily(FontFamily::Source(Cow::Owned(family))),
        StyleProperty::FontSize(s.font_size),
        StyleProperty::FontWeight(FontWeight::new(s.font_weight)),
        StyleProperty::FontStyle(if s.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        }),
        StyleProperty::LetterSpacing(s.letter_spacing),
        StyleProperty::LineHeight(match s.line_height {
            Lh::Px(h) => LineHeight::Absolute(h),
            Lh::Factor(f) => LineHeight::FontSizeRelative(f),
            Lh::Normal => LineHeight::FontSizeRelative(1.2),
        }),
        StyleProperty::Underline(s.underline),
        StyleProperty::Strikethrough(s.strike),
        StyleProperty::Brush(Ink {
            color: if s.invisible {
                Color::TRANSPARENT
            } else {
                s.color
            },
            node,
        }),
    ];
    let numerals: StyleProperty<'static, Ink> = StyleProperty::FontFeatures(if s.tabular {
        "\"tnum\" on".into()
    } else {
        "".into()
    });
    for p in props.into_iter().chain([numerals]) {
        match &range {
            Some(r) => b.push(p, r.clone()),
            None => b.push_default(p),
        }
    }
}

/// Whether an element takes the keyboard.
pub fn focusable(tree: &Tree, id: Id) -> bool {
    let n = tree.get(id);
    if n.attr("disabled").is_some() {
        return false;
    }
    match n.tag.as_str() {
        "input" => n.attr("type") != Some("hidden"),
        "textarea" | "select" | "button" | "rx-editor" => true,
        "a" => n.attr("href").is_some() || n.attr("tabindex").is_some(),
        // `tabindex="-1"` takes focus from a click or a script, not from Tab.
        _ => {
            n.attr("tabindex").is_some() || n.attr("contenteditable").is_some_and(|c| c != "false")
        }
    }
}

/// Fields whose value is typed: text inputs and text areas.
pub fn editable(tree: &Tree, id: Id) -> bool {
    let n = tree.get(id);
    if n.attr("disabled").is_some() || n.attr("readonly").is_some() {
        return false;
    }
    match n.tag.as_str() {
        "textarea" => true,
        "input" => !matches!(
            n.attr("type").unwrap_or("text"),
            "checkbox"
                | "radio"
                | "button"
                | "submit"
                | "reset"
                | "hidden"
                | "range"
                | "color"
                | "file"
                | "image"
        ),
        _ => false,
    }
}

pub fn is_check(tree: &Tree, id: Id) -> bool {
    let n = tree.get(id);
    n.tag == "input" && matches!(n.attr("type"), Some("checkbox" | "radio"))
}

/// HTML's white space: runs of it are one space; none at a block's end.
fn collapse(runs: &mut Vec<Run>) {
    let mut last_space = true;
    for r in runs.iter_mut() {
        if r.style.pre {
            last_space = r.text.ends_with(char::is_whitespace);
            if r.style.upper {
                r.text = r.text.to_uppercase();
            }
            continue;
        }
        let mut out = String::with_capacity(r.text.len());
        for ch in r.text.chars() {
            if ch == '\n' && r.text == "\n" {
                out.push('\n');
                last_space = true;
            } else if ch.is_whitespace() && ch != '\u{a0}' {
                if !last_space {
                    out.push(' ');
                }
                last_space = true;
            } else {
                out.push(ch);
                last_space = false;
            }
        }
        if r.style.upper {
            out = out.to_uppercase();
        }
        r.text = out;
    }
    if let Some(last) = runs.iter_mut().rev().find(|r| !r.text.is_empty())
        && last.text.ends_with(' ')
        && !last.style.pre
    {
        last.text.pop();
    }
    runs.retain(|r| !r.text.is_empty());
}

impl View {
    pub fn new() -> Self {
        let mut sheet = Sheet::parse(&rustx_runtime::base::css_with(false));
        sheet.add(UA);
        Self {
            fonts: FontContext::new(),
            layouts: LayoutContext::new(),
            sheet,
            state: State::default(),
            dark: false,
            viewport: (0.0, 0.0),
            styles: Vec::new(),
            placed: Vec::new(),
            scroll: HashMap::new(),
            scroll_max: HashMap::new(),
            edit: None,
            rich: HashMap::new(),
            taffy: TaffyTree::new(),
            root: None,
            owners: HashMap::new(),
            leaves: Vec::new(),
            texts: Vec::new(),
            keys: Vec::new(),
            shaped: HashMap::new(),
            markers: Vec::new(),
            chains: Vec::new(),
            marker_keys: HashMap::new(),
            fixed: Vec::new(),
            background: Color::WHITE,
            transparent: false,
            canvas: None,
            tint: None,
            corner_radius: 0.0,
            caret_on: true,
            root_dir: std::path::PathBuf::from("."),
            images: Images::new(),
            menu: None,
            sigs: Vec::new(),
            style_under: Vec::new(),
            style_clock: 0,
            styled: None,
            built: Vec::new(),
            built_pass: 0,
            free_leaves: Vec::new(),
            making: (Vec::new(), Vec::new(), false),
        }
    }

    /// Drop what the view keeps for a node whose slot was freed: a new
    /// element in the slot starts clean.
    pub fn forget(&mut self, id: Id) {
        self.scroll.remove(&id);
        self.scroll_max.remove(&id);
        self.rich.remove(&id);
    }

    /// The image `src` names, decoded once while its file stays the same.
    fn image(&mut self, src: &str) -> Option<&peniko::ImageData> {
        if ["data:", "http://", "https://"]
            .iter()
            .any(|s| src.starts_with(s))
        {
            return self.images.load(src, Source::Url);
        }
        let path = src.strip_prefix("file://").unwrap_or(src);
        let path = std::path::Path::new(path);
        let file = if path.is_absolute() && path.exists() {
            path.to_path_buf()
        } else {
            self.root_dir.join(src.trim_start_matches('/'))
        };
        self.images.load(src, Source::File(file))
    }

    /// Take in the images decoded since; whether any landed (the page must
    /// then be laid out again, at their sizes).
    pub fn images_landed(&mut self) -> bool {
        self.images.take_landed()
    }

    /// Wait until every image asked for has landed: a headless run and a
    /// test see the page as it will be. Whether any landed.
    pub fn wait_images(&mut self) -> bool {
        self.images.wait()
    }

    /// Restyle after the pointer or the focus moved. When no box changes
    /// size or place, the boxes are only placed again; returns whether that
    /// was enough, or a full layout is needed.
    pub fn restyle_light(&mut self, tree: &Tree) -> bool {
        if self.root.is_none() {
            return false;
        }
        let same = !self.restyle(tree);
        if same {
            self.place(tree);
        }
        same
    }

    pub fn style(&self, id: Id) -> Option<&Computed> {
        self.styles.get(id).and_then(Option::as_ref)
    }

    /// The root's style with the window's box: its size, its scroll.
    fn box_root(&self, mut c: Computed) -> Computed {
        c.layout.size = Size {
            width: length(self.viewport.0),
            height: length(self.viewport.1),
        };
        c.layout.overflow = taffy::Point {
            x: taffy::Overflow::Hidden,
            y: taffy::Overflow::Scroll,
        };
        c.layout.scrollbar_width = 0.0;
        c.clip = true;
        c.scroll = (false, true);
        c
    }

    /// Restyle what may have changed since the last restyle: an element that
    /// changed, or whose pointer or focus state did, with everything under it
    /// (descendant combinators); every child of an element whose children
    /// changed (`:nth-child`, `:empty`); with a `+` or `~` rule, every sibling
    /// of a changed element. A changed sheet, window size or theme restyles
    /// all. Returns whether a box may have changed size or place.
    fn restyle(&mut self, tree: &Tree) -> bool {
        let cap = tree.capacity();
        if self.styles.len() < cap {
            self.styles.resize_with(cap, || None);
            self.sigs.resize_with(cap, Vec::new);
            self.style_under.resize(cap, 0);
        }
        let inputs = (
            self.sheet.generation(),
            self.viewport,
            self.dark,
            self.transparent,
        );
        let (since, mut full, moved) = match &self.styled {
            Some((stamp, was, state)) if *was == inputs => {
                // What the pointer and focus moved to or from.
                let mut moved: std::collections::HashSet<Id> = std::collections::HashSet::new();
                for (a, b) in [
                    (&state.hover, &self.state.hover),
                    (&state.active, &self.state.active),
                ] {
                    moved.extend(a.iter().filter(|n| !b.contains(n)));
                    moved.extend(b.iter().filter(|n| !a.contains(n)));
                }
                let focus_moved = state.focus != self.state.focus
                    || state.focus_visible != self.state.focus_visible;
                if focus_moved {
                    moved.extend(state.focus.into_iter().chain(self.state.focus));
                }
                (*stamp, focus_moved && self.sheet.focus_within, moved)
            }
            _ => (0, true, Default::default()),
        };
        // shortcut: a pointer or focus moved by the view (a menu, a field) and
        // the tree's stamp are the only inputs watched; a caller that changes
        // `sheet.rules` by hand must make a new sheet.
        let mut on_path: std::collections::HashSet<Id> = std::collections::HashSet::new();
        for &m in &moved {
            let mut at = Some(m);
            while let Some(n) = at.filter(|n| *n < cap && on_path.insert(*n)) {
                at = tree.parent_of(n);
            }
        }
        self.style_clock += 1;
        let clock = self.style_clock;
        let root_font = if full {
            16.0
        } else {
            self.style(tree.root).map_or(16.0, |s| s.text.font_size)
        };
        style::ROOT_FONT.with(|r| r.set(root_font));
        let own = |id: Id| tree.changed_at(id) > since || moved.contains(&id);
        let siblings = self.sheet.siblings;
        let mut boxes = false;
        // (element, restyle all under it, its parent's inherited values changed)
        let mut stack = vec![(tree.root, false, false)];
        let mut decls: Vec<&str> = Vec::new();
        let mut important: Vec<&str> = Vec::new();
        while let Some((id, force, parent_changed)) = stack.pop() {
            let n = tree.get(id);
            if n.is_text() {
                continue;
            }
            let changed_self = own(id);
            let siblings_changed = n.parent.is_some_and(|p| tree.changed_at(p) > since);
            let push_children = |stack: &mut Vec<(Id, bool, bool)>, force: bool, changed: bool| {
                // With a `+` or `~` rule, a changed child restyles all of them.
                let force = force || (siblings && n.children.iter().any(|&c| own(c)));
                for &child in n.children.iter().rev() {
                    stack.push((child, force, changed));
                }
            };
            if !(full || force || changed_self || siblings_changed || parent_changed) {
                if tree.changed_under(id) <= since && !on_path.contains(&id) {
                    continue;
                }
                // Unchanged itself; something under it changed. A hidden
                // element's subtree is not styled.
                if self.styles[id].is_some() {
                    push_children(&mut stack, false, false);
                }
                continue;
            }
            decls.clear();
            important.clear();
            if id == tree.root && !self.sheet.initial.is_empty() {
                decls.push(&self.sheet.initial);
            }
            self.sheet.matching(
                tree,
                id,
                &self.state,
                self.viewport.0,
                self.dark,
                &mut decls,
                &mut important,
            );
            if let Some(inline) = n.attr("style") {
                decls.push(inline);
            }
            decls.append(&mut important);
            let sig: Vec<(usize, usize)> = decls
                .iter()
                .map(|d| (d.as_ptr() as usize, d.len()))
                .collect();
            // The same declarations, from the same parent, on an element whose
            // attributes did not change (the inline one among them): the same style.
            let same = !full && !changed_self && !parent_changed && self.sigs[id] == sig;
            let old = self.styles[id].take();
            let new = if same && old.is_some() {
                old.clone()
            } else {
                let parent = n
                    .parent
                    .and_then(|p| self.styles[p].as_ref())
                    .map(|s| s.text.clone())
                    .unwrap_or_default();
                let mut c = style::compute(&n.tag, &decls, &parent, self.viewport);
                if n.attr("hidden").is_some()
                    || (n.tag == "input" && n.attr("type") == Some("hidden"))
                {
                    c.hidden = true;
                }
                if is_check(tree, id) {
                    c.layout.size = Size {
                        width: length(13.0),
                        height: length(13.0),
                    };
                    c.layout.padding = taffy::Rect::zero();
                    c.layout.border = taffy::Rect::zero();
                    c.layout.margin = taffy::Rect {
                        left: length(4.0),
                        right: length(3.0),
                        top: length(3.0),
                        bottom: length(3.0),
                    };
                    c.text.cursor = style::Cursor::Default;
                    c.background = None;
                }
                // A transparent window: `html` and `body` paint nothing, as the
                // other engine's user-agent sheet forces.
                if self.transparent && (id == tree.root || n.tag == "body") {
                    c.background = None;
                }
                if id == tree.root {
                    c = self.box_root(c);
                }
                (!c.hidden).then_some(c)
            };
            self.sigs[id] = sig;
            if old != new {
                boxes |= match (&old, &new) {
                    (Some(a), Some(b)) => !same_box(a, b),
                    _ => true,
                };
                let mut at = Some(id);
                while let Some(a) = at.filter(|a| self.style_under[*a] != clock) {
                    self.style_under[a] = clock;
                    at = tree.parent_of(a);
                }
            }
            let text_changed = old.as_ref().map(|s| &s.text) != new.as_ref().map(|s| &s.text);
            if id == tree.root {
                let font = new.as_ref().map_or(16.0, |s| s.text.font_size);
                style::ROOT_FONT.with(|r| r.set(font));
                // `rem` everywhere: all again.
                full |= font != root_font;
            }
            let visible = new.is_some();
            if !visible && old.is_some() {
                // Hidden now: nothing under it has a style.
                for d in tree.descendants(id) {
                    self.styles[d] = None;
                }
            }
            self.styles[id] = new;
            if visible {
                push_children(
                    &mut stack,
                    force || changed_self || siblings_changed,
                    text_changed,
                );
            }
        }
        self.styled = Some((tree.stamp(), inputs, self.state.clone()));
        boxes
    }

    /// Restyle and lay the tree out for a window of `size` CSS pixels.
    pub fn layout(&mut self, tree: &Tree, size: (f32, f32)) {
        self.viewport = size;
        let t0 = std::time::Instant::now();
        self.images.generation += 1;
        self.images.take_landed();
        self.restyle(tree);
        let t_style = t0.elapsed();
        if self.built.len() < tree.capacity() {
            self.built.resize_with(tree.capacity(), || None);
        }
        self.built_pass += 1;
        self.fixed.clear();
        if self.styles[tree.root].is_none() {
            let html = style::compute("html", &[], &Inherited::default(), size);
            self.styles[tree.root] = Some(self.box_root(html));
        }
        let root = self.build(tree, tree.root);
        // What no element of the page holds any more: removed, hidden, or
        // flowed into its parent's text.
        for id in 0..self.built.len() {
            if self.built[id]
                .as_ref()
                .is_some_and(|b| b.pass != self.built_pass)
                && let Some(b) = self.built[id].take()
            {
                self.unmake(b);
            }
        }
        for f in self.fixed.clone() {
            let _ = self.taffy.add_child(root, f);
        }
        self.root = Some(root);
        // The canvas: the root's background, else body's (CSS propagates it).
        let body = tree.body();
        self.background = if self.transparent {
            Color::TRANSPARENT
        } else {
            self.style(tree.root)
                .and_then(|s| s.background)
                .or_else(|| self.style(body).and_then(|s| s.background))
                .or(self.canvas)
                .unwrap_or(if self.dark {
                    Color::BLACK
                } else {
                    Color::WHITE
                })
        };
        let t_build = t0.elapsed();
        let (fonts, layouts, leaves, texts, keys, shaped, rich) = (
            &mut self.fonts,
            &mut self.layouts,
            &self.leaves,
            &mut self.texts,
            &self.keys,
            &mut self.shaped,
            &mut self.rich,
        );
        let mut shape = |fonts: &mut FontContext,
                         layouts: &mut LayoutContext<Ink>,
                         i: usize,
                         runs: &[Run],
                         width: Option<f32>,
                         align: Align| match shaped.remove(&keys[i]) {
            Some(mut l) => {
                l.set_alignment(to_parley(align), AlignmentOptions::default());
                l.break_all_lines(width);
                l
            }
            None => text_layout(fonts, layouts, runs, width, align),
        };
        let _ = self.taffy.compute_layout_with_measure(
            root,
            Size {
                width: AvailableSpace::Definite(size.0),
                height: AvailableSpace::Definite(size.1),
            },
            |input, _node, ctx, style| {
                // Taffy's own leaf layout (padding, borders, min and max
                // sizes, box-sizing); the measure is of the content alone.
                let Some(&mut i) = ctx else {
                    return taffy::compute_leaf_layout(input, style, |_, _| 0.0, |_, _| Size::ZERO);
                };
                taffy::compute_leaf_layout(
                    input,
                    style,
                    |_, _| 0.0,
                    |known, available_space| {
                        let available = |a: AvailableSpace| match a {
                            AvailableSpace::Definite(w) => Some(w),
                            AvailableSpace::MinContent => Some(0.0),
                            AvailableSpace::MaxContent => None,
                        };
                        let content = match &leaves[i] {
                            // Taffy measures a leaf several times (min, max, the final
                            // width): the text is shaped once, then only broken again.
                            Leaf::Text {
                                runs,
                                align,
                                nowrap,
                            } => {
                                let width = if *nowrap {
                                    None
                                } else {
                                    known.width.or(available(available_space.width))
                                };
                                let l = match &mut texts[i] {
                                    Some((w, l)) => {
                                        if *w != width.unwrap_or(f32::INFINITY) {
                                            l.set_alignment(
                                                to_parley(*align),
                                                AlignmentOptions::default(),
                                            );
                                            l.break_all_lines(width);
                                        }
                                        l
                                    }
                                    None => {
                                        &mut texts[i]
                                            .insert((
                                                f32::NAN,
                                                shape(fonts, layouts, i, runs, width, *align),
                                            ))
                                            .1
                                    }
                                };
                                let s = Size {
                                    width: l.width().ceil(),
                                    height: l.height().ceil(),
                                };
                                texts[i].as_mut().unwrap().0 = width.unwrap_or(f32::INFINITY);
                                s
                            }
                            Leaf::Field { runs, multiline } => {
                                let line = runs.first().map_or(16.0, |r| r.style.line_px());
                                let width = if *multiline { known.width } else { None };
                                let l = match &mut texts[i] {
                                    Some((_, l)) => {
                                        l.set_alignment(
                                            to_parley(Align::Start),
                                            AlignmentOptions::default(),
                                        );
                                        l.break_all_lines(width);
                                        l
                                    }
                                    None => {
                                        &mut texts[i]
                                            .insert((
                                                f32::NAN,
                                                shape(fonts, layouts, i, runs, width, Align::Start),
                                            ))
                                            .1
                                    }
                                };

                                Size {
                                    width: 150.0,
                                    height: if *multiline {
                                        l.height().max(line * 2.0)
                                    } else {
                                        line.ceil()
                                    },
                                }
                            }
                            Leaf::Svg => Size {
                                width: 16.0,
                                height: 16.0,
                            },
                            // One side given: the other keeps the image's proportions.
                            Leaf::Image(Some((w, h))) => match (known.width, known.height) {
                                (Some(kw), None) => Size {
                                    width: kw,
                                    height: kw * h / w.max(1.0),
                                },
                                (None, Some(kh)) => Size {
                                    width: kh * w / h.max(1.0),
                                    height: kh,
                                },
                                _ => Size {
                                    width: *w,
                                    height: *h,
                                },
                            },
                            Leaf::Image(None) => Size {
                                width: 0.0,
                                height: 0.0,
                            },
                            Leaf::Check => Size {
                                width: 13.0,
                                height: 13.0,
                            },
                            Leaf::Rich { node, base } => {
                                let width = known
                                    .width
                                    .or(available(available_space.width).filter(|w| *w > 0.0))
                                    .unwrap_or(400.0);
                                let height = rich
                                    .get_mut(node)
                                    .map_or(0.0, |r| r.layout(fonts, layouts, base, width))
                                    as f32;
                                Size { width, height }
                            }
                        };
                        Size {
                            width: known.width.unwrap_or(content.width),
                            height: known.height.unwrap_or(content.height),
                        }
                    },
                )
            },
        );
        let t_flow = t0.elapsed();
        // Shaped text no leaf took back.
        self.shaped.clear();
        self.images.trim();
        self.place(tree);
        if std::env::var_os("RUSTX_FRAME_LOG").is_some() {
            let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
            eprintln!(
                "rustx-view layout: style {:.2} build {:.2} flow {:.2} place {:.2} ms",
                ms(t_style),
                ms(t_build - t_style),
                ms(t_flow - t_build),
                ms(t0.elapsed() - t_flow)
            );
        }
    }

    fn leaf(&mut self, leaf: Leaf, style: Style, node: Id, anonymous: bool) -> NodeId {
        let key = match &leaf {
            Leaf::Text { runs, .. } | Leaf::Field { runs, .. } => shape_key(runs),
            _ => String::new(),
        };
        let i = match self.free_leaves.pop() {
            Some(i) => {
                self.keys[i] = key;
                self.leaves[i] = leaf;
                self.texts[i] = None;
                i
            }
            None => {
                self.keys.push(key);
                self.leaves.push(leaf);
                self.texts.push(None);
                self.leaves.len() - 1
            }
        };
        let t = self.taffy.new_leaf_with_context(style, i).expect("taffy");
        self.owners.insert(t, (node, anonymous));
        self.making.0.push(t);
        self.making.1.push(i);
        t
    }

    /// A Taffy node of the element being built.
    fn made(&mut self, t: NodeId, node: Id, anonymous: bool) -> NodeId {
        self.owners.insert(t, (node, anonymous));
        self.making.0.push(t);
        t
    }

    /// Drop the Taffy nodes an element's last build made; its shaped text
    /// goes to `shaped`, for a leaf built again with the same runs.
    fn unmake(&mut self, b: Built) {
        for t in b.made {
            let _ = self.taffy.remove(t);
            self.owners.remove(&t);
        }
        for i in b.leaves {
            let key = std::mem::take(&mut self.keys[i]);
            if let Some((_, layout)) = self.texts[i].take()
                && !key.is_empty()
            {
                self.shaped.insert(key, layout);
            }
            self.leaves[i] = Leaf::Image(None);
            self.free_leaves.push(i);
        }
    }

    /// Every element at or under `node` is still on the page, as last built.
    fn keep(&mut self, tree: &Tree, node: Id) {
        let mut stack = vec![node];
        while let Some(n) = stack.pop() {
            let node = tree.get(n);
            if node.is_text() {
                continue;
            }
            if let Some(Some(b)) = self.built.get_mut(n) {
                b.pass = self.built_pass;
            }
            stack.extend(node.children.iter().copied());
        }
    }

    /// The tree under `node` into Taffy nodes; returns the node made. An
    /// element where nothing changed since its last build keeps its nodes,
    /// and with them Taffy's cache of their sizes.
    fn build(&mut self, tree: &Tree, node: Id) -> NodeId {
        if node != tree.root
            && let Some(Some(b)) = self.built.get(node)
            && !b.volatile
            && tree.changed_under(node) <= b.stamp
            && self.style_under[node] <= b.styled
        {
            let t = b.node;
            self.keep(tree, node);
            return t;
        }
        if let Some(old) = self.built.get_mut(node).and_then(Option::take) {
            self.unmake(old);
        }
        let outer = std::mem::take(&mut self.making);
        let t = self.build_fresh(tree, node);
        let (made, leaves, under) = std::mem::replace(&mut self.making, outer);
        let s = self.styles[node].as_ref();
        let volatile = under
            || s.is_some_and(|s| s.fixed || s.ellipsis)
            || matches!(
                tree.get(node).tag.as_str(),
                "img" | "canvas" | "video" | "rx-editor"
            );
        self.making.2 |= volatile;
        if node >= self.built.len() {
            self.built.resize_with(node + 1, || None);
        }
        self.built[node] = Some(Built {
            node: t,
            made,
            leaves,
            stamp: tree.stamp(),
            styled: self.style_clock,
            volatile,
            pass: self.built_pass,
        });
        t
    }

    fn build_fresh(&mut self, tree: &Tree, node: Id) -> NodeId {
        let n = tree.get(node);
        let computed = self.styles[node].as_ref().expect("styled");
        let layout = computed.layout.clone();
        match n.tag.as_str() {
            "svg" => return self.leaf(Leaf::Svg, with_attr_size(layout, n), node, false),
            "img" | "canvas" | "video" => {
                let size = n
                    .attr("src")
                    .map(str::to_string)
                    .and_then(|src| self.image(&src).map(|d| (d.width as f32, d.height as f32)));
                return self.leaf(Leaf::Image(size), with_attr_size(layout, n), node, false);
            }
            "input" if is_check(tree, node) => return self.leaf(Leaf::Check, layout, node, false),
            "rx-editor" => {
                // The page's `value`, read again only when the page changed
                // it to something other than what the editor last sent.
                let value = n.attr("value").unwrap_or("");
                let r = self
                    .rich
                    .entry(node)
                    .or_insert_with(|| crate::rich::Rich::new(value));
                if r.seen != value {
                    if r.html != value {
                        *r = crate::rich::Rich::new(value);
                    }
                    r.seen = value.to_string();
                }
                let base = computed.text.clone();
                return self.leaf(Leaf::Rich { node, base }, layout, node, false);
            }
            "input" | "textarea" => {
                let value = n.attr("value").map(str::to_string).unwrap_or_else(|| {
                    if n.tag == "textarea" {
                        tree.text_of(node)
                    } else {
                        String::new()
                    }
                });
                let st = computed.text.clone();
                let shown = if value.is_empty() {
                    n.attr("placeholder").unwrap_or("").to_string()
                } else if n.attr("type") == Some("password") {
                    "•".repeat(value.chars().count())
                } else {
                    value
                };
                let runs = vec![Run {
                    text: shown,
                    style: st,
                    node,
                }];
                let multiline = n.tag == "textarea";
                return self.leaf(Leaf::Field { runs, multiline }, layout, node, false);
            }
            "select" => {
                // The chosen option's label, and an arrow.
                let value = n.attr("value").map(str::to_string);
                let options: Vec<Id> = tree
                    .descendants(node)
                    .into_iter()
                    .filter(|&o| tree.get(o).tag == "option")
                    .collect();
                let value_of = |o: Id| {
                    tree.get(o)
                        .attr("value")
                        .map(str::to_string)
                        .unwrap_or_else(|| tree.text_of(o))
                };
                let chosen = options
                    .iter()
                    .find(|&&o| value.as_deref().is_some_and(|v| value_of(o) == v))
                    .or_else(|| {
                        options
                            .iter()
                            .find(|&&o| tree.get(o).attr("selected").is_some())
                    })
                    .or(options.first());
                let label = chosen.map(|&o| tree.text_of(o)).unwrap_or_default();
                let runs = vec![Run {
                    text: format!("{label}  ▾"),
                    style: computed.text.clone(),
                    node,
                }];
                return self.leaf(
                    Leaf::Text {
                        runs,
                        align: Align::Start,
                        nowrap: true,
                    },
                    layout,
                    node,
                    false,
                );
            }
            _ => {}
        }
        let container = computed.layout.display != Display::Block;
        let text = computed.text.clone();
        // A block whose children all flow as text is one Parley layout.
        if !container && !n.children.is_empty() && n.children.iter().all(|&c| self.flows(tree, c)) {
            let mut runs = Vec::new();
            self.collect_runs(tree, node, &mut runs);
            collapse(&mut runs);
            let (align, nowrap) = (text.align, text.nowrap);
            if runs.is_empty() {
                let t = self.taffy.new_leaf(layout).expect("taffy");
                return self.made(t, node, false);
            }
            return self.leaf(
                Leaf::Text {
                    runs,
                    align,
                    nowrap,
                },
                layout,
                node,
                false,
            );
        }
        let mut kids = Vec::new();
        let mut pending: Vec<Run> = Vec::new();
        // The current line of a block: its text, and the inline blocks
        // (buttons, fields, `inline-block`) that sit in it beside the text.
        let mut line: Vec<NodeId> = Vec::new();
        let mut line_has_box = false;
        let children = self.flat_children(tree, node);
        for c in children {
            let is_text = tree.get(c).is_text();
            if !is_text && self.styles[c].is_none() {
                continue;
            }
            // In a flex or grid container every element is an item of its own.
            if is_text || (!container && self.flows(tree, c)) {
                if is_text {
                    pending.push(Run {
                        text: tree.get(c).text.clone(),
                        style: text.clone(),
                        node,
                    });
                } else {
                    self.collect_runs(tree, c, &mut pending);
                }
                continue;
            }
            let atomic = !container
                && self.styles[c].as_ref().is_some_and(|s| {
                    s.atomic && !s.fixed && s.layout.position != Position::Absolute
                });
            self.flush(&mut pending, &mut line, node, &text);
            if atomic {
                let t = self.build(tree, c);
                line.push(t);
                line_has_box = true;
                continue;
            }
            self.close_line(&mut line, &mut line_has_box, &mut kids, node, &text);
            let fixed = self.styles[c].as_ref().is_some_and(|s| s.fixed);
            let t = self.build(tree, c);
            if fixed {
                self.fixed.push(t);
            } else {
                kids.push(t);
            }
        }
        self.flush(&mut pending, &mut line, node, &text);
        self.close_line(&mut line, &mut line_has_box, &mut kids, node, &text);
        // `order` moves an item, keeping the others in document order.
        if container {
            let order_of = |k: &NodeId| {
                self.owners
                    .get(k)
                    .filter(|(_, anon)| !anon)
                    .and_then(|(n, _)| self.styles[*n].as_ref())
                    .map_or(0, |s| s.order)
            };
            if kids.iter().any(|k| order_of(k) != 0) {
                kids.sort_by_key(order_of);
            }
        }
        let t = self.taffy.new_with_children(layout, &kids).expect("taffy");
        self.made(t, node, false)
    }

    /// Children, with those of `display: contents` elements in their place.
    fn flat_children(&self, tree: &Tree, node: Id) -> Vec<Id> {
        let mut out = Vec::new();
        for &c in &tree.get(node).children {
            match self.style(c) {
                Some(s) if s.contents => out.extend(self.flat_children(tree, c)),
                _ => out.push(c),
            }
        }
        out
    }

    /// End a line: text alone stays one leaf; with inline blocks in it, the
    /// line is an anonymous row that wraps, its items on their baseline.
    fn close_line(
        &mut self,
        line: &mut Vec<NodeId>,
        has_box: &mut bool,
        kids: &mut Vec<NodeId>,
        node: Id,
        text: &Inherited,
    ) {
        if !std::mem::take(has_box) {
            kids.append(line);
            return;
        }
        let style = Style {
            display: Display::Flex,
            flex_wrap: taffy::FlexWrap::Wrap,
            align_items: taffy::AlignItems::BASELINE,
            justify_content: match text.align {
                crate::style::Align::Center => taffy::JustifyContent::CENTER,
                crate::style::Align::End => taffy::JustifyContent::END,
                _ => taffy::JustifyContent::START,
            },
            ..Default::default()
        };
        let t = self.taffy.new_with_children(style, line).expect("taffy");
        line.clear();
        self.made(t, node, true);
        kids.push(t);
    }

    fn flush(
        &mut self,
        pending: &mut Vec<Run>,
        kids: &mut Vec<NodeId>,
        node: Id,
        text: &Inherited,
    ) {
        collapse(pending);
        if pending.iter().all(|r| r.text.trim().is_empty()) {
            pending.clear();
            return;
        }
        let runs = std::mem::take(pending);
        let t = self.leaf(
            Leaf::Text {
                runs,
                align: text.align,
                nowrap: text.nowrap,
            },
            Style::default(),
            node,
            true,
        );
        kids.push(t);
    }

    /// Whether a node flows as text in its parent's line: text, or an inline
    /// element with nothing but text-flowing children.
    fn flows(&self, tree: &Tree, id: Id) -> bool {
        let n = tree.get(id);
        if n.is_text() {
            return true;
        }
        let Some(s) = self.style(id) else { return true };
        s.inline
            && !s.fixed
            && s.layout.position != Position::Absolute
            && !matches!(
                n.tag.as_str(),
                "svg" | "img" | "input" | "textarea" | "select" | "button"
            )
            && n.children.iter().all(|&c| self.flows(tree, c))
    }

    fn collect_runs(&self, tree: &Tree, id: Id, runs: &mut Vec<Run>) {
        let n = tree.get(id);
        let Some(s) = self.style(id) else { return };
        if n.tag == "br" {
            runs.push(Run {
                text: "\n".into(),
                style: s.text.clone(),
                node: id,
            });
            return;
        }
        for &c in &n.children {
            let child = tree.get(c);
            if child.is_text() {
                runs.push(Run {
                    text: child.text.clone(),
                    style: s.text.clone(),
                    node: id,
                });
            } else {
                self.collect_runs(tree, c, runs);
            }
        }
    }

    /// Absolute boxes from the last layout, with the scroll offsets now.
    pub fn place(&mut self, tree: &Tree) {
        self.placed.clear();
        self.scroll_max.clear();
        // A list's markers, shaped once each, and each item's place in its list.
        if self.markers.len() > 256 {
            self.markers.clear();
            self.marker_keys.clear();
        }
        let mut li_index: HashMap<Id, usize> = HashMap::new();
        let Some(root) = self.root else { return };
        let fixed: std::collections::HashSet<NodeId> = self.fixed.iter().copied().collect();
        // (taffy node, parent origin, clip, alpha, stacking order, transform, clip's transform)
        // (…, scroll chain, clip outside the scroll box, clip inside)
        type Item = (
            NodeId,
            Vec2,
            f32,
            (i32, u8),
            Affine,
            Affine,
            usize,
            Option<Rect>,
            Option<Rect>,
        );
        self.chains.clear();
        let mut stack: Vec<Item> = vec![(
            root,
            Vec2::ZERO,
            1.0,
            (0, 0),
            Affine::IDENTITY,
            Affine::IDENTITY,
            NO_CHAIN,
            None,
            None,
        )];
        while let Some((t, origin, alpha, order, xf, clip_xf, chain, outer, inner)) = stack.pop() {
            let Some(&(node, anonymous)) = self.owners.get(&t) else {
                continue;
            };
            let Some(s) = self.styles[node].as_ref() else {
                continue;
            };
            let l = *self.taffy.layout(t).expect("laid out");
            let (origin, xf, chain, outer, inner) = if fixed.contains(&t) {
                (Vec2::ZERO, Affine::IDENTITY, NO_CHAIN, None, None)
            } else {
                (origin, xf, chain, outer, inner)
            };
            let x = origin.x + l.location.x as f64;
            let y = origin.y + l.location.y as f64;
            let rect = Rect::new(x, y, x + l.size.width as f64, y + l.size.height as f64);
            let alpha = if anonymous { alpha } else { alpha * s.opacity };
            // `transform`, about the box's center.
            let xf = if anonymous || s.transform.is_empty() {
                xf
            } else {
                let c = rect.center();
                let mut local = Affine::translate((c.x, c.y));
                for op in &s.transform {
                    local *= match *op {
                        Transform::Translate { x, y, x_pct, y_pct } => {
                            Affine::translate((x + x_pct * rect.width(), y + y_pct * rect.height()))
                        }
                        Transform::Scale(sx, sy) => Affine::scale_non_uniform(sx, sy),
                        Transform::Rotate(a) => Affine::rotate(a),
                    };
                }
                xf * local * Affine::translate((-c.x, -c.y))
            };
            let positioned =
                s.fixed || s.layout.position == Position::Absolute || !s.transform.is_empty();
            let order = if anonymous {
                order
            } else if s.z_index != 0 {
                (s.z_index, 1)
            } else if positioned {
                (order.0, 1)
            } else {
                order
            };
            let content_box = Rect::new(
                x + (l.border.left + l.padding.left) as f64,
                y + (l.border.top + l.padding.top) as f64,
                x + (l.size.width - l.border.right - l.padding.right) as f64,
                y + (l.size.height - l.border.bottom - l.padding.bottom) as f64,
            );
            let content = match self.taffy.get_node_context(t).copied() {
                Some(i) => match &self.leaves[i] {
                    Leaf::Text {
                        runs,
                        align,
                        nowrap,
                    } => {
                        let w = content_box.width() as f32;
                        let fresh = self.texts[i].as_ref().is_some_and(|(at, _)| {
                            (*at - w).abs() <= 0.5 || (*nowrap && at.is_infinite())
                        });
                        if !fresh {
                            let width = if *nowrap { None } else { Some(w + 0.5) };
                            match self.texts[i].as_mut() {
                                // Shaped already: only broken again at this width.
                                Some((at, layout)) => {
                                    layout.set_alignment(
                                        to_parley(*align),
                                        AlignmentOptions::default(),
                                    );
                                    layout.break_all_lines(width);
                                    *at = w;
                                }
                                None => {
                                    self.texts[i] = Some((
                                        w,
                                        text_layout(
                                            &mut self.fonts,
                                            &mut self.layouts,
                                            runs,
                                            width,
                                            *align,
                                        ),
                                    ))
                                }
                            }
                        }
                        // Centered or right-aligned text is aligned in its box, not its widest line.
                        if fresh
                            && *align != Align::Start
                            && let Some((_, layout)) = self.texts[i].as_mut()
                        {
                            layout.set_alignment(to_parley(*align), AlignmentOptions::default());
                            layout.break_all_lines(if *nowrap { None } else { Some(w + 0.5) });
                        }
                        // A flex box that is its own text (a select, a button) centers it as an item.
                        let mut at = content_box;
                        if !anonymous
                            && s.layout.display == taffy::Display::Flex
                            && s.layout.align_items == taffy::AlignItems::CENTER
                            && let Some((_, layout)) = self.texts[i].as_ref()
                        {
                            let dy = ((at.height() - layout.height() as f64) / 2.0).max(0.0);
                            at = Rect::new(at.x0, at.y0 + dy, at.x1, at.y1);
                        }
                        Content::Text(i, at)
                    }
                    Leaf::Field { multiline, runs } => {
                        if *multiline {
                            let w = content_box.width() as f32;
                            match self.texts[i].as_mut() {
                                Some((at, layout)) => {
                                    layout.break_all_lines(Some(w));
                                    *at = w;
                                }
                                None => {
                                    self.texts[i] = Some((
                                        w,
                                        text_layout(
                                            &mut self.fonts,
                                            &mut self.layouts,
                                            runs,
                                            Some(w),
                                            Align::Start,
                                        ),
                                    ))
                                }
                            }
                        }
                        Content::Field(i, content_box)
                    }
                    Leaf::Svg => Content::Svg,
                    Leaf::Check => Content::Check,
                    Leaf::Image(_) => Content::Image,
                    Leaf::Rich { node, base } => {
                        let w = content_box.width() as f32;
                        if let Some(r) = self.rich.get_mut(node) {
                            r.layout(&mut self.fonts, &mut self.layouts, base, w);
                        }
                        Content::Rich(content_box)
                    }
                },
                None => Content::Box,
            };
            // A list item's marker, hung to the left of its first line.
            let mut marker = None;
            if !anonymous
                && s.list_marker
                && let Some(parent) = tree.get(node).parent
            {
                let p = tree.get(parent);
                let label = if p.tag == "ol" {
                    if !li_index.contains_key(&node) {
                        for (i, &c) in p
                            .children
                            .iter()
                            .filter(|&&c| tree.get(c).tag == "li")
                            .enumerate()
                        {
                            li_index.insert(c, i);
                        }
                    }
                    format!("{}.", li_index.get(&node).copied().unwrap_or(0) + 1)
                } else {
                    "•".to_string()
                };
                // The brush's node is the list's, so one `•` serves every item.
                let t = &s.text;
                let key = (
                    label,
                    parent,
                    t.color.to_rgba8().to_u8_array(),
                    t.font_size.to_bits(),
                    t.font_weight.to_bits(),
                    t.monospace,
                );
                let at = match self.marker_keys.get(&key) {
                    Some(&at) => at,
                    None => {
                        let run = Run {
                            text: key.0.clone(),
                            style: s.text.clone(),
                            node: parent,
                        };
                        self.markers.push(text_layout(
                            &mut self.fonts,
                            &mut self.layouts,
                            &[run],
                            None,
                            Align::Start,
                        ));
                        self.marker_keys.insert(key, self.markers.len() - 1);
                        self.markers.len() - 1
                    }
                };
                marker = Some(at);
            }
            // `text-overflow: ellipsis` on a line that does not fit.
            if let Content::Text(i, at) = content
                && s.ellipsis
                && s.text.nowrap
                && self.texts[i]
                    .as_ref()
                    .is_some_and(|(_, l)| l.width() as f64 > at.width() + 0.5)
            {
                self.ellipsize(i, at.width() as f32);
            }
            let Some(s) = self.styles[node].as_ref() else {
                continue;
            };
            // `overflow: hidden` on a box that is its own text clips that text too.
            let own_inner = if !anonymous && s.clip && matches!(content, Content::Text(..)) {
                let own = Rect::new(
                    x + l.border.left as f64,
                    y + l.border.top as f64,
                    rect.x1 - l.border.right as f64,
                    rect.y1 - l.border.bottom as f64,
                );
                meet(inner, Some(own))
            } else {
                inner
            };
            let clip = meet(outer, own_inner);
            self.placed.push(Placed {
                node,
                rect,
                clip,
                alpha,
                content,
                anonymous,
                marker,
                xf,
                clip_xf,
                order,
                chain,
                clip_outer: outer,
                clip_inner: own_inner,
            });
            // What the children see: this box's clip and its scroll.
            let mut child_clip_xf = clip_xf;
            let mut child_origin = Vec2::new(x, y);
            let (mut child_chain, mut child_outer, mut child_inner) = (chain, outer, inner);
            if !anonymous && s.clip {
                let pad = Rect::new(
                    x + l.border.left as f64,
                    y + l.border.top as f64,
                    rect.x1 - l.border.right as f64,
                    rect.y1 - l.border.bottom as f64,
                );
                // Clips in two different transforms: the inner one is kept.
                if clip_xf == xf {
                    child_inner = meet(inner, Some(pad));
                } else {
                    (child_outer, child_inner) = (None, Some(pad));
                }
                child_clip_xf = xf;
                let (sx, sy) = s.scroll;
                if sx || sy {
                    let inner = Vec2::new(
                        (l.size.width - l.border.left - l.border.right) as f64,
                        (l.size.height - l.border.top - l.border.bottom) as f64,
                    );
                    let max = Vec2::new(
                        if sx {
                            (l.scrollable_overflow_rect.right() as f64 + l.padding.right as f64
                                - inner.x
                                - l.border.left as f64)
                                .max(0.0)
                        } else {
                            0.0
                        },
                        if sy {
                            (l.scrollable_overflow_rect.bottom() as f64 + l.padding.bottom as f64
                                - inner.y
                                - l.border.top as f64)
                                .max(0.0)
                        } else {
                            0.0
                        },
                    );
                    self.scroll_max.insert(node, max);
                    let off = self.scroll.entry(node).or_insert(Vec2::ZERO);
                    off.x = off.x.clamp(0.0, max.x);
                    off.y = off.y.clamp(0.0, max.y);
                    child_origin -= *off;
                    self.chains.push((node, chain));
                    child_chain = self.chains.len() - 1;
                    // Above the scroll box's content, everything stays.
                    (child_outer, child_inner) = (meet(child_outer, child_inner), None);
                }
            }
            for i in (0..self.taffy.child_count(t)).rev() {
                if let Ok(c) = self.taffy.child_at_index(t, i) {
                    stack.push((
                        c,
                        child_origin,
                        alpha,
                        order,
                        xf,
                        child_clip_xf,
                        child_chain,
                        child_outer,
                        child_inner,
                    ));
                }
            }
        }
        // Positioned layers above: stable, so tree order stays within one.
        self.placed.sort_by_key(|p| p.order);
    }

    /// The deepest element under a point that takes the pointer.
    pub fn hit(&self, _tree: &Tree, x: f64, y: f64) -> Option<Id> {
        let window = kurbo::Point::new(x, y);
        for placed in self.placed.iter().rev() {
            let p = placed.xf.inverse() * window;
            if !placed.rect.contains(p)
                || placed
                    .clip
                    .is_some_and(|c| !c.contains(placed.clip_xf.inverse() * window))
            {
                continue;
            }
            let Some(s) = self.style(placed.node) else {
                continue;
            };
            if s.text.no_pointer || s.text.invisible {
                continue;
            }
            if let Content::Text(i, at) = placed.content
                && let Some((_, layout)) = &self.texts[i]
            {
                // The run under the point, so a click on a `<span>` is its own.
                for line in layout.lines() {
                    let m = line.metrics();
                    for item in line.items() {
                        if let PositionedLayoutItem::GlyphRun(g) = item {
                            let r = Rect::new(
                                at.x0 + g.offset() as f64,
                                at.y0 + m.block_min_coord as f64,
                                at.x0 + (g.offset() + g.advance()) as f64,
                                at.y0 + m.block_max_coord as f64,
                            );
                            let node = g.style().brush.node;
                            if r.contains(p) && self.style(node).is_some_and(|s| !s.text.no_pointer)
                            {
                                return Some(node);
                            }
                        }
                    }
                }
            }
            return Some(placed.node);
        }
        None
    }

    /// Cut leaf `i`'s single line to fit `width`, with an ellipsis.
    fn ellipsize(&mut self, i: usize, width: f32) {
        let Leaf::Text { runs, align, .. } = &self.leaves[i] else {
            return;
        };
        let (original, align) = (runs.clone(), *align);
        let Some((_, layout)) = &self.texts[i] else {
            return;
        };
        let mark = Run {
            text: "…".into(),
            style: original.last().map(|r| r.style.clone()).unwrap_or_default(),
            node: original.last().map_or(0, |r| r.node),
        };
        let mark_width = text_layout(
            &mut self.fonts,
            &mut self.layouts,
            std::slice::from_ref(&mark),
            None,
            Align::Start,
        )
        .width();
        let mut cut =
            parley::Cursor::from_point(layout, (width - mark_width).max(0.0), 1.0).index();
        let whole: String = original.iter().map(|r| r.text.as_str()).collect();
        // The cursor goes to the nearest cluster edge, which may be past the
        // point: one character less while the line still overflows.
        let layout = loop {
            let mut runs = original.clone();
            let mut at = 0;
            for r in runs.iter_mut() {
                let end = at + r.text.len();
                if cut <= at {
                    r.text.clear();
                } else if cut < end {
                    let mut keep = cut - at;
                    while !r.text.is_char_boundary(keep) {
                        keep -= 1;
                    }
                    r.text.truncate(keep);
                }
                at = end;
            }
            runs.retain(|r| !r.text.is_empty());
            let end = runs.last_mut().map(|r| r.text.trim_end().len());
            if let (Some(r), Some(end)) = (runs.last_mut(), end) {
                r.text.truncate(end);
                r.text.push('…');
            } else {
                runs.push(mark.clone());
            }
            let layout = text_layout(&mut self.fonts, &mut self.layouts, &runs, None, align);
            if layout.width() <= width || cut == 0 {
                break layout;
            }
            cut = whole[..cut.min(whole.len())]
                .char_indices()
                .next_back()
                .map_or(0, |(at, _)| at);
        };
        self.texts[i] = Some((width, layout));
        // Not the leaf's own text any more: not kept for the next layout.
        self.keys[i].clear();
    }

    /// The element's border box, as last placed.
    pub fn rect_of(&self, id: Id) -> Option<Rect> {
        self.placed
            .iter()
            .find(|p| p.node == id && !p.anonymous)
            .map(|p| p.rect)
    }

    /// Where `id` is drawn in the window: its box through its transforms.
    pub fn window_rect_of(&self, id: Id) -> Option<Rect> {
        self.placed
            .iter()
            .find(|p| p.node == id && !p.anonymous)
            .map(|p| p.xf.transform_rect_bbox(p.rect))
    }

    /// The text field's layout, if `id` is one: for the caret's position.
    fn field_layout(&self, id: Id) -> Option<(&parley::Layout<Ink>, Rect)> {
        let placed = self.placed.iter().find(|p| p.node == id)?;
        let Content::Field(i, at) = placed.content else {
            return None;
        };
        self.texts[i].as_ref().map(|(_, l)| (l, at))
    }

    /// Where in a field's value a point falls.
    /// The document position in `<rx-editor>` `id` under the window point.
    pub fn rich_hit(&self, id: Id, x: f64, y: f64) -> Option<rustx_ui::editor::Pos> {
        let at = self.rich_origin(id)?;
        let xf = self.placed.iter().find(|p| p.node == id)?.xf;
        let p = xf.inverse() * kurbo::Point::new(x, y);
        Some(self.rich.get(&id)?.hit(p.x - at.0, p.y - at.1))
    }

    /// Where `<rx-editor>` `id`'s content box starts, in the window.
    pub fn rich_origin(&self, id: Id) -> Option<(f64, f64)> {
        self.placed
            .iter()
            .find(|p| p.node == id)
            .and_then(|p| match p.content {
                Content::Rich(at) => Some((at.x0, at.y0)),
                _ => None,
            })
    }

    /// Lay `<rx-editor>` `id` out again after an edit; whether its height
    /// changed (the page around it then moves).
    pub fn rich_changed(&mut self, id: Id) -> bool {
        let Some(base) = self.style(id).map(|s| s.text.clone()) else {
            return true;
        };
        let Some(r) = self.rich.get_mut(&id) else {
            return true;
        };
        let before = r.height;
        let width = r.width();
        r.layout(&mut self.fonts, &mut self.layouts, &base, width);
        (r.height - before).abs() > 0.5
    }

    pub fn field_index(&self, tree: &Tree, id: Id, x: f64, y: f64) -> Option<usize> {
        let value = tree.get(id).attr("value").unwrap_or("");
        if value.is_empty() {
            return Some(0);
        }
        let (layout, at) = self.field_layout(id)?;
        let shift = self
            .edit
            .as_ref()
            .filter(|e| e.node == id)
            .map_or(0.0, |e| e.shift);
        let (ox, oy) = field_origin(layout, at);
        let c = parley::Cursor::from_point(layout, (x - ox + shift) as f32, (y - oy) as f32);
        Some(c.index().min(value.len()))
    }

    /// Keep the caret of the field being edited inside its box.
    pub fn follow_caret(&mut self, tree: &Tree) {
        let Some(edit) = self.edit.clone() else {
            return;
        };
        if tree.get(edit.node).attr("type") == Some("password") {
            return;
        }
        let Some((layout, at)) = self.field_layout(edit.node) else {
            return;
        };
        let caret =
            parley::Cursor::from_byte_index(layout, edit.caret, parley::Affinity::Downstream)
                .geometry(layout, 1.0);
        let width = at.width();
        let mut shift = edit.shift;
        if caret.x0 - shift > width - 2.0 {
            shift = caret.x0 - width + 2.0;
        }
        if caret.x0 - shift < 0.0 {
            shift = caret.x0;
        }
        let max = (layout.width() as f64 - width + 2.0).max(0.0);
        if let Some(e) = self.edit.as_mut() {
            e.shift = shift.clamp(0.0, max);
        }
    }

    /// Scroll the nearest box at or above `id` that can move by `delta`.
    /// Returns the box that moved.
    fn in_chain(&self, mut chain: usize, scroller: Id) -> bool {
        while chain != NO_CHAIN {
            let (id, up) = self.chains[chain];
            if id == scroller {
                return true;
            }
            chain = up;
        }
        false
    }

    /// Move what `scroller` holds by `d` without placing the page again.
    /// False, and nothing moved, when a box inside is transformed or in a
    /// scroll box of its own inside this one.
    fn shift_scrolled(&mut self, scroller: Id, d: Vec2) -> bool {
        let mut moving = Vec::new();
        for (i, p) in self.placed.iter().enumerate() {
            if !self.in_chain(p.chain, scroller) {
                continue;
            }
            if self.chains[p.chain].0 != scroller
                || p.xf != Affine::IDENTITY
                || p.clip_xf != Affine::IDENTITY
            {
                return false;
            }
            moving.push(i);
        }
        for i in moving {
            let p = &mut self.placed[i];
            p.rect = p.rect + d;
            p.content = match p.content {
                Content::Text(t, at) => Content::Text(t, at + d),
                Content::Field(t, at) => Content::Field(t, at + d),
                c => c,
            };
            p.clip_inner = p.clip_inner.map(|c| c + d);
            p.clip = meet(p.clip_outer, p.clip_inner);
        }
        true
    }

    pub fn scroll_by(&mut self, tree: &Tree, mut id: Id, delta: Vec2) -> Option<Id> {
        loop {
            if let Some(max) = self.scroll_max.get(&id).copied() {
                let off = self.scroll.entry(id).or_insert(Vec2::ZERO);
                let next = Vec2::new(
                    (off.x + delta.x).clamp(0.0, max.x),
                    (off.y + delta.y).clamp(0.0, max.y),
                );
                if next != *off {
                    let moved = *off - next;
                    *off = next;
                    // What the box holds moves; the rest stays. A transformed
                    // box inside is placed again from the tree.
                    if !self.shift_scrolled(id, moved) {
                        self.place(tree);
                    }
                    return Some(id);
                }
            }
            id = tree.get(id).parent?;
        }
    }

    /// The caret one line up (`-1`) or down (`1`) in a text area.
    pub fn caret_line(&self, tree: &Tree, dir: f64) -> Option<usize> {
        let e = self.edit.as_ref()?;
        let len = tree.get(e.node).attr("value").map_or(0, str::len);
        let (layout, _) = self.field_layout(e.node)?;
        let g =
            parley::Cursor::from_byte_index(layout, e.caret.min(len), parley::Affinity::Downstream)
                .geometry(layout, 1.0);
        let y = (g.y0 + g.y1) / 2.0 + dir * g.height().max(1.0);
        if y < 0.0 {
            return Some(0);
        }
        if y > layout.height() as f64 {
            return Some(len);
        }
        Some(
            parley::Cursor::from_point(layout, g.x0 as f32, y as f32)
                .index()
                .min(len),
        )
    }

    /// Open `select`'s list under it (above it when there is no room).
    pub fn open_menu(&mut self, tree: &Tree, select: Id) -> bool {
        let (Some(r), Some(s)) = (self.rect_of(select), self.style(select).cloned()) else {
            return false;
        };
        let options: Vec<Id> = tree
            .descendants(select)
            .into_iter()
            .filter(|&o| tree.get(o).tag == "option")
            .collect();
        if options.is_empty() {
            return false;
        }
        let value_of = |o: Id| {
            tree.get(o)
                .attr("value")
                .map(str::to_string)
                .unwrap_or_else(|| tree.text_of(o).trim().to_string())
        };
        let current = tree.get(select).attr("value").map(str::to_string);
        let chosen = options
            .iter()
            .position(|&o| current.as_deref().is_some_and(|v| value_of(o) == v))
            .or_else(|| {
                options
                    .iter()
                    .position(|&o| tree.get(o).attr("selected").is_some())
            })
            .or(Some(0));
        let labels: Vec<parley::Layout<Ink>> = options
            .iter()
            .map(|&o| {
                let run = Run {
                    text: tree.text_of(o).trim().to_string(),
                    style: s.text.clone(),
                    node: select,
                };
                text_layout(
                    &mut self.fonts,
                    &mut self.layouts,
                    std::slice::from_ref(&run),
                    None,
                    Align::Start,
                )
            })
            .collect();
        let row = (s.text.line_px() as f64 + 10.0).max(26.0);
        let widest = labels.iter().map(|l| l.width() as f64).fold(0.0, f64::max);
        let (vw, vh) = (self.viewport.0 as f64, self.viewport.1 as f64);
        let width = r.width().max(widest + 36.0).min(vw - 8.0);
        let height = (row * options.len() as f64 + 8.0).min(vh - 16.0);
        let y = if r.y1 + 2.0 + height <= vh {
            r.y1 + 2.0
        } else {
            (r.y0 - 2.0 - height).max(8.0)
        };
        let x = r.x0.min(vw - width - 4.0).max(4.0);
        let options = options
            .iter()
            .map(|&o| (value_of(o), tree.get(o).attr("disabled").is_some()))
            .collect();
        self.menu = Some(Menu {
            select,
            options,
            labels,
            rect: Rect::new(x, y, x + width, y + height),
            row,
            hover: chosen,
            chosen,
            scroll: 0.0,
        });
        if let Some(m) = self.menu.as_mut() {
            m.reveal(m.chosen.unwrap_or(0));
        }
        true
    }

    fn paint_menu(&self, scene: &mut impl PaintScene, base: Affine) {
        let Some(m) = &self.menu else { return };
        let s = self.style(m.select);
        let bg = s
            .and_then(|s| s.background)
            .filter(|c| c.components[3] > 0.5)
            .unwrap_or(self.background);
        let fg = s.map_or(Color::BLACK, |s| s.text.color);
        let shape = RoundedRect::from_rect(m.rect, 8.0);
        let corner = Vec2::new(8.0, 8.0);
        let shadow = NonUniformRoundedRect::new(
            m.rect,
            NonUniformRoundedRectRadii {
                top_left: corner,
                top_right: corner,
                bottom_right: corner,
                bottom_left: corner,
            },
        );
        scene.draw_box_shadow(
            base,
            &shadow,
            Vec2::new(0.0, 6.0),
            0.0,
            9.0,
            Color::from_rgba8(0, 0, 0, 90),
            anyrender::BoxShadowKind::Outset,
        );
        scene.fill(Fill::NonZero, base, bg, None, &shape, AntiAliasing::Enabled);
        scene.stroke(
            &Stroke::new(1.0),
            base,
            fg.multiply_alpha(0.15),
            None,
            &shape,
            AntiAliasing::Enabled,
        );
        scene.push_clip_layer(Fill::NonZero, base, &shape);
        for (i, label) in m.labels.iter().enumerate() {
            let y = m.rect.y0 + 4.0 + i as f64 * m.row - m.scroll;
            if y + m.row < m.rect.y0 || y > m.rect.y1 {
                continue;
            }
            let row = Rect::new(m.rect.x0 + 4.0, y, m.rect.x1 - 4.0, y + m.row);
            if m.hover == Some(i) {
                scene.fill(
                    Fill::NonZero,
                    base,
                    fg.multiply_alpha(0.12),
                    None,
                    &RoundedRect::from_rect(row, 5.0),
                    AntiAliasing::Enabled,
                );
            }
            if m.chosen == Some(i) {
                let c = kurbo::Point::new(row.x0 + 12.0, row.center().y);
                let mut tick = kurbo::BezPath::new();
                tick.move_to((c.x - 4.0, c.y));
                tick.line_to((c.x - 1.0, c.y + 3.0));
                tick.line_to((c.x + 4.0, c.y - 3.5));
                scene.stroke(
                    &Stroke::new(1.6),
                    base,
                    fg,
                    None,
                    &tick,
                    AntiAliasing::Enabled,
                );
            }
            let fade = if m.options[i].1 { 0.4 } else { 1.0 };
            let top = row.y0 + (m.row - label.height() as f64) / 2.0;
            draw_text(
                scene,
                label,
                base * Affine::translate((row.x0 + 24.0, top)),
                1.0,
                self,
                fade,
            );
        }
        scene.pop_layer();
    }

    pub fn paint(&self, tree: &Tree, scene: &mut impl PaintScene, base: Affine) {
        let (w, h) = (self.viewport.0 as f64, self.viewport.1 as f64);
        let whole = Rect::new(0.0, 0.0, w, h);
        if self.corner_radius > 0.0 {
            scene.push_clip_layer(
                Fill::NonZero,
                base,
                &whole.to_rounded_rect(self.corner_radius),
            );
        }
        if let Some(tint) = self.tint {
            scene.fill(
                Fill::NonZero,
                base,
                tint,
                None,
                &whole,
                AntiAliasing::Enabled,
            );
        }
        scene.fill(
            Fill::NonZero,
            base,
            self.background,
            None,
            &whole,
            AntiAliasing::Enabled,
        );
        let window = Rect::new(0.0, 0.0, w, h);
        let mut current_clip: Option<(Rect, Affine)> = None;
        for p in &self.placed {
            let Some(s) = self.style(p.node) else {
                continue;
            };
            // Outside the window or its clip: nothing to draw.
            let visible = p.clip.map_or(window, |c| {
                p.clip_xf.transform_rect_bbox(c).intersect(window)
            });
            let mut ink = p.rect.inflate(30.0, 30.0);
            if let Some(m) = p.marker.and_then(|m| self.markers.get(m)) {
                // The list marker hangs left of the box.
                ink.x0 -= m.width() as f64 + 8.0;
            }
            let bounds = p.xf.transform_rect_bbox(ink);
            if visible.intersect(bounds).is_zero_area() {
                continue;
            }
            let clip = p.clip.map(|c| (c, p.clip_xf));
            if clip != current_clip {
                if current_clip.is_some() {
                    scene.pop_layer();
                }
                if let Some((c, xf)) = clip {
                    scene.push_clip_layer(Fill::NonZero, base * xf, &c);
                }
                current_clip = clip;
            }
            let base = base * p.xf;
            let alpha = p.alpha;
            if alpha <= 0.0 {
                continue;
            }
            if !p.anonymous {
                paint_box(scene, base, p, s, alpha);
            }
            match p.content {
                Content::Text(i, at) => {
                    if let Some((_, layout)) = &self.texts[i] {
                        draw_text(
                            scene,
                            layout,
                            base * Affine::translate((at.x0, at.y0)),
                            alpha,
                            self,
                            1.0,
                        );
                    }
                }
                Content::Field(i, at) => {
                    if let Some((_, layout)) = &self.texts[i] {
                        self.paint_field(scene, tree, p.node, layout, at, base, alpha, s);
                    }
                }
                Content::Svg => draw_svg(scene, tree, p.node, p.rect, s, base, alpha),
                Content::Check => {
                    draw_check(scene, tree, p.node, p.rect, base, alpha, s.text.accent)
                }
                Content::Image => {
                    if let Some(img) = tree
                        .get(p.node)
                        .attr("src")
                        .and_then(|src| self.images.get(src))
                    {
                        draw_image(scene, base, img, p.rect, s, alpha);
                    }
                }
                Content::Rich(at) => {
                    if let Some(r) = self.rich.get(&p.node) {
                        let focused = self.state.focus == Some(p.node);
                        scene.push_clip_layer(Fill::NonZero, base, &p.rect);
                        let window =
                            Rect::new(0.0, 0.0, self.viewport.0 as f64, self.viewport.1 as f64);
                        let visible = base.transform_rect_bbox(p.rect).intersect(window);
                        r.paint(
                            scene,
                            base * Affine::translate((at.x0, at.y0)),
                            visible,
                            &s.text,
                            focused,
                            self.caret_on,
                            self,
                        );
                        scene.pop_layer();
                    }
                }
                Content::Box => {}
            }
            if let Some(m) = p.marker.and_then(|m| self.markers.get(m)) {
                let x = p.rect.x0 - m.width() as f64 - 8.0;
                let top = match p.content {
                    Content::Text(_, at) => at.y0,
                    _ => p.rect.y0 + s.border_width(0),
                };
                draw_text(
                    scene,
                    m,
                    base * Affine::translate((x, top)),
                    alpha,
                    self,
                    1.0,
                );
            }
            // A scroll box shows where it is: a thin thumb on its right.
            if !p.anonymous
                && let (Some(max), Some(off)) =
                    (self.scroll_max.get(&p.node), self.scroll.get(&p.node))
                && max.y > 0.5
            {
                let track = p.rect.height() - 4.0;
                let thumb = (track * track / (track + max.y)).max(24.0);
                let y0 = p.rect.y0 + 2.0 + (track - thumb) * (off.y / max.y);
                let bar = RoundedRect::new(p.rect.x1 - 6.0, y0, p.rect.x1 - 2.0, y0 + thumb, 2.0);
                scene.fill(
                    Fill::NonZero,
                    base,
                    Color::from_rgba8(128, 128, 128, 110),
                    None,
                    &bar,
                    AntiAliasing::Enabled,
                );
            }
        }
        if current_clip.is_some() {
            scene.pop_layer();
        }
        self.paint_menu(scene, base);
        if self.corner_radius > 0.0 {
            scene.pop_layer();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_field(
        &self,
        scene: &mut impl PaintScene,
        tree: &Tree,
        node: Id,
        layout: &parley::Layout<Ink>,
        at: Rect,
        base: Affine,
        alpha: f32,
        s: &Computed,
    ) {
        let edit = self.edit.as_ref().filter(|e| e.node == node);
        let shift = edit.map_or(0.0, |e| e.shift);
        let (ox, oy) = field_origin(layout, at);
        scene.push_clip_layer(Fill::NonZero, base, &at.inflate(1.0, 1.0));
        let to = base * Affine::translate((ox - shift, oy));
        let has_value = tree.get(node).attr("value").is_some_and(|v| !v.is_empty());
        if let Some(e) = edit {
            let sel = e.selection();
            if has_value && !sel.is_empty() {
                let selection = parley::Selection::new(
                    parley::Cursor::from_byte_index(
                        layout,
                        sel.start,
                        parley::Affinity::Downstream,
                    ),
                    parley::Cursor::from_byte_index(layout, sel.end, parley::Affinity::Downstream),
                );
                selection.geometry_with(layout, |b, _| {
                    let r = Rect::new(b.x0, b.y0, b.x1, b.y1);
                    scene.fill(
                        Fill::NonZero,
                        to,
                        Color::from_rgba8(0x33, 0x8c, 0xff, 0x66),
                        None,
                        &r,
                        AntiAliasing::Enabled,
                    );
                });
            }
        }
        // The placeholder: the field's color, fainter.
        draw_text(
            scene,
            layout,
            to,
            alpha,
            self,
            if has_value { 1.0 } else { 0.45 },
        );
        if let Some(e) = edit
            && self.caret_on
        {
            let index = if has_value { e.caret } else { 0 };
            let g = parley::Cursor::from_byte_index(layout, index, parley::Affinity::Downstream)
                .geometry(layout, 1.5);
            let caret = Rect::new(g.x0, g.y0, g.x1, g.y1);
            scene.fill(
                Fill::NonZero,
                to,
                s.text.color.with_alpha(1.0).multiply_alpha(alpha),
                None,
                &caret,
                AntiAliasing::Enabled,
            );
        }
        scene.pop_layer();
    }
}

/// A field's single line sits in the middle of its box.
impl Menu {
    /// The option under a point, if the point is on the list.
    pub fn row_at(&self, x: f64, y: f64) -> Option<usize> {
        if !self.rect.contains((x, y)) {
            return None;
        }
        let i = ((y - self.rect.y0 - 4.0 + self.scroll) / self.row).floor();
        (i >= 0.0 && (i as usize) < self.options.len()).then_some(i as usize)
    }

    /// Scroll the list so option `i` shows.
    pub fn reveal(&mut self, i: usize) {
        let top = i as f64 * self.row;
        let inner = self.rect.height() - 8.0;
        if top < self.scroll {
            self.scroll = top;
        } else if top + self.row > self.scroll + inner {
            self.scroll = top + self.row - inner;
        }
    }

    /// The next option that is not disabled, `dir` away from the hovered one.
    pub fn step(&mut self, dir: i32) {
        let n = self.options.len() as i32;
        let mut i = self
            .hover
            .map_or(if dir > 0 { -1 } else { n }, |h| h as i32);
        loop {
            i += dir;
            if i < 0 || i >= n {
                return;
            }
            if !self.options[i as usize].1 {
                self.hover = Some(i as usize);
                self.reveal(i as usize);
                return;
            }
        }
    }
}

/// Two styles that lay out alike: only colors, shadows, transforms or the
/// like differ.
fn same_box(a: &Computed, b: &Computed) -> bool {
    let (x, y) = (&a.text, &b.text);
    a.layout == b.layout
        && a.hidden == b.hidden
        && a.inline == b.inline
        && a.contents == b.contents
        && a.order == b.order
        && a.fixed == b.fixed
        && a.list_marker == b.list_marker
        && a.scroll == b.scroll
        && a.clip == b.clip
        && a.ellipsis == b.ellipsis
        && x.font_size == y.font_size
        && x.font_weight == y.font_weight
        && x.font_family == y.font_family
        && x.line_height == y.line_height
        && x.letter_spacing == y.letter_spacing
        && x.monospace == y.monospace
        && x.italic == y.italic
        && x.align == y.align
        && x.nowrap == y.nowrap
        && x.pre == y.pre
        && x.upper == y.upper
        && x.tabular == y.tabular
        && x.underline == y.underline
        && x.strike == y.strike
}

fn field_origin(layout: &parley::Layout<Ink>, at: Rect) -> (f64, f64) {
    let h = layout.height() as f64;
    let y = if layout.lines().count() <= 1 {
        at.y0 + ((at.height() - h) / 2.0).max(0.0)
    } else {
        at.y0
    };
    (at.x0, y)
}

/// `width` and `height` attributes, when the style says nothing.
fn with_attr_size(mut layout: Style, n: &crate::tree::Node) -> Style {
    let read = |a: &str| {
        n.attr(a)
            .and_then(|v| v.trim_end_matches("px").parse::<f32>().ok())
    };
    if layout.size.width == Dimension::auto()
        && let Some(w) = read("width")
    {
        layout.size.width = length(w);
    }
    if layout.size.height == Dimension::auto()
        && let Some(h) = read("height")
    {
        layout.size.height = length(h);
    }
    layout
}

/// `backdrop-filter`'s list as the painter's filter: `blur(px)`, the colour
/// functions (a number or a percentage), `hue-rotate(deg)`, and
/// `url(#liquid-glass)`, the thick glass rustx draws. Anything else is
/// dropped, as a browser drops the whole declaration.
fn backdrop_filter(value: &str, rect: Rect) -> Option<anyrender::filters::Filter> {
    use anyrender::filters::{Filter, FilterEffect};
    let mut effects = Vec::new();
    let mut rest = value.trim();
    while !rest.is_empty() {
        let open = rest.find('(')?;
        let close = open + rest[open..].find(')')?;
        let name = rest[..open].trim();
        let arg = rest[open + 1..close].trim();
        rest = rest[close + 1..].trim_start();
        let amount = || -> Option<f32> {
            Some(match arg.strip_suffix('%') {
                Some(p) => p.trim().parse::<f32>().ok()? / 100.0,
                None if arg.is_empty() => 1.0,
                None => arg.parse().ok()?,
            })
        };
        effects.push(match name {
            "blur" => FilterEffect::blur(arg.trim_end_matches("px").trim().parse().ok()?),
            "brightness" => FilterEffect::brightness(amount()?),
            "contrast" => FilterEffect::contrast(amount()?),
            "grayscale" => FilterEffect::grayscale(amount()?),
            "invert" => FilterEffect::invert(amount()?),
            "opacity" => FilterEffect::opacity(amount()?),
            "saturate" => FilterEffect::saturate(amount()?),
            "sepia" => FilterEffect::sepia(amount()?),
            "hue-rotate" => FilterEffect::hue_rotate(
                arg.trim_end_matches("deg")
                    .trim()
                    .parse::<f32>()
                    .ok()?
                    .to_radians(),
            ),
            "url" if arg.trim_matches(['"', '\'']).ends_with("#liquid-glass") => {
                use anyrender::filters::displacement::{ColorChannel, DisplacementMapFilter};
                FilterEffect::DisplacementMap(DisplacementMapFilter {
                    scale: 24.0,
                    x_channel: ColorChannel::Red,
                    y_channel: ColorChannel::Green,
                })
            }
            _ => return None,
        });
    }
    (!effects.is_empty()).then(|| Filter::linear_list(effects, rect))
}

fn paint_box(scene: &mut impl PaintScene, base: Affine, p: &Placed, s: &Computed, alpha: f32) {
    let fade = |c: Color| c.multiply_alpha(alpha);
    let rect = p.rect;
    // Radii too big for the box shrink together, as CSS scales them.
    let [tl, tr, br, bl] = s.radii;
    let factor = [
        rect.width() / (tl + tr),
        rect.width() / (bl + br),
        rect.height() / (tl + bl),
        rect.height() / (tr + br),
    ]
    .into_iter()
    .filter(|f| f.is_finite())
    .fold(1.0f64, f64::min)
    .max(0.0);
    let r = [tl * factor, tr * factor, br * factor, bl * factor];
    let rounded = |rect: Rect, by: f64| {
        RoundedRect::from_rect(
            rect,
            kurbo::RoundedRectRadii::new(
                (r[0] + by).max(0.0),
                (r[1] + by).max(0.0),
                (r[2] + by).max(0.0),
                (r[3] + by).max(0.0),
            ),
        )
    };
    let shape = rounded(rect, 0.0);
    let corners = || {
        let v = |x: f64| Vec2::new(x, x);
        NonUniformRoundedRectRadii {
            top_left: v(r[0]),
            top_right: v(r[1]),
            bottom_right: v(r[2]),
            bottom_left: v(r[3]),
        }
    };
    // `backdrop-filter`: an empty layer that carries it; `damage::record`
    // fills it with what is behind, filtered (anyrender_vello_cpu::backdrop).
    if let Some(filter) = s.backdrop.as_deref().and_then(|v| backdrop_filter(v, rect)) {
        scene.push_layer(
            Fill::NonZero,
            peniko::BlendMode::default(),
            1.0,
            base,
            &shape,
            None,
            Some(std::sync::Arc::new(filter)),
        );
        scene.pop_layer();
    }
    for sh in s.shadows.iter().filter(|sh| !sh.inset) {
        let box_shape = NonUniformRoundedRect::new(rect, corners());
        scene.draw_box_shadow(
            base,
            &box_shape,
            Vec2::new(sh.x, sh.y),
            sh.spread,
            sh.blur / 2.0,
            fade(sh.color),
            anyrender::BoxShadowKind::Outset,
        );
    }
    if let Some(bg) = s.background
        && bg.components[3] > 0.0
    {
        scene.fill(
            Fill::NonZero,
            base,
            fade(bg),
            None,
            &shape,
            AntiAliasing::Enabled,
        );
    }
    if let Some(g) = &s.gradient {
        let rad = (g.angle - 90.0).to_radians();
        let (dx, dy) = (rad.cos(), rad.sin());
        let half = (rect.width() * dx.abs() + rect.height() * dy.abs()) / 2.0;
        let c = rect.center();
        let start = kurbo::Point::new(c.x - dx * half, c.y - dy * half);
        let end = kurbo::Point::new(c.x + dx * half, c.y + dy * half);
        let stops: Vec<peniko::ColorStop> = g
            .stops
            .iter()
            .map(|(at, col)| peniko::ColorStop::from((*at, fade(*col))))
            .collect();
        let grad = peniko::Gradient::new_linear(start, end).with_stops(stops.as_slice());
        scene.fill(
            Fill::NonZero,
            base,
            &grad,
            None,
            &shape,
            AntiAliasing::Enabled,
        );
    }
    for sh in s.shadows.iter().filter(|sh| sh.inset) {
        let box_shape = NonUniformRoundedRect::new(rect, corners());
        scene.draw_box_shadow(
            base,
            &box_shape,
            Vec2::new(sh.x, sh.y),
            sh.spread,
            sh.blur / 2.0,
            fade(sh.color),
            anyrender::BoxShadowKind::Inset,
        );
    }
    let widths = [
        s.border_width(0),
        s.border_width(1),
        s.border_width(2),
        s.border_width(3),
    ];
    if widths.iter().any(|w| *w > 0.0) {
        let same = widths.iter().all(|w| *w == widths[0])
            && s.border_colors.iter().all(|c| *c == s.border_colors[0]);
        if same {
            let bw = widths[0];
            let color = fade(s.border_colors[0]);
            match s.border_style {
                BorderStyle::Double if bw >= 3.0 => {
                    let line = bw / 3.0;
                    scene.stroke(
                        &Stroke::new(line),
                        base,
                        color,
                        None,
                        &rounded(rect.inset(-line / 2.0), -line / 2.0),
                        AntiAliasing::Enabled,
                    );
                    scene.stroke(
                        &Stroke::new(line),
                        base,
                        color,
                        None,
                        &rounded(rect.inset(-bw + line / 2.0), -bw + line / 2.0),
                        AntiAliasing::Enabled,
                    );
                }
                style => {
                    let stroke = match style {
                        BorderStyle::Dashed => {
                            Stroke::new(bw).with_dashes(0.0, [bw * 3.0, bw * 2.0])
                        }
                        BorderStyle::Dotted => Stroke::new(bw)
                            .with_caps(kurbo::Cap::Round)
                            .with_dashes(0.0, [0.0, bw * 2.0]),
                        _ => Stroke::new(bw),
                    };
                    scene.stroke(
                        &stroke,
                        base,
                        color,
                        None,
                        &rounded(rect.inset(-bw / 2.0), -bw / 2.0),
                        AntiAliasing::Enabled,
                    );
                }
            }
        } else {
            // Sides of their own: each a band along its edge, inside the
            // rounded shape so corners stay round.
            let round = r.iter().any(|x| *x > 0.0);
            if round {
                scene.push_clip_layer(Fill::NonZero, base, &shape);
            }
            let bands = [
                Rect::new(rect.x0, rect.y0, rect.x1, rect.y0 + widths[0]),
                Rect::new(rect.x1 - widths[1], rect.y0, rect.x1, rect.y1),
                Rect::new(rect.x0, rect.y1 - widths[2], rect.x1, rect.y1),
                Rect::new(rect.x0, rect.y0, rect.x0 + widths[3], rect.y1),
            ];
            for (i, band) in bands.iter().enumerate() {
                if widths[i] > 0.0 && s.border_colors[i].components[3] > 0.0 {
                    scene.fill(
                        Fill::NonZero,
                        base,
                        fade(s.border_colors[i]),
                        None,
                        band,
                        AntiAliasing::Enabled,
                    );
                }
            }
            if round {
                scene.pop_layer();
            }
        }
    }
    if let Some((w, col)) = s.outline {
        let grow = s.outline_offset + w / 2.0;
        scene.stroke(
            &Stroke::new(w),
            base,
            fade(col),
            None,
            &rounded(rect.inflate(grow, grow), grow),
            AntiAliasing::Enabled,
        );
    }
}

/// Text in its own colors (`rich::INK`), at full opacity.
pub(crate) fn draw_text_at(
    scene: &mut impl PaintScene,
    layout: &parley::Layout<Ink>,
    at: Affine,
    view: &View,
) {
    draw_text(scene, layout, at, 1.0, view, 1.0);
}

fn draw_text(
    scene: &mut impl PaintScene,
    layout: &parley::Layout<Ink>,
    at: Affine,
    alpha: f32,
    view: &View,
    fade: f32,
) {
    for line in layout.lines() {
        let m = line.metrics();
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(g) = item else {
                continue;
            };
            let run = g.run();
            let ink = g.style().brush;
            // The color the element has now: a hover that changes only colors
            // repaints without laying the text out again.
            let color = match view.style(ink.node) {
                Some(s) if s.text.invisible => continue,
                Some(s) => s.text.color.multiply_alpha(fade),
                None => ink.color,
            };
            if color.components[3] <= 0.0 {
                continue;
            }
            // An inline element's own background, behind its glyphs.
            if let Some(bg) = view
                .style(ink.node)
                .filter(|s| s.inline)
                .and_then(|s| s.background)
            {
                let r = Rect::new(
                    g.offset() as f64 - 2.0,
                    m.block_min_coord as f64,
                    (g.offset() + g.advance()) as f64 + 2.0,
                    m.block_max_coord as f64,
                );
                scene.fill(
                    Fill::NonZero,
                    at,
                    bg.multiply_alpha(alpha),
                    None,
                    &RoundedRect::from_rect(r, 3.0),
                    AntiAliasing::Enabled,
                );
            }
            let glyphs = || {
                g.positioned_glyphs().map(|p| anyrender::Glyph {
                    id: p.id as _,
                    x: p.x,
                    y: p.y,
                })
            };
            if let Some(sh) = view
                .style(ink.node)
                .and_then(|s| s.text.text_shadow.clone())
            {
                scene.draw_glyphs(
                    run.font(),
                    run.font_size(),
                    anyrender::GlyphPixelSnap::Hinted,
                    bytemuck::cast_slice(run.normalized_coords()),
                    kurbo::Vec2::ZERO,
                    Fill::NonZero,
                    sh.color,
                    alpha,
                    at * Affine::translate((sh.x, sh.y)),
                    None,
                    glyphs(),
                    AntiAliasing::Enabled,
                );
            }
            scene.draw_glyphs(
                run.font(),
                run.font_size(),
                anyrender::GlyphPixelSnap::Hinted,
                bytemuck::cast_slice(run.normalized_coords()),
                kurbo::Vec2::ZERO,
                Fill::NonZero,
                color,
                alpha,
                at,
                None,
                g.positioned_glyphs().map(|p| anyrender::Glyph {
                    id: p.id as _,
                    x: p.x,
                    y: p.y,
                }),
                AntiAliasing::Enabled,
            );
            let style = g.style();
            let size = run.font_size() as f64;
            let (x0, x1) = (g.offset() as f64, (g.offset() + g.advance()) as f64);
            let baseline = g.baseline() as f64;
            let ink_color = color.multiply_alpha(alpha);
            if style.underline.is_some() {
                let y = baseline + size * 0.12;
                let t = (size / 14.0).max(1.0);
                scene.fill(
                    Fill::NonZero,
                    at,
                    ink_color,
                    None,
                    &Rect::new(x0, y, x1, y + t),
                    AntiAliasing::Enabled,
                );
            }
            if style.strikethrough.is_some() {
                let y = baseline - size * 0.3;
                let t = (size / 14.0).max(1.0);
                scene.fill(
                    Fill::NonZero,
                    at,
                    ink_color,
                    None,
                    &Rect::new(x0, y, x1, y + t),
                    AntiAliasing::Enabled,
                );
            }
        }
    }
}

fn draw_image(
    scene: &mut impl PaintScene,
    base: Affine,
    img: &peniko::ImageData,
    rect: Rect,
    s: &Computed,
    alpha: f32,
) {
    let (iw, ih) = (img.width.max(1) as f64, img.height.max(1) as f64);
    let (w, h) = (rect.width(), rect.height());
    let (sx, sy) = match s.fit {
        style::Fit::Fill => (w / iw, h / ih),
        style::Fit::Cover => {
            let k = (w / iw).max(h / ih);
            (k, k)
        }
        style::Fit::Contain => {
            let k = (w / iw).min(h / ih);
            (k, k)
        }
    };
    let (x, y) = (rect.x0 + (w - iw * sx) / 2.0, rect.y0 + (h - ih * sy) / 2.0);
    let limit = w.min(h) / 2.0;
    let [a, b, c, d] = s.radii.map(|r| r.min(limit));
    let shape = RoundedRect::from_rect(rect, kurbo::RoundedRectRadii::new(a, b, c, d));
    scene.push_clip_layer(Fill::NonZero, base, &shape);
    let quality = if sx < 1.0 {
        peniko::ImageQuality::High
    } else {
        peniko::ImageQuality::Medium
    };
    let brush = peniko::ImageBrush {
        image: img,
        sampler: peniko::ImageSampler {
            quality,
            alpha,
            ..Default::default()
        },
    };
    scene.draw_image(
        brush,
        base * Affine::translate((x, y)) * Affine::scale_non_uniform(sx, sy),
    );
    scene.pop_layer();
}

fn draw_check(
    scene: &mut impl PaintScene,
    tree: &Tree,
    id: Id,
    rect: Rect,
    base: Affine,
    alpha: f32,
    accent: Option<Color>,
) {
    let n = tree.get(id);
    let checked = n.attr("checked").is_some();
    let accent = accent
        .unwrap_or(Color::from_rgb8(0x00, 0x70, 0xf3))
        .multiply_alpha(alpha);
    let edge = Color::from_rgb8(0x76, 0x76, 0x76).multiply_alpha(alpha);
    let white = Color::WHITE.multiply_alpha(alpha);
    if n.attr("type") == Some("radio") {
        let c = kurbo::Circle::new(rect.center(), rect.width() / 2.0 - 0.5);
        scene.fill(Fill::NonZero, base, white, None, &c, AntiAliasing::Enabled);
        scene.stroke(
            &Stroke::new(1.0),
            base,
            if checked { accent } else { edge },
            None,
            &c,
            AntiAliasing::Enabled,
        );
        if checked {
            scene.fill(
                Fill::NonZero,
                base,
                accent,
                None,
                &kurbo::Circle::new(rect.center(), rect.width() / 4.0),
                AntiAliasing::Enabled,
            );
        }
        return;
    }
    let shape = RoundedRect::from_rect(rect.inset(-0.5), 2.0);
    if checked {
        scene.fill(
            Fill::NonZero,
            base,
            accent,
            None,
            &shape,
            AntiAliasing::Enabled,
        );
        let mut tick = BezPath::new();
        tick.move_to((
            rect.x0 + rect.width() * 0.22,
            rect.y0 + rect.height() * 0.52,
        ));
        tick.line_to((
            rect.x0 + rect.width() * 0.42,
            rect.y0 + rect.height() * 0.72,
        ));
        tick.line_to((rect.x0 + rect.width() * 0.78, rect.y0 + rect.height() * 0.3));
        scene.stroke(
            &Stroke::new(1.8).with_caps(kurbo::Cap::Round),
            base,
            white,
            None,
            &tick,
            AntiAliasing::Enabled,
        );
    } else {
        scene.fill(
            Fill::NonZero,
            base,
            white,
            None,
            &shape,
            AntiAliasing::Enabled,
        );
        scene.stroke(
            &Stroke::new(1.0),
            base,
            edge,
            None,
            &shape,
            AntiAliasing::Enabled,
        );
    }
}

/// `<svg viewBox>` and its shapes (`path`, `circle`, `rect`, `line`,
/// `polyline`, `polygon`, `ellipse`), filled or stroked as they say,
/// scaled from the view box to the box.
fn draw_svg(
    scene: &mut impl PaintScene,
    tree: &Tree,
    id: Id,
    rect: Rect,
    s: &Computed,
    base: Affine,
    alpha: f32,
) {
    let svg = tree.get(id);
    let view: Vec<f64> = svg
        .attr("viewBox")
        .map(|v| v.split([' ', ',']).filter_map(|p| p.parse().ok()).collect())
        .unwrap_or_default();
    let (vx, vy, vw, vh) = match view.as_slice() {
        [a, b, c, d] if *c > 0.0 && *d > 0.0 => (*a, *b, *c, *d),
        _ => (0.0, 0.0, rect.width().max(1.0), rect.height().max(1.0)),
    };
    let scale = (rect.width() / vw).min(rect.height() / vh);
    let (ox, oy) = (
        rect.x0 + (rect.width() - vw * scale) / 2.0,
        rect.y0 + (rect.height() - vh * scale) / 2.0,
    );
    let to_box =
        base * Affine::translate((ox, oy)) * Affine::scale(scale) * Affine::translate((-vx, -vy));
    let current = s.text.color;
    let paint_of = |v: Option<&str>| -> Option<Color> {
        match v {
            None | Some("none") => None,
            Some(v) => style::color(v, current).map(|c| c.multiply_alpha(alpha)),
        }
    };
    let root_fill = svg.attr("fill").or(s.fill.as_deref()).or(Some("black"));
    let root_stroke = svg.attr("stroke").or(s.stroke.as_deref());
    let root_width: f64 = svg
        .attr("stroke-width")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.0);
    // Children inherit fill, stroke and its width from their group.
    let mut stack: Vec<(Id, Option<&str>, Option<&str>, f64)> = svg
        .children
        .iter()
        .rev()
        .map(|&c| (c, root_fill, root_stroke, root_width))
        .collect();
    while let Some((c, fill, stroke, width)) = stack.pop() {
        let child = tree.get(c);
        if child.is_text() {
            continue;
        }
        let fill = child.attr("fill").or(fill);
        let stroke = child.attr("stroke").or(stroke);
        let width = child
            .attr("stroke-width")
            .and_then(|v| v.parse().ok())
            .unwrap_or(width);
        for &g in child.children.iter().rev() {
            stack.push((g, fill, stroke, width));
        }
        let num = |a: &str| {
            child
                .attr(a)
                .and_then(|v| v.trim_end_matches("px").parse::<f64>().ok())
                .unwrap_or(0.0)
        };
        let path: BezPath = match child.tag.as_str() {
            "path" => match child.attr("d").map(BezPath::from_svg) {
                Some(Ok(p)) => p,
                _ => continue,
            },
            "circle" => {
                kurbo::Shape::to_path(&kurbo::Circle::new((num("cx"), num("cy")), num("r")), 0.1)
            }
            "ellipse" => kurbo::Shape::to_path(
                &kurbo::Ellipse::new((num("cx"), num("cy")), (num("rx"), num("ry")), 0.0),
                0.1,
            ),
            "rect" => {
                let r = Rect::new(
                    num("x"),
                    num("y"),
                    num("x") + num("width"),
                    num("y") + num("height"),
                );
                kurbo::Shape::to_path(&RoundedRect::from_rect(r, num("rx").max(num("ry"))), 0.1)
            }
            "line" => {
                let mut p = BezPath::new();
                p.move_to((num("x1"), num("y1")));
                p.line_to((num("x2"), num("y2")));
                p
            }
            "polyline" | "polygon" => {
                let v: Vec<f64> = child
                    .attr("points")
                    .unwrap_or("")
                    .split([' ', ','])
                    .filter_map(|p| p.parse().ok())
                    .collect();
                let mut p = BezPath::new();
                for (i, pt) in v.as_chunks::<2>().0.iter().enumerate() {
                    if i == 0 {
                        p.move_to((pt[0], pt[1]));
                    } else {
                        p.line_to((pt[0], pt[1]));
                    }
                }
                if child.tag == "polygon" {
                    p.close_path();
                }
                p
            }
            _ => continue,
        };
        let closed = !matches!(child.tag.as_str(), "line" | "polyline");
        if closed && let Some(f) = paint_of(fill) {
            scene.fill(Fill::NonZero, to_box, f, None, &path, AntiAliasing::Enabled);
        }
        if let Some(sc) = paint_of(stroke) {
            let style = Stroke::new(width)
                .with_caps(kurbo::Cap::Round)
                .with_join(kurbo::Join::Round);
            scene.stroke(&style, to_box, sc, None, &path, AntiAliasing::Enabled);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn page(ops: &[serde_json::Value]) -> Tree {
        let mut tree = Tree::new(&["app".into()]);
        tree.apply(ops);
        tree
    }

    #[test]
    fn a_select_opens_its_list_and_steps_past_disabled_options() {
        let tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "select"]),
            json!(["sa", 2, "value", "b"]),
            json!(["el", 3, "option"]),
            json!(["sa", 3, "value", "a"]),
            json!(["tx", 4, "Alpha"]),
            json!(["el", 5, "option"]),
            json!(["sa", 5, "value", "b"]),
            json!(["tx", 6, "Beta"]),
            json!(["el", 7, "option"]),
            json!(["sa", 7, "disabled", ""]),
            json!(["tx", 8, "Gamma"]),
            json!(["el", 9, "option"]),
            json!(["tx", 10, "Delta"]),
            json!(["ap", 3, 4]),
            json!(["ap", 5, 6]),
            json!(["ap", 7, 8]),
            json!(["ap", 9, 10]),
            json!(["ap", 2, 3]),
            json!(["ap", 2, 5]),
            json!(["ap", 2, 7]),
            json!(["ap", 2, 9]),
            json!(["ap", 1, 2]),
        ]);
        let mut view = View::new();
        view.layout(&tree, (400.0, 300.0));
        let select = tree.of_runtime(2).unwrap();
        assert!(view.open_menu(&tree, select));
        let m = view.menu.as_mut().unwrap();
        assert_eq!(m.chosen, Some(1));
        m.step(1);
        // Gamma is disabled; an option without a value is its text.
        assert_eq!(m.hover, Some(3));
        assert_eq!(m.options[3].0, "Delta");
        let (x, y) = (m.rect.x0 + 10.0, m.rect.y0 + 4.0 + m.row * 0.5);
        assert_eq!(m.row_at(x, y), Some(0));
        assert_eq!(m.row_at(m.rect.x1 + 5.0, y), None);
    }

    #[test]
    fn an_editor_mounted_in_a_freed_slot_has_no_undo_history() {
        let mut tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "rx-editor"]),
            json!(["ap", 1, 2]),
        ]);
        let mut view = View::new();
        view.layout(&tree, (400.0, 300.0));
        let old = tree.of_runtime(2).unwrap();
        view.rich.get_mut(&old).unwrap().editor.insert_text("hello");
        assert!(view.rich[&old].editor.can_undo());
        tree.freed.clear();
        tree.apply(&[
            json!(["rm", 2]),
            json!(["el", 3, "rx-editor"]),
            json!(["ap", 1, 3]),
        ]);
        let new = tree.of_runtime(3).unwrap();
        assert_eq!(new, old, "the slot is reused");
        for id in std::mem::take(&mut tree.freed) {
            view.forget(id);
        }
        view.layout(&tree, (400.0, 300.0));
        assert!(!view.rich[&new].editor.can_undo());
        tree.apply(&[json!(["rm", 3])]);
        for id in std::mem::take(&mut tree.freed) {
            view.forget(id);
        }
        assert!(view.rich.is_empty(), "a removed editor is freed");
    }

    #[test]
    fn a_transparent_window_paints_no_canvas_html_or_body() {
        let tree = page(&[json!(["by", 1, "app"])]);
        let mut view = View::new();
        view.sheet.add("html,body{background:#123456}");
        view.layout(&tree, (100.0, 100.0));
        assert_eq!(view.background, Color::from_rgb8(0x12, 0x34, 0x56));
        view.transparent = true;
        view.layout(&tree, (100.0, 100.0));
        assert_eq!(view.background, Color::TRANSPARENT);
        let body = tree.body();
        assert!(view.style(body).unwrap().background.is_none());
    }

    fn png_of(path: &std::path::Path, side: u32) {
        let file = std::fs::File::create(path).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), side, side);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().unwrap();
        w.write_image_data(&vec![200; (side * side * 4) as usize])
            .unwrap();
    }

    #[test]
    fn two_hundred_images_stay_under_the_cap_and_a_rewritten_one_is_read_again() {
        let dir = std::env::temp_dir().join(format!("rustx-view-images-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "img"]),
            json!(["ap", 1, 2]),
        ]);
        let mut view = View::new();
        let one = 32 * 32 * 4;
        view.images.cap = 10 * one;
        for i in 0..200 {
            let file = dir.join(format!("{i}.png"));
            png_of(&file, 32);
            tree.apply(&[json!(["sa", 2, "src", file.to_str().unwrap()])]);
            view.layout(&tree, (400.0, 300.0));
            assert!(view.wait_images(), "decoded off this thread");
            view.layout(&tree, (400.0, 300.0));
            assert!(view.images.bytes <= view.images.cap);
            let src = file.to_str().unwrap();
            assert!(view.images.get(src).is_some(), "the image drawn now stays");
        }
        assert!(view.images.map.len() <= 10);
        // Missing, then written: it appears; written again larger: it is read again.
        let late = dir.join("late.png");
        let src = late.to_str().unwrap().to_string();
        tree.apply(&[json!(["sa", 2, "src", src.clone()])]);
        view.layout(&tree, (400.0, 300.0));
        view.wait_images();
        assert!(view.images.get(&src).is_none());
        png_of(&late, 8);
        view.layout(&tree, (400.0, 300.0));
        view.wait_images();
        assert_eq!(view.images.get(&src).map(|d| d.width), Some(8));
        png_of(&late, 16);
        view.layout(&tree, (400.0, 300.0));
        view.wait_images();
        assert_eq!(view.images.get(&src).map(|d| d.width), Some(16));
        // Laid out at its size once it landed.
        view.layout(&tree, (400.0, 300.0));
        assert_eq!(
            view.rect_of(tree.of_runtime(2).unwrap()).map(|r| r.width()),
            Some(16.0)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_hover_that_changes_only_colors_is_not_laid_out_again() {
        let tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "button"]),
            json!(["sa", 2, "class", "b"]),
            json!(["tx", 3, "Go"]),
            json!(["ap", 2, 3]),
            json!(["ap", 1, 2]),
        ]);
        let mut view = View::new();
        view.sheet
            .add(".b:hover{color:red;background:#eee} .b:active{padding:20px}");
        view.layout(&tree, (400.0, 300.0));
        let b = tree.of_runtime(2).unwrap();
        view.state.hover = vec![b];
        assert!(view.restyle_light(&tree));
        assert_eq!(
            view.style(b).unwrap().text.color,
            Color::from_rgb8(255, 0, 0)
        );
        view.state.active = vec![b];
        assert!(!view.restyle_light(&tree));
    }

    #[test]
    fn a_data_url_image_is_decoded_off_the_thread_and_laid_out() {
        let dir = std::env::temp_dir().join(format!("rustx-view-data-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("p.png");
        png_of(&file, 12);
        const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let bytes = std::fs::read(&file).unwrap();
        let mut b64 = String::new();
        for chunk in bytes.chunks(3) {
            let n = chunk
                .iter()
                .enumerate()
                .fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
            for i in 0..4 {
                b64.push(if i <= chunk.len() {
                    B64[(n >> (18 - 6 * i) & 63) as usize] as char
                } else {
                    '='
                });
            }
        }
        let tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "img"]),
            json!(["sa", 2, "src", format!("data:image/png;base64,{b64}")]),
            json!(["ap", 1, 2]),
        ]);
        let mut view = View::new();
        view.layout(&tree, (400.0, 300.0));
        let img = tree.of_runtime(2).unwrap();
        assert!(view.wait_images());
        view.layout(&tree, (400.0, 300.0));
        assert_eq!(view.rect_of(img).map(|r| r.width()), Some(12.0));
        assert_eq!(data_url("data:,a%20b"), Some(b"a b".to_vec()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_png_is_decoded_to_straight_rgba() {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&[255, 0, 0, 0, 0, 255])
                .unwrap();
        }
        let img = decode_image(&bytes).unwrap();
        assert_eq!((img.width, img.height), (2, 1));
        assert_eq!(img.data.data(), &[255, 0, 0, 255, 0, 0, 255, 255]);
        assert!(decode_image(b"not an image").is_none());
    }

    #[test]
    fn a_table_row_lays_its_cells_side_by_side() {
        let tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "table"]),
            json!(["el", 3, "tr"]),
            json!(["el", 4, "td"]),
            json!(["tx", 5, "File"]),
            json!(["el", 6, "td"]),
            json!(["tx", 7, "User"]),
            json!(["ap", 4, 5]),
            json!(["ap", 6, 7]),
            json!(["ap", 3, 4]),
            json!(["ap", 3, 6]),
            json!(["ap", 2, 3]),
            json!(["ap", 1, 2]),
        ]);
        let mut view = View::new();
        view.sheet.add(crate::UA);
        view.layout(&tree, (400.0, 300.0));
        let (a, b) = (
            view.rect_of(tree.of_runtime(4).unwrap()).unwrap(),
            view.rect_of(tree.of_runtime(6).unwrap()).unwrap(),
        );
        assert_eq!(a.y0, b.y0);
        assert!(b.x0 >= a.x1 - 0.5);
    }

    #[test]
    fn a_button_is_laid_out_and_a_click_on_its_text_finds_it() {
        let tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "div"]),
            json!(["sa", 2, "style", "display:flex;gap:10px;padding:20px"]),
            json!(["el", 3, "button"]),
            json!(["sa", 3, "style", "width:100px;height:40px"]),
            json!(["tx", 4, "add one"]),
            json!(["ap", 3, 4]),
            json!(["ap", 2, 3]),
            json!(["ap", 1, 2]),
            json!(["on", 3, "click"]),
        ]);
        let mut view = View::new();
        view.sheet.add("body{margin:0}");
        view.layout(&tree, (400.0, 300.0));
        let button = tree.of_runtime(3).unwrap();
        assert_eq!(
            view.rect_of(button),
            Some(Rect::new(20.0, 20.0, 120.0, 60.0))
        );
        let hit = view.hit(&tree, 70.0, 40.0).unwrap();
        assert_eq!(tree.listener(hit, "click"), Some((button, 3)));
        assert_eq!(
            view.hit(&tree, 300.0, 250.0)
                .and_then(|n| tree.listener(n, "click")),
            None
        );
    }

    #[test]
    fn sheets_style_by_class_and_hover_restyles() {
        let tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "div"]),
            json!(["sa", 2, "class", "card"]),
            json!(["ap", 1, 2]),
        ]);
        let mut view = View::new();
        view.sheet.add(
            "body{margin:0} .card{width:50px;height:20px;background:#f00} .card:hover{width:70px}",
        );
        view.layout(&tree, (400.0, 300.0));
        let card = tree.of_runtime(2).unwrap();
        assert_eq!(view.rect_of(card).map(|r| r.width()), Some(50.0));
        assert_eq!(
            view.style(card).and_then(|s| s.background),
            Some(Color::from_rgb8(255, 0, 0))
        );
        view.state.hover = vec![card];
        view.layout(&tree, (400.0, 300.0));
        assert_eq!(view.rect_of(card).map(|r| r.width()), Some(70.0));
    }

    #[test]
    fn a_scroll_box_scrolls_its_children_and_clamps() {
        let tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "div"]),
            json!(["sa", 2, "style", "height:100px;overflow-y:auto"]),
            json!(["el", 3, "div"]),
            json!(["sa", 3, "style", "height:300px;flex-shrink:0"]),
            json!(["ap", 2, 3]),
            json!(["ap", 1, 2]),
        ]);
        let mut view = View::new();
        view.sheet.add("body{margin:0}");
        view.layout(&tree, (400.0, 300.0));
        let (outer, inner) = (tree.of_runtime(2).unwrap(), tree.of_runtime(3).unwrap());
        assert_eq!(view.scroll_max.get(&outer), Some(&Vec2::new(0.0, 200.0)));
        assert_eq!(
            view.scroll_by(&tree, inner, Vec2::new(0.0, 500.0)),
            Some(outer)
        );
        view.place(&tree);
        assert_eq!(view.rect_of(inner).map(|r| r.y0), Some(-200.0));
        // Clipped by its scroll box: a point below it is not inside.
        assert_ne!(view.hit(&tree, 10.0, 150.0), Some(inner));
    }

    #[test]
    fn a_fixed_box_is_placed_against_the_window() {
        let tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "div"]),
            json!(["sa", 2, "style", "margin:40px"]),
            json!(["el", 3, "div"]),
            json!([
                "sa",
                3,
                "style",
                "position:fixed;top:0;right:0;width:30px;height:10px"
            ]),
            json!(["ap", 2, 3]),
            json!(["ap", 1, 2]),
        ]);
        let mut view = View::new();
        view.layout(&tree, (400.0, 300.0));
        assert_eq!(
            view.rect_of(tree.of_runtime(3).unwrap()),
            Some(Rect::new(370.0, 0.0, 400.0, 10.0))
        );
    }

    #[test]
    fn a_transformed_box_is_hit_where_it_is_drawn() {
        let tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "div"]),
            json!([
                "sa",
                2,
                "style",
                "position:absolute;left:200px;top:100px;width:100px;height:50px;transform:translate(-50%, -50%)"
            ]),
            json!(["ap", 1, 2]),
        ]);
        let mut view = View::new();
        view.sheet.add("body{margin:0}");
        view.layout(&tree, (400.0, 300.0));
        let modal = tree.of_runtime(2).unwrap();
        // Drawn from (150, 75) to (250, 125): its untransformed box is elsewhere.
        assert_eq!(view.hit(&tree, 160.0, 80.0), Some(modal));
        assert_ne!(view.hit(&tree, 290.0, 140.0), Some(modal));
    }

    #[test]
    fn a_line_too_long_ends_in_an_ellipsis() {
        let tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "div"]),
            json!([
                "sa",
                2,
                "style",
                "width:60px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis"
            ]),
            json!(["tx", 3, "a very long file name.pdf"]),
            json!(["ap", 2, 3]),
            json!(["ap", 1, 2]),
        ]);
        let mut view = View::new();
        view.layout(&tree, (400.0, 300.0));
        let leaf = view
            .placed
            .iter()
            .find_map(|p| {
                if let Content::Text(i, _) = p.content {
                    Some(i)
                } else {
                    None
                }
            })
            .unwrap();
        let (_, layout) = view.texts[leaf].as_ref().unwrap();
        assert!(layout.width() <= 61.0, "{}", layout.width());
    }

    #[test]
    fn white_space_collapses_as_html_does() {
        let s = Inherited::default();
        let mut runs = vec![
            Run {
                text: "  a   b ".into(),
                style: s.clone(),
                node: 0,
            },
            Run {
                text: " c  ".into(),
                style: s,
                node: 0,
            },
        ];
        collapse(&mut runs);
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(text, "a b c");
    }

    #[test]
    fn buttons_in_a_block_sit_side_by_side_in_its_line() {
        let tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "div"]),
            json!(["el", 3, "button"]),
            json!(["sa", 3, "style", "width:60px;height:20px"]),
            json!(["el", 4, "button"]),
            json!(["sa", 4, "style", "width:80px;height:20px"]),
            json!(["ap", 2, 3]),
            json!(["ap", 2, 4]),
            json!(["el", 5, "p"]),
            json!(["tx", 6, "below"]),
            json!(["ap", 5, 6]),
            json!(["ap", 1, 2]),
            json!(["ap", 1, 5]),
        ]);
        let mut view = View::new();
        view.sheet.add("body{margin:0} p{margin:0}");
        view.layout(&tree, (400.0, 300.0));
        let (a, b, p) = (
            tree.of_runtime(3).unwrap(),
            tree.of_runtime(4).unwrap(),
            tree.of_runtime(5).unwrap(),
        );
        assert_eq!(view.rect_of(a), Some(Rect::new(0.0, 0.0, 60.0, 20.0)));
        assert_eq!(view.rect_of(b), Some(Rect::new(60.0, 0.0, 140.0, 20.0)));
        assert_eq!(view.rect_of(p).map(|r| r.y0), Some(20.0));
    }

    #[test]
    fn a_box_is_sized_by_its_content_unless_it_says_otherwise() {
        let tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "div"]),
            json!([
                "sa",
                2,
                "style",
                "width:100px;height:10px;padding:5px;border:1px solid"
            ]),
            json!(["el", 3, "div"]),
            json!([
                "sa",
                3,
                "style",
                "width:100px;height:10px;padding:5px;box-sizing:border-box"
            ]),
            json!(["ap", 1, 2]),
            json!(["ap", 1, 3]),
        ]);
        let mut view = View::new();
        view.sheet.add("body{margin:0}");
        view.layout(&tree, (400.0, 300.0));
        assert_eq!(
            view.rect_of(tree.of_runtime(2).unwrap()).map(|r| r.width()),
            Some(112.0)
        );
        assert_eq!(
            view.rect_of(tree.of_runtime(3).unwrap()).map(|r| r.width()),
            Some(100.0)
        );
    }

    #[test]
    fn a_fixed_header_keeps_its_padding() {
        let tree = page(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "header"]),
            json!([
                "sa",
                2,
                "style",
                "position:fixed;top:0;left:0;right:0;padding:0.8rem 1.2rem;border-bottom:1px solid"
            ]),
            json!(["tx", 3, "ticks 0"]),
            json!(["ap", 2, 3]),
            json!(["ap", 1, 2]),
        ]);
        let mut view = View::new();
        view.sheet.add("body{margin:0}");
        view.layout(&tree, (400.0, 300.0));
        let r = view.rect_of(tree.of_runtime(2).unwrap()).unwrap();
        assert_eq!(r.width(), 400.0);
        assert!(r.height() > 12.8 * 2.0 + 15.0, "{r:?}");
    }

    #[test]
    fn a_scroll_moves_the_boxes_as_placing_them_again_would() {
        let mut ops = vec![
            json!(["by", 1, "app"]),
            json!(["el", 2, "div"]),
            json!(["sa", 2, "style", "height:100px;overflow:auto"]),
        ];
        for i in 0..20u64 {
            ops.push(json!(["el", 10 + i * 3, "div"]));
            ops.push(json!([
                "sa",
                10 + i * 3,
                "style",
                "height:30px;overflow:hidden"
            ]));
            ops.push(json!(["tx", 11 + i * 3, format!("row {i}")]));
            ops.push(json!(["ap", 10 + i * 3, 11 + i * 3]));
            ops.push(json!(["ap", 2, 10 + i * 3]));
        }
        ops.push(json!(["ap", 1, 2]));
        let tree = page(&ops);
        let mut view = View::new();
        view.sheet.add("body{margin:0}");
        view.layout(&tree, (200.0, 200.0));
        let list = tree.of_runtime(2).unwrap();
        assert_eq!(
            view.scroll_by(&tree, list, Vec2::new(0.0, 75.0)),
            Some(list)
        );
        let shifted: Vec<_> = view
            .placed
            .iter()
            .map(|p| (p.node, p.rect, p.clip, p.content))
            .collect();
        view.place(&tree);
        let placed: Vec<_> = view
            .placed
            .iter()
            .map(|p| (p.node, p.rect, p.clip, p.content))
            .collect();
        assert_eq!(shifted, placed);
        assert_eq!(
            view.rect_of(tree.of_runtime(10).unwrap()).map(|r| r.y0),
            Some(-75.0)
        );
    }

    fn painted(view: &View, tree: &Tree) -> Vec<u8> {
        use anyrender::ImageRenderer as _;
        let mut pixels = vec![0u8; 100 * 60 * 4];
        anyrender_vello_cpu::VelloCpuImageRenderer::new(100, 60).render(
            |s| view.paint(tree, s, kurbo::Affine::IDENTITY),
            &mut pixels,
        );
        pixels
    }

    #[test]
    fn the_window_plan_paints_its_canvas_tint_and_corners() {
        let tree = page(&[json!(["by", 1, "app"])]);
        let at = |p: &[u8], x: usize, y: usize| p[(y * 100 + x) * 4..][..4].to_vec();
        // `Config::background`: the canvas where the page sets none.
        let mut view = View::new();
        view.canvas = Some(Color::from_rgb8(24, 24, 27));
        view.layout(&tree, (100.0, 60.0));
        assert_eq!(at(&painted(&view, &tree), 50, 30), vec![24, 24, 27, 255]);
        // `Config::tint` and `corner_radius` on a see-through window.
        let mut view = View::new();
        view.transparent = true;
        view.tint = Some(Color::from_rgba8(40, 40, 40, 160));
        view.corner_radius = 12.0;
        view.layout(&tree, (100.0, 60.0));
        let p = painted(&view, &tree);
        assert_eq!(at(&p, 0, 0)[3], 0, "the corner is clear");
        assert_eq!(at(&p, 50, 30)[3], 160, "the tint under the page");
    }

    /// What a view laid out again and again after each change shows, and a
    /// new view laying the same tree out once.
    fn same_as_fresh(view: &View, tree: &Tree, sheet: &str, step: &str) {
        let mut fresh = View::new();
        fresh.sheet.add(sheet);
        fresh.state = view.state.clone();
        fresh.layout(tree, (400.0, 300.0));
        let boxes = |v: &View| -> Vec<(Id, [i64; 4], bool)> {
            v.placed
                .iter()
                .map(|p| {
                    let r = p.rect;
                    let q = |x: f64| (x * 100.0).round() as i64;
                    (p.node, [q(r.x0), q(r.y0), q(r.x1), q(r.y1)], p.anonymous)
                })
                .collect()
        };
        assert_eq!(boxes(view), boxes(&fresh), "boxes after {step}");
        for id in tree.descendants(tree.root) {
            assert_eq!(
                view.style(id),
                fresh.style(id),
                "style of {id} after {step}"
            );
        }
    }

    #[test]
    fn a_layout_after_changes_matches_a_fresh_one() {
        let sheet = "body{margin:0} li{padding:2px} li:nth-child(2n){color:red} \
            .on{padding:9px;font-size:20px} .on b{font-weight:700;margin-left:5px} \
            .on + li{margin-top:7px} li:empty{height:3px} .row:hover{padding:12px} \
            .flex{display:flex;gap:4px} p span{color:blue}";
        let mut ops = vec![
            json!(["by", 1, "app"]),
            json!(["el", 2, "ul"]),
            json!(["el", 3, "p"]),
            json!(["tx", 4, "a "]),
            json!(["el", 5, "span"]),
            json!(["tx", 6, "flowing"]),
            json!(["ap", 5, 6]),
            json!(["ap", 3, 4]),
            json!(["ap", 3, 5]),
            json!(["ap", 1, 3]),
        ];
        for i in 0..8u64 {
            let (li, tx, b) = (10 + i * 3, 11 + i * 3, 12 + i * 3);
            ops.push(json!(["el", li, "li"]));
            ops.push(json!(["sa", li, "class", "row"]));
            ops.push(json!(["tx", tx, format!("row {i} ")]));
            ops.push(json!(["el", b, "b"]));
            ops.push(json!(["ap", li, tx]));
            ops.push(json!(["ap", li, b]));
            ops.push(json!(["ap", 2, li]));
        }
        ops.push(json!(["ap", 1, 2]));
        let mut tree = page(&ops);
        let mut view = View::new();
        view.sheet.add(sheet);
        view.layout(&tree, (400.0, 300.0));
        same_as_fresh(&view, &tree, sheet, "the first layout");
        let steps: Vec<(&str, Vec<serde_json::Value>)> = vec![
            (
                "a text",
                vec![json!(["st", 14, "a much longer row text that wraps maybe"])],
            ),
            ("a class", vec![json!(["sa", 13, "class", "row on"])]),
            (
                "an inline style",
                vec![json!(["sa", 19, "style", "width:50px"])],
            ),
            (
                "a new row",
                vec![json!(["el", 90, "li"]), json!(["ap", 2, 90])],
            ),
            (
                "a row's text in it",
                vec![json!(["tx", 91, "late"]), json!(["ap", 90, 91])],
            ),
            ("a row moved first", vec![json!(["ib", 2, 31, 10])]),
            ("a row removed", vec![json!(["rm", 16])]),
            ("hidden", vec![json!(["sa", 22, "hidden", ""])]),
            ("shown again", vec![json!(["ra", 22, "hidden"])]),
            ("a flex list", vec![json!(["sa", 2, "class", "flex"])]),
            (
                "the span's text",
                vec![json!(["st", 6, "flowing on and on"])],
            ),
            ("the class back", vec![json!(["sa", 13, "class", "row"])]),
        ];
        for (step, ops) in steps {
            assert!(tree.apply(&ops) > 0, "{step} changed nothing");
            view.layout(&tree, (400.0, 300.0));
            same_as_fresh(&view, &tree, sheet, step);
        }
        // The pointer on a row, then on another: restyled, laid out again.
        for runtime in [10, 25] {
            view.state.hover = vec![
                tree.of_runtime(runtime).unwrap(),
                tree.of_runtime(2).unwrap(),
            ];
            if !view.restyle_light(&tree) {
                view.layout(&tree, (400.0, 300.0));
            }
            same_as_fresh(&view, &tree, sheet, "a hover");
        }
        // A narrower window.
        view.layout(&tree, (200.0, 300.0));
        let mut fresh = View::new();
        fresh.sheet.add(sheet);
        fresh.state = view.state.clone();
        fresh.layout(&tree, (200.0, 300.0));
        assert_eq!(
            view.rect_of(tree.of_runtime(2).unwrap()),
            fresh.rect_of(tree.of_runtime(2).unwrap())
        );
    }

    /// `cargo test --release -p rustx-view --lib -- --ignored --nocapture ten_thousand_rows_edit`:
    /// 10 000 rows; one row's text changed, then one row hovered, each timed
    /// from the change to laid-out boxes.
    #[test]
    #[ignore]
    fn ten_thousand_rows_edit() {
        let mut ops = vec![json!(["by", 1, "app"]), json!(["el", 2, "ul"])];
        for i in 0..10_000u64 {
            let (li, tx) = (10 + i * 2, 11 + i * 2);
            ops.push(json!(["el", li, "li"]));
            ops.push(json!(["sa", li, "class", "row"]));
            ops.push(json!(["tx", tx, format!("row {i}: some text in the row")]));
            ops.push(json!(["ap", li, tx]));
            ops.push(json!(["ap", 2, li]));
        }
        ops.push(json!(["ap", 1, 2]));
        let mut tree = page(&ops);
        let mut view = View::new();
        view.sheet
            .add("body{margin:0} .row{padding:2px} .row:hover{background:#eee}");
        let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1000.0;
        let t = std::time::Instant::now();
        view.layout(&tree, (800.0, 600.0));
        let first = ms(t);
        let median = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        let mut edits = Vec::new();
        for k in 0..20u64 {
            tree.apply(&[json!(["st", 11 + k * 500 * 2, format!("changed {k}")])]);
            let t = std::time::Instant::now();
            view.layout(&tree, (800.0, 600.0));
            edits.push(ms(t));
        }
        let mut hovers = Vec::new();
        for k in 0..20usize {
            let li = tree.of_runtime(10 + k as u64 * 2).unwrap();
            view.state.hover = vec![li, tree.of_runtime(2).unwrap()];
            let t = std::time::Instant::now();
            assert!(view.restyle_light(&tree));
            hovers.push(ms(t));
            assert_eq!(
                view.style(li).unwrap().background,
                Some(Color::from_rgb8(0xee, 0xee, 0xee))
            );
        }
        println!(
            "10000 rows: first layout {first:.1} ms; a row's text changed {:.2} ms; a row hovered {:.2} ms (medians of 20)",
            median(edits),
            median(hovers)
        );
    }
}
