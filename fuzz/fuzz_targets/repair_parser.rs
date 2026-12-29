#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let input = String::from_utf8_lossy(data);

    if let Ok(repaired) = jsonrepair_rs::jsonrepair(&input) {
        jsonrepair_rs_fuzz::validate_json(repaired.as_bytes())
            .expect("successful repairs must be valid JSON");
    }
});
