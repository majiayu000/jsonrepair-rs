use jsonrepair_rs::{
    jsonrepair, jsonrepair_reader_to_writer, jsonrepair_with_options, JsonRepairErrorKind,
    RepairOptions,
};

#[test]
fn keeps_sibling_records_after_transposed_closers() {
    let rows = r#"[{"id":0},{"d":{"b":[{"n":"中"},{"n":2}@}, {"id":2},{"id":3}]"#;
    for (broken, correct) in [("}]", "]}"), ("} \r\n ]", "] \r\n }")] {
        let raw = rows.replace('@', broken);
        let expected = rows.replace('@', correct);
        let fixed = jsonrepair(&raw).unwrap();
        assert_eq!(fixed, expected);
        assert_eq!(jsonrepair(&fixed).unwrap(), fixed);
        let mut bytes = Vec::new();
        jsonrepair_reader_to_writer(raw.as_bytes(), &mut bytes).unwrap();
        assert_eq!(bytes, expected.as_bytes());
    }
}

#[test]
fn requires_a_following_record_and_no_other_edits() {
    for raw in [
        r#"[{"d":{"b":[{}}]},2]"#,
        r#"[{"d":{"b":[{}}]},{bad:1}]"#,
        r#"[{"d":{"b":[{}}]},{"id":1}"#,
        r#"[{"d":{"b":[1}]},{"id":1}]"#,
    ] {
        let err = jsonrepair(raw).unwrap_err();
        assert_eq!(err.kind, JsonRepairErrorKind::UnexpectedCharacter);
        assert_eq!(err.position, raw.find(',').unwrap());
    }
    let valid = r#"[{"d":{"b":[{"n":"}}]},{"}]}},{"id":1}]"#;
    assert_eq!(jsonrepair(valid).unwrap(), valid);
}

#[test]
fn strict_keeps_original_error_location() {
    let raw = "[{\"d\":{\"b\":[{\"n\":\"中\"}}\r\n]},{\"id\":1}]";
    let err = jsonrepair_with_options(raw, RepairOptions::strict()).unwrap_err();
    assert_eq!(err.kind, JsonRepairErrorKind::UnexpectedCharacter);
    assert_eq!(err.position, raw.chars().position(|c| c == ',').unwrap());
    assert_eq!((err.line, err.column), (2, 3));
}
