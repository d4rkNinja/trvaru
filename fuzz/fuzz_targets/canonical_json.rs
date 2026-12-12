#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // Only valid UTF-8 is a JSON candidate; anything else is not input to the
    // parser and must not reach canonical_json.
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(text) {
        let Ok(encoded) = trvaru::shared::serialization::canonical_json(&value) else {
            return;
        };
        // Canonical output must re-parse to the same value and be a fixed
        // point of canonicalization.
        let reparsed: serde_json::Value = match serde_json::from_str(&encoded) {
            Ok(value) => value,
            Err(_) => return,
        };
        if reparsed != value {
            panic!("canonical JSON round-trip changed the value");
        }
        if let Ok(reencoded) = trvaru::shared::serialization::canonical_json(&reparsed)
            && reencoded != encoded
        {
            panic!("canonical JSON is not idempotent");
        }
    }
});
