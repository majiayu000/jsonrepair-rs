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
