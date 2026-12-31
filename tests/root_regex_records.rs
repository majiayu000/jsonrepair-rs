use jsonrepair_rs::{
    jsonrepair, jsonrepair_reader_to_writer, jsonrepair_with_options, JsonRepairErrorKind,
    RepairOptions,
};

#[test]
fn regex_records_are_independent_of_their_position() {
    for (input, expected) in [
        ("1\n/ab/i", "[\n1,\n\"/ab/i\"\n]"),
        ("/ab/i\n1", "[\n\"/ab/i\",\n1\n]"),
        ("{}, /[a/b]+/gi", "[\n{}, \"/[a/b]+/gi\"\n]"),
        ("1 // note\r\n/x/", "[\n1, \r\n\"/x/\"\n]"),
    ] {
        assert_eq!(jsonrepair(input).unwrap(), expected, "{input:?}");
        let mut out = Vec::new();
        jsonrepair_reader_to_writer(input.as_bytes(), &mut out).unwrap();
        assert_eq!(out, expected.as_bytes());
        assert_eq!(
            jsonrepair_with_options(input, RepairOptions::strict())
                .unwrap_err()
                .kind,
            JsonRepairErrorKind::StrictModeViolation
        );
    }
}

#[test]
fn slash_still_requires_a_separator_and_default_comments_remain_comments() {
    assert_eq!(
        jsonrepair("1 /ab/i").unwrap_err().kind,
        JsonRepairErrorKind::UnexpectedCharacter
    );
    assert_eq!(jsonrepair("1\n// note").unwrap(), "1\n");
    assert_eq!(jsonrepair("1\n/* note */").unwrap(), "1\n");
}
