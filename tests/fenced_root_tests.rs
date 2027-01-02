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

#[test]
fn nested_final_quote_retry_uses_all_open_containers_and_preserves_value_bytes() {
    use jsonrepair_rs::{jsonrepair_reader_to_writer, jsonrepair_reader_to_writer_with_options};
    for (pre, post) in [
        ("```json", "```"),
        ("```json\n", "\n```"),
        ("```json\r\n", "\r\n```"),
        ("```\n", "\n```"),
    ] {
        let ws = &pre[if pre.starts_with("```json") { 7 } else { 3 }..];
        let tail = &post[..post.len() - 3];
        for (prefix, closers) in [
            (r#"{"diagnostics":[{"fix":"#, "}]}"),
            (r#"{"diagnostics":{"fix":"#, "}}"),
            (r#"[{"fix":"#, "}]"),
            (r#"{"diagnostics":["#, "]}"),
            (r#"{"diagnostics":[["#, "] ] }"),
            (r#"{"previous":{"text":"[{}]\""},"rows":[{"fix":"#, "}]}"),
        ] {
            for text in [
                "Correct it.",
                "修正这个词。",
                "字面量}]",
                "one ``` two",
                "a\"b",
                "尾斜杠\\",
                "[ok] {}",
                "",
                "  preserve spaces  ",
                "line\nnext",
                "🦀",
            ] {
                let encoded = serde_json::to_string(text).unwrap();
                let valid = format!("{prefix}{encoded}{closers}");
                let missing = format!("{prefix}{}{closers}", &encoded[..encoded.len() - 1]);
                let wrapped = format!("{pre}{valid}{post}");
                let broken = format!("{pre}{missing}{post}");
                assert_eq!(jsonrepair(&valid).unwrap(), valid);
                assert_eq!(
                    jsonrepair_with_options(&valid, RepairOptions::strict()).unwrap(),
                    valid
                );
                assert!(jsonrepair_with_options(&wrapped, RepairOptions::strict()).is_err());
                assert_eq!(jsonrepair(&wrapped).unwrap(), format!("{ws}{valid}{tail}"));
                let expected = format!("{ws}{valid}{tail}");
                let output = jsonrepair(&broken).unwrap();
                assert_eq!(output, expected, "{broken:?}");
                assert_eq!(
                    serde_json::from_str::<serde_json::Value>(&output).unwrap(),
                    serde_json::from_str::<serde_json::Value>(&valid).unwrap()
                );
                let mut stream = Vec::new();
                jsonrepair_reader_to_writer(broken.as_bytes(), &mut stream).unwrap();
                assert_eq!(stream, output.as_bytes());
                assert_eq!(jsonrepair(&output).unwrap(), output);
                assert!(jsonrepair_with_options(&broken, RepairOptions::strict()).is_err());
                let mut stream = Vec::new();
                assert!(jsonrepair_reader_to_writer_with_options(
                    broken.as_bytes(),
                    &mut stream,
                    RepairOptions::strict()
                )
                .is_err());
                assert!(stream.is_empty());
            }
        }
    }
}

#[test]
fn nested_fenced_retry_preserves_ambiguous_or_incomplete_tails() {
    for (input, expected) in [
        (
            r#"```json{"outer":{"fix":"x}```"#,
            r#"{"outer":{"fix":"x}```"}}"#,
        ),
        (
            r#"```json{"diag":[{"fix":"x}]```"#,
            r#"{"diag":[{"fix":"x}]```"}]}"#,
        ),
        (
            r#"```json{"diag":[{"fix":"x}}]```"#,
            r#"{"diag":[{"fix":"x}}]```"}]}"#,
        ),
        (
            r#"```json{"diag":[{"fix":"x}]} ````"#,
            r#"{"diag":[{"fix":"x}]} ````"}]}"#,
        ),
        (
            r#"```json{"diag":[{"fix":"x}]} ``` trailing"#,
            r#"{"diag":[{"fix":"x}]} ``` trailing"}]}"#,
        ),
        (
            r#"```json{"diag":[{"fix":"x}]} ``` 2"#,
            r#"{"diag":[{"fix":"x}]} ``` 2"}]}"#,
        ),
        (
            r#"```json{foo:[{"fix":"x}]}```"#,
            r#"{"foo":[{"fix":"x}]}```"}]}"#,
        ),
        (
            r#"```json{"diag":[{"fix":"x\q}]} ```"#,
            r#"{"diag":[{"fix":"xq}]} ```"}]}"#,
        ),
        (
            r#"```json{"diag":[{"fix":"x\}]} ```"#,
            r#"{"diag":[{"fix":"x}]} ```"}]}"#,
        ),
        (
            r#"```json{"diag":[{"fix":"x}]} ``` ```"#,
            r#"{"diag":[{"fix":"x}]} ``` ```"}]}"#,
        ),
        (
            r#"```json{"diag":[{"fix":"x```}```b}]} ```"#,
            r#"{"diag":[{"fix":"x```}```b}]} ```"}]}"#,
        ),
        (
            r#"```json{"diag":[{"fix":"x}]}```b}]} ```"#,
            r#"{"diag":[{"fix":"x}]}```b}]} ```"}]}"#,
        ),
        (
            "```json\n{\"diag\":[{\"fix\":\"x}]} ```\n2\n```",
            "\n{\"diag\":[{\"fix\":\"x}]} ```\\n2\\n```\"}]}",
        ),
    ] {
        assert_eq!(jsonrepair(input).unwrap(), expected, "{input:?}");
        assert_eq!(jsonrepair(expected).unwrap(), expected);
        let mut stream = Vec::new();
        jsonrepair_rs::jsonrepair_reader_to_writer(input.as_bytes(), &mut stream).unwrap();
        assert_eq!(stream, expected.as_bytes());
    }
}

#[test]
fn nested_fenced_retry_does_not_reencode_valid_escapes_or_change_real_string_endings() {
    for body in [
        r#"{"outer":[{"fix":"\uD83E\uDD80\t\n\u0041\\\""}]}"#,
        r#"{"outer":{"fix":"a}]} ``` b"}}"#,
        r#"{"outer":{"fix":"a```b```"}}"#,
    ] {
        let wrapped = format!("```json\n{body}\n```");
        assert_eq!(jsonrepair(&wrapped).unwrap(), format!("\n{body}\n"));
        assert_eq!(jsonrepair(body).unwrap(), body);
    }
    let malformed = r#"```json{"outer":[{"fix":"\uD83E\uDD80\t\n\u0041\\\"}]}```"#;
    let expected = r#"{"outer":[{"fix":"\uD83E\uDD80\t\n\u0041\\\""}]}"#;
    assert_eq!(jsonrepair(malformed).unwrap(), expected);
    assert_eq!(jsonrepair(expected).unwrap(), expected);
    let mut buf = Vec::new();
    jsonrepair_rs::jsonrepair_reader_to_writer(malformed.as_bytes(), &mut buf).unwrap();
    assert_eq!(buf, expected.as_bytes());
}
