use jsonrepair_rs::{jsonrepair, jsonrepair_with_options, RepairOptions};

#[test]
fn empty_fraction_exponents_keep_their_type_across_record_endings() {
    let numbers = [
        ("1.e3", "1.0e3"),
        ("-2.E-1", "-2.0E-1"),
        ("+3.e+2", "3.0e+2"),
    ];
    for ending in ["\r", "\n", "\r\n"] {
        for (token, repaired) in numbers {
            let input = format!("{token} \t{ending}{{\"x\":2}}");
            let expected = format!("[\n{repaired}, \t{ending}{{\"x\":2}}\n]");
            assert_eq!(jsonrepair(&input).unwrap(), expected);
            assert!(jsonrepair_with_options(&input, RepairOptions::strict()).is_err());
            assert_eq!(
                jsonrepair_with_options(&expected, RepairOptions::strict()).unwrap(),
                expected
            );
        }
    }
}

#[test]
fn horizontal_whitespace_does_not_split_number_like_labels() {
    assert_eq!(jsonrepair("[1.e3 units]").unwrap(), r#"["1.e3 units"]"#);
    assert_eq!(jsonrepair("[-2.E-1\tkg]").unwrap(), r#"["-2.E-1\tkg"]"#);
}
