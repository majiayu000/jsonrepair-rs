use jsonrepair_rs::{jsonrepair, jsonrepair_with_options, JsonRepairErrorKind, RepairOptions};

fn assert_repaired_json(input: &str) {
    let repaired = jsonrepair(input).unwrap_or_else(|err| {
        panic!("repair failed for {input:?}: {err}");
    });

    serde_json::from_str::<serde_json::Value>(&repaired).unwrap_or_else(|err| {
        panic!("invalid repaired JSON for {input:?}: {repaired:?}: {err}");
    });
}

#[test]
fn plus_prefixed_bare_dot_is_rejected() {
    assert!(
        jsonrepair("+.").is_err(),
        "bare plus-prefixed dot must not repair to invalid JSON"
    );
    assert!(
        jsonrepair("[+.]").is_err(),
        "bare plus-prefixed dot in arrays must not repair to invalid JSON"
    );
}

#[test]
fn plus_prefixed_leading_dot_numbers_remain_parseable() {
    assert_repaired_json("+.5");
    assert_repaired_json("[+.5]");
    assert_repaired_json("{value:+.5}");
}

#[test]
fn plus_prefixed_exponent_only_tokens_are_rejected() {
    for input in ["+e", "+e1", "+E", "+e+1", "[+e]", "{v:+e1}"] {
        assert!(
            jsonrepair(input).is_err(),
            "plus-prefixed exponent-only token {input:?} must not repair to invalid JSON"
        );
    }
}

#[test]
fn empty_fraction_before_complete_exponent_keeps_numbers() {
    for (input, expected) in [
        ("1.e3", "1.0e3"),
        ("NumberDecimal(1.e3)", "1.0e3"),
        ("-2.E-3", "-2.0E-3"),
        ("{ratio:+4.e+05}", r#"{"ratio":4.0e+05}"#),
        ("[0.e0,1.e+3,-0.E-2]", "[0.0e0,1.0e+3,-0.0E-2]"),
        ("1.e3\n-2.E-3", "[\n1.0e3,\n-2.0E-3\n]"),
        ("[1.e3 /* note */ ,2.]", "[1.0e3  ,2.0]"),
    ] {
        let repaired = jsonrepair(input).unwrap();
        assert_eq!(repaired, expected, "{input:?}");
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap();
        assert_eq!(
            jsonrepair_with_options(input, RepairOptions::strict())
                .unwrap_err()
                .kind,
            JsonRepairErrorKind::StrictModeViolation,
        );
        assert_eq!(
            jsonrepair_with_options(&repaired, RepairOptions::strict()).unwrap(),
            repaired
        );
    }
}

#[test]
fn empty_fraction_does_not_coerce_lookalikes() {
    for input in [
        "1.e",
        "1.E-",
        "1.exp",
        ".e3",
        "01.e3",
        "-01.E-3",
        "1.e3.4",
        "1.e3kg",
        "1.e3 units",
        "1.e3)",
        "1.e3:42",
    ] {
        assert_eq!(jsonrepair(input).unwrap(), format!("\"{input}\""));
    }
    for input in ["1.e+", "+-1.e3", "+1.e", "+1.e3kg"] {
        assert!(jsonrepair(input).is_err(), "{input:?}");
    }
    let quoted = r#"["1.e3","-2.E-3","1.e+3"]"#;
    assert_eq!(jsonrepair(quoted).unwrap(), quoted);
    assert_eq!(
        jsonrepair_with_options(
            "1.e3//tag",
            RepairOptions::default().with_preserve_comment_markers(true)
        )
        .unwrap(),
        r#""1.e3//tag""#,
    );
}
