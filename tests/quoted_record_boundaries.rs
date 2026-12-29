use jsonrepair_rs::{jsonrepair, jsonrepair_with_options, RepairOptions};

#[test]
fn quoted_root_records_recognize_all_line_endings() {
    for end in ["\r", "\n", "\r\n"] {
        for (next, repaired) in [("true", "true"), ("None", "null"), ("label", "\"label\"")] {
            for trivia in ["", " \t", " // ignored", " # ignored"] {
                let kept = trivia.split(['/', '#']).next().unwrap();
                let input = format!("\"alpha\"{trivia}{end}{next}");
                let expected = format!("[\n\"alpha\",{kept}{end}{repaired}\n]");
                assert_eq!(jsonrepair(&input).unwrap(), expected, "{input:?}");
            }
        }
    }
}

#[test]
fn quoted_carriage_return_content_and_valid_json_are_preserved() {
    assert_eq!(jsonrepair("\"alpha\rbeta\"").unwrap(), r#""alpha\rbeta""#);
    for valid in ["\"alpha\"\r", "[\"alpha\"\r,\rtrue]", "{\"key\"\r:\r0}"] {
        assert_eq!(
            jsonrepair_with_options(valid, RepairOptions::strict()).unwrap(),
            valid
        );
    }
}
