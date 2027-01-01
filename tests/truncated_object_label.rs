use jsonrepair_rs::{
    jsonrepair, jsonrepair_reader_to_writer_with_options, jsonrepair_with_options,
    JsonRepairErrorKind, RepairOptions,
};

#[test]
fn retain_final_label_without_rounding_the_record() {
    for label in ["[INFO]", "job [ok]", "items[0]", "阶段[完成]", "step[12]"] {
        let prefix = r#"{"id":9007199254740993,"latency":1.2300e-9,"msg":""#;
        let raw = format!("{prefix}{label}\r\n");
        let expected = format!("{prefix}{label}\"}}\r\n");
        assert_eq!(jsonrepair(&raw).unwrap(), expected);
        assert_eq!(jsonrepair(&expected).unwrap(), expected);
        let options = RepairOptions::new()
            .with_preserve_comment_markers(true)
            .with_decode_unquoted_escapes(true)
            .with_max_input_bytes(raw.len());
        let mut bytes = Vec::new();
        jsonrepair_reader_to_writer_with_options(raw.as_bytes(), &mut bytes, options).unwrap();
        assert_eq!(bytes, expected.as_bytes());
    }
}

#[test]
fn only_a_single_tag_and_two_missing_closers() {
    for raw in [
        r#"{"msg":"[]"#,
        r#"{"msg":"[1,2]"#,
        r#"{"msg":"[INFO]]"#,
        r#"{"msg":"[[INFO]"#,
        r#"{"msg":"[INFO]" [0]"#,
        r#"{"msg":"[INFO]"} [0]"#,
        r#"{"nested":{"msg":"[INFO]"#,
        r#"{msg:"[INFO]"#,
    ] {
        assert_eq!(
            jsonrepair(raw).unwrap_err().kind,
            JsonRepairErrorKind::UnexpectedCharacter,
            "{raw}"
        );
    }
    for (raw, expected) in [
        (
            r#"{"msg":"[INFO], "id":[3]}"#,
            r#"{"msg":"[INFO]", "id":[3]}"#,
        ),
        (r#"{"msg":[[1],2]"#, r#"{"msg":[[1],2]}"#),
        (r#"[{"msg":"[INFO]"#, r#"[{"msg":""},["INFO"]]"#),
    ] {
        assert_eq!(jsonrepair(raw).unwrap(), expected);
    }
}

#[test]
fn strict_and_input_limit_errors_stay_intact() {
    let raw = r#"{"id":2,"msg":"[INFO]"#;
    let err = jsonrepair_with_options(raw, RepairOptions::strict()).unwrap_err();
    assert_eq!(err.kind, JsonRepairErrorKind::UnexpectedCharacter);
    assert_eq!((err.position, err.line, err.column), (15, 1, 16));
    let limited = RepairOptions::new().with_max_input_bytes(raw.len() - 1);
    assert_eq!(
        jsonrepair_with_options(raw, limited).unwrap_err().kind,
        JsonRepairErrorKind::InputTooLarge
    );
}
