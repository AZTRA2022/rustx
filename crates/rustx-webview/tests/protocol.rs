//! What the page says to the host, and the values it carries.

use rustx_dom::Value;
use rustx_webview::protocol::{
    FromPage, WireError, decode, encode_reply, json_to_value, value_to_json,
};
use serde_json::{Value as Json, json};

fn parsed(text: &str) -> Json {
    serde_json::from_str(text).expect("the host writes JSON")
}
#[test]
fn awkward_text_survives_the_trip() {
    let text = "say \"hi\"\n\ttab \\ slash \u{2028}\u{2029} \u{1F980} \0 end";
    let value = Value::Record(vec![("t".to_string(), Value::String(text.to_string()))]);
    let json = value_to_json(&value, 0).expect("writes");
    let written = serde_json::to_string(&json).expect("serializes");
    let back = json_to_value(&parsed(&written), 0).expect("reads");
    assert_eq!(back, value);
}

#[test]
fn nan_and_infinity_are_refused_by_name() {
    for number in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            value_to_json(&Value::Number(number), 0).expect_err("not JSON"),
            WireError::NotANumber
        );
    }
}

#[test]
fn a_value_nested_too_deep_is_refused() {
    let mut value = Value::Null;
    for _ in 0..200 {
        value = Value::List(vec![value]);
    }
    assert_eq!(
        value_to_json(&value, 0).expect_err("too deep"),
        WireError::TooDeep
    );
}

#[test]
fn a_message_nested_too_deep_is_refused_not_a_crash() {
    let deep = format!(
        r#"{{"t":"callback","id":1,"args":[{}0{}]}}"#,
        "[".repeat(300),
        "]".repeat(300)
    );
    assert_eq!(decode(&deep).expect_err("too deep"), WireError::TooDeep);
}

