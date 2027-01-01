use jsonrepair_rs::{jsonrepair, jsonrepair_with_options, JsonRepairErrorKind, RepairOptions};

#[test]
fn a_keyword_prefix_does_not_split_an_unquoted_label() {
    for (input, expected) in [
        (
            "[false-positive, true-positive, true, false]",
            r#"["false-positive", "true-positive", true, false]"#,
        ),
        ("NaN.csv", r#""NaN.csv""#),
        (
            "{file:None.txt,contact:null@example.org,ok:True}",
            r#"{"file":"None.txt","contact":"null@example.org","ok":true}"#,
        ),
        (
            "callback(Infinity-分类,undefined.js)",
            r#"["Infinity-分类","undefined.js"]"#,
        ),
        (
            "[null-NaNometer,TRUE-Infinity.csv,False.test/* note */]",
            r#"["null-NaNometer","TRUE-Infinity.csv","False.test"]"#,
        ),
    ] {
        let repaired = jsonrepair(input).unwrap();
        assert_eq!(repaired, expected, "{input:?}");
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap();
        assert_eq!(
            jsonrepair_with_options(input, RepairOptions::strict())
                .unwrap_err()
                .kind,
            JsonRepairErrorKind::StrictModeViolation
        );
        assert_eq!(
            jsonrepair_with_options(&repaired, RepairOptions::strict()).unwrap(),
            repaired
        );
    }
}

#[test]
fn keyword_neighbors_still_start_separate_values() {
    for (input, expected) in [
        ("[true-1,false.5]", "[true,-1,false,0.5]"),
        ("[true-NaN,null-InFiNiTy]", "[true,null,null,null]"),
        ("[True+Infinity,False+NaN]", "[true,null,false,null]"),
        (r#"[True"tag",None 2]"#, r#"[true,"tag",null, 2]"#),
        ("[true/* note */,false]", "[true,false]"),
    ] {
        assert_eq!(jsonrepair(input).unwrap(), expected, "{input:?}");
    }
}

#[test]
fn preserved_slashes_stay_with_keyword_prefixed_labels() {
    let options = RepairOptions::new().with_preserve_comment_markers(true);
    for (input, expected) in [
        ("[true//docs]", r#"["true//docs"]"#),
        ("[false/*old*/,null]", r#"["false/*old*/",null]"#),
        ("{path:None/archive}", r#"{"path":"None/archive"}"#),
        ("callback(NaN/raw,2)", r#"["NaN/raw",2]"#),
        ("[true,/a,b/g]", r#"[true,"/a,b/g"]"#),
        ("[false,true,null]", "[false,true,null]"),
    ] {
        let repaired = jsonrepair_with_options(input, options).unwrap();
        assert_eq!(repaired, expected, "{input:?}");
        assert_eq!(
            jsonrepair_with_options(&repaired, RepairOptions::strict()).unwrap(),
            repaired
        );
    }
    assert_eq!(jsonrepair("[false/*old*/,null]").unwrap(), "[false,null]");
    assert_eq!(
        jsonrepair("[true//docs\n,false]").unwrap(),
        "[true\n,false]"
    );
}

#[test]
fn preserved_slashes_stay_with_signed_nonfinite_labels() {
    let options = RepairOptions::new().with_preserve_comment_markers(true);
    for (input, expected) in [
        ("-Infinity/raw", r#""-Infinity/raw""#),
        ("[-NaN/raw,2]", r#"["-NaN/raw",2]"#),
        (
            "{value:-Infinity/*note*/,next:2}",
            r#"{"value":"-Infinity/*note*/","next":2}"#,
        ),
        ("[true-NaN/raw,2]", r#"["true-NaN/raw",2]"#),
        ("callback(-Infinity/raw,2)", r#"["-Infinity/raw",2]"#),
    ] {
        let repaired = jsonrepair_with_options(input, options).unwrap();
        assert_eq!(repaired, expected, "{input:?}");
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap();
        assert_eq!(
            jsonrepair_with_options(&repaired, RepairOptions::strict()).unwrap(),
            repaired
        );
    }
}

#[test]
fn signed_nonfinite_tokens_keep_their_existing_boundaries() {
    let options = RepairOptions::new().with_preserve_comment_markers(true);
    assert_eq!(
        jsonrepair_with_options("[-NaN,-Infinity,true-NaN]", options).unwrap(),
        "[null,null,true,null]"
    );
    assert_eq!(jsonrepair("[-NaN/*note*/,2]").unwrap(), "[null,2]");
}
