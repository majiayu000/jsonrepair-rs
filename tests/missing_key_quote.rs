use jsonrepair_rs::{
    jsonrepair, jsonrepair_reader_to_writer, jsonrepair_with_options, RepairOptions,
};

#[test]
fn closes_only_the_missing_key_quotes_before_literals() {
    for (input, expected) in [
        (
            r#"{"note":"草莓", "row_id: null, "visible: false}"#,
            r#"{"note":"草莓", "row_id": null, "visible": false}"#,
        ),
        (r#"{"a: null, "b: false}"#, r#"{"a": null, "b": false}"#),
        (r#"{"a: null, "b": false}"#, r#"{"a": null, "b": false}"#),
        (r#"{"a": null, "b: false}"#, r#"{"a": null, "b": false}"#),
        (r#"{"a: null, "b: true}"#, r#"{"a": null, "b": true}"#),
        (
            r#"{"a: null, "b: false, "c": 42}"#,
            r#"{"a": null, "b": false, "c": 42}"#,
        ),
        (
            r#"{"名":{"a: null, "b: false}}"#,
            r#"{"名":{"a": null, "b": false}}"#,
        ),
        (
            r#"{"_x2:true , "k:v":[1,2]}"#,
            r#"{"_x2":true , "k:v":[1,2]}"#,
        ),
    ] {
        assert!(jsonrepair_with_options(input, RepairOptions::strict()).is_err());
        assert_eq!(jsonrepair(input).unwrap(), expected);
        assert_eq!(jsonrepair(expected).unwrap(), expected);
        let mut out = Vec::new();
        jsonrepair_reader_to_writer(input.as_bytes(), &mut out).unwrap();
        assert_eq!(out, expected.as_bytes());
    }
}

#[test]
fn preserves_literal_text_in_complete_keys_and_values() {
    for input in [
        r#"{"a: null":false}"#,
        r#"{"a: null, ": false}"#,
        r#"{"a: null, \"b: false": 1}"#,
        r#"{"a: null, b: false": true}"#,
        r#"{"a: true}":42}"#,
        r#"{"https://example.test": false}"#,
        r#"{"a": "x: null, \"b: false"}"#,
    ] {
        assert_eq!(jsonrepair(input).unwrap(), input);
        assert_eq!(
            jsonrepair_with_options(input, RepairOptions::strict()).unwrap(),
            input
        );
    }
}

#[test]
fn refuses_ambiguous_keys_literals_and_incomplete_tails() {
    for input in [
        r#"{"a: false", "b": true}"#,
        r#"{"two words: null}"#,
        r#"{"9x: false}"#,
        r#"{"名: false}"#,
        r#"{"a: nullish}"#,
        r#"{"a: true0}"#,
        r#"{"a: false!}"#,
        r#"{"a: True}"#,
        r#"{"a: 1}"#,
        r#"{"a: null, b: false}"#,
        r#"{"a: false,}"#,
        r#"{"a: null, "b": 1"#,
        r#"{"a: null, "b": }"#,
    ] {
        assert!(jsonrepair(input).is_err(), "{input}");
    }
}

#[test]
fn keeps_array_fields_under_their_original_names() {
    for ws in ["", " ", "\n  ", "\r\n\t"] {
        let expected = format!(
            r#"{{"translation":"译文","breakdown":{ws}[{{"children":{ws}[{{"original":"If X, Y."}}]}}],"ok":true}}"#
        );
        for keys in [
            &["breakdown"][..],
            &["children"],
            &["breakdown", "children"],
        ] {
            let mut input = expected.clone();
            for key in keys {
                input = input.replace(&format!("{key}\":"), &format!("{key}:"));
            }
            assert!(jsonrepair_with_options(&input, RepairOptions::strict()).is_err());
            assert_eq!(jsonrepair(&input).unwrap(), expected);
            assert_eq!(jsonrepair(&expected).unwrap(), expected);
            let mut out = Vec::new();
            jsonrepair_reader_to_writer(input.as_bytes(), &mut out).unwrap();
            assert_eq!(out, expected.as_bytes());
        }
    }
}

#[test]
fn distinguishes_closed_colon_keys_and_ambiguous_prefixes() {
    for (input, expected) in [
        (r#"{"a:":[1]}"#, r#"{"a:":[1]}"#),
        (r#"{"a:" [1]}"#, r#"{"a:": [1]}"#),
        (r#"{"a: [1]" [2]}"#, r#"{"a: [1]": [2]}"#),
        (r#"{"two words: [1]}"#, r#"{"two words:": [1]}"#),
        (r#"{"0k: []}"#, r#"{"0k:": []}"#),
        (r#"{"k:: []}"#, r#"{"k::": []}"#),
        (r#"{"k: [1}"#, r#"{"k:": [1]}"#),
    ] {
        assert_eq!(jsonrepair(input).unwrap(), expected);
    }
}

#[test]
fn distinguishes_real_array_closers_from_comment_text() {
    for (input, expected) in [
        (r#"{"children: [1] /*x*/}"#, r#"{"children": [1] }"#),
        ("{\"children: [1] //x\n}", "{\"children\": [1] \n}"),
        ("{\"children: [1] #x\n}", "{\"children\": [1] \n}"),
        (r#"{"children: [1] /* ] */}"#, r#"{"children": [1] }"#),
        (r#"{"children: [1 /* ] */}"#, r#"{"children:": [1] }"#),
        ("{\"children: [1 // ]\n}", "{\"children:\": [1] \n}"),
        ("{\"children: [1 # ]\n}", "{\"children:\": [1] \n}"),
        (r#"{"children: [[1] /* ] */}"#, r#"{"children:": [[1]] }"#),
        (
            r#"{"children: [[1] /*x*/] /*tail*/}"#,
            r#"{"children": [[1] ] }"#,
        ),
        (r#"{"children:" [1] /*x*/}"#, r#"{"children:": [1] }"#),
        (r#"{"children:":[1] /*x*/}"#, r#"{"children:":[1] }"#),
        (
            r#"{"children: [1]" [2] /*x*/}"#,
            r#"{"children: [1]": [2] }"#,
        ),
    ] {
        assert_eq!(jsonrepair(input).unwrap(), expected, "{input}");
        let mut out = Vec::new();
        jsonrepair_reader_to_writer(input.as_bytes(), &mut out).unwrap();
        assert_eq!(out, expected.as_bytes());
        assert_eq!(jsonrepair(expected).unwrap(), expected);
        assert!(jsonrepair_with_options(input, RepairOptions::strict()).is_err());
    }
}
