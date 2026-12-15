use jsonrepair_rs::{
    jsonrepair, jsonrepair_reader_to_writer, jsonrepair_with_options, JsonRepairErrorKind,
    JsonRepairStreamError, RepairOptions,
};

#[test]
fn parser_errors_count_a_leading_bom_as_one_original_character() {
    for (input, position, line, column) in [
        ("", 0, 1, 1),
        ("{\"键🦀\":0} ?", 9, 1, 10),
        ("[\n  \"\\uQQQQ\"]", 5, 2, 4),
        ("[\r\n  1,\r\n  \"\\uQQQQ\"]", 12, 3, 4),
    ] {
        let plain = jsonrepair(input).unwrap_err();
        assert_eq!(
            (plain.position, plain.line, plain.column),
            (position, line, column)
        );

        let marked = format!("\u{feff}{input}");
        let error = jsonrepair(&marked).unwrap_err();
        assert_eq!(error.kind, plain.kind);
        assert_eq!(error.message, plain.message);
        assert_eq!(error.position, position + 1);
        assert_eq!(error.line, line);
        assert_eq!(error.column, column + usize::from(line == 1));

        let mut output = Vec::new();
        let stream_error = jsonrepair_reader_to_writer(marked.as_bytes(), &mut output).unwrap_err();
        assert!(matches!(stream_error, JsonRepairStreamError::Repair(e) if e == error));
        assert!(output.is_empty());
    }
}

#[test]
fn bom_does_not_shift_strict_or_input_limit_diagnostics() {
    let input = "\u{feff}{}";
    assert_eq!(jsonrepair(input).unwrap(), "{}");
    let strict = jsonrepair_with_options(input, RepairOptions::strict()).unwrap_err();
    assert_eq!(strict.kind, JsonRepairErrorKind::StrictModeViolation);
    assert_eq!((strict.position, strict.line, strict.column), (0, 1, 1));

    let limited = RepairOptions::new().with_max_input_bytes(input.len() - 1);
    let error = jsonrepair_with_options(input, limited).unwrap_err();
    assert_eq!(error.kind, JsonRepairErrorKind::InputTooLarge);
    assert_eq!((error.position, error.line, error.column), (0, 0, 0));
}

#[test]
fn all_line_endings_have_consistent_parser_and_strict_coordinates() {
    for end in ["\r", "\n", "\r\n"] {
        let prefix = format!("\u{feff}{{\"键🦀\":0}}{end}  ");
        let input = format!("{prefix}?");
        let error = jsonrepair(&input).unwrap_err();
        assert_eq!(error.kind, JsonRepairErrorKind::UnexpectedCharacter);
        assert_eq!(
            (error.position, error.line, error.column),
            (prefix.chars().count(), 2, 3)
        );
        let mut output = Vec::new();
        let streamed = jsonrepair_reader_to_writer(input.as_bytes(), &mut output).unwrap_err();
        assert!(matches!(streamed,JsonRepairStreamError::Repair(e) if e==error));
        assert!(output.is_empty());

        let strict_prefix = format!("{{\"键🦀\":0,{end}  ");
        let broken = format!("{strict_prefix}next:1}}");
        let strict = jsonrepair_with_options(&broken, RepairOptions::strict()).unwrap_err();
        assert_eq!(strict.kind, JsonRepairErrorKind::StrictModeViolation);
        assert_eq!(
            (strict.position, strict.line, strict.column),
            (strict_prefix.chars().count(), 2, 3)
        );
    }
}
