use jsonrepair_rs::{jsonrepair, jsonrepair_with_options, JsonRepairErrorKind, RepairOptions};

fn check(input: &str, expected: &str) {
    let repaired = jsonrepair(input).unwrap();
    assert_eq!(repaired, expected, "{input:?}");
    serde_json::from_str::<serde_json::Value>(&repaired).unwrap();
    assert_eq!(
        jsonrepair_with_options(input, RepairOptions::strict())
            .unwrap_err()
            .kind,
        JsonRepairErrorKind::StrictModeViolation
    );
}

#[test]
fn unicode_labels_can_start_the_second_root_value() {
    check("Paris\n北京\n上海", "[\n\"Paris\",\n\"北京\",\n\"上海\"\n]");
    check("{}\r\nÉcole", "[\n{},\r\n\"École\"\n]");
    check("1,１２３,4", "[\n1,\"１２３\",4\n]");
}

#[test]
fn missing_colon_accepts_an_unquoted_unicode_label() {
    check(r#"{"city" 北京}"#, r#"{"city": "北京"}"#);
    check(r#"{"code"１２３}"#, r#"{"code":"１２３"}"#);
}

#[test]
fn a_truncated_multi_argument_wrapper_can_end_before_a_unicode_row() {
    check("callback(1,2\n東京", "[\n[1,2],\n\"東京\"\n]");
}

#[test]
fn unicode_labels_still_need_a_boundary() {
    for input in ["1 北京", "1\n，上海", "1\n\u{0301}e", r#"{"city"：北京}"#] {
        assert!(jsonrepair(input).is_err(), "{input:?}");
    }
    let valid = r#"{"city":"北京\n上海","code":"１２３","count":123}"#;
    assert_eq!(
        jsonrepair_with_options(valid, RepairOptions::strict()).unwrap(),
        valid
    );
}
