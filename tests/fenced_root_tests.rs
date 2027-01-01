use jsonrepair_rs::{jsonrepair, jsonrepair_with_options, JsonRepairErrorKind, RepairOptions};

#[test]
fn trailing_comma_before_fence_preserves_the_single_root() {
    for (input, expected) in [
        ("```json\n{\"a\":1,\"b\":2},\n```", "\n{\"a\":1,\"b\":2}\n"),
        ("```\r\n[1,2], // trailing\r\n```\r\n", "\r\n[1,2] \r\n\r\n"),
        ("```json\ntrue,\n```", "\ntrue\n"),
        ("```json\n\"blue\",\n```", "\n\"blue\"\n"),
    ] {
        assert_eq!(jsonrepair(input).unwrap(), expected, "{input:?}");
    }
}

#[test]
fn a_real_second_value_still_creates_a_root_list() {
    for (input, expected) in [
        ("```jsonl\n1\n2\n```", "[\n\n1,\n2\n\n]"),
        ("```json\n1,\n2,\n```", "[\n\n1,\n2\n\n]"),
        ("1,\n```json\n2\n```", "[\n1,\n\n2\n\n]"),
        ("1,\n`blue`", "[\n1,\n\"blue\"\n]"),
        ("```json\n1,\n```json\n2\n```", "[\n\n1,\n\n2\n\n]"),
        ("```json\n1\n```,\n```json\n2\n```", "[\n\n1\n,\n\n2\n\n]"),
    ] {
        assert_eq!(jsonrepair(input).unwrap(), expected, "{input:?}");
    }
}

#[test]
fn strict_mode_still_rejects_fenced_trailing_commas() {
    let error = jsonrepair_with_options("```json\n{},\n```", RepairOptions::strict()).unwrap_err();
    assert_eq!(error.kind, JsonRepairErrorKind::StrictModeViolation);
}

#[test]
fn redundant_root_closers_before_a_terminal_fence() {
    use jsonrepair_rs::jsonrepair_reader_to_writer;

    for (input, expected) in [
        ("```json\n[{\"a\":1}\n}\n]\n```", "\n[{\"a\":1}]\n\n\n"),
        ("```json\n{\"a\":1}\n}\n```", "\n{\"a\":1}\n\n"),
        ("[{\"a\":1}\n}\n]\n```", "[{\"a\":1}]\n\n\n"),
        ("```json\n[1]\n}\n```", "\n[1]\n\n"),
        (
            "```json\n{\"label\":\"café\"}\n]}\n```",
            "\n{\"label\":\"café\"}\n\n",
        ),
        ("```\n[1,2]]\n```", "\n[1,2]\n"),
        (
            "```json\n[{\"key\":{\"ok\":true}}]}]\n```",
            "\n[{\"key\":{\"ok\":true}}]\n",
        ),
        ("{}\n]\n``` \t\r\n", "{}\n\n \t\r\n"),
        ("{}\n]\n```\u{200b}", "{}\n\n "),
    ] {
        assert_eq!(jsonrepair(input).unwrap(), expected, "{input:?}");
        let mut output = Vec::new();
        jsonrepair_reader_to_writer(input.as_bytes(), &mut output).unwrap();
        assert_eq!(output, expected.as_bytes(), "{input:?}");
        assert!(jsonrepair_with_options(input, RepairOptions::strict()).is_err());
    }
}

#[test]
fn surplus_closer_fence_repair_does_not_consume_other_suffixes() {
    use jsonrepair_rs::jsonrepair_reader_to_writer;

    for input in [
        "{}\n]\n```json",
        "{}\n]\n```json\n{}\n```",
        "{}\n]\n```\n1",
        "{}\n]\n``` trailing",
        "{}\n]\n``` //comment",
        "{}\n]\n```;",
        "{}\n]\n```}",
        "{}\n]\n````",
        "{}\n]\n```\n```",
        "{}\n]\n```\u{000b}",
        "```json\n{}\n```\n]\n```",
        "```json\n{},\n```\n]\n```",
        "1\n2\n]\n```",
        "```json\n1\n2\n]\n```",
        "{\"a\":1] ,\"b\":2}\n```",
    ] {
        assert_eq!(
            jsonrepair(input).unwrap_err().kind,
            JsonRepairErrorKind::UnexpectedCharacter,
            "{input:?}"
        );
        let mut output = Vec::new();
        assert!(jsonrepair_reader_to_writer(input.as_bytes(), &mut output).is_err());
        assert!(output.is_empty(), "{input:?}");
    }
}

