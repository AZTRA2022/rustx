//! The messages the page sends to the host, and the values they carry.
//!
//! Host to page there is one message, the commands of a frame, written by
//! [`crate::dom`]. Page to host, JSON objects with a `"t"`:
//!
//! - `{"t":"ready","ids":[…]}`: the document is there, with these ids.
//! - `{"t":"event","node":id,"name":"click","seq":n,"event":{…}}`: an event
//!   on a node the host built. `seq` numbers the input of a field.
//! - `{"t":"call","id":n,"name":"…","args":[…]}`: a native call.
//! - `{"t":"callback","id":n,"args":[…]}`: a library calling a prop.
//! - `{"t":"error","message":"…"}`: a command the page could not run.
//!
//! Anything that is not one of these is the application's own message.

use rustx_dom::Value;
use serde_json::{Map, Value as Json, json};

/// How deep a value may nest on the wire. serde_json refuses to parse past
/// 128; staying below it means what we write we can read.
const MAX_DEPTH: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub enum WireError {
    /// Not JSON, truncated, or a field missing or of the wrong kind.
    Malformed(String),
    /// A `"t"` this side does not know.
    UnknownTag(String),
    /// NaN and infinity: JSON has no way to write them.
    NotANumber,
    /// Nested deeper than `MAX_DEPTH`.
    TooDeep,
    /// Bytes where the message is JSON text: they travel in a frame.
    BytesAsText,
}

impl std::fmt::Display for WireError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Malformed(why) => write!(f, "malformed message: {why}"),
            Self::UnknownTag(tag) => write!(f, "unknown message tag `{tag}`"),
            Self::NotANumber => f.write_str("NaN and infinity cannot cross to the page"),
            Self::TooDeep => write!(f, "nested deeper than {MAX_DEPTH} levels"),
            Self::BytesAsText => f.write_str("bytes cannot be written as JSON text"),
        }
    }
}

impl std::error::Error for WireError {}

/// What the page sends.
#[derive(Debug, Clone, PartialEq)]
pub enum FromPage {
    Ready {
        ids: Vec<String>,
    },
    Event {
        node: u64,
        name: String,
        seq: u64,
        event: Value,
    },
    Call {
        id: u64,
        name: String,
        args: Vec<Value>,
    },
    Callback {
        id: u64,
        args: Vec<Value>,
    },
    Error {
        message: String,
    },
    /// `document.title` changed after the page was ready: the window's title follows.
    Title {
        title: String,
    },
}

pub fn decode(text: &str) -> Result<FromPage, WireError> {
    let json: Json = serde_json::from_str(text).map_err(|error| {
        let said = error.to_string();
        match said.contains("recursion limit") {
            true => WireError::TooDeep,
            false => WireError::Malformed(said),
        }
    })?;
    let object = json
        .as_object()
        .ok_or_else(|| WireError::Malformed("not an object".to_string()))?;
    match text_of(object, "t")? {
        "ready" => Ok(FromPage::Ready {
            ids: field(object, "ids")?
                .as_array()
                .ok_or_else(|| WireError::Malformed("`ids` is not a list".to_string()))?
                .iter()
                .map(|id| {
                    id.as_str()
                        .map(str::to_string)
                        .ok_or_else(|| WireError::Malformed("an id is not a string".to_string()))
                })
                .collect::<Result<_, _>>()?,
        }),
        "event" => Ok(FromPage::Event {
            node: number_of(object, "node")?,
            name: text_of(object, "name")?.to_string(),
            // Absent for an event that is not a field's input.
            seq: object.get("seq").and_then(Json::as_u64).unwrap_or(0),
            event: json_to_value(field(object, "event")?, 0)?,
        }),
        "call" => Ok(FromPage::Call {
            id: number_of(object, "id")?,
            name: text_of(object, "name")?.to_string(),
            args: arguments_of(object)?,
        }),
        "callback" => Ok(FromPage::Callback {
            id: number_of(object, "id")?,
            args: arguments_of(object)?,
        }),
        "error" => Ok(FromPage::Error {
            message: text_of(object, "message")?.to_string(),
        }),
        "title" => Ok(FromPage::Title {
            title: text_of(object, "title")?.to_string(),
        }),
        other => Err(WireError::UnknownTag(other.to_string())),
    }
}

fn field<'a>(object: &'a Map<String, Json>, name: &str) -> Result<&'a Json, WireError> {
    object
        .get(name)
        .ok_or_else(|| WireError::Malformed(format!("`{name}` is missing")))
}

fn text_of<'a>(object: &'a Map<String, Json>, name: &str) -> Result<&'a str, WireError> {
    field(object, name)?
        .as_str()
        .ok_or_else(|| WireError::Malformed(format!("`{name}` is not a string")))
}

fn number_of(object: &Map<String, Json>, name: &str) -> Result<u64, WireError> {
    field(object, name)?
        .as_u64()
        .ok_or_else(|| WireError::Malformed(format!("`{name}` is not a whole number")))
}

