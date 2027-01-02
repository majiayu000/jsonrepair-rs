use jsonrepair_rs::{
    jsonrepair, jsonrepair_reader_to_writer_with_options, jsonrepair_with_options,
    JsonRepairErrorKind, RepairOptions,
};

#[test]
fn keep_a_literal_braced_phrase_and_its_suffix() {
    for (phrase, suffix) in [
        ("words{words in brackets}", "more words"),
        ("项目{编号}", "详情"),
    ] {
        for key in ["text", r#""text""#] {
            for tail in ["", "m", suffix] {
                for sibling in ["", r#","id":2"#] {
                    let raw = format!("{{{key}:{phrase}{tail}{sibling}}}");
                    let expected = format!(r#"{{"text":"{phrase}{tail}"{sibling}}}"#);
                    assert_eq!(jsonrepair(&raw).unwrap(), expected);
                    assert_eq!(jsonrepair(&expected).unwrap(), expected);
                    let options = RepairOptions::new()
                        .with_decode_unquoted_escapes(true)
                        .with_preserve_comment_markers(true);
                    let mut out = Vec::new();
                    jsonrepair_reader_to_writer_with_options(raw.as_bytes(), &mut out, options)
                        .unwrap();
                    assert_eq!(out, expected.as_bytes());
                }
            }
        }
    }
}

#[test]
fn require_plain_words_and_an_unambiguous_end() {
    for raw in [
        "{text:words{a:1}}",
        "{text:words{a,b}}",
        "{text:words{a[b]}}",
        "{text:words{a}{b}}",
        "{text:words{a}",
        "{text:words{}}",
        "{text:words{{a}}}",
        "{text:words{a}next:1}",
        r#"{text:words{a}"next":1}"#,
        "{text:words{a},next}",
        "{text:words{a},}",
        "{text:true{a}}",
        "{text:words{a}\nmore}",
    ] {
        assert!(jsonrepair(raw).is_err(), "{raw}");
    }
    for (raw, expected) in [
        ("[words{a:1}]", r#"["words",{"a":1}]"#),
        ("{text:{a:1}}", r#"{"text":{"a":1}}"#),
        (
            r#"{text:"words{a:1}",id:2}"#,
            r#"{"text":"words{a:1}","id":2}"#,
        ),
    ] {
        assert_eq!(jsonrepair(raw).unwrap(), expected);
    }
}

#[test]
fn strict_still_reports_the_opening_brace() {
    let raw = "{text:words{words in brackets}more words}";
    let err = jsonrepair_with_options(raw, RepairOptions::strict()).unwrap_err();
    assert_eq!(err.kind, JsonRepairErrorKind::UnexpectedCharacter);
    assert_eq!((err.position, err.line, err.column), (11, 1, 12));
}
