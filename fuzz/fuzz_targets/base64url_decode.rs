#![no_main]

use libfuzzer_sys::fuzz_target;
use trvaru::shared::serialization::{
    decode_base64url_bounded, decode_base64url_exact, encode_base64url, is_canonical_base64url,
};

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let canonical = is_canonical_base64url(text);
    match decode_base64url_bounded(text, 1_048_576) {
        Ok(decoded) => {
            // Anything the decoder accepts must be canonical and must
            // re-encode to the identical string.
            assert!(canonical, "decoder accepted non-canonical input: {text:?}");
            assert_eq!(encode_base64url(&decoded), text);
        }
        Err(_) => {
            assert!(!canonical, "decoder rejected canonical input: {text:?}");
        }
    }
    // Exact-length decode must agree with bounded decode on length.
    if let Ok(exact) = decode_base64url_exact(text, 32)
        && let Ok(bounded) = decode_base64url_bounded(text, usize::MAX)
    {
        assert_eq!(exact, bounded);
        assert_eq!(exact.len(), 32);
    }
});