fn arguments_of(object: &Map<String, Json>) -> Result<Vec<Value>, WireError> {
    field(object, "args")?
        .as_array()
        .ok_or_else(|| WireError::Malformed("`args` is not a list".to_string()))?
        .iter()
        .map(|each| json_to_value(each, 0))
        .collect()
}

pub fn json_to_value(json: &Json, depth: usize) -> Result<Value, WireError> {
    from_json(json, depth, &mut None)
}

/// `json` as a value; with `buffers`, a placeholder is the buffer it names.
fn from_json(
    json: &Json,
    depth: usize,
    buffers: &mut Option<&mut [Option<Vec<u8>>]>,
) -> Result<Value, WireError> {
    if depth > MAX_DEPTH {
        return Err(WireError::TooDeep);
    }
    Ok(match json {
        Json::Null => Value::Null,
        Json::Bool(whether) => Value::Bool(*whether),
        Json::Number(number) => Value::Number(number.as_f64().ok_or(WireError::NotANumber)?),
        Json::String(text) => Value::String(text.clone()),
        Json::Array(items) => Value::List(
            items
                .iter()
                .map(|each| from_json(each, depth + 1, buffers))
                .collect::<Result<_, _>>()?,
        ),
        Json::Object(fields) => {
            if let (Some(buffers), 1, Some(index)) = (
                buffers.as_deref_mut(),
                fields.len(),
                fields.get(PLACEHOLDER),
            ) {
                let buffer = index
                    .as_u64()
                    .and_then(|i| buffers.get_mut(usize::try_from(i).ok()?))
                    .and_then(Option::take)
                    .ok_or_else(|| {
                        WireError::Malformed(
                            "frame: a placeholder names no buffer, or one already used".to_string(),
                        )
                    })?;
                return Ok(Value::Bytes(buffer));
            }
            Value::Record(
                fields
                    .iter()
                    .map(|(name, each)| Ok((name.clone(), from_json(each, depth + 1, buffers)?)))
                    .collect::<Result<_, WireError>>()?,
            )
        }
    })
}

pub fn value_to_json(value: &Value, depth: usize) -> Result<Json, WireError> {
    to_json(value, depth, &mut None)
}

/// `value` as JSON; bytes are either refused (`sides` is `None`) or put in
/// `sides` and written as `{"__rustx_bytes": index}`.
fn to_json<'a>(
    value: &'a Value,
    depth: usize,
    sides: &mut Option<Vec<&'a [u8]>>,
) -> Result<Json, WireError> {
    if depth > MAX_DEPTH {
        return Err(WireError::TooDeep);
    }
    Ok(match value {
        Value::Null => Json::Null,
        Value::Bool(whether) => Json::Bool(*whether),
        Value::Number(number) if number.is_finite() => json!(number),
        Value::Number(_) => return Err(WireError::NotANumber),
        Value::String(text) => Json::String(text.clone()),
        Value::Bytes(bytes) => match sides {
            Some(sides) => {
                sides.push(bytes);
                json!({ PLACEHOLDER: sides.len() - 1 })
            }
            None => return Err(WireError::BytesAsText),
        },
        Value::List(items) => Json::Array(
            items
                .iter()
                .map(|each| to_json(each, depth + 1, sides))
                .collect::<Result<_, _>>()?,
        ),
        Value::Record(fields) => {
            // A record that reads as a placeholder would come back as bytes.
            if sides.is_some() && fields.len() == 1 && fields[0].0 == PLACEHOLDER {
                return Err(WireError::Malformed(format!(
                    "a record with the one field `{PLACEHOLDER}` cannot be framed"
                )));
            }
            Json::Object(
                fields
                    .iter()
                    .map(|(name, each)| Ok((name.clone(), to_json(each, depth + 1, sides)?)))
                    .collect::<Result<_, WireError>>()?,
            )
        }
    })
}

/// `json` as text that is ASCII only: what is not is written `\uXXXX`. A
/// synchronous request reads its reply as bytes the page cannot tell from
/// text (`x-user-defined`), so JSON that is meant for it must read the same
/// in any decoding.
pub fn json_ascii(json: &Json) -> String {
    use serde::Serialize;
    struct Ascii;
    impl serde_json::ser::Formatter for Ascii {
        fn write_string_fragment<W: ?Sized + std::io::Write>(
            &mut self,
            out: &mut W,
            fragment: &str,
        ) -> std::io::Result<()> {
            let mut run = 0;
            for (at, letter) in fragment.char_indices() {
                if letter.is_ascii() {
                    continue;
                }
                out.write_all(&fragment.as_bytes()[run..at])?;
                let mut units = [0u16; 2];
                for unit in letter.encode_utf16(&mut units) {
                    write!(out, "\\u{unit:04x}")?;
                }
                run = at + letter.len_utf8();
            }
            out.write_all(&fragment.as_bytes()[run..])
        }
    }
    let mut out = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, Ascii);
    // A `Json` always serializes, and what is written is UTF-8 by construction.
    let _ = json.serialize(&mut serializer);
    String::from_utf8(out).unwrap_or_default()
}

/// What a frame says in place of a buffer.
const PLACEHOLDER: &str = "__rustx_bytes";

