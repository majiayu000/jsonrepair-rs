#![cfg(feature = "serde")]

use jsonrepair_rs::jsonrepair_value_with_schema;
use serde_json::{json, Number};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Measure;
#[global_allocator]
static ALLOC: Measure = Measure;
thread_local! { static REQUESTS: Cell<Option<usize>> = const { Cell::new(None) }; }

fn count() {
    let _ = REQUESTS.try_with(|slot| {
        if let Some(n) = slot.get() {
            slot.set(Some(n + 1));
        }
    });
}

unsafe impl GlobalAlloc for Measure {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[test]
fn canonical_fraction_correction_avoids_decimal_scratch_allocations() {
    if Number::from_u128(u128::MAX).is_some() {
        return;
    }
    let raw = json!(vec!["1.25"; 1024]).to_string();
    let schema = json!({"type":"array","items":{"type":"number"}});
    let expected = json!(vec![1.25; 1024]);
    assert_eq!(
        jsonrepair_value_with_schema(&raw, &schema).unwrap(),
        expected
    );
    REQUESTS.with(|slot| slot.set(Some(0)));
    let actual = jsonrepair_value_with_schema(&raw, &schema).unwrap();
    let count = REQUESTS.with(|slot| slot.replace(None).unwrap());
    assert_eq!(actual, expected);
    eprintln!("1024 canonical fractions: {count} allocations");
    assert!(count < 2500, "{count}");
}

fn old_round_trips(text: &str, number: &serde_json::Number) -> bool {
    // Only arbitrary_precision can store u128::MAX. The dependency's
    // unified feature set is fixed for the process; probe once rather than
    // allocating the sentinel's decimal representation for every conversion.
    static ARBITRARY_PRECISION: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ARBITRARY_PRECISION.get_or_init(|| serde_json::Number::from_u128(u128::MAX).is_some()) {
        // Compare the retained decimal directly, since as_f64() may round
        // an exact Number.
        // Parsing can lowercase E and insert an exponent's optional + sign.
        // Compare those spellings without imposing a bound on the exponent.
        let decimal_spelling = |text: &str| text.replace('E', "e").replace("e+", "e");
        return decimal_spelling(text) == decimal_spelling(&number.to_string());
    }
    // The shortest float representation can hide rounding of large integers.
    // Render integral floats in full; ordinary fractions use JSON's decimal form.
    let rendered = match number.as_f64() {
        Some(value) if value.fract() == 0.0 => format!("{value:.0}"),
        _ => number.to_string(),
    };
    match (
        old_normalized_decimal(text),
        old_normalized_decimal(&rendered),
    ) {
        (Some(original), Some(converted)) => original == converted,
        _ => false,
    }
}

#[cfg(feature = "serde")]
fn old_normalized_decimal(text: &str) -> Option<(String, i64)> {
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, exponent),
        None => (text, "0"),
    };
    let fraction_len = mantissa
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    let negative = mantissa.starts_with('-');
    let digits: String = mantissa
        .trim_start_matches('-')
        .chars()
        .filter(|ch| *ch != '.')
        .collect();
    let significant = digits.trim_start_matches('0').trim_end_matches('0');
    if significant.is_empty() {
        // A zero mantissa is exact regardless of the exponent's magnitude.
        return Some(("0".to_owned(), 0));
    }
    let trailing_zeros = digits.len() - digits.trim_end_matches('0').len();
    let exponent = exponent
        .parse::<i64>()
        .ok()?
        .checked_sub(i64::try_from(fraction_len).ok()?)?
        .checked_add(i64::try_from(trailing_zeros).ok()?)?;
    let signed_digits = if negative {
        format!("-{significant}")
    } else {
        significant.to_owned()
    };
    Some((signed_digits, exponent))
}

#[test]
fn decimal_correction_keeps_previous_conversion_policy() {
    let schema = json!({"type":"number"});
    let mut cases = Vec::new();
    for sign in ["", "-"] {
        for integer in [
            "0",
            "1",
            "123456789",
            "9007199254740993",
            "18446744073709551616",
        ] {
            for fraction in ["", ".0", ".25", ".0000000000001", ".234567890123456789"] {
                for exponent in [
                    "",
                    "e+2",
                    "E-2",
                    "e300",
                    "e-300",
                    "e400",
                    "e-999999999999999999999",
                ] {
                    cases.push(format!("{sign}{integer}{fraction}{exponent}"));
                }
            }
        }
    }
    for text in cases {
        let expected = match text.parse::<Number>() {
            Ok(number) if number.is_i64() || number.is_u64() || old_round_trips(&text, &number) => {
                serde_json::Value::Number(number)
            }
            _ => json!(text),
        };
        assert_eq!(
            jsonrepair_value_with_schema(&json!(text).to_string(), &schema).unwrap(),
            expected,
            "{text}"
        );
    }
}
