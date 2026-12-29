#![cfg(feature = "serde")]

use jsonrepair_rs::{
    jsonrepair_parse, jsonrepair_parse_with_options, jsonrepair_value,
    jsonrepair_value_with_options, jsonrepair_value_with_schema, JsonRepairErrorKind,
    JsonRepairParseError, RepairOptions,
};
use serde_json::json;

#[test]
fn repairs_and_returns_value() {
    let value = jsonrepair_value("{name: 'Ada', active: True, attempts: [1,2,],}").unwrap();

    assert_eq!(value["name"], "Ada");
    assert_eq!(value["active"], true);
    assert_eq!(value["attempts"][1], 2);
}

#[derive(Debug, serde::Deserialize, PartialEq)]
struct User {
    name: String,
    active: bool,
}

#[test]
fn repairs_and_deserializes_target_type() {
    let user: User = jsonrepair_parse("{name: 'Ada', active: True}").unwrap();

    assert_eq!(
        user,
        User {
            name: "Ada".to_string(),
            active: true,
        }
    );
}

#[test]
fn preserves_repair_errors() {
    let err = jsonrepair_value(r#""\u00""#).unwrap_err();

    assert!(matches!(err, JsonRepairParseError::Repair(_)));
}

#[test]
fn strict_options_apply_to_serde_helpers() {
    let value = jsonrepair_value_with_options(
        r#"{"name": "Ada", "active": true}"#,
        RepairOptions::strict(),
    )
    .unwrap();
    assert_eq!(value["name"], "Ada");

    let err = jsonrepair_parse_with_options::<User>(
        "{name: 'Ada', active: True}",
        RepairOptions::strict(),
    )
    .unwrap_err();

    assert!(matches!(
        err,
        JsonRepairParseError::Repair(repair_err)
            if repair_err.kind == JsonRepairErrorKind::StrictModeViolation
    ));
}

#[test]
fn corrects_nested_tool_arguments_from_valid_json() {
    let schema = json!({
        "type": "object",
        "properties": {
            "count": { "type": "integer" },
            "active": { "type": "boolean" },
            "ratio": { "type": "number" },
            "tags": { "type": "array", "items": { "type": "string", "enum": ["Rust", "Go"] } },
            "nested": { "type": "object", "properties": { "level": { "type": "integer" } } }
        }
    });
    let input = r#"{"count":"5","active":"TRUE","ratio":"1.25","tags":"rust","nested":{"level":"2"},"extra":"4"}"#;

    let corrected = jsonrepair_value_with_schema(input, &schema).unwrap();

    assert_eq!(
        corrected,
        json!({
            "count": 5,
            "active": true,
            "ratio": 1.25,
            "tags": ["Rust"],
            "nested": { "level": 2 },
            "extra": "4"
        })
    );
}

#[test]
fn leaves_ambiguous_or_invalid_values_unchanged() {
    let schema = json!({
        "type": "object",
        "properties": {
            "count": { "type": "integer" },
            "active": { "type": "boolean" },
            "choice": { "type": "string", "enum": ["Foo", "fOO"] },
            "tags": { "type": "array", "items": { "type": "string" } }
        }
    });
    let input = r#"{"count":"5.5","active":"yes","choice":"FOO","tags":null}"#;

    assert_eq!(
        jsonrepair_value_with_schema(input, &schema).unwrap(),
        serde_json::from_str::<serde_json::Value>(input).unwrap()
    );
}

#[test]
fn repairs_syntax_then_corrects_each_array_item() {
    let schema = json!({
        "type": "array",
        "items": { "type": "object", "properties": { "count": { "type": "integer" } } }
    });

    assert_eq!(
        jsonrepair_value_with_schema("[{count: '1'}, {count: '2',}]", &schema).unwrap(),
        json!([{ "count": 1 }, { "count": 2 }])
    );
}

#[test]
fn schema_correction_preserves_repair_errors() {
    let err = jsonrepair_value_with_schema(r#""\u00""#, &json!({ "type": "string" })).unwrap_err();

    assert!(matches!(err, JsonRepairParseError::Repair(_)));
}

fn retains_large_decimals() -> bool {
    let parsed: serde_json::Number = "18446744073709551617".parse().unwrap();
    parsed.as_u128() == Some(18446744073709551617)
}

// In a downstream build with arbitrary_precision the expected JSON number is
// the input decimal itself, not the result of rounding through a host float.
fn expected_number(text: &str, default_storage: serde_json::Value) -> serde_json::Value {
    if retains_large_decimals() {
        serde_json::from_str(text).unwrap()
    } else {
        default_storage
    }
}

#[test]
fn schema_number_corrects_large_integer_only_when_exact() {
    let text = "18446744073709551617";
    let input = json!({ "n": text }).to_string();
    let schema = json!({ "properties": { "n": { "type": "number" } } });

    assert_eq!(
        jsonrepair_value_with_schema(&input, &schema).unwrap(),
        json!({ "n": expected_number(text, json!(text)) })
    );
}

#[test]
fn schema_number_corrects_thirty_digit_integer_only_when_exact() {
    let text = "999999999999999999999999999999";
    let input = json!({ "n": text }).to_string();
    let schema = json!({ "properties": { "n": { "type": "number" } } });

    assert_eq!(
        jsonrepair_value_with_schema(&input, &schema).unwrap(),
        json!({ "n": expected_number(text, json!(text)) })
    );
}

#[test]
fn schema_number_corrects_other_decimals_only_when_exact() {
    for text in [
        "-9223372036854775809",
        "18446744073709551617.0",
        "1.8446744073709551617e19",
        "1.8446744073709552e19",
        "0.10000000000000001",
        "1e-400",
        "1e400",
        "1e9223372036854775808",
        "-1E+999999999999999999999999999999",
        "1e-9223372036854775809",
        "-1e-999999999999999999999999999999",
    ] {
        let input = json!(text).to_string();
        assert_eq!(
            jsonrepair_value_with_schema(&input, &json!({ "type": "number" })).unwrap(),
            expected_number(text, json!(text)),
            "wrong representation for {text}"
        );
    }
}

#[test]
fn schema_number_corrects_retained_decimals() {
    if !retains_large_decimals() {
        return;
    }

    for text in [
        "18446744073709551617",
        "999999999999999999999999999999",
        "-9223372036854775809",
        "18446744073709551617.0",
        "1.8446744073709551617e19",
        "1.8446744073709552e19",
        "0.10000000000000001",
        "1e-400",
        "1e400",
        "1e9223372036854775808",
        "1e+9223372036854775808",
        "1E9223372036854775808",
        "1e-9223372036854775809",
        "1.2500e+999999999999999999999999999999",
        "125E-999999999999999999999999999999",
    ] {
        assert_eq!(
            jsonrepair_value_with_schema(&json!(text).to_string(), &json!({ "type": "number" }))
                .unwrap(),
            serde_json::from_str::<serde_json::Value>(text).unwrap(),
            "must convert retained decimal {text}"
        );
    }
}

#[test]
fn schema_number_corrects_exact_and_ordinary_decimal_strings() {
    for (text, expected) in [
        ("18446744073709551615", json!(u64::MAX)),
        ("-9223372036854775808", json!(i64::MIN)),
        ("18446744073709551616", json!(18446744073709551616.0_f64)),
        (
            "1.8446744073709551616e19",
            json!(18446744073709551616.0_f64),
        ),
        ("0.1", json!(0.1)),
        ("0.1000", json!(0.1)),
        ("1.25", json!(1.25)),
        ("1.2500e+0", json!(1.25)),
        ("125e-2", json!(1.25)),
        ("1e3", json!(1000.0)),
        ("-0.0", json!(-0.0)),
    ] {
        let input = json!(text).to_string();
        assert_eq!(
            jsonrepair_value_with_schema(&input, &json!({ "type": "number" })).unwrap(),
            expected_number(text, expected),
            "must convert {text}"
        );
    }
}

#[test]
fn schema_number_corrects_zero_with_unbounded_exponents() {
    for text in [
        "0e9223372036854775808",
        "-0e9223372036854775808",
        "0E+9223372036854775808",
        "-0.000E+999999999999999999999999999999",
        "0.000e-9223372036854775809",
        "-0e-999999999999999999999999999999",
    ] {
        let expected: serde_json::Number = text.parse().unwrap();
        assert_eq!(expected.as_f64(), Some(0.0), "must parse zero {text}");
        assert_eq!(
            jsonrepair_value_with_schema(&json!(text).to_string(), &json!({ "type": "number" }))
                .unwrap(),
            serde_json::Value::Number(expected),
            "must convert exact zero {text}"
        );
    }
}

#[test]
fn schema_numeric_correction_respects_nested_number_and_integer_storage() {
    let input = r#"{"numbers":["18446744073709551617","999999999999999999999999999999"],"integers":["18446744073709551617","999999999999999999999999999999"]}"#;
    let schema = json!({
        "properties": {
            "numbers": { "items": { "type": "number" } },
            "integers": { "items": { "type": "integer" } }
        }
    });

    let mut expected = serde_json::from_str::<serde_json::Value>(input).unwrap();
    for cell in expected["numbers"].as_array_mut().unwrap() {
        *cell = expected_number(cell.as_str().unwrap(), cell.clone());
    }

    assert_eq!(
        jsonrepair_value_with_schema(input, &schema).unwrap(),
        expected
    );
}