/// The content type of a request or reply that is a frame.
pub const FRAME_TYPE: &str = "application/x-rustx-frame";

/// Whether `value` holds bytes anywhere: then it travels as a frame, not as
/// JSON text.
pub fn holds_bytes(value: &Value) -> bool {
    match value {
        Value::Bytes(_) => true,
        Value::List(items) => items.iter().any(holds_bytes),
        Value::Record(fields) => fields.iter().any(|(_, each)| holds_bytes(each)),
        _ => false,
    }
}

/// A value with bytes in it, as one buffer: a little-endian `u32` with the
/// length of a JSON header, the header (`{"v": the value with each bytes
/// replaced by {"__rustx_bytes": i}, "n": [length of each buffer]}`), then
/// the buffers as they are, one after the other. The bytes are copied once,
/// into the frame; nothing is encoded.
pub fn encode_frame(value: &Value) -> Result<Vec<u8>, WireError> {
    let mut sides = Some(Vec::new());
    let json = to_json(value, 0, &mut sides)?;
    let sides = sides.unwrap_or_default();
    let header =
        json!({ "v": json, "n": sides.iter().map(|b| b.len()).collect::<Vec<_>>() }).to_string();
    let header_len = u32::try_from(header.len())
        .map_err(|_| WireError::Malformed("the header is longer than 4 GiB".to_string()))?;
    let mut frame =
        Vec::with_capacity(4 + header.len() + sides.iter().map(|b| b.len()).sum::<usize>());
    frame.extend_from_slice(&header_len.to_le_bytes());
    frame.extend_from_slice(header.as_bytes());
    for buffer in sides {
        frame.extend_from_slice(buffer);
    }
    Ok(frame)
}

/// Where the header's value and each buffer are in a frame.
fn read_frame(frame: &[u8]) -> Result<(Json, Vec<std::ops::Range<usize>>), WireError> {
    let bad = |why: &str| WireError::Malformed(format!("frame: {why}"));
    let (prefix, rest) = frame
        .split_first_chunk::<4>()
        .ok_or_else(|| bad("no length"))?;
    let header_len = u32::from_le_bytes(*prefix) as usize;
    if header_len > rest.len() {
        return Err(bad("the header is longer than the frame"));
    }
    let header: Json =
        serde_json::from_slice(&rest[..header_len]).map_err(|e| bad(&e.to_string()))?;
    let lengths = header
        .get("n")
        .and_then(Json::as_array)
        .ok_or_else(|| bad("`n` is not a list"))?;
    let mut at = 4 + header_len;
    let mut spans = Vec::with_capacity(lengths.len());
    for length in lengths {
        let length = length
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| *n <= frame.len() - at)
            .ok_or_else(|| bad("a buffer is longer than what is left"))?;
        spans.push(at..at + length);
        at += length;
    }
    if at != frame.len() {
        return Err(bad("bytes after the last buffer"));
    }
    let value = header
        .get("v")
        .ok_or_else(|| bad("`v` is missing"))?
        .clone();
    Ok((value, spans))
}

/// The value of a frame written by [`encode_frame`] or by the page; each
/// buffer is copied out of `frame`.
pub fn decode_frame(frame: &[u8]) -> Result<Value, WireError> {
    let (json, spans) = read_frame(frame)?;
    let mut buffers: Vec<Option<Vec<u8>>> = spans
        .into_iter()
        .map(|span| Some(frame[span].to_vec()))
        .collect();
    from_json(&json, 0, &mut Some(&mut buffers))
}

/// [`decode_frame`] for a frame the caller is done with: the first buffer is
/// the frame's own allocation, moved down over the header, not copied to a
/// new one. A request's 16 MB body is one allocation from the socket to the
/// native.
pub fn decode_frame_owned(mut frame: Vec<u8>) -> Result<Value, WireError> {
    let (json, spans) = read_frame(&frame)?;
    let mut buffers: Vec<Option<Vec<u8>>> = Vec::with_capacity(spans.len());
    // The last first: cutting a tail off leaves the front where it was.
    for span in spans.iter().skip(1).rev() {
        buffers.push(Some(frame.split_off(span.start)));
    }
    buffers.reverse();
    if let Some(first) = spans.first() {
        frame.truncate(first.end);
        frame.drain(..first.start);
        buffers.insert(0, Some(frame));
    }
    from_json(&json, 0, &mut Some(&mut buffers))
}

/// The answer to a call, by the id the page gave it.
pub fn encode_reply(id: u64, outcome: Result<Value, String>) -> Result<String, WireError> {
    Ok(match outcome {
        Ok(value) => json!({ "t": "reply", "id": id, "ok": value_to_json(&value, 0)? }),
        Err(message) => json!({ "t": "reply", "id": id, "err": message }),
    }
    .to_string())
}

#[cfg(test)]
mod title_tests {
    use super::*;

    #[test]
    fn a_title_message_is_decoded() {
        assert_eq!(
            decode(r#"{"t":"title","title":"Settings"}"#),
            Ok(FromPage::Title {
                title: "Settings".into()
            })
        );
        assert!(decode(r#"{"t":"title"}"#).is_err());
    }
}
