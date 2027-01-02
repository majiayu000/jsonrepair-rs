use jsonrepair_rs::{
    jsonrepair, jsonrepair_reader_to_writer, jsonrepair_with_options, JsonRepairErrorKind,
    RepairOptions,
};

fn refuse(input: &str) {
    let error = jsonrepair(input).expect_err("ambiguous inferred array key");
    assert_eq!(error.kind, JsonRepairErrorKind::ColonExpected, "{input}");
    assert_eq!(error.message, "Ambiguous inferred array key", "{input}");
    let mut bytes = Vec::new();
    assert!(jsonrepair_reader_to_writer(input.as_bytes(), &mut bytes).is_err());
    assert!(bytes.is_empty());
    assert!(jsonrepair_with_options(input, RepairOptions::strict()).is_err());
}

fn exact(input: &str, expected: &str) {
    assert_eq!(jsonrepair(input).unwrap(), expected, "{input}");
    assert_eq!(jsonrepair(expected).unwrap(), expected);
    let mut bytes = Vec::new();
    jsonrepair_reader_to_writer(input.as_bytes(), &mut bytes).unwrap();
    assert_eq!(bytes, expected.as_bytes());
}

#[test]
fn same_object_inference_never_creates_a_duplicate_decoded_key() {
    for key in [r#""topics""#, r#""top\u0069cs""#, r#""\u0074opics""#] {
        for (first, second) in [
            (
                format!("{key}:[\"keep\"]"),
                r#""topics:["other"]"#.to_owned(),
            ),
            (
                r#""topics:["other"]"#.to_owned(),
                format!("{key}:[\"keep\"]"),
            ),
        ] {
            let raw = format!(r#"{{"language":"en","sender_class":"person",{first},{second}}}"#);
            refuse(&raw);
            refuse(&format!("\x60\x60\x60json\n{raw}\n\x60\x60\x60"));
        }
    }
    for input in [
        r#"{"topics":["keep"],"topics:":["colon"],"topics:["other"]}"#,
        r#"{"topics:["other"],"topics:":["colon"],"topics":["keep"]}"#,
        r#"{"topics:":["colon"],"topics:["other"],"topics":["keep"]}"#,
        r#"{"topics:["one"],"topics:["two"]}"#,
        r#"{"outer":{"topics":["keep"],"topics:["other"]}}"#,
        r#"{"$a1":["keep"],"$a1:["other"]}"#,
        r#"{"\u0024a1":["keep"],"$a1:["other"]}"#,
        r#"{topics:["keep"],"topics:["other"]}"#,
        r#"{"topics:["other"],"topics"=["keep"]}"#,
        r#"{"topics":["keep"] "topics:["other"]}"#,
        r#"{"topics":["keep"],/* comment */"topics:["other"]}"#,
    ] {
        refuse(input);
    }
}

#[test]
fn collision_checks_do_not_change_other_object_keys_or_nested_values() {
    for (input, expected) in [
        (
            r#"{"topics":["keep"],"topics:":["other"]}"#,
            r#"{"topics":["keep"],"topics:":["other"]}"#,
        ),
        (
            r#"{"topics:":["colon"],"topics:["other"]}"#,
            r#"{"topics:":["colon"],"topics":["other"]}"#,
        ),
        (
            r#"{"Topics":["keep"],"topics:["other"]}"#,
            r#"{"Topics":["keep"],"topics":["other"]}"#,
        ),
        (
            r#"{"top\u00edcs":["keep"],"topics:["other"]}"#,
            r#"{"top\u00edcs":["keep"],"topics":["other"]}"#,
        ),
        (
            r#"{"top\\u0069cs":["keep"],"topics:["other"]}"#,
            r#"{"top\\u0069cs":["keep"],"topics":["other"]}"#,
        ),
        (
            r#"{"meta":{"topics":["keep"]},"topics:["other"]}"#,
            r#"{"meta":{"topics":["keep"]},"topics":["other"]}"#,
        ),
        (
            r#"{"topics:["other"],"meta":{"topics":["keep"]}}"#,
            r#"{"topics":["other"],"meta":{"topics":["keep"]}}"#,
        ),
        (
            r#"{"a":{"topics:["one"]},"b":{"topics:["two"]}}"#,
            r#"{"a":{"topics":["one"]},"b":{"topics":["two"]}}"#,
        ),
        (
            r#"{"meta":[{"topics":["keep"],"x":"quoted \"topics\" } , ["}],"topics:["other"]}"#,
            r#"{"meta":[{"topics":["keep"],"x":"quoted \"topics\" } , ["}],"topics":["other"]}"#,
        ),
        (
            r#"{"other":1,"other":2,"topics:["other"]}"#,
            r#"{"other":1,"other":2,"topics":["other"]}"#,
        ),
        (
            r#"{"topics:["other"],"other":1,"other":2}"#,
            r#"{"topics":["other"],"other":1,"other":2}"#,
        ),
        (r#"{"topics":1,"topics":2}"#, r#"{"topics":1,"topics":2}"#),
        (r#"{"topics: [1}"#, r#"{"topics:": [1]}"#),
        (
            r#"{"topics:" ["one"],"topics":["two"]}"#,
            r#"{"topics:": ["one"],"topics":["two"]}"#,
        ),
    ] {
        exact(input, expected);
    }
}

#[test]
fn many_same_object_members_are_checked_without_guessing_a_duplicate() {
    let mut body = (0..2048)
        .map(|i| format!(r#""k{i}":{i}"#))
        .collect::<Vec<_>>();
    body.push(r#""topics:["other"]"#.to_owned());
    let input = format!("{{{}}}", body.join(","));
    let expected = input.replace(r#""topics:"#, r#""topics":"#);
    exact(&input, &expected);
    body.insert(0, r#""top\u0069cs":["keep"]"#.to_owned());
    refuse(&format!("{{{}}}", body.join(",")));
}
