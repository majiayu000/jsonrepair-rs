#![cfg(feature = "serde")]

use jsonrepair_rs::jsonrepair_value_with_schema;
use serde_json::{json, Number};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Measure;
#[global_allocator]
static ALLOC: Measure = Measure;
thread_local! {
    static SENTINEL_REQUESTS: Cell<Option<usize>> = const { Cell::new(None) };
}

fn count(size: usize) {
    // u128::MAX has 39 decimal digits. The deliberately small input,
    // schema and fractional output cannot require a string of that size.
    if size == 39 {
        let _ = SENTINEL_REQUESTS.try_with(|slot| {
            if let Some(n) = slot.get() {
                slot.set(Some(n + 1));
            }
        });
    }
}

unsafe impl GlobalAlloc for Measure {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(size);
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[test]
fn repeated_fractional_correction_does_not_allocate_precision_probe() {
    let schema = json!({"type":"number"});
    let raw = r#""1.25""#;
    let expected = json!(1.25);
    let retaining = Number::from_u128(u128::MAX).is_some();
    // Warm the public entry point once: the feature set is process-wide.
    assert_eq!(
        jsonrepair_value_with_schema(raw, &schema).unwrap(),
        expected
    );
    SENTINEL_REQUESTS.with(|slot| slot.set(Some(0)));
    for _ in 0..512 {
        assert_eq!(
            jsonrepair_value_with_schema(raw, &schema).unwrap(),
            expected
        );
    }
    let count = SENTINEL_REQUESTS.with(|slot| slot.replace(None).unwrap());
    eprintln!("retaining={retaining}; 512 conversions: {count} requests of 39 bytes");
    assert_eq!(count, 0);
}

#[test]
fn feature_specific_numeric_conversion_policy_is_unchanged() {
    let schema = json!({"type":"number"});
    let retaining = Number::from_u128(u128::MAX).is_some();
    for text in [
        "1.25",
        "0.125",
        "-1.25",
        "0",
        "-0",
        "3e2",
        "0E+8",
        "0e999999999999999999999",
        "1.234567890123456789",
        "9007199254740993.1",
        "18446744073709551617",
        "123456789012345678901234567890",
        "1E-2",
        "1e+2",
        "1e-400",
        "1e400",
        "01",
        "1.2.3",
        "not a number",
    ] {
        let raw = json!(text).to_string();
        let result = jsonrepair_value_with_schema(&raw, &schema).unwrap();
        eprintln!("policy {retaining} {text:?}: {}", result);
        if matches!(
            text,
            "1.25" | "0.125" | "-1.25" | "0" | "3e2" | "0E+8" | "1E-2" | "1e+2"
        ) {
            assert!(result.is_number(), "{text}");
        }
        if matches!(text, "01" | "1.2.3" | "not a number") {
            assert_eq!(result, json!(text));
        }
        if matches!(
            text,
            "1.234567890123456789"
                | "9007199254740993.1"
                | "18446744073709551617"
                | "123456789012345678901234567890"
        ) {
            assert_eq!(result.is_number(), retaining, "{text}");
        }
    }
}
