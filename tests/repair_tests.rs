use jsonrepair_rs::{jsonrepair, jsonrepair_with_options, RepairOptions};

// ── Helpers ──────────────────────────────────────────────────

const DEFAULT_STACK_TEST_STACK_SIZE: usize = 2 * 1024 * 1024;

fn ok(input: &str, expected: &str) {
    let result = jsonrepair(input).unwrap_or_else(|e| panic!("repair failed for {input:?}: {e}"));
    assert_eq!(result, expected, "input: {input:?}");
}

fn err(input: &str) {
    assert!(
        jsonrepair(input).is_err(),
        "expected error for {input:?}, got: {:?}",
        jsonrepair(input)
    );
}

fn err_exact(input: &str, message: &str, position: usize) {
    let err = jsonrepair(input).expect_err(&format!("expected precise error for {input:?}"));
    assert_eq!(err.message, message, "input: {input:?}");
    assert_eq!(err.position, position, "input: {input:?}");
    assert!(err.line > 0, "expected line info for {input:?}");
    assert!(err.column > 0, "expected column info for {input:?}");
}

fn run_with_default_stack<F>(f: F)
where
    F: FnOnce() + Send + 'static,
{
    let handle = std::thread::Builder::new()
        .name("default-stack-regression".to_string())
        .stack_size(DEFAULT_STACK_TEST_STACK_SIZE)
        .spawn(f)
        .unwrap_or_else(|e| panic!("failed to spawn default-stack test thread: {e}"));

    if let Err(payload) = handle.join() {
        std::panic::resume_unwind(payload);
    }
}

