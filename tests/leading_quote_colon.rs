use jsonrepair_rs::{
    jsonrepair, jsonrepair_reader_to_writer_with_options, jsonrepair_with_options,
    JsonRepairStreamError, RepairOptions,
};

#[test]
fn keeps_a_leading_quotation_and_its_explanation_together() {
    for (input, expected, position) in [
        (
            r#"{"title": ""Late trains": City responds..."}"#,
            r#"{"title": "\"Late trains\": City responds..."}"#,
            24,
        ),
        (
            r#"{"id":2,"caption":""快讯": 小镇开园","rank":7}"#,
            r#"{"id":2,"caption":"\"快讯\": 小镇开园","rank":7}"#,
            23,
        ),
    ] {
        assert_eq!(jsonrepair(input).unwrap(), expected);
        assert_eq!(jsonrepair(expected).unwrap(), expected);
        let mut out = Vec::new();
        jsonrepair_reader_to_writer_with_options(
            input.as_bytes(),
            &mut out,
            RepairOptions::default(),
        )
        .unwrap();
        assert_eq!(out, expected.as_bytes());
        let error = jsonrepair_with_options(input, RepairOptions::strict()).unwrap_err();
        assert_eq!(
            (error.position, error.line, error.column),
            (position, 1, position + 1)
        );
        out.clear();
        match jsonrepair_reader_to_writer_with_options(
            input.as_bytes(),
            &mut out,
            RepairOptions::strict(),
        ) {
            Err(JsonRepairStreamError::Repair(e)) => assert_eq!(error, e),
            _ => panic!("expected the same strict diagnostic"),
        }
        assert!(out.is_empty());
    }
}

#[test]
fn requires_an_outer_quote_and_a_clear_member_boundary() {
    for input in [
        r#"{"title":""Update": City opens}"#,
        "{\"title\":\"\"Update\": City opens\r\n{\"next\":\"fresh\"}",
        r#"{"title":""Update": City opens","rank"}"#,
        r#"{"title":""Update": City opens",}"#,
        r#"{"title":""Update": City opens","rank":7"#,
        r#"{"title":""Update": City opens","next":"unfinished}"#,
        r#"{"title":""Update": true story"}"#,
        r#"{"title":""Update": 123"}"#,
        r#"{"title":""Update": true"}"#,
        r#"{"title":""Update": null"}"#,
        r#"{"title":""Update": [1]}"#,
        r#"{"title":""Update": "City opens"}"#,
        r#"{"title":""Update": City, opens"}"#,
    ] {
        assert!(jsonrepair(input).is_err(), "{input}");
    }
    let siblings = r#"{"title":"","Update":"City opens"}"#;
    assert_eq!(jsonrepair(siblings).unwrap(), siblings);
}
