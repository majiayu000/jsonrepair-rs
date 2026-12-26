use jsonrepair_rs::{
    jsonrepair, jsonrepair_reader_to_writer, jsonrepair_to_writer, jsonrepair_with_options,
    RepairOptions,
};
use serde_json::{json, Value};

#[test]
fn redundant_array_separators_preserve_structure() {
    let cases = [
        ("[1,,3]", json!([1, 3])),
        (r#"["a",,"b"]"#, json!(["a", "b"])),
        ("[,,]", json!([])),
        ("[1,,]", json!([1])),
        ("[,1]", json!([1])),
        ("[1,,2,,3]", json!([1, 2, 3])),
        (r#"{"a":[1,,3],"b":4}"#, json!({"a":[1,3],"b":4})),
        (r#"[{"a":1},,{"a":2}]"#, json!([{"a":1},{"a":2}])),
        ("[[1],,[2]]", json!([[1], [2]])),
        ("[1, ,2]", json!([1, 2])),
        ("[1,,,2]", json!([1, 2])),
        (r#"["a,,b",3]"#, json!(["a,,b", 3])),
        ("[[1],3]", json!([[1], 3])),
        ("[1,2,3]", json!([1, 2, 3])),
        ("[1 2 3]", json!([1, 2, 3])),
        ("[1,2,]", json!([1, 2])),
        ("[1,/*comment*/,3]", json!([1, 3])),
        ("[1,null,3]", json!([1, null, 3])),
        (r#"[{"a":[1,,2]},3]"#, json!([{"a":[1,2]},3])),
        ("[true,,false]", json!([true, false])),
        ("[,,,2,,,]", json!([2])),
        ("[1, //comment\n, #other\n,2]", json!([1, 2])),
    ];
    let mut failures = Vec::new();
    for (source, expected) in cases {
        match jsonrepair(source) {
            Ok(out) => match serde_json::from_str::<Value>(&out) {
                Ok(value) if value == expected => {}
                _ => failures.push(format!("{source:?}: {out:?} ≠ {expected}")),
            },
            Err(error) => failures.push(format!("{source:?}: {error}")),
        }
    }
    assert!(
        failures.is_empty(),
        "{} mismatches:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn redundant_commas_preserve_whitespace_and_public_api_contracts() {
    let source = "[1, \t,\n null,, 3, ,]";
    let expected = "[1, \t\n null, 3 ]";
    assert_eq!(jsonrepair(source).unwrap(), expected);
    let mut writer = Vec::new();
    jsonrepair_to_writer(source, &mut writer).unwrap();
    assert_eq!(writer, expected.as_bytes());
    writer.clear();
    jsonrepair_reader_to_writer(source.as_bytes(), &mut writer).unwrap();
    assert_eq!(writer, expected.as_bytes());
    assert!(jsonrepair_with_options(source, RepairOptions::strict()).is_err());

    for source in [r#"["a,,b",3]"#, "[[1],3]", "[1,null,3]", "[1,2,3]"] {
        assert_eq!(jsonrepair(source).unwrap(), source);
        assert_eq!(
            jsonrepair_with_options(source, RepairOptions::strict()).unwrap(),
            source
        );
    }
    for (source, expected) in [
        ("1,2,3", json!([1, 2, 3])),
        ("[1,2]\n[3,4]", json!([[1, 2], [3, 4]])),
    ] {
        assert_eq!(
            serde_json::from_str::<Value>(&jsonrepair(source).unwrap()).unwrap(),
            expected
        );
    }
}

#[cfg(feature = "serde")]
#[test]
fn redundant_commas_in_typed_arrays() {
    let value: Vec<Option<u32>> = jsonrepair_rs::jsonrepair_parse("[1,,null,,3]").unwrap();
    assert_eq!(value, vec![Some(1), None, Some(3)]);
}
