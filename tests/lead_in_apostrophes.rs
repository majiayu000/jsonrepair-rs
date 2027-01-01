use jsonrepair_rs::{
    jsonrepair, jsonrepair_reader_to_writer_with_options, jsonrepair_with_options,
    JsonRepairErrorKind, RepairOptions,
};
use serde_json::{json, Value};

#[test]
fn preserve_the_entire_lead_in_and_following_object() {
    let nested = json!({"stuff": [{"a": "foo", "blist": [{
        "text": "a\n b c, floof: a\n ... a b (c), floof: \n a", "id": 8
    }]}]});
    for object in [nested, json!({"x": 1})] {
        let body = serde_json::to_string_pretty(&object).unwrap();
        for (lead, position) in [
            ("Here's your JSON:", 5),
            ("Here’s your JSON:", 5),
            ("It's ready:", 3),
            ("I've prepared this:", 2),
        ] {
            for newline in ["\n", "\r\n"] {
                let input = format!("{lead}{newline}{body}");
                let repaired = jsonrepair(&input).unwrap();
                assert_eq!(
                    serde_json::from_str::<Value>(&repaired).unwrap(),
                    json!([lead, object])
                );
                let mut out = Vec::new();
                jsonrepair_reader_to_writer_with_options(
                    input.as_bytes(),
                    &mut out,
                    RepairOptions::default(),
                )
                .unwrap();
                assert_eq!(out, repaired.as_bytes());

                let err = jsonrepair_with_options(&input, RepairOptions::strict()).unwrap_err();
                assert_eq!(err.kind, JsonRepairErrorKind::UnexpectedCharacter);
                assert_eq!(err.position, position);
            }
        }
    }
}

#[test]
fn keep_other_quote_boundaries() {
    for input in [
        "Here's your JSON:",
        "Here's your JSON: {}",
        "Here's your JSON:\n[]",
        "Here's 'hello'\n{}",
    ] {
        assert!(jsonrepair(input).is_err(), "{input:?}");
    }
    for (input, expected) in [
        ("'Ready'\n{}", json!(["Ready", {}])),
        ("Here'\n{}", json!(["Here", {}])),
        (
            "https://example.org/o'neil\n{}",
            json!(["https://example.org/o'neil", {}]),
        ),
        ("['Here's your JSON:',{}]", json!(["Here's your JSON:", {}])),
    ] {
        assert_eq!(
            serde_json::from_str::<Value>(&jsonrepair(input).unwrap()).unwrap(),
            expected
        );
    }
}