fn run_depth_regression(name: &str, f: impl FnOnce() + Send + 'static) {
    const CHILD_TEST: &str = "JSONREPAIR_DEPTH_SUBPROCESS";
    if std::env::var(CHILD_TEST).as_deref() == Ok(name) {
        run_with_default_stack(f);
        return;
    }

    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(CHILD_TEST, name)
        .output()
        .expect("run depth regression subprocess");
    assert!(
        output.status.success(),
        "depth regression exited with {}\nstdout: {}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

// ── 1. Valid JSON (pass-through, whitespace preserved) ───────

#[test]
fn valid_object() {
    ok(r#"{"a":2}"#, r#"{"a":2}"#);
}

#[test]
fn valid_object_with_spaces() {
    ok(r#"{"a": 2}"#, r#"{"a": 2}"#);
}

#[test]
fn valid_array() {
    ok("[1,2,3]", "[1,2,3]");
}

#[test]
fn valid_array_with_spaces() {
    ok("[ 1 , 2 , 3 ]", "[ 1 , 2 , 3 ]");
}

#[test]
fn valid_string() {
    ok(r#""hello""#, r#""hello""#);
}

#[test]
fn valid_number() {
    ok("42", "42");
}

#[test]
fn valid_negative_float() {
    ok("-3.14", "-3.14");
}

#[test]
fn valid_keywords() {
    ok("true", "true");
    ok("false", "false");
    ok("null", "null");
}

#[test]
fn valid_nested() {
    ok(
        r#"{"a":[1,{"b":true}],"c":null}"#,
        r#"{"a":[1,{"b":true}],"c":null}"#,
    );
}

#[test]
fn valid_empty_object_with_spaces() {
    ok("{  }", "{  }");
}

// ── 2. Quote repairs (whitespace preserved) ──────────────────

#[test]
fn single_quotes_to_double() {
    ok("{'name': 'John'}", r#"{"name": "John"}"#);
}

#[test]
fn single_quotes_value() {
    ok("'hello'", r#""hello""#);
}

#[test]
fn preserves_apostrophe_inside_single_quoted_string() {
    ok(r#"{"a": 'it's'}"#, r#"{"a": "it's"}"#);
}

#[test]
fn curly_double_quotes() {
    ok("\u{201C}hello\u{201D}", r#""hello""#);
}

#[test]
fn curly_single_quotes() {
    ok("\u{2018}hello\u{2019}", r#""hello""#);
}

#[test]
fn backtick_quotes() {
    ok("`hello`", r#""hello""#);
}

#[test]
fn unquoted_keys() {
    ok(r#"{name: "John"}"#, r#"{"name": "John"}"#);
}

// ── 3. String repairs ────────────────────────────────────────

#[test]
fn escape_unescaped_newline_in_string() {
    ok("\"hello\nworld\"", r#""hello\nworld""#);
}

#[test]
fn escape_unescaped_tab_in_string() {
    ok("\"hello\tworld\"", r#""hello\tworld""#);
}

#[test]
fn invalid_escape_sequence() {
    ok(r#""hello\a""#, r#""helloa""#);
}

#[test]
fn string_concatenation() {
    ok(r#""hello" + " " + "world""#, r#""hello world""#);
}

#[test]
fn incomplete_unicode_escape() {
    err(r#""\u00""#);
}

// ── 4. Missing commas (whitespace preserved) ─────────────────

#[test]
fn missing_comma_between_object_properties() {
    ok(r#"{"a": 1 "b": 2}"#, r#"{"a": 1, "b": 2}"#);
}

#[test]
fn missing_comma_between_array_elements() {
    ok("[1 2 3]", "[1, 2, 3]");
}

// ── 5. Trailing commas (comma removed, whitespace preserved) ─

#[test]
fn trailing_comma_in_object() {
    ok(r#"{"a": 1, "b": 2,}"#, r#"{"a": 1, "b": 2}"#);
}

#[test]
fn trailing_comma_in_array() {
    ok("[1, 2, 3,]", "[1, 2, 3]");
}

// ── 6. Leading commas ────────────────────────────────────────

#[test]
fn leading_comma_in_object() {
    ok(r#"{,"a": 1}"#, r#"{"a": 1}"#);
}

#[test]
fn leading_comma_in_array() {
    ok("[,1,2]", "[1,2]");
}

// ── 7. Missing colon ────────────────────────────────────────

#[test]
fn missing_colon_no_space() {
    ok(r#"{"a"1}"#, r#"{"a":1}"#);
}

#[test]
fn missing_colon_with_space() {
    ok(r#"{"a" 1}"#, r#"{"a": 1}"#);
}

#[test]
fn equals_as_colon() {
    ok(r#"{"a" = 1}"#, r#"{"a" : 1}"#);
}

#[test]
fn quoted_keys_can_end_before_equals() {
    for (input, expected) in [
        (r#"{"name"="Ada"}"#, r#"{"name":"Ada"}"#),
        // The missing brace must not turn the value into part of the key.
        (r#"{"name"="Ada""#, r#"{"name":"Ada"}"#),
        (r#"{"a,b" = 1, "b":2}"#, r#"{"a,b" : 1, "b":2}"#),
        (r#"{'name'/* note */='a=b'}"#, r#"{"name":"a=b"}"#),
        (r#"{"rows"=[{"id"="A1"}]}"#, r#"{"rows":[{"id":"A1"}]}"#),
    ] {
        ok(input, expected);
        assert!(jsonrepair_with_options(input, RepairOptions::strict()).is_err());
        assert_eq!(
            jsonrepair_with_options(expected, RepairOptions::strict()).unwrap(),
            expected
        );
    }
}

#[test]
fn equals_inside_strings_is_still_content() {
    let valid = r#"{"a=b":"x=y"}"#;
    ok(valid, valid);
    assert_eq!(
        jsonrepair_with_options(valid, RepairOptions::strict()).unwrap(),
        valid
    );
    ok(r#"{"notes":"f"="g"}"#, r#"{"notes":"f\"=\"g"}"#);
}

#[test]
fn an_explicit_colon_after_a_quoted_fragment_still_ends_the_key() {
    ok(r#"{"a"="b":2}"#, r#"{"a\"=\"b":2}"#);
    ok(r#"{"a"=b":2}"#, r#"{"a\"=b":2}"#);
    ok(r#"{"a" = "b:c" : 2}"#, r#"{"a\" = \"b:c" : 2}"#);
    ok(r#"{"a"="b:c"}"#, r#"{"a":"b:c"}"#);
    ok(r#"{"a"="b", "c":2}"#, r#"{"a":"b", "c":2}"#);
    ok(r#"{"a"={"b":2}}"#, r#"{"a":{"b":2}}"#);
    ok(r#"{"a"=null":2}"#, r#"{"a\"=null":2}"#);
    ok(
        r#"{"id":1,"a"="b"/* gap */:{"x"="y":2},"note"="v:w"}"#,
        r#"{"id":1,"a\"=\"b":{"x\"=\"y":2},"note":"v:w"}"#,
    );
    err_exact(r#"{"a"='b':2}"#, "Object key expected", 8);
}

// ── 8. Missing value ────────────────────────────────────────

#[test]
fn missing_value_in_object() {
    ok(r#"{"a":}"#, r#"{"a":null}"#);
}

// ── 9. Comments (removed, surrounding whitespace preserved) ──

#[test]
fn line_comment() {
    ok("{\n// comment\n\"a\": 1\n}", "{\n\n\"a\": 1\n}");
}

#[test]
fn block_comment() {
    ok("{/* comment */\"a\": 1}", "{\"a\": 1}");
}

#[test]
fn hash_comment() {
    ok("{\n# comment\n\"a\": 1\n}", "{\n\n\"a\": 1\n}");
}

// ── 10. Python keywords ──────────────────────────────────────

#[test]
fn python_true() {
    ok("True", "true");
}

#[test]
fn python_false() {
    ok("False", "false");
}

#[test]
fn python_none() {
    ok("None", "null");
}

#[test]
fn python_keywords_in_object() {
    ok(
        r#"{"flag": True, "value": None}"#,
        r#"{"flag": true, "value": null}"#,
    );
}

#[test]
fn case_insensitive_keywords() {
    ok("TRUE", "true");
    ok("FALSE", "false");
    ok("NULL", "null");
    ok("undefined", "null");
}

#[test]
fn keyword_labels_keep_domains_starting_with_digits() {
    ok(
        "[null@123.test,true@42.test]",
        r#"["null@123.test","true@42.test"]"#,
    );
    ok(
        "{to:None@3d.test,ok:True}",
        r#"{"to":"None@3d.test","ok":true}"#,
    );
    ok("[true-1,false.5]", "[true,-1,false,0.5]");
    ok("[NaN.csv,True,null]", r#"["NaN.csv",true,null]"#);
}

#[test]
fn keyword_prefixes_in_unquoted_unicode_labels_stay_one_value() {
    for label in [
        "NaN值",
        "True值",
        "False例",
        "null项",
        "None型",
        "Infinity符号",
        "undefined变量",
        "TRUE２",
    ] {
        ok(&format!("[{label},2]"), &format!("[\"{label}\",2]"));
    }
}

#[test]
fn unicode_labels_keep_object_and_wrapper_boundaries() {
    ok(
        "{label:None型,active:True}",
        r#"{"label":"None型","active":true}"#,
    );
    ok("callback(NaN值,false)", r#"["NaN值",false]"#);
    // A separated keyword or an adjacent quoted value still ends the token.
    ok(r#"[True 2,False"值",None]"#, r#"[true, 2,false,"值",null]"#);
}

// ── 11. JavaScript keywords ──────────────────────────────────

#[test]
fn js_undefined() {
    ok("undefined", "null");
}

#[test]
fn js_nan() {
    ok("NaN", "null");
}

#[test]
fn js_infinity() {
    ok("Infinity", "null");
}

#[test]
fn signed_non_finite_numbers() {
    ok("-Infinity", "null");
    ok("+Infinity", "null");
    ok("-NaN", "null");
    ok("+NaN", "null");
    ok("- Infinity", "null");
    ok("+\tInfinity", "null");
    ok("-\u{00A0}Infinity", "null");
    ok(r#"{"x":-Infinity,"y":+NaN}"#, r#"{"x":null,"y":null}"#);
    ok(r#"{"x":- Infinity}"#, r#"{"x":null}"#);
    ok("{\"x\":-\u{00A0}Infinity}", r#"{"x":null}"#);
    ok("-Infinity;", "null");
    ok("+NaN;", "null");
}

// ── 12. Truncated JSON ───────────────────────────────────────

#[test]
fn truncated_object() {
    ok(r#"{"a": 1, "b": 2"#, r#"{"a": 1, "b": 2}"#);
}

#[test]
fn truncated_array() {
    ok("[1, 2, 3", "[1, 2, 3]");
}

#[test]
fn truncated_string() {
    ok(r#""hello"#, r#""hello""#);
}

#[test]
fn truncated_nested() {
    ok(r#"{"a": [1, 2, {"b": 3"#, r#"{"a": [1, 2, {"b": 3}]}"#);
}

#[test]
fn llm_stream_prefix_ending_at_first_url_slash() {
    ok(
        r##"{"content":"# Heading\nhttps:/"##,
        r##"{"content":"# Heading\nhttps:/"}"##,
    );
}

#[test]
fn llm_stream_string_prefixes_remain_repairable() {
    let full =
        r##"{"content":"# Heading\nhttps://example.com/path","items":[{"id":1,"name":"Ada"}]}"##;
    for end in full
        .char_indices()
        .map(|(index, _)| index)
        .skip(1)
        .chain(std::iter::once(full.len()))
    {
        let prefix = &full[..end];
        let repaired = jsonrepair_rs::jsonrepair(prefix)
            .unwrap_or_else(|error| panic!("prefix {prefix:?} failed: {error}"));
        serde_json::from_str::<serde_json::Value>(&repaired)
            .unwrap_or_else(|error| panic!("prefix {prefix:?} produced invalid JSON: {error}"));
    }
}

#[test]
fn unsupported_whitespace_only_array_value_does_not_loop() {
    for input in ["[\u{000C}", "[1,\u{000C}"] {
        assert!(
            jsonrepair(input).is_err(),
            "input {input:?} must return an error"
        );
    }
}

#[test]
fn root_list_trailing_comma_does_not_remove_earlier_separator() {
    let repaired = jsonrepair("R ,[{[").unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&repaired).unwrap();
    assert_eq!(parsed.as_array().map(Vec::len), Some(2));
}

#[test]
fn invalid_escape_before_control_character_is_escaped_in_output() {
    ok("'z\\\u{0010}'", r#""z\u0010""#);
}

#[test]
fn isolated_unicode_surrogates_return_invalid_unicode_error() {
    use jsonrepair_rs::JsonRepairErrorKind;

    for input in [r#""\udfff""#, r#""\ud83d""#, r#""\ud83d\u0041""#] {
        let error = jsonrepair(input).expect_err("isolated surrogate must fail");
        assert_eq!(error.kind, JsonRepairErrorKind::InvalidUnicode);
    }
    ok(r#""\ud83d\ude00""#, r#""\ud83d\ude00""#);
}

#[test]
fn escaped_comma_does_not_cause_recursive_string_retry() {
    let input = "'\\,'?";
    if let Ok(repaired) = jsonrepair(input) {
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap();
    }
}

#[test]
fn empty_fenced_root_value_does_not_leave_trailing_comma() {
    let repaired = jsonrepair("\0\n``````").unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&repaired).unwrap();
    assert_eq!(parsed.as_array().map(Vec::len), Some(1));
}

// ── 13. Markdown code fences ─────────────────────────────────

#[test]
fn markdown_json_fence() {
    ok("```json\n{\"a\": 1}\n```", "\n{\"a\": 1}\n");
}

#[test]
fn markdown_plain_fence() {
    ok("```\n{\"a\": 1}\n```", "\n{\"a\": 1}\n");
}

// ── 14. Numbers ──────────────────────────────────────────────

#[test]
fn leading_zeros_as_string() {
    ok("0789", r#""0789""#);
}

#[test]
fn trailing_dot() {
    ok("2.", "2.0");
}

#[test]
fn truncated_exponent() {
    ok("2e", "2e0");
}

#[test]
fn number_with_exponent() {
    ok("1e5", "1e5");
}

#[test]
fn negative_number() {
    ok("-42", "-42");
}

#[test]
fn plus_prefixed_numbers() {
    ok("+42", "42");
    ok("[+1,+2,+3]", "[1,2,3]");
    ok("{value:+.5}", "{\"value\":0.5}");
}

#[test]
fn leading_dot_numbers() {
    ok(".5", "0.5");
    ok("-.5", "-0.5");
    ok("[.5e2, -.5e-1]", "[0.5e2, -0.5e-1]");
    ok("{value: .25}", "{\"value\": 0.25}");
}

// ── 15. MongoDB constructors ─────────────────────────────────

#[test]
fn mongodb_object_id() {
    ok(r#"{"_id": ObjectId("123abc")}"#, r#"{"_id": "123abc"}"#);
}

#[test]
fn mongodb_number_long() {
    ok(r#"{"count": NumberLong("42")}"#, r#"{"count": "42"}"#);
}

#[test]
fn mongodb_new_wrapper_variants() {
    ok(r#"{"_id": new ObjectId("123abc")}"#, r#"{"_id": "123abc"}"#);
    ok(r#"{"_id": NEW ObjectId("123abc")}"#, r#"{"_id": "123abc"}"#);
    ok(r#"{"count": new NumberLong("42")}"#, r#"{"count": "42"}"#);
    ok(r#"{"count": NEW numberlong("42")}"#, r#"{"count": "42"}"#);
    ok(
        r#"{"created": isodate("2020-01-01")}"#,
        r#"{"created": "2020-01-01"}"#,
    );
    ok(r#"{"n": new NumberInt()}"#, r#"{"n": null}"#);
}

// ── 16. JSONP ────────────────────────────────────────────────

#[test]
fn jsonp_callback() {
    ok(r#"callback({"a": 1})"#, r#"{"a": 1}"#);
}

#[test]
fn known_wrappers_multiple_arguments() {
    for (input, expected) in [
        (r#"callback({"a":1},2)"#, r#"[{"a":1},2]"#),
        ("callback(1,2,3)", "[1,2,3]"),
        (r#"ObjectId("a","b")"#, r#"["a","b"]"#),
        (r#"ObjectId("a", "b")"#, r#"["a", "b"]"#),
        ("NumberLong(1,2)", "[1,2]"),
        (r#"callback({"a":1},2);"#, r#"[{"a":1},2]"#),
        (r#"callback(callback({"a":1}),2)"#, r#"[{"a":1},2]"#),
        ("callback(callback(1,2),3)", "[[1,2],3]"),
        (
            r#"{"ids":new ObjectId("a","b"),"n":NumberLong(1,2)}"#,
            r#"{"ids":["a","b"],"n":[1,2]}"#,
        ),
        ("[callback(1,2),callback(3,4)]", "[[1,2],[3,4]]"),
        (
            r#"callback("a,b)",[1,2],{"x":3})"#,
            r#"["a,b)",[1,2],{"x":3}]"#,
        ),
        (
            " callback( /* before */ 1, /* between */ 2 ); ",
            " [  1,  2 ] ",
        ),
        ("callback(1,2", "[1,2]"),
        (r#"{"x":callback(1,2}"#, r#"{"x":[1,2]}"#),
        ("[callback(1,2]", "[[1,2]]"),
        (r#"{"x":callback(callback(1,2),3}"#, r#"{"x":[[1,2],3]}"#),
        (r#"{"x":ObjectId("a","b"}"#, r#"{"x":["a","b"]}"#),
        (r#"{"x":callback(1}"#, r#"{"x":1}"#),
        ("[callback(1]", "[1]"),
        (r#"{"x":callback(1,"y":2}"#, r#"{"x":1,"y":2}"#),
        ("{x:callback(1,y:2}", r#"{"x":1,"y":2}"#),
        (r#"{"x":callback(1,2,"y":3}"#, r#"{"x":[1,2],"y":3}"#),
        ("{x:callback(1,2,y:3}", r#"{"x":[1,2],"y":3}"#),
        (
            r#"{"x":callback({"a":1},"y":[2,3]}"#,
            r#"{"x":{"a":1},"y":[2,3]}"#,
        ),
        (
            r#"{"x":callback(1, /* key */ 'y' /* colon */ :2}"#,
            r#"{"x":1,  "y"  :2}"#,
        ),
        (r#"{"x":callback(1,"y\"z":2}"#, r#"{"x":1,"y\"z":2}"#),
        (r#"{"x":callback(1,键:2}"#, r#"{"x":1,"键":2}"#),
        (
            r#"{"x":new ObjectId("a","b","y":2}"#,
            r#"{"x":["a","b"],"y":2}"#,
        ),
        (
            r#"{"x":callback(callback(1,2,"y":3}"#,
            r#"{"x":[1,2],"y":3}"#,
        ),
        (r#"{"x":callback(1,"y":2,"z":3}"#, r#"{"x":1,"y":2,"z":3}"#),
        (r#"{"x":callback(1,"y":}"#, r#"{"x":1,"y":null}"#),
        (
            r#"callback("a:b",{"key":2},[3,4]);"#,
            r#"["a:b",{"key":2},[3,4]]"#,
        ),
        (
            r#"{"x":callback(1,https://example.com}"#,
            r#"{"x":[1,"https://example.com"]}"#,
        ),
        (
            r#"{"x":callback(1,callback(2,"y":3}"#,
            r#"{"x":[1,2],"y":3}"#,
        ),
        (r#"{"x":callback([1],2,"y":3}"#, r#"{"x":[[1],2],"y":3}"#),
        ("[{x:callback(1,y:2}]", r#"[{"x":1,"y":2}]"#),
        (r#"{"x":callback(1,foo)}"#, r#"{"x":[1,"foo"]}"#),
        (
            r#"{"x":callback(1,https://example.com)}"#,
            r#"{"x":[1,"https://example.com"]}"#,
        ),
        (r#"callback(1,foo)"#, r#"[1,"foo"]"#),
        (r#"[callback(1,foo)]"#, r#"[[1,"foo"]]"#),
        (r#"callback(foo,bar)"#, r#"["foo","bar"]"#),
        (r#"callback(foo)"#, r#""foo""#),
        (r#"callback(1,foo);"#, r#"[1,"foo"]"#),
        (r#"callback(1,foo(bar))"#, r#"[1,"foo(bar)"]"#),
        (
            r#"callback(1,https://example.com/path_(a))"#,
            r#"[1,"https://example.com/path_(a)"]"#,
        ),
        (
            r#"callback(1,https://example.com/path_(a(b)))"#,
            r#"[1,"https://example.com/path_(a(b))"]"#,
        ),
        (r#"callback(1,callback(2,foo))"#, r#"[1,[2,"foo"]]"#),
        (r#"callback(1,[foo)])"#, r#"[1,["foo)"]]"#),
        (r#"callback(1,{x:foo)})"#, r#"[1,{"x":"foo)"}]"#),
        (r#"new ObjectId(1,foo)"#, r#"[1,"foo"]"#),
        (r#"NumberLong(1,foo)"#, r#"[1,"foo"]"#),
        (r#"callback(1,值)"#, r#"[1,"值"]"#),
        (r#"callback(1,"foo)")"#, r#"[1,"foo)"]"#),
        (
            r#"callback(1,"https://example.com/a)")"#,
            r#"[1,"https://example.com/a)"]"#,
        ),
        (r#"{"x":callback(1,foo}"#, r#"{"x":[1,"foo"]}"#),
        (r#"[callback(1,foo]"#, r#"[[1,"foo"]]"#),
        (r#"{"x":callback(1,foo,"y":2}"#, r#"{"x":[1,"foo"],"y":2}"#),
        (r#"{x:callback(1,foo,y:2}"#, r#"{"x":[1,"foo"],"y":2}"#),
        (r#"foo)"#, r#""foo)""#),
        (r#"{x:foo)}"#, r#"{"x":"foo)"}"#),
        (r#"[foo)]"#, r#"["foo)"]"#),
        (
            r#"https://example.com/path_(a)"#,
            r#""https://example.com/path_(a)""#,
        ),
        (r#"https://example.com/a)"#, r#""https://example.com/a)""#),
        ("{\"x\":callback(,\"y\":2}", "{\"x\":null,\"y\":2}"),
        ("{x:callback(,y:2}", "{\"x\":null,\"y\":2}"),
        (
            "{\"x\":callback(, /* key */ 'y' /* colon */ :2}",
            "{\"x\":null,  \"y\"  :2}",
        ),
        ("{\"x\":callback(,键:2}", "{\"x\":null,\"键\":2}"),
        ("{\"x\":callback(callback(,\"y\":2}", "{\"x\":null,\"y\":2}"),
        ("{\"x\":new ObjectId(,\"y\":2}", "{\"x\":null,\"y\":2}"),
        ("[{x:callback(,y:2}]", "[{\"x\":null,\"y\":2}]"),
        ("callback(1,2\n{\"a\":3}", "[\n[1,2],\n{\"a\":3}\n]"),
        ("callback(1,2\r\n \t[3,4]", "[\n[1,2],\r\n \t[3,4]\n]"),
        ("callback(1,2\n3", "[\n[1,2],\n3\n]"),
        ("callback(1,2\ntrue", "[\n[1,2],\ntrue\n]"),
        ("callback(1,2\n\"next\"", "[\n[1,2],\n\"next\"\n]"),
        ("callback(1,foo\n{\"a\":3}", "[\n[1,\"foo\"],\n{\"a\":3}\n]"),
        (
            "callback(1,https://example.com/path_(a)\n{\"a\":3}",
            "[\n[1,\"https://example.com/path_(a)\"],\n{\"a\":3}\n]",
        ),
        (
            "callback(1,2 // tail\n{\"a\":3}",
            "[\n[1,2], \n{\"a\":3}\n]",
        ),
        (
            "callback(1,callback(2,3\n{\"a\":4}",
            "[\n[1,[2,3]],\n{\"a\":4}\n]",
        ),
        ("callback(1,2)\n{\"a\":3}", "[\n[1,2],\n{\"a\":3}\n]"),
        ("callback(1\n{\"a\":3}", "[\n1,\n{\"a\":3}\n]"),
        ("callback(1,\n2)", "[1,\n2]"),
        ("callback(1,2\n)", "[1,2\n]"),
        ("callback()", "null"),
    ] {
        ok(input, expected);
        serde_json::from_str::<serde_json::Value>(expected).unwrap();
    }
}

#[test]
fn known_wrappers_malformed_arguments_keep_typed_errors() {
    use jsonrepair_rs::JsonRepairErrorKind;

    for (input, kind, position) in [
        (
            r#"callback(1,foo))"#,
            JsonRepairErrorKind::UnexpectedCharacter,
            15,
        ),
        (
            r#"callback(1,https://example.com))"#,
            JsonRepairErrorKind::UnexpectedCharacter,
            31,
        ),
        (
            r#"callback(1,foo,)"#,
            JsonRepairErrorKind::UnexpectedCharacter,
            15,
        ),
        (
            r#"callback(1,https:/)"#,
            JsonRepairErrorKind::UnexpectedCharacter,
            17,
        ),
        ("callback(1,)", JsonRepairErrorKind::UnexpectedCharacter, 11),
        (
            "callback(1,,2)",
            JsonRepairErrorKind::UnexpectedCharacter,
            11,
        ),
        (
            "callback(1,2 {\"a\":3})",
            JsonRepairErrorKind::UnexpectedCharacter,
            13,
        ),
        (
            "{\"x\":callback(,2}",
            JsonRepairErrorKind::UnexpectedCharacter,
            14,
        ),
        (
            "callback(,\"y\":2)",
            JsonRepairErrorKind::UnexpectedCharacter,
            9,
        ),
        (
            "[callback(,\"y\":2)]",
            JsonRepairErrorKind::UnexpectedCharacter,
            10,
        ),
        ("callback(,2)", JsonRepairErrorKind::UnexpectedCharacter, 9),
        ("callback(1,", JsonRepairErrorKind::UnexpectedEnd, 11),
        (
            r#"callback(1,"y":2)"#,
            JsonRepairErrorKind::UnexpectedCharacter,
            14,
        ),
        (
            r#"[callback(1,"y":2)]"#,
            JsonRepairErrorKind::UnexpectedCharacter,
            15,
        ),
        (
            r#"[callback({"x":1},"y":2)]"#,
            JsonRepairErrorKind::UnexpectedCharacter,
            21,
        ),
        (
            r#"{"x":callback(1,https:/}"#,
            JsonRepairErrorKind::UnexpectedCharacter,
            22,
        ),
        (
            r#"{"x":callback(1,}"#,
            JsonRepairErrorKind::UnexpectedCharacter,
            16,
        ),
        (
            "[callback(1,]",
            JsonRepairErrorKind::UnexpectedCharacter,
            12,
        ),
        (
            "callback(1,2;)",
            JsonRepairErrorKind::UnexpectedCharacter,
            12,
        ),
        (
            r#"ObjectId("a","\uZZZZ")"#,
            JsonRepairErrorKind::InvalidUnicode,
            14,
        ),
    ] {
        let error = jsonrepair(input).expect_err(input);
        assert_eq!(error.kind, kind, "input: {input:?}");
        assert_eq!(error.position, position, "input: {input:?}");
        assert_eq!(error.line, 1);
        assert_eq!(error.column, position + 1);
    }
}

#[test]
fn trailing_semicolon() {
    ok(r#"{"a": 1};"#, r#"{"a": 1}"#);
    ok("1;", "1");
    ok("2e+;", "2e+0");
}

// ── 17. Ellipsis ─────────────────────────────────────────────

#[test]
fn ellipsis_in_array() {
    ok("[1,2,3,...]", "[1,2,3]");
}

#[test]
fn ellipsis_in_array_with_spaces() {
    // Comma before ellipsis stripped, ellipsis consumed, trailing whitespace preserved
    ok("[1, 2, 3, ... ]", "[1, 2, 3  ]");
}

#[test]
fn ellipsis_in_object() {
    // Comma before ellipsis stripped, trailing space before } preserved
    ok(r#"{"a": 1, ...}"#, r#"{"a": 1 }"#);
}

#[test]
fn many_ellipsis_in_array() {
    let input = format!("[{}1]", "...,".repeat(2048));
    ok(&input, "[1]");
}

// ── 18. BOM handling ─────────────────────────────────────────

#[test]
fn bom_prefix() {
    ok("\u{FEFF}{\"a\": 1}", "{\"a\": 1}");
}

// ── 19. Special whitespace ───────────────────────────────────

#[test]
fn non_breaking_space() {
    // Special whitespace is normalized to a regular space outside strings.
    ok("{\u{00A0}\"a\": 1}", "{ \"a\": 1}");
}

// ── 20. NDJSON ───────────────────────────────────────────────

#[test]
fn ndjson_two_objects() {
    ok("{\"a\":1}\n{\"b\":2}", "[\n{\"a\":1},\n{\"b\":2}\n]");
}

#[test]
fn dollar_labels_follow_repaired_value_boundaries() {
    ok("{}\n$ref", "[\n{},\n\"$ref\"\n]");
    ok("{},$schema", "[\n{},\"$schema\"\n]");
    ok("{\"key\"\n$ref}", "{\"key\":\n\"$ref\"}");
    ok("callback(1,2\n$ref", "[\n[1,2],\n\"$ref\"\n]");
    ok("$ref", r#""$ref""#);
    err("{} $ref");
}

#[test]
fn unquoted_records_respect_cr_line_endings() {
    for end in ["\r", "\n", "\r\n"] {
        let input = format!("alpha{end}beta");
        let expected = format!("[\n\"alpha\",{end}\"beta\"\n]");
        ok(&input, &expected);

        let mut bytes = Vec::new();
        jsonrepair_rs::jsonrepair_reader_to_writer(input.as_bytes(), &mut bytes).unwrap();
        assert_eq!(bytes, expected.as_bytes());
    }
    ok("alpha beta", "\"alpha beta\"");
    ok("\"alpha\rbeta\"", "\"alpha\\rbeta\"");
}

#[test]
fn completed_roots_accept_bare_cr_without_losing_layout() {
    for end in ["\r", "\n", "\r\n"] {
        let input = format!("{{\"键\":1}} \t{end}  {{\"b\":2}}");
        let expected = format!("[\n{{\"键\":1}}, \t{end}  {{\"b\":2}}\n]");
        ok(&input, &expected);
        ok(&expected, &expected);
        let mut bytes = Vec::new();
        jsonrepair_rs::jsonrepair_reader_to_writer(input.as_bytes(), &mut bytes).unwrap();
        assert_eq!(bytes, expected.as_bytes());
        let strict = jsonrepair_with_options(&input, RepairOptions::strict()).unwrap_err();
        assert_eq!(
            strict.kind,
            jsonrepair_rs::JsonRepairErrorKind::StrictModeViolation
        );
    }
    ok("{}// tail\r[]\rtrue", "[\n{},\r[],\rtrue\n]");
    ok("callback(1,2\r{}", "[\n[1,2],\r{}\n]");
    ok("{}\r \t", "{}\r \t");
    ok("[1,\r2]", "[1,\r2]");
    ok(r#""a\rb""#, r#""a\rb""#);
    err("{} \t{}");
    err("{}\r?");
}

// ── 21. Error cases ──────────────────────────────────────────

#[test]
fn empty_input() {
    err("");
}

#[test]
fn whitespace_only() {
    err("   ");
}

// ── 22. Complex / mixed repairs ──────────────────────────────

#[test]
fn mixed_repairs() {
    ok(
        "{'name': 'John', age: 30, 'active': True,}",
        r#"{"name": "John", "age": 30, "active": true}"#,
    );
}

#[test]
fn deeply_nested_with_issues() {
    ok(
        "{a: [1, {b: 'hello' c: True},]}",
        r#"{"a": [1, {"b": "hello", "c": true}]}"#,
    );
}

#[test]
fn object_with_comments_and_trailing_commas() {
    ok(
        "{\n  // name\n  \"name\": \"John\",\n  /* age */\n  \"age\": 30,\n}",
        "{\n  \n  \"name\": \"John\",\n  \n  \"age\": 30\n}",
    );
}

// ── 23. JS parity gaps (newly added) ──────────────────────────

#[test]
fn unquoted_url_as_string() {
    ok("https://www.bible.com/", "\"https://www.bible.com/\"");
    ok(
        "{url:https://www.bible.com/}",
        r#"{"url":"https://www.bible.com/"}"#,
    );
    ok(
        "[https://www.bible.com/,2]",
        r#"["https://www.bible.com/",2]"#,
    );
}

#[test]
fn mixed_case_url_schemes_preserve_content_and_following_fields() {
    for scheme in ["HTTP", "HtTpS", "FtP", "MAILTO", "File", "Data", "IRC"] {
        let url = format!("{scheme}://Example.org/A+b;c?X=1#Part");
        let input = format!("{{url:{url},next:2}}");
        let expected = format!("{{\"url\":\"{url}\",\"next\":2}}");
        for policy in [
            RepairOptions::new(),
            RepairOptions::new().with_preserve_comment_markers(true),
            RepairOptions::new().with_decode_unquoted_escapes(true),
        ] {
            assert_eq!(jsonrepair_with_options(&input, policy).unwrap(), expected);
        }
    }
}

#[test]
fn mixed_case_url_schemes_keep_wrapper_and_missing_quote_boundaries() {
    ok(
        "{links:cb(1,HtTps://Example.org/A,a:b),next:2}",
        r#"{"links":[1,"HtTps://Example.org/A","a:b"],"next":2}"#,
    );
    ok(
        r#"["See HTTPS://Example.org/A/,2]"#,
        r#"["See HTTPS://Example.org/A/",2]"#,
    );
    ok("{url:// note\n2,next:3}", "{\"url\":\n2,\"next\":3}");
}

#[test]
fn url_parentheses_stop_owning_delimiters_after_non_url_text() {
    let policy = RepairOptions::new().with_preserve_comment_markers(true);
    let repaired = jsonrepair_with_options("{url:https://x/a( text,next:2}", policy).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap(),
        serde_json::json!({"url":"https://x/a( text","next":2})
    );
}

#[test]
fn url_apostrophes_look_ahead_through_json_escapes() {
    let policy = RepairOptions::new()
        .with_preserve_comment_markers(true)
        .with_decode_unquoted_escapes(true);
    let repaired = jsonrepair_with_options(r"{url:https://x/O'\/path}", policy).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap(),
        serde_json::json!({"url":"https://x/O'/path"})
    );
}

#[test]
fn url_escape_decoding_does_not_require_comment_preservation() {
    let policy = RepairOptions::new().with_decode_unquoted_escapes(true);
    let repaired = jsonrepair_with_options(r"{url:https://example.com/a\/b}", policy).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap(),
        serde_json::json!({"url":"https://example.com/a/b"})
    );
}

#[test]
fn decoded_url_parentheses_preserve_direct_wrapper_boundaries() {
    let policy = RepairOptions::new()
        .with_preserve_comment_markers(true)
        .with_decode_unquoted_escapes(true);
    for prefix in ["https://example.com/", "//example.com/"] {
        for (path, decoded) in [
            (r"a\u0028b)", "a(b)"),
            (r"a(b\u0029", "a(b)"),
            (r"a\u0028b\u0029", "a(b)"),
            (r"a\u0028(b)\u0029", "a((b))"),
            (r"a\u0028'b)", "a('b)"),
        ] {
            let input = format!("cb({prefix}{path},2)");
            let repaired = jsonrepair_with_options(&input, policy).unwrap();
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&repaired).unwrap(),
                serde_json::json!([format!("{prefix}{decoded}"), 2]),
                "input: {input:?}"
            );
            assert_eq!(
                jsonrepair_with_options(&repaired, policy.with_strict(true)).unwrap(),
                repaired
            );
        }
        for decode in [false, true] {
            let repaired = jsonrepair_with_options(
                &format!("cb({prefix}a((b)),2)"),
                policy.with_decode_unquoted_escapes(decode),
            )
            .unwrap();
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&repaired).unwrap(),
                serde_json::json!([format!("{prefix}a((b))"), 2])
            );
        }
    }
}

#[test]
fn url_with_missing_end_quote() {
    ok("\"https://www.bible.com/", "\"https://www.bible.com/\"");
    ok(
        r#"{"url":"https://www.bible.com/}"#,
        r#"{"url":"https://www.bible.com/"}"#,
    );
    ok(
        r#"["https://www.bible.com/,2]"#,
        r#"["https://www.bible.com/",2]"#,
    );
}

#[test]
fn truncated_url_after_text_preserves_path() {
    for (input, expected) in [
        (
            r#""see https://example.com/foo/"#,
            r#""see https://example.com/foo/""#,
        ),
        (
            r#"{"content":"see https://example.com/foo/"#,
            r#"{"content":"see https://example.com/foo/"}"#,
        ),
        (
            r#"{"content":"see https://example.com/foo}"#,
            r#"{"content":"see https://example.com/foo"}"#,
        ),
        (
            r#"["see https://example.com/foo/,1]"#,
            r#"["see https://example.com/foo/",1]"#,
        ),
        (
            r#"{"content":"see https://example.com/a%20b/}"#,
            r#"{"content":"see https://example.com/a%20b/"}"#,
        ),
    ] {
        ok(input, expected);
    }
    for scheme in ["http", "https", "ftp", "mailto", "file", "data", "irc"] {
        ok(
            &format!("\"see {scheme}://example.com/foo/"),
            &format!("\"see {scheme}://example.com/foo/\""),
        );
    }
}

#[test]
fn truncated_url_with_following_prose() {
    for (input, expected) in [
        (
            r#"{"content":"see https://example.com/foo and/or more}"#,
            r#"{"content":"see https://example.com/foo and/or more"}"#,
        ),
        (
            r#"["see https://example.com/a%20b and/or more,1]"#,
            r#"["see https://example.com/a%20b and/or more",1]"#,
        ),
        (
            "{\"content\":\"# Heading\nhttps://example.com/foo and/or more}",
            r##"{"content":"# Heading\nhttps://example.com/foo and/or more"}"##,
        ),
        (
            r#"{"content":"see https://example.com/foo and/or more/"#,
            r#"{"content":"see https://example.com/foo and/or more/"}"#,
        ),
        (
            r#"{"content":"see https://example.com/foo and/or more"/* comment */}"#,
            r#"{"content":"see https://example.com/foo and/or more"}"#,
        ),
        (
            r#"{"content":"see https://example.com/foo and more}"#,
            r#"{"content":"see https://example.com/foo and more"}"#,
        ),
        (
            r#"["see https://example.com/a%20b and more,1]"#,
            r#"["see https://example.com/a%20b and more",1]"#,
        ),
        (
            "{\"content\":\"# Heading\nhttps://example.com/foo and more}",
            r##"{"content":"# Heading\nhttps://example.com/foo and more"}"##,
        ),
        (
            r#"{"content":"see https://example.com/foo and https://example.org/bar}"#,
            r#"{"content":"see https://example.com/foo and https://example.org/bar"}"#,
        ),
        (
            r#"{"content":"see https://example.com/foo and more"}"#,
            r#"{"content":"see https://example.com/foo and more"}"#,
        ),
        (
            r#"{"content":"see https://example.com/foo   }"#,
            r#"{"content":"see https://example.com/foo"   }"#,
        ),
    ] {
        ok(input, expected);
    }
}

#[test]
fn truncated_url_prose_before_comments() {
    for (input, expected) in [
        (
            r#"{"content":"see https://example.com/foo and more/* trailing */}"#,
            r#"{"content":"see https://example.com/foo and more"}"#,
        ),
        (
            r#"["see https://example.com/foo and/or more /* trailing */,1]"#,
            r#"["see https://example.com/foo and/or more" ,1]"#,
        ),
        (
            "{\"content\":\"see https://example.com/foo and/or more// trailing\n}",
            "{\"content\":\"see https://example.com/foo and/or more\"\n}",
        ),
        (
            "[\"see https://example.com/a%20b and more // trailing\n,1]",
            "[\"see https://example.com/a%20b and more\" \n,1]",
        ),
        (
            r#"{"content":"see https://example.com/foo and more/* trailing */"}"#,
            r#"{"content":"see https://example.com/foo and more/* trailing */"}"#,
        ),
        (
            r#"{"content":"see https://example.com/foo and more// trailing"}"#,
            r#"{"content":"see https://example.com/foo and more// trailing"}"#,
        ),
    ] {
        ok(input, expected);
    }
}

#[test]
fn truncated_url_after_real_newline_preserves_content() {
    ok(
        r##"{"content":"# Heading\nhttps://example.com/foo}"##,
        r##"{"content":"# Heading\nhttps://example.com/foo"}"##,
    );
    for prefix in ["# Heading\n", "# Heading\n  ", "# Heading\r\n"] {
        let content = format!("{prefix}https://example.com/foo");
        let quoted = serde_json::to_string(&content).unwrap();
        ok(
            &format!("{{\"content\":\"{content}}}"),
            &format!("{{\"content\":{quoted}}}"),
        );
        let content = format!("{prefix}https:/");
        let quoted = serde_json::to_string(&content).unwrap();
        ok(
            &format!("{{\"content\":\"{content}"),
            &format!("{{\"content\":{quoted}}}"),
        );
    }
}

#[test]
fn unquoted_percent_encoded_url_remains_one_value() {
    for (input, expected) in [
        (
            "[https://example.com/a%20b,1]",
            r#"["https://example.com/a%20b",1]"#,
        ),
        (
            "[https://example.com/a%20b]",
            r#"["https://example.com/a%20b"]"#,
        ),
        (
            "{url:https://example.com/a%20b/}",
            r#"{"url":"https://example.com/a%20b/"}"#,
        ),
        (
            r#"{"a":"see https://example.com/a%20b/c"}"#,
            r#"{"a":"see https://example.com/a%20b/c"}"#,
        ),
    ] {
        ok(input, expected);
    }
}

#[test]
fn missing_start_quote() {
    ok(r#"abc""#, r#""abc""#);
    ok(r#"[a","b"]"#, r#"["a","b"]"#);
    ok(r#"{"a":foo","b":"bar"}"#, r#"{"a":"foo","b":"bar"}"#);
}

#[test]
fn unescaped_double_quotes_in_string() {
    ok(
        r#""The TV has a 24" screen""#,
        r#""The TV has a 24\" screen""#,
    );
    ok(
        r#"{"key": "apple "bee" carrot"}"#,
        r#"{"key": "apple \"bee\" carrot"}"#,
    );
    ok(r#"["a" 2]"#, r#"["a", 2]"#);
}

#[test]
fn replace_special_whitespace_outside_strings() {
    ok("{\"a\":\u{2000}\"foo\"}", "{\"a\": \"foo\"}");
    ok("{\"a\":\u{200B}\"foo\"}", "{\"a\": \"foo\"}");
    ok("{\"a\":\"foo\u{00A0}bar\"}", "{\"a\":\"foo\u{00A0}bar\"}");
}

#[test]
fn mixed_mismatched_brackets() {
    ok("[}", "[]");
    ok("{]", "{}");
    ok("[2,}", "[2]");
    ok("{\"a\":2]", "{\"a\":2}");
}

// ── 24. More JS parity coverage ───────────────────────────────

#[test]
fn comments_after_string_delimiter() {
    ok(r#"["a"/* foo */]"#, r#"["a"]"#);
    ok(r#"["(a)"/* foo */]"#, r#"["(a)"]"#);
    ok(r#"["a]"/* foo */]"#, r#"["a]"]"#);
    ok(r#"{"a":"b"/* foo */}"#, r#"{"a":"b"}"#);
}

#[test]
fn jsonp_variants() {
    ok("callback_123({});", "{}");
    ok("callback_123([]);", "[]");
    ok("CALLBACK_123({});", "{}");
    ok("callback({}", "{}");
    ok("/* foo bar */ callback_123 ({})", " {}");
    ok("/* foo bar */ callback_123 (  {}  )", "   {}  ");
}

#[test]
fn markdown_fenced_variants() {
    ok("```\n{\"a\":\"b\"}\n```", "\n{\"a\":\"b\"}\n");
    ok("```json\n{\"a\":\"b\"}\n```", "\n{\"a\":\"b\"}\n");
    ok("```{\"a\":\"b\"}```", "{\"a\":\"b\"}");
    ok(
        "\n ```json\n{\"a\":\"b\"}\n```\n  ",
        "\n \n{\"a\":\"b\"}\n\n  ",
    );
}

#[test]
fn escaped_string_wrapper_variants() {
    ok("\\\"hello world\\\"", r#""hello world""#);
    ok("\\\"hello world\\", r#""hello world""#);
}

#[test]
fn trailing_comma_root_variants() {
    ok("4,", "4");
    ok("4 ,", "4 ");
    ok("4 , ", "4  ");
    ok("{\"a\":2},", "{\"a\":2}");
    ok("[1,2,3],", "[1,2,3]");
}

#[test]
fn missing_closing_bracket_variants() {
    ok("[", "[]");
    ok("[\"foo\"", "[\"foo\"]");
    ok("{\"foo\":\"bar\"", "{\"foo\":\"bar\"}");
    ok("[{\"b\":2]", "[{\"b\":2}]");
}

#[test]
fn redundant_closing_bracket_variants() {
    ok("{\"a\": 1}}", "{\"a\": 1}");
    ok("{\"a\": 1}}]}", "{\"a\": 1}");
    ok("{}}", "{}");
}

#[test]
fn parse_unquoted_strings_more() {
    ok("hello world", "\"hello world\"");
    ok("She said: no way", "\"She said: no way\"");
    ok(
        "[\"This is C(2)\", This is F(3)]",
        "[\"This is C(2)\", \"This is F(3)\"]",
    );
}

#[test]
fn invalid_numbers_as_string() {
    ok("0.0.1", "\"0.0.1\"");
    ok("234..5", "\"234..5\"");
    ok("2e3.4", "\"2e3.4\"");
    ok(
        "746de9ad-d4ff-4c66-97d7-00a92ad46967",
        "\"746de9ad-d4ff-4c66-97d7-00a92ad46967\"",
    );
}

#[test]
fn regex_repairs() {
    ok(
        "{regex: /standalone-styles.css/}",
        "{\"regex\": \"/standalone-styles.css/\"}",
    );
    ok("/[a-z]_/", "\"/[a-z]_/\"");
    ok(
        "/foo\"; console.log(-1); \"/",
        "\"/foo\\\"; console.log(-1); \\\"/\"",
    );
    ok("/\t/", r#""/\t/""#);
    ok("/\x08/", r#""/\b/""#);
    ok(r"/\\z/", r#""/\\\\z/""#);
}

#[test]
fn special_quotes_behavior() {
    ok("\"Rounded “ quote\"", "\"Rounded “ quote\"");
    ok("'Rounded “ quote'", "\"Rounded “ quote\"");
    ok("'Double \\\" quote'", "\"Double \\\" quote\"");
    ok("\u{2018}foo\u{2019}", "\"foo\"");
    ok("\u{201C}foo\u{201D}", "\"foo\"");
    ok("\u{0060}foo\u{00B4}", "\"foo\"");
}

#[test]
fn numbers_at_end_variants() {
    ok("{\"a\":2e-}", "{\"a\":2e-0}");
    ok("{\"a\":-}", "{\"a\":-0}");
    ok("[2e,]", "[2e0]");
    ok("[2e ", "[2e0] ");
    ok("[-,]", "[-0]");
}

#[test]
fn comma_separated_root_values() {
    ok("1,2,3", "[\n1,2,3\n]");
    ok("1,2,3,", "[\n1,2,3\n]");
    ok("a,b", "[\n\"a\",\"b\"\n]");
    ok("1\n2\n3", "[\n1,\n2,\n3\n]");
}

// ── 25. Markdown Wrapper Variants ─────────────────────────────

#[test]
fn invalid_markdown_fenced_wrappers() {
    ok("[```\n{\"a\":\"b\"}\n```]", "\n{\"a\":\"b\"}\n");
    ok("[```json\n{\"a\":\"b\"}\n```]", "\n{\"a\":\"b\"}\n");
    ok("{```\n{\"a\":\"b\"}\n```}", "\n{\"a\":\"b\"}\n");
    ok("{```json\n{\"a\":\"b\"}\n```}", "\n{\"a\":\"b\"}\n");
}

// ── 26. Non-repairable Should Error ───────────────────────────

#[test]
fn non_repairable_cases_should_error() {
    err_exact("", "Unexpected end of json string", 0);
    err_exact("{\"a\",", "Colon expected", 4);
    err_exact("{:2}", "Object key expected", 1);
    err_exact("{\"a\":2}{}", "Unexpected character \"{\"", 7);
    err_exact("{\"a\" ]", "Colon expected", 5);
    err_exact("{\"a\":2}foo", "Unexpected character \"f\"", 7);
    err_exact("foo [", "Unexpected character \"[\"", 4);
    err_exact("\"\\u26\"", "Invalid unicode character \"\\u26\"\"", 1);
    err_exact("\"\\uZ000\"", "Invalid unicode character \"\\uZ000\"", 1);
    err_exact("\"\\uZ000", "Invalid unicode character \"\\uZ000\"", 1);
    err_exact("\"abc\u{0000}\"", "Invalid character '\\0'", 4);
    err_exact("\"abc\u{001F}\"", "Invalid character '\\u{1f}'", 4);
    err_exact("callback {}", "Unexpected character \"{\"", 9);
}

// ── 27. Extended JS parity batch ──────────────────────────────

#[test]
fn delimiter_strings_and_unicode() {
    ok("\"\"", "\"\"");
    ok("\"[\"", "\"[\"");
    ok("\"]\"", "\"]\"");
    ok("\"{\"", "\"{\"");
    ok("\"}\"", "\"}\"");
    ok("\":\"", "\":\"");
    ok("\",\"", "\",\"");

    ok("\"★\"", "\"★\"");
    ok("\"😀\"", "\"😀\"");
    ok("\"йнформация\"", "\"йнформация\"");
    ok("{\"★\":true}", "{\"★\":true}");
    ok("{\"😀\":true}", "{\"😀\":true}");
}

#[test]
fn mongodb_extensive_document() {
    let mongo_document = "{\n\
   \"_id\" : ObjectId(\"123\"),\n\
   \"isoDate\" : ISODate(\"2012-12-19T06:01:17.171Z\"),\n\
   \"regularNumber\" : 67,\n\
   \"long\" : NumberLong(\"2\"),\n\
   \"long2\" : NumberLong(2),\n\
   \"int\" : NumberInt(\"3\"),\n\
   \"int2\" : NumberInt(3),\n\
   \"decimal\" : NumberDecimal(\"4\"),\n\
   \"decimal2\" : NumberDecimal(4)\n\
}";

    let expected = "{\n\
   \"_id\" : \"123\",\n\
   \"isoDate\" : \"2012-12-19T06:01:17.171Z\",\n\
   \"regularNumber\" : 67,\n\
   \"long\" : \"2\",\n\
   \"long2\" : 2,\n\
   \"int\" : \"3\",\n\
   \"int2\" : 3,\n\
   \"decimal\" : \"4\",\n\
   \"decimal2\" : 4\n\
}";

    ok(mongo_document, expected);
}

#[test]
fn unknown_symbols_to_string_more() {
    ok("[1,foo,4]", "[1,\"foo\",4]");
    ok("{foo: bar}", "{\"foo\": \"bar\"}");
    ok("foo 2 bar", "\"foo 2 bar\"");
    ok("{greeting: hello world}", "{\"greeting\": \"hello world\"}");
    ok(
        "{greeting: hello world\nnext: \"line\"}",
        "{\"greeting\": \"hello world\",\n\"next\": \"line\"}",
    );
    ok(
        "{greeting: hello world!}",
        "{\"greeting\": \"hello world!\"}",
    );
}

#[test]
fn missing_comma_object_properties_more() {
    ok("{\"a\":2\n\"b\":3\n}", "{\"a\":2,\n\"b\":3\n}");
    ok("{\"a\":2\n\"b\":3\nc:4}", "{\"a\":2,\n\"b\":3,\n\"c\":4}");
    ok(
        "{\n  \"firstName\": \"John\"\n  lastName: Smith",
        "{\n  \"firstName\": \"John\",\n  \"lastName\": \"Smith\"}",
    );
    ok(
        "{\n  \"firstName\": \"John\" /* comment */ \n  lastName: Smith",
        "{\n  \"firstName\": \"John\",  \n  \"lastName\": \"Smith\"}",
    );
    ok(
        "{\n  \"firstName\": \"John\"\n  ,  lastName: Smith",
        "{\n  \"firstName\": \"John\"\n  ,  \"lastName\": \"Smith\"}",
    );
}

#[test]
fn mixed_missing_comma_quotes_brackets() {
    ok(
        "{\"array\": [\na\nb\n]}",
        "{\"array\": [\n\"a\",\n\"b\"\n]}",
    );
    ok("1\n2", "[\n1,\n2\n]");
    ok("[a,b\nc]", "[\"a\",\"b\",\n\"c\"]");
}

#[test]
fn ndjson_with_comments_and_commas() {
    let text1 = "/* 1 */\n{}\n\n/* 2 */\n{}\n\n/* 3 */\n{}\n";
    let text2 = "/* 1 */\n{},\n\n/* 2 */\n{},\n\n/* 3 */\n{}\n";
    let text3 = "/* 1 */\n{},\n\n/* 2 */\n{},\n\n/* 3 */\n{},\n";
    let expected = "[\n\n{},\n\n\n{},\n\n\n{}\n\n]";

    ok(text1, expected);
    ok(text2, expected);
    ok(text3, expected);
}

#[test]
fn leading_zero_more_cases() {
    ok("000789", "\"000789\"");
    ok("001.2", "\"001.2\"");
    ok("002e3", "\"002e3\"");
    ok("-01", "\"-01\"");
    ok("-00", "\"-00\"");
    ok("00.", "\"00.0\"");
    ok("00e", "\"00e0\"");
    ok("[0789]", "[\"0789\"]");
    ok("[-01]", "[\"-01\"]");
    ok("{value:0789}", "{\"value\":\"0789\"}");
    ok("{value:-01}", "{\"value\":\"-01\"}");
}

#[test]
fn comma_and_comment_variants() {
    ok("[/* a */,/* b */1,2,3]", "[1,2,3]");
    ok(
        "{/* a */,/* b */\"message\": \"hi\"}",
        "{\"message\": \"hi\"}",
    );
    ok("[1,2,3,\n]", "[1,2,3\n]");
    ok("[1,2,3,  \n  ]", "[1,2,3  \n  ]");
    ok("{\"a\":2  ,  }", "{\"a\":2    }");
    ok("{\"a\":2  , \n }", "{\"a\":2   \n }");
    ok("{},", "{}");
}

// ── 28. String Edge Cases ─────────────────────────────────────

#[test]
fn valid_escaped_unicode_sequences() {
    ok("\"\\u2605\"", "\"\\u2605\"");
    ok("\"\\u2605A\"", "\"\\u2605A\"");
    ok("\"\\ud83d\\ude00\"", "\"\\ud83d\\ude00\"");
    ok(
        "\"\\u0439\\u043d\\u0444\\u043e\\u0440\\u043c\\u0430\\u0446\\u0438\\u044f\"",
        "\"\\u0439\\u043d\\u0444\\u043e\\u0440\\u043c\\u0430\\u0446\\u0438\\u044f\"",
    );
}

#[test]
fn missing_end_quote_variants() {
    ok("\"12:20", "\"12:20\"");
    ok("{\"time\":\"12:20}", "{\"time\":\"12:20\"}");
    ok(
        "{\"date\":2024-10-18T18:35:22.229Z}",
        "{\"date\":\"2024-10-18T18:35:22.229Z\"}",
    );
    ok("\"She said:", "\"She said:\"");
    ok("{\"text\": \"She said:", "{\"text\": \"She said:\"}");
    ok("[\"hello, world]", "[\"hello\", \"world\"]");
    ok("[\"hello,\"world\"]", "[\"hello\",\"world\"]");
    ok("{\"a\":\"b}", "{\"a\":\"b\"}");
    ok("{\"a\":\"b,\"c\":\"d\"}", "{\"a\":\"b\",\"c\":\"d\"}");
    ok("{\"a\":\"b,c,\"d\":\"e\"}", "{\"a\":\"b,c\",\"d\":\"e\"}");
    ok("{a:\"b,c,\"d\":\"e\"}", "{\"a\":\"b,c\",\"d\":\"e\"}");
    ok("[\"b,c,]", "[\"b\",\"c\"]");
    ok("\u{2018}abc", "\"abc\"");
    ok("\"it's working", "\"it's working\"");
}

#[test]
fn missing_end_quote_with_comments_and_concat_markers() {
    ok("[\"abc+/*comment*/\"def\"]", "[\"abcdef\"]");
    ok("[\"abc/*comment*/+\"def\"]", "[\"abcdef\"]");
    ok("[\"abc,/*comment*/\"def\"]", "[\"abc\",\"def\"]");
}

#[test]
fn stop_at_next_return_when_missing_end_quote() {
    ok("[\n\"abc,\n\"def\"\n]", "[\n\"abc\",\n\"def\"\n]");
    ok("[\n\"abc,  \n\"def\"\n]", "[\n\"abc\",  \n\"def\"\n]");
    ok("[\"abc]\n", "[\"abc\"]\n");
    ok("[\"abc  ]\n", "[\"abc\"  ]\n");
    ok("[\n[\n\"abc\n]\n]\n", "[\n[\n\"abc\"\n]\n]\n");
}

#[test]
fn string_content_and_escape_adjustments() {
    ok("\"{a:b}\"", "\"{a:b}\"");
    ok("\"foo'bar\"", "\"foo'bar\"");
    ok("\"foo\\\"bar\"", "\"foo\\\"bar\"");
    ok("'foo\"bar'", "\"foo\\\"bar\"");
    ok("'foo\\'bar'", "\"foo'bar\"");
    ok("\"foo\\'bar\"", "\"foo'bar\"");
    ok("\"\\a\"", "\"a\"");
}

#[test]
fn undefined_values_and_control_characters() {
    ok("{\"a\":undefined}", "{\"a\":null}");
    ok("[undefined]", "[null]");
    ok("\"hello\x08world\"", "\"hello\\bworld\"");
    ok("\"hello\x0cworld\"", "\"hello\\fworld\"");
    ok("\"hello\rworld\"", "\"hello\\rworld\"");
    ok("{\"key\nafter\": \"foo\"}", "{\"key\\nafter\": \"foo\"}");
    ok("[\"hello\nworld\"  ]", "[\"hello\\nworld\"  ]");
    ok("[\"hello\nworld\"\n]", "[\"hello\\nworld\"\n]");
}

#[test]
fn more_comment_behaviors() {
    ok("/* foo */ {}", " {}");
    ok("{} /* foo */ ", "{}  ");
    ok("{} /* foo ", "{} ");
    ok("\n/* foo */\n{}", "\n\n{}");
    ok(
        "{\"a\":\"foo\",/*hello*/\"b\":\"bar\"}",
        "{\"a\":\"foo\",\"b\":\"bar\"}",
    );
    ok("{\"flag\":/*boolean*/true}", "{\"flag\":true}");
    ok("{} // comment", "{} ");
    ok(
        "{\n\"a\":\"foo\",//hello\n\"b\":\"bar\"\n}",
        "{\n\"a\":\"foo\",\n\"b\":\"bar\"\n}",
    );
    ok("\"/* foo */\"", "\"/* foo */\"");
}

#[test]
fn escaped_string_content_variants() {
    ok(r#"\"hello \\"world\\"\\"#, "\"hello \\\"world\\\"\"");
    ok(r#"[\"hello \\"world\\"\"]"#, "[\"hello \\\"world\\\"\"]");
    let input = concat!(
        "{\\\"stringified\\\": \\\"hello ",
        "\\\\\"",
        "world",
        "\\\\\"",
        "\\\"}"
    );
    ok(input, "{\"stringified\": \"hello \\\"world\\\"\"}");
    ok("\\\"hello\"", "\"hello\"");
}

#[test]
fn string_concatenation_more_cases() {
    ok("\"hello\" + \" world\"", "\"hello world\"");
    ok("\"hello\" +\n \" world\"", "\"hello world\"");
    ok("\"a\"+\"b\"+\"c\"", "\"abc\"");
    ok("\"hello\" + /*comment*/ \" world\"", "\"hello world\"");
    ok(
        "{\n  \"greeting\": 'hello' +\n 'world'\n}",
        "{\n  \"greeting\": \"helloworld\"\n}",
    );
    ok("\"hello +\n \" world\"", "\"hello world\"");
    ok("\"hello +", "\"hello\"");
    ok("[\"hello +]", "[\"hello\"]");
}

#[test]
fn missing_colon_more_cases() {
    ok("{\"a\" \"b\"}", "{\"a\": \"b\"}");
    ok("{\"a\" true}", "{\"a\": true}");
    ok("{\"a\" false}", "{\"a\": false}");
    ok("{\"a\" null}", "{\"a\": null}");
    ok("{\"a\" +1}", "{\"a\":1}");
    ok("{\"a\" .5}", "{\"a\": 0.5}");
    ok("{\n\"a\" \"b\"\n}", "{\n\"a\": \"b\"\n}");
    ok("{\"a\" 'b'}", "{\"a\": \"b\"}");
    ok("{'a' 'b'}", "{\"a\": \"b\"}");
    ok("{“a” “b”}", "{\"a\": \"b\"}");
    ok("{a 'b'}", "{\"a\": \"b\"}");
    ok("{a “b”}", "{\"a\": \"b\"}");
}

// ── 29. Additional Structural Parity ──────────────────────────

#[test]
fn valid_json_more_pass_through() {
    ok(
        "{\"a\":2.3e100,\"b\":\"str\",\"c\":null,\"d\":false,\"e\":[1,2,3]}",
        "{\"a\":2.3e100,\"b\":\"str\",\"c\":null,\"d\":false,\"e\":[1,2,3]}",
    );
    ok("  { \n } \t ", "  { \n } \t ");
    ok("[1,2,[3,4,5]]", "[1,2,[3,4,5]]");
    ok("[{},[]]", "[{},[]]");
    ok(
        "\"\\\"\\\\\\/\\b\\f\\n\\r\\t\"",
        "\"\\\"\\\\\\/\\b\\f\\n\\r\\t\"",
    );
    ok("\"\\u260E\"", "\"\\u260E\"");
    ok("0e+2", "0e+2");
    ok("-0", "-0");
    ok("2300e+3", "2300e+3");
    ok("2300e-3", "2300e-3");
}

#[test]
fn jsonp_scalar_variants() {
    ok("callback_123(2);", "2");
    ok("callback_123(\"foo\");", "\"foo\"");
    ok("callback_123(null);", "null");
    ok("callback_123(true);", "true");
    ok("callback_123(false);", "false");
    ok("callback123({\"a\":1});", "{\"a\":1}");
    ok("jsonp_123({\"a\":1});", "{\"a\":1}");
    ok("jQuery123456789012345_678({\"ok\":true});", "{\"ok\":true}");
    ok("cb({\"a\":1});", "{\"a\":1}");
    ok("  /* foo bar */   callback_123({});  ", "     {}  ");
    ok("\n/* foo\nbar */\ncallback_123 ({});\n\n", "\n\n{}\n\n");
}

#[test]
fn unknown_function_call_is_not_wrapper() {
    ok("hello(world)", "\"hello(world)\"");
    ok("foo(1,2)", "\"foo(1,2)\"");
    ok("{expr:foo(1,2)}", "{\"expr\":\"foo(1,2)\"}");
}

#[test]
fn leading_comma_space_variants() {
    ok("[, 1,2,3]", "[ 1,2,3]");
    ok("[ , 1,2,3]", "[  1,2,3]");
    ok("{ ,\"message\": \"hi\"}", "{ \"message\": \"hi\"}");
    ok("{, \"message\": \"hi\"}", "{ \"message\": \"hi\"}");
}

#[test]
fn trailing_comma_string_non_match() {
    ok("\"[1,2,3,]\"", "\"[1,2,3,]\"");
    ok("\"{a:2,}\"", "\"{a:2,}\"");
}

#[test]
fn complex_missing_closing_brackets() {
    ok("{\"a\":{\"b\":2}", "{\"a\":{\"b\":2}}");
    ok("{\n  \"a\":{\"b\":2\n}", "{\n  \"a\":{\"b\":2\n}}");
    ok("[{\"b\":2\n]", "[{\"b\":2}\n]");
    ok("[{\"i\":1{\"i\":2}]", "[{\"i\":1},{\"i\":2}]");
    ok("[{\"i\":1,{\"i\":2}]", "[{\"i\":1},{\"i\":2}]");
    ok("{\n\"values\":[1,2,3\n}", "{\n\"values\":[1,2,3]\n}");
    ok("{\n\"values\":[1,2,3\n", "{\n\"values\":[1,2,3]}\n");
}

#[test]
fn redundant_closing_bracket_more_cases() {
    ok("{\"a\": 1 }  }  ]  }  ", "{\"a\": 1 }        ");
    ok("{\"a\":2,]}", "{\"a\":2}");
    ok("[}]", "[]");
}

#[test]
fn unquoted_clock_and_ratio_labels_are_single_values() {
    ok("[12:30,18:00,16:9]", r#"["12:30","18:00","16:9"]"#);
    ok(
        "{time:09:35:21,count:2}",
        r#"{"time":"09:35:21","count":2}"#,
    );
    ok("{1:2,3:4}", r#"{"1":2,"3":4}"#);
    ok("[1 2,3]", "[1, 2,3]");
    assert!(jsonrepair_with_options("[12:30]", RepairOptions::strict()).is_err());
}

#[test]
fn invalid_number_delimiter_cases() {
    ok("[0.0.1,2]", "[\"0.0.1\",2]");
    ok("[2 0.0.1 2]", "[2, \"0.0.1 2\"]");
}

#[test]
fn regex_escape_char_variant() {
    ok("/\\//", "\"/\\\\//\"");
}

#[test]
fn quote_repair_does_not_crash() {
    ok("{pattern: '’'}", "{\"pattern\": \"’\"}");
}

#[test]
fn newline_list_with_strings() {
    ok("a\nb", "[\n\"a\",\n\"b\"\n]");
}

// ── 30. Valid JSON pass-through (remaining official assertions) ──

#[test]
fn valid_object_variants() {
    ok("{}", "{}");
    ok("{\"a\": {}}", "{\"a\": {}}");
    ok("{\"a\": \"b\"}", "{\"a\": \"b\"}");
}

#[test]
fn valid_array_variants() {
    ok("[]", "[]");
    ok("[  ]", "[  ]");
    ok("[{}]", "[{}]");
    ok("{\"a\":[]}", "{\"a\":[]}");
    ok(
        "[1, \"hi\", true, false, null, {}, []]",
        "[1, \"hi\", true, false, null, {}, []]",
    );
}

#[test]
fn valid_number_variants() {
    ok("23", "23");
    ok("0", "0");
    ok("0.0", "0.0");
    ok("2.3", "2.3");
    ok("2300e3", "2300e3");
    ok("-2", "-2");
    ok("2e-3", "2e-3");
    ok("2.3e-3", "2.3e-3");
}

#[test]
fn valid_string_pass_through() {
    ok("\"str\"", "\"str\"");
}

// ── 31. Add missing quotes (remaining official) ──────────────────

#[test]
fn add_missing_quotes_complete() {
    ok("abc", "\"abc\"");
    ok("hello   world", "\"hello   world\"");
    ok(
        "{\nmessage: hello world\n}",
        "{\n\"message\": \"hello world\"\n}",
    );
    ok("{a:2}", "{\"a\":2}");
    ok("{a: 2}", "{\"a\": 2}");
    ok("{2: 2}", "{\"2\": 2}");
    ok("{true: 2}", "{\"true\": 2}");
    ok("{\n  a: 2\n}", "{\n  \"a\": 2\n}");
    ok("[a,b]", "[\"a\",\"b\"]");
    ok("[\na,\nb\n]", "[\n\"a\",\n\"b\"\n]");
}

#[test]
fn undefined_key_should_be_quoted() {
    ok("{undefined:1}", "{\"undefined\":1}");
}

// ── 32. Unquoted URL (remaining official) ────────────────────────

#[test]
fn unquoted_international_urls_hold_their_entire_value() {
    let input = "{url:https://例子.test/東京?q=桜+花,ok:true}";
    let expected = r#"{"url":"https://例子.test/東京?q=桜+花","ok":true}"#;
    for preserve in [false, true] {
        for decode in [false, true] {
            let opts = RepairOptions::default()
                .with_preserve_comment_markers(preserve)
                .with_decode_unquoted_escapes(decode);
            assert_eq!(jsonrepair_with_options(input, opts).unwrap(), expected);
        }
    }
    ok(
        "[https://example.test/café,3]",
        r#"["https://example.test/café",3]"#,
    );
    assert!(jsonrepair_with_options(input, RepairOptions::strict()).is_err());
    assert_eq!(
        jsonrepair_with_options(expected, RepairOptions::strict()).unwrap(),
        expected
    );
}

#[test]
fn unquoted_url_complete() {
    ok(
        "{url:https://www.bible.com/,\"id\":2}",
        "{\"url\":\"https://www.bible.com/\",\"id\":2}",
    );
    ok("[https://www.bible.com/]", "[\"https://www.bible.com/\"]");
}

// ── 33. URL missing end quote (remaining official) ───────────────

#[test]
fn url_missing_end_quote_complete() {
    ok(
        "{\"url\":\"https://www.bible.com/,\"id\":2}",
        "{\"url\":\"https://www.bible.com/\",\"id\":2}",
    );
    ok("[\"https://www.bible.com/]", "[\"https://www.bible.com/\"]");
}

// ── 34. Truncated JSON (remaining official) ──────────────────────

#[test]
fn truncated_json_complete() {
    ok("\"foo\"", "\"foo\"");
    ok("[\"foo\",", "[\"foo\"]");
    ok("{\"foo\":\"bar", "{\"foo\":\"bar\"}");
    ok("{\"foo\":", "{\"foo\":null}");
    ok("{\"foo\"", "{\"foo\":null}");
    ok("{\"foo", "{\"foo\":null}");
    ok("{", "{}");
    ok("2e+", "2e+0");
    ok("2e-", "2e-0");
}

#[test]
fn truncated_unicode_escape() {
    // These are truncated JSON (no closing quote) — the unicode escape is cut off
    ok("{\"foo\":\"bar\\u20", "{\"foo\":\"bar\"}");
    ok("\"\\u", "\"\"");
    ok("\"\\u2", "\"\"");
    ok("\"\\u260", "\"\"");
    ok("\"\\u2605", "\"\\u2605\"");
    ok("{\"s \\ud", "{\"s\": null}");
}

#[test]
fn truncated_string_with_commas() {
    ok(
        "{\"message\": \"it's working",
        "{\"message\": \"it's working\"}",
    );
    ok(
        "{\"text\":\"Hello Sergey,I hop",
        "{\"text\":\"Hello Sergey,I hop\"}",
    );
    ok(
        "{\"message\": \"with, multiple, commma's, you see?",
        "{\"message\": \"with, multiple, commma's, you see?\"}",
    );
}

// ── 35. Ellipsis complete (remaining official) ───────────────────

#[test]
fn ellipsis_with_comments() {
    ok("[1,2,3,/*comment1*/.../*comment2*/]", "[1,2,3]");
    ok(
        "[\n  1,\n  2,\n  3,\n  /*comment1*/  .../*comment2*/\n]",
        "[\n  1,\n  2,\n  3\n    \n]",
    );
    ok(
        "{\"a\":2,\"b\":3,/*comment1*/.../*comment2*/}",
        "{\"a\":2,\"b\":3}",
    );
    ok(
        "{\n  \"a\":2,\n  \"b\":3,\n  /*comment1*/.../*comment2*/\n}",
        "{\n  \"a\":2,\n  \"b\":3\n  \n}",
    );
}

#[test]
fn ellipsis_in_array_nested() {
    ok("{\"array\":[1,2,3,...]}", "{\"array\":[1,2,3]}");
}

#[test]
fn ellipsis_mid_and_start() {
    ok("[1,2,3,...,9]", "[1,2,3,9]");
    ok("[...,7,8,9]", "[7,8,9]");
    ok("[..., 7,8,9]", "[ 7,8,9]");
    ok("[...]", "[]");
    ok("[ ... ]", "[  ]");
}

#[test]
fn ellipsis_in_object_variants() {
    ok("{\"a\":2,\"b\":3, ... }", "{\"a\":2,\"b\":3  }");
    ok(
        "{\"nested\":{\"a\":2,\"b\":3, ... }}",
        "{\"nested\":{\"a\":2,\"b\":3  }}",
    );
    ok(
        "{\"a\":2,\"b\":3,...,\"z\":26}",
        "{\"a\":2,\"b\":3,\"z\":26}",
    );
    ok("{...}", "{}");
    ok("{ ... }", "{  }");
}

// ── 36. Missing start quote (remaining official) ─────────────────

#[test]
fn missing_start_quote_complete() {
    ok("[a\",b\"]", "[\"a\",\"b\"]");
    ok(
        "{a\":\"foo\",\"b\":\"bar\"}",
        "{\"a\":\"foo\",\"b\":\"bar\"}",
    );
    ok(
        "{\"a\":\"foo\",b\":\"bar\"}",
        "{\"a\":\"foo\",\"b\":\"bar\"}",
    );
}

// ── 37. Single quote variants (remaining official) ───────────────

#[test]
fn single_quote_complete() {
    ok("{'a':'foo'}", "{\"a\":\"foo\"}");
    ok("{\"a\":'foo'}", "{\"a\":\"foo\"}");
    ok("{a:'foo',b:'bar'}", "{\"a\":\"foo\",\"b\":\"bar\"}");
}

// ── 38. Special quote variants (remaining official) ──────────────

#[test]
fn special_quote_variants_complete() {
    ok("{\u{201C}a\u{201D}:\u{201C}b\u{201D}}", "{\"a\":\"b\"}");
    ok("{\u{2018}a\u{2019}:\u{2018}b\u{2019}}", "{\"a\":\"b\"}");
    ok("{\u{0060}a\u{00B4}:\u{0060}b\u{00B4}}", "{\"a\":\"b\"}");
}

#[test]
fn special_quotes_inside_normal_string() {
    ok("\"Rounded \u{2018} quote\"", "\"Rounded \u{2018} quote\"");
    ok(
        "'\u{0052}ounded \u{2018} quote'",
        "\"\u{0052}ounded \u{2018} quote\"",
    );
}

#[test]
fn mixed_quote_styles() {
    // mix single quotes: backtick open, single quote close
    ok("\u{0060}foo'", "\"foo\"");
}

// ── 39. Missing object value (remaining official) ────────────────

#[test]
fn missing_object_value_complete() {
    ok("{\"a\":,\"b\":2}", "{\"a\":null,\"b\":2}");
    ok("{\"a\":", "{\"a\":null}");
}

// ── 40. Unescaped double quote variants (remaining official) ─────

#[test]
fn unescaped_double_quotes_complete() {
    ok("[\",\",\":\"]", "[\",\",\":\"]");
    ok("[\"a\" 2", "[\"a\", 2]");
    ok("[\",\" 2", "[\",\", 2]");
}

// ── 41. Special whitespace variants (remaining official) ─────────

#[test]
fn special_whitespace_complete() {
    ok(
        "{\"a\":\u{00A0}\"foo\u{00A0}bar\"}",
        "{\"a\": \"foo\u{00A0}bar\"}",
    );
    ok("{\"a\":\u{180E}\"foo\"}", "{\"a\": \"foo\"}");
    ok("{\"a\":\u{2002}\"foo\"}", "{\"a\": \"foo\"}");
    ok("{\"a\":\u{202F}\"foo\"}", "{\"a\": \"foo\"}");
    ok("{\"a\":\u{205F}\"foo\"}", "{\"a\": \"foo\"}");
    ok("{\"a\":\u{3000}\"foo\"}", "{\"a\": \"foo\"}");
    ok("{\"a\":\u{FEFF}\"foo\"}", "{\"a\": \"foo\"}");
}

// ── 42. Comments after delimiter string (remaining official) ─────

#[test]
fn comment_after_delimiter_string_complete() {
    ok("{\"a\":\"(b)\"/* foo */}", "{\"a\":\"(b)\"}");
}

// ── 43. JSONP (remaining official) ───────────────────────────────

#[test]
fn jsonp_newline_variant() {
    ok("/* foo bar */\ncallback_123({})", "\n{}");
}

// ── 44. Markdown fenced code blocks (remaining official) ─────────

#[test]
fn markdown_fenced_complete() {
    // without closing fence
    ok("```\n{\"a\":\"b\"}\n", "\n{\"a\":\"b\"}\n");
    // without opening fence
    ok("\n{\"a\":\"b\"}\n```", "\n{\"a\":\"b\"}\n");
    // array
    ok("```\n[1,2,3]\n```", "\n[1,2,3]\n");
    // python language tag
    ok("```python\n{\"a\":\"b\"}\n```", "\n{\"a\":\"b\"}\n");
}

// ── 45. Escaped string (remaining official) ──────────────────────

// NOTE: JS official has `[\"hello\, \"world\"]` → `["hello", "world"]`
// but labels it "a bit weird". Our escaped-string parser treats `\,` as content.
// Skipped for now; revisit if needed.

#[test]
fn escaped_string_unbalanced() {
    ok("\\\"hello\"", "\"hello\"");
}

// ── 46. Trailing comma with comments (remaining official) ────────

#[test]
fn trailing_comma_with_comment_array() {
    ok("[1,2,3,/*foo*/]", "[1,2,3]");
}

#[test]
fn trailing_comma_with_comment_object() {
    ok("{\"a\":2/*foo*/,/*foo*/}", "{\"a\":2}");
}

// ── 47. Missing closing brace (remaining official) ───────────────

#[test]
fn missing_closing_brace_complete() {
    ok("{\"a\":2,", "{\"a\":2}");
}

// ── 48. Missing closing bracket array (remaining official) ───────

#[test]
fn missing_closing_bracket_array_complete() {
    ok("[1,2,3,", "[1,2,3]");
    ok("[[1,2,3,", "[[1,2,3]]");
}

// ── 49. Redundant closing bracket (remaining official) ───────────

#[test]
fn redundant_closing_bracket_complete() {
    ok("{\"a\":2]", "{\"a\":2}");
}

// ── 50. Missing comma between array items (remaining official) ───

#[test]
fn missing_comma_array_items_complete() {
    ok("{\"array\": [{}{}]}", "{\"array\": [{},{}]}");
    ok("{\"array\": [{} {}]}", "{\"array\": [{}, {}]}");
    ok("{\"array\": [{}\n{}]}", "{\"array\": [{},\n{}]}");
    ok("{\"array\": [\n{}\n{}\n]}", "{\"array\": [\n{},\n{}\n]}");
    ok("{\"array\": [\n1\n2\n]}", "{\"array\": [\n1,\n2\n]}");
    ok(
        "{\"array\": [\n\"a\"\n\"b\"\n]}",
        "{\"array\": [\n\"a\",\n\"b\"\n]}",
    );
    // normal array pass-through
    ok("[\n{},\n{}\n]", "[\n{},\n{}\n]");
}

// ── 51. Invalid number (remaining official) ──────────────────────

#[test]
fn invalid_number_es2020() {
    ok("ES2020", "\"ES2020\"");
}

// ── 52. Missing closing (unquoted string in array passthrough) ───

#[test]
fn unquoted_string_pass_through_quoted() {
    ok(
        "[\"This is C(2)\", \"This is F(3)\"]",
        "[\"This is C(2)\", \"This is F(3)\"]",
    );
}

// ── 53. Depth limit ──────────────────────────────────────────────

#[test]
fn repair_rejects_objectid_recursion_on_default_stack() {
    run_depth_regression("repair_rejects_objectid_recursion_on_default_stack", || {
        let input = format!("{}\"id\"{}", "ObjectId(".repeat(400), ")".repeat(400));
        let error = jsonrepair(&input).unwrap_err();
        assert_eq!(
            error.kind,
            jsonrepair_rs::JsonRepairErrorKind::MaxDepthExceeded
        );
    });
}

#[test]
fn repair_rejects_callback_recursion_on_default_stack() {
    run_depth_regression("repair_rejects_callback_recursion_on_default_stack", || {
        let input = format!("{}null{}", "callback(".repeat(400), ")".repeat(400));
        let error = jsonrepair(&input).unwrap_err();
        assert_eq!(
            error.kind,
            jsonrepair_rs::JsonRepairErrorKind::MaxDepthExceeded
        );
    });
}

#[test]
fn repair_rejects_concatenation_recursion_on_default_stack() {
    run_depth_regression(
        "repair_rejects_concatenation_recursion_on_default_stack",
        || {
            let input = vec!["\"a\""; 1200].join("+");
            let error = jsonrepair(&input).unwrap_err();
            assert_eq!(
                error.kind,
                jsonrepair_rs::JsonRepairErrorKind::MaxDepthExceeded
            );
        },
    );
}

#[test]
fn repair_rejects_array_recursion_on_default_stack() {
    run_depth_regression("repair_rejects_array_recursion_on_default_stack", || {
        for input in [
            "[".repeat(513),
            format!("{}{}", "[".repeat(513), "]".repeat(513)),
        ] {
            let error = jsonrepair(&input).unwrap_err();
            assert_eq!(
                error.kind,
                jsonrepair_rs::JsonRepairErrorKind::MaxDepthExceeded
            );
        }
    });
}

#[test]
fn repair_rejects_object_recursion_on_default_stack() {
    run_depth_regression("repair_rejects_object_recursion_on_default_stack", || {
        let input = format!("{}null{}", "{\"a\":".repeat(513), "}".repeat(513));
        let error = jsonrepair(&input).unwrap_err();
        assert_eq!(
            error.kind,
            jsonrepair_rs::JsonRepairErrorKind::MaxDepthExceeded
        );
    });
}

#[test]
fn repair_rejects_fence_recursion_on_default_stack() {
    run_depth_regression("repair_rejects_fence_recursion_on_default_stack", || {
        let input = format!("[{}null]", "```json\n".repeat(513));
        let error = jsonrepair(&input).unwrap_err();
        assert_eq!(
            error.kind,
            jsonrepair_rs::JsonRepairErrorKind::MaxDepthExceeded
        );
    });
}

#[test]
fn repair_observes_shared_depth_budget_on_default_stack() {
    run_depth_regression(
        "repair_observes_shared_depth_budget_on_default_stack",
        || {
            for wrapper in ["ObjectId(", "callback(", "new ObjectId(", "NumberLong("] {
                let input = format!("{}null{}", wrapper.repeat(128), ")".repeat(128));
                ok(&input, "null");
                let input = format!("{}null{}", wrapper.repeat(129), ")".repeat(129));
                let error = jsonrepair(&input).unwrap_err();
                assert_eq!(
                    error.kind,
                    jsonrepair_rs::JsonRepairErrorKind::MaxDepthExceeded
                );
            }

            let input = format!("{}null{}", "{\"a\":".repeat(128), "}".repeat(128));
            ok(&input, &input);
            let input = vec!["\"a\""; 129].join("+");
            ok(&input, &format!("\"{}\"", "a".repeat(129)));

            let prefix = format!("{}{}", "[".repeat(63), "ObjectId(".repeat(64));
            let suffix = format!("{}{}", ")".repeat(64), "]".repeat(63));
            let input = format!("{prefix}\"a\"+\"b\"{suffix}");
            let expected = format!("{}\"ab\"{}", "[".repeat(63), "]".repeat(63));
            ok(&input, &expected);
            let input = format!("{prefix}\"a\"+\"b\"+\"c\"{suffix}");
            let error = jsonrepair(&input).unwrap_err();
            assert_eq!(
                error.kind,
                jsonrepair_rs::JsonRepairErrorKind::MaxDepthExceeded
            );

            let value = format!("{}null{}", "ObjectId(".repeat(127), ")".repeat(127));
            ok(&format!("[{value},{value}]"), "[null,null]");
            let input = format!("[{}null]", "```json\n".repeat(127));
            assert!(jsonrepair(&input).is_ok());
        },
    );
}

#[test]
fn repair_rejects_deeply_nested_input() {
    run_with_default_stack(|| {
        let depth = 129;
        let input = "[".repeat(depth);
        let result = jsonrepair(&input);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(
            err.message.contains("depth"),
            "Expected depth error, got: {}",
            err.message
        );
        assert_eq!(
            err.kind,
            jsonrepair_rs::JsonRepairErrorKind::MaxDepthExceeded
        );
    });
}

#[test]
fn repair_accepts_max_depth_nesting() {
    run_with_default_stack(|| {
        let depth = 128;
        let input = "[".repeat(depth) + &"]".repeat(depth);
        assert!(jsonrepair(&input).is_ok());
    });
}

// ── 54. Idempotency ─────────────────────────────────────────────

#[test]
fn repair_is_idempotent() {
    let inputs = vec![
        "{'name': 'John'}",
        "{a: 1, b: 2,}",
        "[1, 2, /* comment */ 3]",
        "True",
        "{foo: bar}",
        "[1 2 3]",
        "```json\n{\"a\": 1}\n```",
    ];
    for input in inputs {
        let first = jsonrepair(input).unwrap();
        let second = jsonrepair(&first).unwrap();
        assert_eq!(first, second, "Not idempotent for input: {:?}", input);
    }
}

// ── 55. Output validity ─────────────────────────────────────────

#[test]
fn repair_output_is_valid_json() {
    let inputs = vec![
        "{'name': 'John'}",
        "{a: 1, b: 2,}",
        "[1, 2, 3,]",
        "True",
        "None",
        "{foo: bar}",
        "[1 2 3]",
        "\"hello\" + \" world\"",
        "// comment\n{\"a\": 1}",
        "NaN",
        "Infinity",
        "-01",
        "00e",
        "{value:-01}",
        "{undefined:1}",
        "/\t/",
        "/\x08/",
        r"/\\z/",
    ];
    for input in inputs {
        let result = jsonrepair(input).unwrap();
        assert!(
            serde_json::from_str::<serde_json::Value>(&result).is_ok(),
            "Invalid JSON output for input {:?}: {:?}",
            input,
            result
        );
    }
}

// ── 56. Error enrichment ─────────────────────────────────────────

#[test]
fn error_includes_line_and_column() {
    let input = "";
    let err = jsonrepair(input).unwrap_err();
    assert!(err.line > 0, "Expected line info in error");
    assert!(err.column > 0, "Expected column info in error");
}

#[test]
fn error_includes_kind() {
    use jsonrepair_rs::JsonRepairErrorKind;
    let err = jsonrepair("").unwrap_err();
    assert_eq!(err.kind, JsonRepairErrorKind::UnexpectedEnd);
}

// ── 57. Large and hostile input regressions ─────────────────────

#[test]
fn large_deeply_nested_truncated_array_repairs_below_limit() {
    run_with_default_stack(|| {
        let depth = 128;
        let input = format!("{}true", "[".repeat(depth));
        let expected = format!("{}true{}", "[".repeat(depth), "]".repeat(depth));

        assert_eq!(jsonrepair(&input).unwrap(), expected);
    });
}

#[test]
fn large_quoted_string_passthrough_is_valid_json() {
    let payload = "x".repeat(64 * 1024);
    let input = format!("{{\"payload\":\"{payload}\"}}");

    let repaired = jsonrepair(&input).unwrap();

    assert_eq!(repaired.len(), input.len());
    assert!(repaired.starts_with("{\"payload\":\""));
    assert!(repaired.ends_with("\"}"));
    let parsed: serde_json::Value = serde_json::from_str(&repaired).unwrap();
    assert_eq!(parsed["payload"].as_str().unwrap().len(), payload.len());
}

#[test]
fn many_block_comments_are_stripped_without_panic() {
    let input = format!("[0,{}1]", "/* hostile comment */".repeat(4 * 1024));

    assert_eq!(jsonrepair(&input).unwrap(), "[0,1]");
}

#[test]
fn repeated_repairable_invalid_escapes_are_normalized() {
    let escape_count = 4 * 1024;
    let input = format!("\"{}\"", "\\a".repeat(escape_count));

    let repaired = jsonrepair(&input).unwrap();

    assert_eq!(repaired.len(), escape_count + 2);
    let parsed: String = serde_json::from_str(&repaired).unwrap();
    assert_eq!(parsed, "a".repeat(escape_count));
}

#[test]
fn repeated_invalid_unicode_escapes_return_clear_error() {
    use jsonrepair_rs::JsonRepairErrorKind;

    let input = format!("\"{}\"", "\\uZ000".repeat(512));
    let err = jsonrepair(&input).unwrap_err();

    assert_eq!(err.kind, JsonRepairErrorKind::InvalidUnicode);
    assert_eq!(err.position, 1);
    assert!(err.message.contains("\\uZ000"));
}

#[test]
fn long_truncated_array_in_object_is_closed_without_panic() {
    let item_count = 4 * 1024;
    let input = format!("{{items:[{}", "1,".repeat(item_count));
    let expected = format!("{{\"items\":[{}]}}", vec!["1"; item_count].join(","));

    assert_eq!(jsonrepair(&input).unwrap(), expected);
}

#[test]
fn known_wrappers_closed_colon_arguments() {
    for (input, expected) in [
        (
            "{\"x\":callback(1,https://example.com/a//b,a:b)}",
            "{\"x\":[1,\"https://example.com/a//b\",\"a:b\"]}",
        ),
        (
            "{\"x\":callback(1,https://example.com/path_(a)#frag,a:b)}",
            "{\"x\":[1,\"https://example.com/path_(a)#frag\",\"a:b\"]}",
        ),
        ("{\"x\":callback(1,a:b)}", "{\"x\":[1,\"a:b\"]}"),
        ("callback(1,a:b)", "[1,\"a:b\"]"),
        ("[callback(1,a:b)]", "[[1,\"a:b\"]]"),
        ("{\"x\":callback(1,a:b,2)}", "{\"x\":[1,\"a:b\",2]}"),
        (
            "{\"x\":callback(1,a:b(foo),2)}",
            "{\"x\":[1,\"a:b(foo)\",2]}",
        ),
        (
            "{\"x\":callback(1,callback(2,a:b))}",
            "{\"x\":[1,[2,\"a:b\"]]}",
        ),
        (
            "{\"x\":callback(1,a:b),\"y\":2}",
            "{\"x\":[1,\"a:b\"],\"y\":2}",
        ),
        (
            "{\"x\":callback(1,\"y\":\"a)b\"}",
            "{\"x\":1,\"y\":\"a)b\"}",
        ),
        (
            "{\"x\":callback(1,y:foo(bar)}",
            "{\"x\":1,\"y\":\"foo(bar)\"}",
        ),
    ] {
        let repaired = jsonrepair(input).unwrap();
        assert_eq!(repaired, expected, "input {input:?}");
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap();
    }
}

#[test]
fn known_wrappers_direct_argument_boundaries() {
    for (input, expected) in [
        (
            "callback(1,\"https://example.com/path_(a))",
            "[1,\"https://example.com/path_(a)\"]",
        ),
        ("callback(1,\"foo(bar))", "[1,\"foo(bar)\"]"),
        ("callback(1,\"foo)", "[1,\"foo\"]"),
        ("callback(1,{\"a\":2)", "[1,{\"a\":2}]"),
        ("callback(1,[2)", "[1,[2]]"),
        ("callback(1,{\"a\":2,)", "[1,{\"a\":2}]"),
        ("callback(1,[2,)", "[1,[2]]"),
        ("{\"x\":callback(1,\"foo)}", "{\"x\":[1,\"foo\"]}"),
        ("[callback(1,{\"a\":2)]", "[[1,{\"a\":2}]]"),
        ("callback(1,\"foo)\")", "[1,\"foo)\"]"),
        ("callback(1,\"foo)bar\")", "[1,\"foo)bar\"]"),
        ("callback(1,\"foo(bar)\")", "[1,\"foo(bar)\"]"),
        (
            "callback(1,\"foo(\\\"bar\\\")\")",
            "[1,\"foo(\\\"bar\\\")\"]",
        ),
        ("callback(1,{\"a\":\"foo)\"})", "[1,{\"a\":\"foo)\"}]"),
        ("callback(1,[\"foo)\"])", "[1,[\"foo)\"]]"),
        ("callback(1,{a:foo)})", "[1,{\"a\":\"foo)\"}]"),
        ("callback(1,[foo)])", "[1,[\"foo)\"]]"),
        ("callback(1,{a:[\"foo)\"]})", "[1,{\"a\":[\"foo)\"]}]"),
        (
            "callback(1,\"https://example.com/path_(a)\")",
            "[1,\"https://example.com/path_(a)\"]",
        ),
    ] {
        let repaired = jsonrepair(input).unwrap();
        assert_eq!(repaired, expected, "input {input:?}");
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap();
    }
}

#[test]
fn known_wrappers_equals_properties() {
    for (input, expected) in [
        (r###"{x:callback(1,y=2}"###, r###"{"x":1,"y":2}"###),
        (r###"{"x":callback(1,"y"=2}"###, r###"{"x":1,"y":2}"###),
        (r###"{x:callback(1,'y'=2}"###, r###"{"x":1,"y":2}"###),
        (
            r###"{x:callback(1,y /*key*/ =2}"###,
            r###"{"x":1,"y"  :2}"###,
        ),
        (r###"{x:callback(1,2,y=3}"###, r###"{"x":[1,2],"y":3}"###),
        (r###"{x:callback(,y=2}"###, r###"{"x":null,"y":2}"###),
        (r###"{x:callback(,"y"=2}"###, r###"{"x":null,"y":2}"###),
        (r###"{y=2}"###, r###"{"y":2}"###),
        (r###"{"y"=2}"###, r###"{"y":2}"###),
        (r###"{x:callback(1,y=2)}"###, r###"{"x":[1,"y=2"]}"###),
        (r###"callback(1,y=2)"###, r###"[1,"y=2"]"###),
        (r###"[callback(1,y=2)]"###, r###"[[1,"y=2"]]"###),
        (
            r###"{x:callback(1,https://example.com/?y=2)}"###,
            r###"{"x":[1,"https://example.com/?y=2"]}"###,
        ),
        (r###"{x:callback(1,"y=2")}"###, r###"{"x":[1,"y=2"]}"###),
    ] {
        let repaired = jsonrepair(input).unwrap();
        assert_eq!(repaired, expected, "input {input:?}");
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap();
    }
}

#[test]
fn known_wrappers_regex_argument_boundaries() {
    for (input, expected) in [
        (r###"callback(1,/foo)"###, r###"[1,"/foo/"]"###),
        (r###"{x:callback(1,/foo)}"###, r###"{"x":[1,"/foo/"]}"###),
        (r###"[callback(1,/foo)]"###, r###"[[1,"/foo/"]]"###),
        (r###"ObjectId(/foo)"###, r###""/foo/""###),
        (r###"NumberLong(1,/foo)"###, r###"[1,"/foo/"]"###),
        (r###"callback(1,/(foo)/)"###, r###"[1,"/(foo)/"]"###),
        (r###"callback(1,/foo)/)"###, r###"[1,"/foo)/"]"###),
        (r###"callback(1,/foo\))"###, r###"[1,"/foo\\)/"]"###),
        (r###"callback(1,/[(]foo)"###, r###"[1,"/[(]foo/"]"###),
        (r###"callback(1,/[)]foo)"###, r###"[1,"/[)]foo/"]"###),
        (r###"callback(1,/foo(bar))"###, r###"[1,"/foo(bar)/"]"###),
        (r###"callback(1,/[)]/i)"###, r###"[1,"/[)]/i"]"###),
        (r###"callback(1,/foo)bar/i)"###, r###"[1,"/foo)bar/i"]"###),
        (r###"callback(1,/foo\/bar)"###, r###"[1,"/foo\\/bar/"]"###),
        (r###"/foo)"###, r###""/foo)/""###),
        (r###"/foo"###, r###""/foo/""###),
        (r###"/(foo)/"###, r###""/(foo)/""###),
        (r###"/[)]/i"###, r###""/[)]/i""###),
        (r###"{r:/foo)}"###, r###"{"r":"/foo)}/"}"###),
        (r###"callback(1,{r:/foo)/})"###, r###"[1,{"r":"/foo)/"}]"###),
        (r###"callback(1,[/foo)/])"###, r###"[1,["/foo)/"]]"###),
        (
            r###"callback(1,/foo)
{"a":3}"###,
            r###"[
[1,"/foo/"],
{"a":3}
]"###,
        ),
    ] {
        let repaired = jsonrepair(input).unwrap();
        assert_eq!(repaired, expected, "input {input:?}");
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap();
    }
}

#[test]
fn known_wrappers_closed_regex_lookahead() {
    for (input, expected) in [
        (
            r###"{x:callback(1,/}/,a:b)}"###,
            r###"{"x":[1,"/}/","a:b"]}"###,
        ),
        (
            r###"{x:callback(1,/]/,a:b)}"###,
            r###"{"x":[1,"/]/","a:b"]}"###,
        ),
        (
            r###"{x:callback(1,/(/,a:b)}"###,
            r###"{"x":[1,"/(/","a:b"]}"###,
        ),
        (
            r###"{x:callback(1,/)/,a:b)}"###,
            r###"{"x":[1,"/)/","a:b"]}"###,
        ),
        (
            r###"{x:callback(1,/[{}()]/i,a:b)}"###,
            r###"{"x":[1,"/[{}()]/i","a:b"]}"###,
        ),
        (
            r###"{x:callback(1,/\}\)\//g,a:b)}"###,
            r###"{"x":[1,"/\\}\\)\\//g","a:b"]}"###,
        ),
        (
            r###"{x:callback(1,/(a)b/,a:b)}"###,
            r###"{"x":[1,"/(a)b/","a:b"]}"###,
        ),
        (r###"callback(1,/}/,a:b)"###, r###"[1,"/}/","a:b"]"###),
        (r###"[callback(1,/}/,a:b)]"###, r###"[[1,"/}/","a:b"]]"###),
        (
            r###"{x:NumberLong(1,/}/,a=b)}"###,
            r###"{"x":[1,"/}/","a=b"]}"###,
        ),
        (
            r###"{x:callback(1,/}/,a:b),y:2}"###,
            r###"{"x":[1,"/}/","a:b"],"y":2}"###,
        ),
        (
            r###"{x:callback(1,/}/,y:2}"###,
            r###"{"x":[1,"/}/"],"y":2}"###,
        ),
        (
            r###"{x:callback(1,/}/,y=2}"###,
            r###"{"x":[1,"/}/"],"y":2}"###,
        ),
    ] {
        let repaired = jsonrepair(input).unwrap();
        assert_eq!(repaired, expected, "input {input:?}");
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap();
    }
}

#[test]
fn known_wrappers_quoted_literal_parentheses() {
    for (input, expected) in [
        (r###"callback(1,"foo)bar)"###, r###"[1,"foo)bar"]"###),
        (
            r###"{x:callback(1,"foo)bar)}"###,
            r###"{"x":[1,"foo)bar"]}"###,
        ),
        (r###"[callback(1,"foo)bar)]"###, r###"[[1,"foo)bar"]]"###),
        (r###"ObjectId("foo)bar)"###, r###""foo)bar""###),
        (r###"callback("foo)bar)"###, r###""foo)bar""###),
        (r###"callback(1,"foo)bar);"###, r###"[1,"foo)bar"]"###),
        (
            r###"callback(1,"foo)bar,baz)"###,
            r###"[1,"foo)bar","baz"]"###,
        ),
        (
            r###"callback(1,callback(2,"foo)bar))"###,
            r###"[1,[2,"foo)bar"]]"###,
        ),
        (r###"callback(1,"foo(bar))"###, r###"[1,"foo(bar)"]"###),
        (r###"callback(1,"foo)bar")"###, r###"[1,"foo)bar"]"###),
        (
            r###"callback(1,"foo\"bar)baz)"###,
            r###"[1,"foo\"bar)baz"]"###,
        ),
        (
            r###"callback(1,"https://example.com/foo)bar)"###,
            r###"[1,"https://example.com/foo)bar"]"###,
        ),
        (r###""foo)bar""###, r###""foo)bar""###),
        (r###"{x:"foo)bar}"###, r###"{"x":"foo)bar"}"###),
        (r###"callback(1,"foo)"###, r###"[1,"foo"]"###),
    ] {
        let repaired = jsonrepair(input).unwrap();
        assert_eq!(repaired, expected, "input {input:?}");
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap();
    }
}

#[test]
fn known_wrappers_repaired_quote_and_hash_lookahead() {
    for (input, expected) in [
        (
            r###"{x:callback(1,"foo,a:b)}"###,
            r###"{"x":[1,"foo","a:b"]}"###,
        ),
        (r###"callback(1,"foo,a:b)"###, r###"[1,"foo","a:b"]"###),
        (
            r###"{x:callback(1,"foo,a=b)}"###,
            r###"{"x":[1,"foo","a=b"]}"###,
        ),
        (
            r###"{x:callback(1,"foo,a:b),y:2}"###,
            r###"{"x":[1,"foo","a:b"],"y":2}"###,
        ),
        (
            r###"{x:callback(1,"foo,a:b")}"###,
            r###"{"x":[1,"foo,a:b"]}"###,
        ),
        (
            r###"{x:callback(1,"foo\"bar,a:b)}"###,
            r###"{"x":[1,"foo\"bar","a:b"]}"###,
        ),
        (
            r###"{x:callback(1,"foo)bar,a:b)}"###,
            r###"{"x":[1,"foo)bar","a:b"]}"###,
        ),
        (
            r###"{x:callback(1,foo#bar,a:b)}"###,
            r###"{"x":[1,"foo#bar","a:b"]}"###,
        ),
        (
            r###"callback(1,foo#bar,a:b)"###,
            r###"[1,"foo#bar","a:b"]"###,
        ),
        (
            r###"{x:callback(1,foo #bar,a:b)}"###,
            r###"{"x":[1,"foo #bar","a:b"]}"###,
        ),
        (
            r###"{x:callback(1,foo#bar,a=b)}"###,
            r###"{"x":[1,"foo#bar","a=b"]}"###,
        ),
        (
            r###"{x:callback(1,foo#bar,a:b),y:2}"###,
            r###"{"x":[1,"foo#bar","a:b"],"y":2}"###,
        ),
        (
            "{x:callback(1,#comment\nfoo,a:b)}",
            "{\"x\":[1,\n\"foo\",\"a:b\"]}",
        ),
        (
            "{x:callback(1,true #comment\n,a:b)}",
            "{\"x\":[1,true \n,\"a:b\"]}",
        ),
        (
            "{x:callback(1,2 #comment\n,a:b)}",
            "{\"x\":[1,2 \n,\"a:b\"]}",
        ),
        (
            r###"{x:callback(1,foo#bar,y:2}"###,
            r###"{"x":[1,"foo#bar"],"y":2}"###,
        ),
        (
            r###"{x:callback(1,"foo#bar",a:b)}"###,
            r###"{"x":[1,"foo#bar","a:b"]}"###,
        ),
        (
            r###"{x:callback(1,/#}/,a:b)}"###,
            r###"{"x":[1,"/#}/","a:b"]}"###,
        ),
        (
            r###"{x:callback(1,https://example.com/#bar,a:b)}"###,
            r###"{"x":[1,"https://example.com/#bar","a:b"]}"###,
        ),
    ] {
        let repaired = jsonrepair(input).unwrap();
        assert_eq!(repaired, expected, "input {input:?}");
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap();
    }
}

#[test]
fn known_wrappers_share_container_depth_budget() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let limit = jsonrepair(&"[".repeat(513)).unwrap_err().position;
            for wrapper in ["callback(0,", "ObjectId(", "NumberLong(", "callback("] {
                let good = format!(
                    "{}{}0){}",
                    "[".repeat(limit - 1),
                    wrapper,
                    "]".repeat(limit - 1)
                );
                let value = if wrapper == "callback(0," {
                    "[0,0]"
                } else {
                    "0"
                };
                assert_eq!(
                    jsonrepair(&good).unwrap(),
                    format!(
                        "{}{}{}",
                        "[".repeat(limit - 1),
                        value,
                        "]".repeat(limit - 1)
                    )
                );
                let input = format!("{}{}0){}", "[".repeat(limit), wrapper, "]".repeat(limit));
                let error = jsonrepair(&input).unwrap_err();
                assert_eq!(
                    error.kind,
                    jsonrepair_rs::JsonRepairErrorKind::MaxDepthExceeded
                );
                assert_eq!(error.message, "Maximum nesting depth exceeded");
                assert_eq!(error.position, limit + wrapper.find('(').unwrap());
                assert_eq!((error.line, error.column), (1, error.position + 1));
            }
            for wrapper in ["callback(0,", "ObjectId("] {
                let input = format!("{}0{}", wrapper.repeat(limit), ")".repeat(limit));
                let expected = if wrapper == "callback(0," {
                    format!("{}0{}", "[0,".repeat(limit), "]".repeat(limit))
                } else {
                    "0".to_owned()
                };
                assert_eq!(jsonrepair(&input).unwrap(), expected);
                let input = format!("{}0{}", wrapper.repeat(limit + 1), ")".repeat(limit + 1));
                let error = jsonrepair(&input).unwrap_err();
                assert_eq!(
                    error.kind,
                    jsonrepair_rs::JsonRepairErrorKind::MaxDepthExceeded
                );
                assert_eq!(error.message, "Maximum nesting depth exceeded");
                assert_eq!(
                    error.position,
                    wrapper.len() * limit + wrapper.find('(').unwrap()
                );
            }
            let input = format!(
                "{{x:{}callback(0,0){}}}",
                "[".repeat(limit - 2),
                "]".repeat(limit - 2)
            );
            assert_eq!(
                jsonrepair(&input).unwrap(),
                format!(
                    "{{\"x\":{}[0,0]{}}}",
                    "[".repeat(limit - 2),
                    "]".repeat(limit - 2)
                )
            );
            let input = format!(
                "{{x:{}callback(0,0){}}}",
                "[".repeat(limit - 1),
                "]".repeat(limit - 1)
            );
            assert_eq!(
                jsonrepair(&input).unwrap_err().kind,
                jsonrepair_rs::JsonRepairErrorKind::MaxDepthExceeded
            );
            let sibling = format!(
                "{}0{}",
                "callback(0,".repeat(limit - 1),
                ")".repeat(limit - 1)
            );
            let value = format!("{}0{}", "[0,".repeat(limit - 1), "]".repeat(limit - 1));
            assert_eq!(
                jsonrepair(&format!("[{sibling},{sibling}]")).unwrap(),
                format!("[{value},{value}]")
            );
            assert_eq!(
                jsonrepair("[callback(),callback(0),new ObjectId(\"id\"),NumberLong(1,2)]")
                    .unwrap(),
                "[null,0,\"id\",[1,2]]"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn known_wrappers_quoted_punctuation_final_close() {
    for (input, expected) in [
        ("callback(\"foo):bar)", "\"foo):bar\""),
        ("callback(1,\"foo):bar)", "[1,\"foo):bar\"]"),
        ("{x:callback(1,\"foo):bar)}", "{\"x\":[1,\"foo):bar\"]}"),
        ("[callback(1,\"foo):bar)]", "[[1,\"foo):bar\"]]"),
        ("ObjectId(\"foo):bar)", "\"foo):bar\""),
        ("callback(1,callback(2,\"foo):bar))", "[1,[2,\"foo):bar\"]]"),
        ("callback(1,\"foo) :bar);", "[1,\"foo) :bar\"]"),
        ("callback(1,\"foo):bar,a:b)", "[1,\"foo):bar\",\"a:b\"]"),
        (
            "{x:callback(1,\"foo):bar,a=b),y:2}",
            "{\"x\":[1,\"foo):bar\",\"a=b\"],\"y\":2}",
        ),
        ("callback(1,\"foo):bar\")", "[1,\"foo):bar\"]"),
        (
            "callback(1,\"foo):bar)\n{\"y\":2}",
            "[\n[1,\"foo):bar\"],\n{\"y\":2}\n]",
        ),
        (
            "{x:callback(1,\"foo):bar),y:\"baz)\"}",
            "{\"x\":[1,\"foo):bar\"],\"y\":\"baz)\"}",
        ),
        ("callback(\"foo) #comment )\n", "\"foo\" \n"),
    ] {
        let repaired = jsonrepair(input).unwrap();
        assert_eq!(repaired, expected, "input {input:?}");
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap();
    }
}

#[test]
fn known_wrappers_incomplete_regex_final_close() {
    for (input, expected) in [
        ("callback(/foo)bar)", "\"/foo)bar/\""),
        ("callback(1,/foo)bar)", "[1,\"/foo)bar/\"]"),
        ("{x:callback(1,/foo)bar)}", "{\"x\":[1,\"/foo)bar/\"]}"),
        ("[callback(1,/foo)bar)]", "[[1,\"/foo)bar/\"]]"),
        ("ObjectId(/foo)bar)", "\"/foo)bar/\""),
        ("callback(/foo):bar)", "\"/foo):bar/\""),
        ("callback(/foo)bar)baz)", "\"/foo)bar)baz/\""),
        ("callback(1,callback(2,/foo)bar))", "[1,[2,\"/foo)bar/\"]]"),
        ("callback(callback(/foo),2)", "[\"/foo/\",2]"),
        ("callback(/foo)bar(baz))", "\"/foo)bar(baz)/\""),
        ("callback(/foo)bar[()])", "\"/foo)bar[()]/\""),
        ("callback(/foo)bar\\))", "\"/foo)bar\\\\)/\""),
        ("callback(/foo) #comment )\n", "\"/foo/\" \n"),
        (
            "callback(1,/foo)bar)\n{\"y\":2}",
            "[\n[1,\"/foo)bar/\"],\n{\"y\":2}\n]",
        ),
        ("callback(/foo)bar/i)", "\"/foo)bar/i\""),
        (
            "{x:callback(/foo)bar),y:\"baz)\"}",
            "{\"x\":\"/foo)bar/\",\"y\":\"baz)\"}",
        ),
    ] {
        let repaired = jsonrepair(input).unwrap();
        assert_eq!(repaired, expected, "input {input:?}");
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap();
    }
}

#[test]
fn embedded_phrase_survives_comments_and_wrapper_terminators() {
    for (input, expected) in [
        (r#"callback("he said "hi"");"#, r#""he said \"hi\"""#),
        (r#""he said "hi"";"#, r#""he said \"hi\"""#),
        (
            r#"{"note":"say "hi"" /* note */,"v":1}"#,
            r#"{"note":"say \"hi\"" ,"v":1}"#,
        ),
        (
            "[\"note \"hi\"\" // end\r\n,2]",
            "[\"note \\\"hi\\\"\" \r\n,2]",
        ),
        ("[\"note \"hi\"\" # end\n,2]", "[\"note \\\"hi\\\"\" \n,2]"),
    ] {
        ok(input, expected);
        assert!(jsonrepair_with_options(input, RepairOptions::strict()).is_err());
        assert_eq!(
            jsonrepair_with_options(expected, RepairOptions::strict()).unwrap(),
            expected
        );
    }
    err(r#""he said "hi"")"#);
    let policy = RepairOptions::new().with_preserve_comment_markers(true);
    let literal = r##"["/* note */","// hi","# tag"]"##;
    assert_eq!(jsonrepair_with_options(literal, policy).unwrap(), literal);
}