#[test]
fn what_cannot_be_read_is_a_typed_error() {
    assert_eq!(
        decode(r#"{"t":"mystery"}"#).expect_err("unknown"),
        WireError::UnknownTag("mystery".to_string())
    );
    for broken in [
        r#"{"t":"event","node":1,"name":"onClick","ev"#,
        "",
        "[]",
        r#"{"t":"event","node":"one","name":"x","event":{}}"#,
        r#"{"t":"call","id":1,"name":"f"}"#,
        r#"{"t":7}"#,
    ] {
        assert!(
            matches!(decode(broken), Err(WireError::Malformed(_))),
            "{broken:?} should be malformed"
        );
    }
}

#[test]
fn a_call_decodes_and_its_reply_names_the_same_id() {
    let call = decode(r#"{"t":"call","id":7,"name":"add","args":[1,2]}"#).expect("decodes");
    assert_eq!(
        call,
        FromPage::Call {
            id: 7,
            name: "add".to_string(),
            args: vec![Value::Number(1.0), Value::Number(2.0)]
        }
    );
    let ok = parsed(&encode_reply(7, Ok(Value::Number(3.0))).expect("writes"));
    assert_eq!(ok, json!({ "t": "reply", "id": 7, "ok": 3.0 }));
    let failed = parsed(&encode_reply(7, Err("no".to_string())).expect("writes"));
    assert_eq!(failed, json!({ "t": "reply", "id": 7, "err": "no" }));
}

#[test]
fn a_ready_message_carries_the_ids_the_document_had() {
    let ready = decode(r#"{"t":"ready","ids":["app","nav"]}"#).expect("decodes");
    assert_eq!(
        ready,
        FromPage::Ready {
            ids: vec!["app".to_string(), "nav".to_string()]
        }
    );
    assert!(matches!(
        decode(r#"{"t":"ready","ids":[1]}"#),
        Err(WireError::Malformed(_))
    ));
}

#[test]
fn an_event_names_its_node_its_kind_and_the_numbered_input() {
    let event = decode(
        r#"{"t":"event","node":4,"name":"input","seq":7,"event":{"kind":"input","value":"ab"}}"#,
    )
    .expect("decodes");
    let FromPage::Event {
        node,
        name,
        seq,
        event,
    } = event
    else {
        panic!("an event was sent");
    };
    assert_eq!((node, name.as_str(), seq), (4, "input", 7));
    assert_eq!(event.get("value"), Some(&Value::String("ab".to_string())));

    // A click has no sequence number.
    let click = decode(r#"{"t":"event","node":1,"name":"click","event":{}}"#).expect("decodes");
    assert!(matches!(click, FromPage::Event { seq: 0, .. }));
}

#[test]
fn a_command_the_page_could_not_run_is_reported() {
    let error = decode(r#"{"t":"error","message":"boom","op":"ap"}"#).expect("decodes");
    assert_eq!(
        error,
        FromPage::Error {
            message: "boom".to_string()
        }
    );
}

mod frames {
    use rustx_dom::Value;
    use rustx_webview::protocol::{
        WireError, decode_frame, decode_frame_owned, encode_frame, holds_bytes, value_to_json,
    };

    fn bytes(n: usize, seed: u8) -> Vec<u8> {
        (0..n)
            .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
            .collect()
    }

    #[test]
    fn bytes_inside_lists_and_records_round_trip_through_a_frame_without_base64() {
        let big = bytes(70_000, 3);
        let value = Value::List(vec![
            Value::Bytes(vec![]),
            Value::Record(vec![
                ("data".to_string(), Value::Bytes(big.clone())),
                ("n".to_string(), Value::Number(2.5)),
                ("name".to_string(), Value::String("é\u{1F980}".to_string())),
            ]),
            Value::Bytes(vec![0, 255, 128]),
            Value::Null,
        ]);
        assert!(holds_bytes(&value));
        let frame = encode_frame(&value).expect("encodes");
        // The bytes are in the frame as they are: no base64 (a third larger),
        // no list of numbers.
        assert!(frame.windows(big.len()).any(|w| w == big.as_slice()));
        assert!(frame.len() < big.len() + 3 + 400, "{} bytes", frame.len());
        assert_eq!(decode_frame(&frame).expect("decodes"), value);
        // The frame that is given up decodes to the same, without copying its first buffer.
        assert_eq!(decode_frame_owned(frame).expect("decodes"), value);
    }

    #[test]
    fn the_owned_decoding_agrees_on_one_buffer_and_on_none() {
        for value in [
            Value::List(vec![Value::Bytes(bytes(1000, 9))]),
            Value::List(vec![Value::Number(1.0)]),
            Value::List(vec![Value::Bytes(vec![]), Value::Bytes(vec![7])]),
        ] {
            let frame = encode_frame(&value).expect("encodes");
            assert_eq!(decode_frame_owned(frame).expect("decodes"), value);
        }
    }

    #[test]
    fn a_value_with_no_bytes_does_not_need_a_frame() {
        assert!(!holds_bytes(&Value::List(vec![
            Value::Number(1.0),
            Value::Null
        ])));
    }

    #[test]
    fn bytes_cannot_be_written_as_json_text() {
        assert_eq!(
            value_to_json(&Value::Bytes(vec![1]), 0).expect_err("not JSON"),
            WireError::BytesAsText
        );
    }

    #[test]
    fn a_damaged_frame_is_refused_by_name_and_never_panics() {
        let frame = encode_frame(&Value::List(vec![Value::Bytes(bytes(10, 1))])).expect("encodes");
        for cut in 0..frame.len() {
            assert!(decode_frame(&frame[..cut]).is_err(), "cut at {cut}");
        }
        let mut longer = frame.clone();
        longer.push(0);
        assert!(decode_frame(&longer).is_err(), "trailing bytes");
        assert!(decode_frame_owned(longer).is_err(), "trailing bytes, owned");
        assert!(decode_frame_owned(frame[..frame.len() - 1].to_vec()).is_err());
        // One buffer named twice cannot be handed out twice.
        let header = br#"{"v":[{"__rustx_bytes":0},{"__rustx_bytes":0}],"n":[1]}"#;
        let mut twice = (header.len() as u32).to_le_bytes().to_vec();
        twice.extend_from_slice(header);
        twice.push(9);
        assert!(decode_frame(&twice).is_err());
        let mut huge = frame.clone();
        huge[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(
            decode_frame(&huge).is_err(),
            "a header longer than the frame"
        );
        // A placeholder that names a buffer the frame does not have.
        let header = br#"{"v":{"__rustx_bytes":5},"n":[1]}"#;
        let mut lying = (header.len() as u32).to_le_bytes().to_vec();
        lying.extend_from_slice(header);
        lying.push(9);
        assert!(decode_frame(&lying).is_err());
    }

    #[test]
    fn a_record_that_looks_like_a_placeholder_is_refused_on_the_way_out() {
        let value = Value::Record(vec![("__rustx_bytes".to_string(), Value::Number(0.0))]);
        assert!(encode_frame(&Value::List(vec![value, Value::Bytes(vec![1])])).is_err());
    }
}
