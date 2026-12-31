use jsonrepair_rs::jsonrepair;

fn ok(input: &str, expected: &str) {
    let result = jsonrepair(input).unwrap_or_else(|e| panic!("repair failed for {input:?}: {e}"));
    assert_eq!(result, expected, "input: {input:?}");
}

// An unescaped quoted phrase that ends right at the end of a value must stay
// inside the value instead of becoming a new key or array element.

#[test]
fn embedded_quotes_at_value_end_in_object() {
    ok(
        r#"{"text":"跟进"25年12月""}"#,
        r#"{"text":"跟进\"25年12月\""}"#,
    );
    ok(
        r#"{"text":"跟进"25年12月"", "b":1}"#,
        r#"{"text":"跟进\"25年12月\"", "b":1}"#,
    );
    ok(r#"{"a":"he said "hi""}"#, r#"{"a":"he said \"hi\""}"#);
}

#[test]
fn embedded_quotes_at_value_end_in_array() {
    ok(r#"["a "quote""]"#, r#"["a \"quote\""]"#);
    ok(r#"["a "quote"", "b"]"#, r#"["a \"quote\"", "b"]"#);
    ok(r#"["x"y""]"#, r#"["x\"y\""]"#);
}

#[test]
fn embedded_quote_followed_by_digits_that_are_not_a_number() {
    ok(r#"{"a":"v"2b c"}"#, r#"{"a":"v\"2b c"}"#);
}

#[test]
fn quote_boundaries_that_still_end_the_string() {
    // A real number after the quote is the next value.
    ok(r#"["a"2]"#, r#"["a",2]"#);
    ok(r#"["a"2.5e3, 1]"#, r#"["a",2.5e3, 1]"#);
    ok(r#"{"a"1}"#, r#"{"a":1}"#);
    ok(r#"["a"2 true,"b"]"#, r#"["a",2, true,"b"]"#);
    ok(r#"["a"2+Infinity,"b"]"#, r#"["a",2,null,"b"]"#);
    ok(r#"["a"2e+5 ,1]"#, r#"["a",2e+5 ,1]"#);
    // Keys keep their own recovery: the value-end rule does not apply.
    ok(r#"{"a"b"","z":1}"#, r#"{"a\"b":"","z":1}"#);
    // Adjacent strings and empty strings keep their meaning.
    ok(r#"["a""b"]"#, r#"["a","b"]"#);
    ok(r#"["a",""]"#, r#"["a",""]"#);
    ok(r#"["a" ""]"#, r#"["a", ""]"#);
    // A balanced embedded phrase in the middle is unchanged.
    ok(r#"{"a":"x "y" z"}"#, r#"{"a":"x \"y\" z"}"#);
}

#[test]
fn numeric_phrases_at_value_end_are_not_new_fields() {
    ok(
        r#"{"note":"order "123"","count":2}"#,
        r#"{"note":"order \"123\"","count":2}"#,
    );
    ok(r#"["版本"3.14"","ok"]"#, r#"["版本\"3.14\"","ok"]"#);
    ok(r#"{"label":"値"1e+2""}"#, r#"{"label":"値\"1e+2\""}"#);
    // An actual adjacent number, a key and a separated empty string stay distinct.
    ok(r#"["a"2,"b"]"#, r#"["a",2,"b"]"#);
    ok(r#"["a"2 ""]"#, r#"["a",2, ""]"#);
    ok(r#"{"a"1}"#, r#"{"a":1}"#);
    let clean = r#"{"note":"order \"123\"","count":2}"#;
    assert_eq!(
        jsonrepair_rs::jsonrepair_with_options(clean, jsonrepair_rs::RepairOptions::strict())
            .unwrap(),
        clean
    );
}

#[test]
fn parenthesized_feet_and_inches_in_object_values() {
    use jsonrepair_rs::{jsonrepair_with_options, RepairOptions};

    for (input, expected) in [
        (r#"{ "height": "(5'3")" }"#, r#"{ "height": "(5'3\")" }"#),
        (
            r#"{"a":2,"尺寸":"(16'11")" ,"next":"ok"}"#,
            r#"{"a":2,"尺寸":"(16'11\")" ,"next":"ok"}"#,
        ),
        (
            r#"[{"x":"(5'0")","y":"(6'1")"}]"#,
            r#"[{"x":"(5'0\")","y":"(6'1\")"}]"#,
        ),
    ] {
        ok(input, expected);
        ok(expected, expected);
        assert!(jsonrepair_with_options(input, RepairOptions::strict()).is_err());
        assert_eq!(
            jsonrepair_with_options(expected, RepairOptions::strict()).unwrap(),
            expected
        );
    }
}

#[test]
fn inch_mark_requires_a_complete_object_value() {
    ok(r#"cb("5'3")"#, r#""5'3""#);
    ok(r#"{"x":"(5′3″)"}"#, r#"{"x":"(5′3″)"}"#);
    for input in [
        r#"{"x":"53""}"#,
        r#"{"x":"(53")"}"#,
        r#"{"x":"('3")"}"#,
        r#"{"x":"(5'")"}"#,
        r#"{"x":"note (5'3")"}"#,
        r#"{"x":"(5'3") more"}"#,
        r#"{"x":"(5'3"/* gap */)"}"#,
    ] {
        assert!(jsonrepair(input).is_err(), "{input:?}");
    }
}
