use jsonrepair_rs::{
    jsonrepair, jsonrepair_reader_to_writer_with_options, jsonrepair_with_options,
    JsonRepairStreamError, RepairOptions,
};

#[test]
fn preserves_listing_title_and_complete_siblings() {
    for (raw, expected) in [
        (
            r#"{"titre":""Analyste": équipe produit","competences":["SQL"],"savoirEtre":[],"motsCles":["données"]}"#,
            r#"{"titre":"\"Analyste\": équipe produit","competences":["SQL"],"savoirEtre":[],"motsCles":["données"]}"#,
        ),
        (
            r#"{"title":""Engineer": product engineering","skills":["SQL","Rust"],"soft_skills":[],"keywords":["design"]}"#,
            r#"{"title":"\"Engineer\": product engineering","skills":["SQL","Rust"],"soft_skills":[],"keywords":["design"]}"#,
        ),
        (
            r#"{"outer":{"title":""News": City responds","rank":7,"next":"fresh","items":[]},"after":"intact"}"#,
            r#"{"outer":{"title":"\"News\": City responds","rank":7,"next":"fresh","items":[]},"after":"intact"}"#,
        ),
    ] {
        assert_eq!(jsonrepair(raw).unwrap(), expected);
        assert_eq!(jsonrepair(expected).unwrap(), expected);
        let mut out = Vec::new();
        jsonrepair_reader_to_writer_with_options(
            raw.as_bytes(),
            &mut out,
            RepairOptions::default(),
        )
        .unwrap();
        assert_eq!(out, expected.as_bytes());
        let error = jsonrepair_with_options(raw, RepairOptions::strict()).unwrap_err();
        out.clear();
        match jsonrepair_reader_to_writer_with_options(
            raw.as_bytes(),
            &mut out,
            RepairOptions::strict(),
        ) {
            Err(JsonRepairStreamError::Repair(e)) => assert_eq!(e, error),
            other => panic!("expected strict error, got {other:?}"),
        }
        assert!(out.is_empty());
    }
}

#[test]
fn retains_the_conservative_boundary() {
    for raw in [
        r#"{"title":""Assistant": documentation","skills":[]}"#,
        r#"{"title":""News": true story","skills":[]}"#,
        r#"{"title":""News": City responds","skills":["SQL",]}"#,
        r#"{"title":""News": City responds","skills":["SQL" "Rust"]}"#,
        r#"{"title":""News": City responds","skills":["SQL"],}"#,
        r#"{"title":""News": City responds","skills":["SQL"]"#,
        r#"{"title":""News": City responds","skills":["SQL"],"next"}"#,
        r#"{"title":""News": City responds","skills":[["SQL"]]}"#,
        r#"{"title":""News": City responds","skills":[{"name":"SQL"}]}"#,
        r#"{"title":""News": City responds","skills":["SQL"],"next":"unfinished}"#,
    ] {
        assert!(jsonrepair(raw).is_err(), "{raw}");
    }
    for raw in [
        r#"{"title":"","News":"City responds","skills":["SQL"]}"#,
        r#"{"title":"\"News\": City responds","skills":["SQL"]}"#,
    ] {
        assert_eq!(jsonrepair(raw).unwrap(), raw);
    }
}

#[test]
fn bounds_only_the_extended_lookahead() {
    let raw_prefix = r#"{"title":""News": City responds","#;
    let good_prefix = r#"{"title":"\"News\": City responds","#;
    let array_suffix = |n| format!(r#""items":["{}"]}}"#, "x".repeat(n));
    let within = 8192 - array_suffix(0).len();
    let suffix = array_suffix(within);
    assert_eq!(
        jsonrepair(&format!("{raw_prefix}{suffix}")).unwrap(),
        format!("{good_prefix}{suffix}")
    );
    assert!(jsonrepair(&format!("{raw_prefix}{}", array_suffix(within + 1))).is_err());

    // Single final scalar already worked before this extension.
    let suffix = format!(r#""item":"{}"}}"#, "x".repeat(9000));
    assert_eq!(
        jsonrepair(&format!("{raw_prefix}{suffix}")).unwrap(),
        format!("{good_prefix}{suffix}")
    );
}
