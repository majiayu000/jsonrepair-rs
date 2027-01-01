use jsonrepair_rs::{
    jsonrepair, jsonrepair_reader_to_writer, jsonrepair_with_options, JsonRepairErrorKind,
    RepairOptions,
};

#[test]
fn inline_object_is_text_not_another_member() {
    for (raw, expected) in [
        (
            r#"{"text":"example {"nested":["a", "b"]} and "quoted"","next":"ok"}"#,
            r#"{"text":"example {\"nested\":[\"a\", \"b\"]} and \"quoted\"","next":"ok"}"#,
        ),
        (
            r#"{"text":"示例 { "a" : 1 } for later"}"#,
            r#"{"text":"示例 { \"a\" : 1 } for later"}"#,
        ),
        (
            r#"{"text":"see {"b":"c"} below","next":{"a":2},"flag":true}"#,
            r#"{"text":"see {\"b\":\"c\"} below","next":{"a":2},"flag":true}"#,
        ),
    ] {
        assert_eq!(jsonrepair(raw).unwrap(), expected);
        assert_eq!(jsonrepair(expected).unwrap(), expected);
        let mut out = Vec::new();
        jsonrepair_reader_to_writer(raw.as_bytes(), &mut out).unwrap();
        assert_eq!(out, expected.as_bytes());
    }
}

#[test]
fn require_prose_and_complete_boundaries() {
    for raw in [
        r#"{"text":"example {"a":1}","next":"ok"}"#,
        r#"{"text":"example {"a":1 for later","next":"ok"}"#,
        r#"{"text":"example {"a":01} for later","next":"ok"}"#,
        r#"{"text":"example {"a":1} for later,"next":"ok"}"#,
    ] {
        assert!(jsonrepair(raw).is_err(), "{raw}");
    }
    assert_eq!(
        jsonrepair(r#"{"text":"example" "next":{"a":1}}"#).unwrap(),
        r#"{"text":"example", "next":{"a":1}}"#
    );
    let raw = r#"{"text":"example {"nested":["a", "b"]} and "quoted"","next":"ok"}"#;
    let err = jsonrepair_with_options(raw, RepairOptions::strict()).unwrap_err();
    assert_eq!(err.kind, JsonRepairErrorKind::UnexpectedCharacter);
    assert_eq!((err.position, err.line, err.column), (17, 1, 18));
}