#[test]
fn ordinary_surplus_closers_and_markdown_fences_keep_exact_output() {
    for (input, expected) in [
        ("[{\"a\":1}}]", "[{\"a\":1}]"),
        ("```json\n[{\"a\":1}]\n```", "\n[{\"a\":1}]\n"),
        ("{\"a\":1}}", "{\"a\":1}"),
        ("{\"text\":\"``` ] }\"}", "{\"text\":\"``` ] }\"}"),
        (
            "```json\n{\"text\":\"``` ] }\"}\n```",
            "\n{\"text\":\"``` ] }\"}\n",
        ),
        ("[1,2]", "[1,2]"),
        (
            "```json\n{\"text\":\"中文\"}\n```",
            "\n{\"text\":\"中文\"}\n",
        ),
    ] {
        assert_eq!(jsonrepair(input).unwrap(), expected, "{input:?}");
    }
}

#[test]
fn terminal_fence_is_not_an_empty_key_in_an_unclosed_root_object() {
    use jsonrepair_rs::jsonrepair_reader_to_writer;

    for body in [
        r#"{"a": 1"#,
        r#"{"":42"#,
        r#"{"":"keep","a":true"#,
        r#"{"a":null"#,
        r#"{"a":[1,2]"#,
        r#"{"a":"x```y""#,
        r#"{"数":{"":12345678901234567890.12345678901234567890}"#,
    ] {
        for tag in ["json", ""] {
            for eol in ["\n", "\r\n"] {
                let input = format!("```{tag}{eol}{body}{eol}```");
                let expected = format!("{eol}{body}}}{eol}");
                assert_eq!(jsonrepair(&input).unwrap(), expected, "{input:?}");
                assert_eq!(jsonrepair(&expected).unwrap(), expected);
                let mut output = Vec::new();
                jsonrepair_reader_to_writer(input.as_bytes(), &mut output).unwrap();
                assert_eq!(output, expected.as_bytes());
                assert!(jsonrepair_with_options(&input, RepairOptions::strict()).is_err());
            }
        }
    }
}

#[test]
fn indented_fence_and_backtick_quoted_key_are_distinct() {
    for (input, expected) in [
        ("```json\n{\"x\":1\n  ``` \n", "\n{\"x\":1}\n   \n"),
        ("```json\n{\"x\":1\n`b`:2}\n```", "\n{\"x\":1,\n\"b\":2}\n"),
    ] {
        assert_eq!(jsonrepair(input).unwrap(), expected, "{input:?}");
    }
}

#[test]
fn missing_last_value_quote_keeps_the_root_brace_and_fence_out_of_the_string() {
    use jsonrepair_rs::jsonrepair_reader_to_writer;

    for tag in ["json", ""] {
        for sep in ["", "\n", "\r\n"] {
            for body in [
                r#"{"key": "a"#,
                r#"{"id": 1, "key": "测试"#,
                r#"{"k":"x,y:z"#,
            ] {
                let input = format!("\t```{tag}{sep}{body}}}{sep}``` ");
                let expected = format!("\t{sep}{body}\"}}{sep} ");
                assert_eq!(jsonrepair(&input).unwrap(), expected, "{input:?}");
                assert_eq!(jsonrepair(&expected).unwrap(), expected);
                let mut output = Vec::new();
                jsonrepair_reader_to_writer(input.as_bytes(), &mut output).unwrap();
                assert_eq!(output, expected.as_bytes());
                assert!(jsonrepair_with_options(&input, RepairOptions::strict()).is_err());
            }
        }
    }
}

#[test]
fn a_fence_like_suffix_need_not_be_a_wrapper() {
    for (input, expected) in [
        (r#"```json{"key":"a}```"}```"#, r#"{"key":"a}```"}"#),
        (r#"{"key":"a}```"#, r#"{"key":"a}```"}"#),
        (r#"```{"key":"a}````"#, r#"{"key":"a}````"}"#),
        (r#"```{"key":"a}```text"#, r#"{"key":"a}```text"}"#),
        (r#"```{"key":"a```"#, r#"{"key":"a```"}"#),
        (r#"```{"key":"a}```b}```"#, r#"{"key":"a}```b}```"}"#),
    ] {
        assert_eq!(jsonrepair(input).unwrap(), expected, "{input:?}");
    }
}
