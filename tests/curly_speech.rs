use jsonrepair_rs::{
    jsonrepair, jsonrepair_reader_to_writer_with_options, jsonrepair_with_options,
    JsonRepairErrorKind, RepairOptions,
};
use serde_json::json;

#[test]
fn retain_quoted_words_in_curly_prose() {
    for text in [
        r#"When he said "no," I left."#,
        r#"If you say "no", I will leave."#,
        r#"She said "yes", but he left."#,
        r#"Because I refused, he said "Wait!""#,
        r#"She said "don't," but I didn’t listen."#,
    ] {
        let raw = format!(r#"{{"parts":[{{"source":“{text}”, "next":1}}]}}"#);
        let repaired = jsonrepair(&raw).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&repaired).unwrap(),
            json!({"parts":[{"source":text, "next":1}]})
        );
        assert_eq!(jsonrepair(&repaired).unwrap(), repaired);
        let opts = RepairOptions::new()
            .with_preserve_comment_markers(true)
            .with_decode_unquoted_escapes(true)
            .with_max_input_bytes(raw.len());
        let mut bytes = Vec::new();
        jsonrepair_reader_to_writer_with_options(raw.as_bytes(), &mut bytes, opts).unwrap();
        assert_eq!(bytes, repaired.as_bytes());
    }
}

#[test]
fn preserve_mixed_closers_and_member_boundaries() {
    for (raw, expected) in [
        (
            r#"{"a":“he said "no", I’d leave.”}"#,
            r#"{"a":"he said \"no", "I":"d leave."}"#,
        ),
        (
            r#"{"a":“first", "b":“next”}"#,
            r#"{"a":"first", "b":"next"}"#,
        ),
        (
            r#"{"a":“she’s fine", "b":"ok"}"#,
            r#"{"a":"she’s fine", "b":"ok"}"#,
        ),
        (
            r#"{"a":“first ", b: “next”}"#,
            r#"{"a":"first ", "b": "next"}"#,
        ),
        (
            r#"{"a":“he said "yes", "b":"next”}"#,
            r#"{"a":"he said \"yes", "b":"next”"}"#,
        ),
        (
            r#"{"a":“he said "yes", b: “next”}"#,
            r#"{"a":"he said \"yes", "b": "next"}"#,
        ),
    ] {
        assert_eq!(jsonrepair(raw).unwrap(), expected);
    }
}

#[test]
fn strict_diagnostics_unchanged() {
    let raw = r#"{"a":“I said "no," I left.”}"#;
    let err = jsonrepair_with_options(raw, RepairOptions::strict()).unwrap_err();
    assert_eq!(err.kind, JsonRepairErrorKind::ColonExpected);
    assert_eq!((err.position, err.line, err.column), (27, 1, 28));
}
