use jsonrepair_rs::{jsonrepair, jsonrepair_with_options, RepairOptions};

#[test]
fn ellipses_and_empty_separators_keep_the_enclosing_container() {
    for (input, expected) in [
        ("[1,...,,2]", "[1,2]"),
        ("[...,,2]", "[2]"),
        ("[1,...,,,]", "[1]"),
        ("[1,...,,...,,2]", "[1,2]"),
        ("[1,..., /* gap */,\n 2]", "[1, \n 2]"),
        (r#"{"a":1,...,,"b":2}"#, r#"{"a":1,"b":2}"#),
        (r#"{"outer":{...,,,},"tail":2}"#, r#"{"outer":{},"tail":2}"#),
        (
            r#"{"items":[1,...,,2],"tail":3}"#,
            r#"{"items":[1,2],"tail":3}"#,
        ),
    ] {
        assert_eq!(jsonrepair(input).unwrap(), expected, "{input:?}");
        assert!(jsonrepair_with_options(input, RepairOptions::strict()).is_err());
    }
}

#[test]
fn ellipsis_like_string_content_is_unchanged() {
    let input = r#"{"...,,":["...,,",2]}"#;
    assert_eq!(jsonrepair(input).unwrap(), input);
    let strict = jsonrepair_with_options(input, RepairOptions::strict()).unwrap();
    assert_eq!(strict, input);
}
