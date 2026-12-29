use jsonrepair_rs::{jsonrepair, jsonrepair_with_options, RepairOptions};

#[test]
fn discard_empty_object_separators_without_losing_members() {
    for (input, expected) in [
        (r#"{,,"a":1}"#, r#"{"a":1}"#),
        (r#"{"a":1,,"b":2}"#, r#"{"a":1,"b":2}"#),
        (r#"{"a":1,,,}"#, r#"{"a":1}"#),
        ("{,,,}", "{}"),
        (r#"[{"a":1,,"b":2}]"#, r#"[{"a":1,"b":2}]"#),
        (r#"{"missing":,,"next":2}"#, r#"{"missing":null,"next":2}"#),
        ("{\"a\":1, /* gap */,\n\"b\":2}", "{\"a\":1, \n\"b\":2}"),
    ] {
        assert_eq!(jsonrepair(input).unwrap(), expected, "{input:?}");
        assert!(jsonrepair_with_options(input, RepairOptions::strict()).is_err());
    }
}

#[test]
fn keep_literal_commas_and_valid_object_layout_unchanged() {
    let valid = r#"{"a,,b":"x,,y", "z":null}"#;
    assert_eq!(jsonrepair(valid).unwrap(), valid);
    let strict = jsonrepair_with_options(valid, RepairOptions::strict()).unwrap();
    assert_eq!(strict, valid);
}
