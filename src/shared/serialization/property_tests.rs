//! Adversarial property-based and regression tests for canonical JSON and
//! canonical unpadded base64url in [`super`]. Callers enforce canonicality
//! by comparing `canonical_json(parsed)` to stored text (recovery kits,
//! key files, database documents), so decode/encode round-trips and
//! re-encode stability are load-bearing invariants.

use proptest::prelude::*;
use serde_json::{Map, Value};

/// Arbitrary decoded-value strategy: scalars plus nested arrays/objects.
/// Object keys are drawn from a small alphabet so collisions and ordering
/// permutations are exercised; values include control characters and
/// unicode that must survive JSON string escaping.
fn json_value() -> impl Strategy<Value = Value> {
    let scalar = prop_oneof![
        Just(Value::Null),
        Just(Value::Bool(true)),
        Just(Value::Bool(false)),
        any::<i64>().prop_map(Value::from),
        any::<u64>().prop_map(Value::from),
        // Floats drawn as scaled integers: arbitrary f64 bits (at any
        // magnitude) do not all survive a shortest-repr decimal round
        // trip, so draw values that are exactly representable.
        (-1_000_000i64..1_000_000i64)
            .prop_map(|scaled| f64::from(i32::try_from(scaled).unwrap_or_default()) * 0.25)
            .prop_filter("finite f64 only", |value| value.is_finite())
            .prop_map(
                |value| serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number)
            ),
        "[a-zA-Z0-9 _\\u{0}-\\u{1f}\\u{7f}\\u{e9}\\u{4e2d}-]{0,16}".prop_map(Value::String),
    ];
    scalar.prop_recursive(4, 64, 8, |inner| {
        let array = prop::collection::vec(inner.clone(), 0..6).prop_map(Value::Array);
        let object =
            prop::collection::vec((r"[abz019_]{1,4}", inner.clone()), 0..6).prop_map(|entries| {
                let mut map = Map::new();
                for (key, child) in entries {
                    map.insert(key, child);
                }
                Value::Object(map)
            });
        prop_oneof![array, object]
    })
}

/// Arbitrary byte payloads for base64url round-trips, bounded so proptest
/// stays fast.
fn byte_payload() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(any::<u8>(), 1..=64)
}

proptest! {
    /// decode(encode(x)) is structurally equal to x, and re-encoding a
    /// decoded canonical value is byte-stable. This is exactly the
    /// comparison recovery kits and key files perform against stored text.
    #[test]
    fn prop_canonical_json_round_trip_and_reencode_stability(value in json_value()) {
        let encoded = crate::shared::serialization::canonical_json(&value)
            .expect("canonical encoding of an in-memory Value");
        let decoded: Value = serde_json::from_str(&encoded)
            .expect("canonical output must parse as JSON");
        prop_assert_eq!(&decoded, &value);
        let reencoded = crate::shared::serialization::canonical_json(&decoded)
            .expect("re-encoding a decoded canonical value");
        prop_assert_eq!(&reencoded, &encoded);
    }

    /// Valid payloads round-trip through canonical base64url, the encoding
    /// contains no padding or foreign-alphabet bytes, and decoding is the
    /// exact inverse under both the exact and bounded contracts.
    #[test]
    fn prop_base64url_valid_payloads_round_trip(bytes in byte_payload()) {
        let encoded = crate::shared::serialization::encode_base64url(&bytes);
        prop_assert!(
            !encoded.contains('='),
            "canonical encoding contains padding: {:?}",
            encoded
        );
        prop_assert!(
            encoded
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'),
            "canonical encoding left the base64url alphabet: {:?}",
            encoded
        );
        prop_assert!(crate::shared::serialization::is_canonical_base64url(&encoded));
        prop_assert_eq!(
            crate::shared::serialization::decode_base64url_exact(&encoded, bytes.len()),
            Ok(bytes.clone())
        );
        prop_assert_eq!(
            crate::shared::serialization::decode_base64url_bounded(&encoded, bytes.len()),
            Ok(bytes.clone())
        );
        prop_assert_eq!(
            crate::shared::serialization::decode_base64url_exact(&encoded, bytes.len() + 1),
            Err(crate::shared::serialization::Base64UrlError::Length),
            "exact contract accepted a wrong byte length"
        );
    }

    /// Any single-character substitution with a non-alphabet byte (NUL,
    /// whitespace, padding, control, standard-base64 `+`/`/`) must make the
    /// value non-canonical and both decoders must reject it — never panic,
    /// never silently accept.
    #[test]
    fn prop_base64url_rejects_non_alphabet_mutations(
        bytes in byte_payload(),
        position in 0usize..64,
        hostile in prop_oneof![
            Just('\0'),
            Just(' '),
            Just('\n'),
            Just('\t'),
            Just('='),
            Just('+'),
            Just('/'),
            Just('\u{1b}'),
            Just('\u{fffd}'),
        ],
    ) {
        let encoded = crate::shared::serialization::encode_base64url(&bytes);
        prop_assume!(!encoded.is_empty());
        let index = position % encoded.len();
        let mut mutated: String = encoded.chars().collect();
        mutated.replace_range(index..=index, &hostile.to_string());
        prop_assert!(
            !crate::shared::serialization::is_canonical_base64url(&mutated),
            "non-alphabet mutation accepted as canonical: {mutated:?} (hostile {hostile:?})"
        );
        prop_assert!(
            crate::shared::serialization::decode_base64url_exact(&mutated, bytes.len()).is_err(),
            "exact decoder accepted non-alphabet mutation: {mutated:?}"
        );
        prop_assert!(
            crate::shared::serialization::decode_base64url_bounded(&mutated, usize::MAX).is_err(),
            "bounded decoder accepted non-alphabet mutation: {:?}",
            mutated
        );
    }

    /// Truncations of a canonical value must be rejected as non-canonical
    /// whenever they change the decoded bytes or length class, and must
    /// never panic. Single leading/trailing truncations that merely drop
    /// to a shorter valid encoding of different bytes are still caught by
    /// the exact-length contract when the original length is required.
    #[test]
    fn prop_base64url_truncation_never_panics_and_exact_rejects_shorter(
        bytes in byte_payload(),
        keep in 0usize..64,
    ) {
        let encoded = crate::shared::serialization::encode_base64url(&bytes);
        let keep = (keep % (encoded.len() + 1)).min(encoded.len());
        let truncated = &encoded[..keep];
        // Must not panic for any prefix (including empty and len % 4 == 1).
        let _ = crate::shared::serialization::is_canonical_base64url(truncated);
        let decoded = crate::shared::serialization::decode_base64url_bounded(
            truncated,
            usize::MAX,
        );
        if let Ok(decoded_bytes) = decoded {
            // A truncated encoding that still decodes must decode to a
            // strict prefix-length value, never to the original bytes
            // unless nothing was cut, and the exact contract for the
            // original length must reject it.
            if keep < encoded.len() {
                let exact = crate::shared::serialization::decode_base64url_exact(
                    truncated,
                    bytes.len(),
                );
                prop_assert!(
                    exact.is_err(),
                    "truncated encoding {:?} accepted at original length {} (decoded {:?})",
                    truncated,
                    bytes.len(),
                    decoded_bytes
                );
            }
        }
    }
}

#[test]
fn canonical_json_deep_nesting_is_stable_and_truncation_errors_without_panic() {
    // Deeply nested but valid JSON: canonical encoding must be stable
    // under decode/re-encode (callers compare against stored text).
    // Depth 100 stays below serde_json's 128 parse-recursion limit while
    // still exercising hostile nesting well past application payloads.
    let depth = 100usize;
    let mut value = Value::String("leaf".to_owned());
    for _ in 0..depth {
        value = Value::Array(vec![value]);
    }
    let encoded = crate::shared::serialization::canonical_json(&value).expect("encode deep");
    let decoded: Value = serde_json::from_str(&encoded).expect("decode deep");
    assert_eq!(decoded, value);
    assert_eq!(
        crate::shared::serialization::canonical_json(&decoded).expect("re-encode deep"),
        encoded
    );
    // Hostile truncated/mutated canonical text: parsing must fail with an
    // error (serde_json recursion limit or syntax error), never panic.
    for cut in [
        0usize,
        1,
        7,
        encoded.len() / 2,
        encoded.len().saturating_sub(1),
    ] {
        let damaged = &encoded[..cut.min(encoded.len())];
        let result: Result<Value, _> = serde_json::from_str(damaged);
        assert!(
            result.is_err(),
            "truncated canonical JSON accepted: len {cut}"
        );
    }
    let oversized = "[".repeat(10_000);
    let result: Result<Value, _> = serde_json::from_str(&oversized);
    assert!(result.is_err(), "oversized nesting accepted without error");
}

#[test]
fn base64url_odd_length_padding_whitespace_and_nul_are_rejected() {
    // Lengths congruent to 1 mod 4 are impossible in base64url.
    for value in ["A", "QUJDR", "QUJDREVGR"] {
        assert!(
            !crate::shared::serialization::is_canonical_base64url(value),
            "odd-length value accepted: {value:?}"
        );
        assert!(
            crate::shared::serialization::decode_base64url_exact(value, 8).is_err(),
            "odd-length value decoded: {value:?}"
        );
        assert!(
            crate::shared::serialization::decode_base64url_bounded(value, usize::MAX).is_err(),
            "odd-length value decoded (bounded): {value:?}"
        );
    }
    // Padding, whitespace (leading/trailing/internal), NUL, and the
    // standard-base64 alphabet must never be silently accepted.
    for value in [
        "QQ==", "QQ=", "QQ==\n", " QQ", "QQ ", "Q Q", "Q\tQ", "QQ\0", "Q\0Q", "+/+/", "AB+/",
    ] {
        assert!(
            !crate::shared::serialization::is_canonical_base64url(value),
            "hostile value accepted as canonical: {value:?}"
        );
        assert!(
            crate::shared::serialization::decode_base64url_exact(value, 64).is_err(),
            "hostile value decoded (exact): {value:?}"
        );
        assert!(
            crate::shared::serialization::decode_base64url_bounded(value, usize::MAX).is_err(),
            "hostile value decoded (bounded): {value:?}"
        );
    }
    // Empty input is non-canonical (legacy schema requires a value).
    assert!(!crate::shared::serialization::is_canonical_base64url(""));
    // Wrong exact length is a Length error, not Malformed acceptance of a
    // shorter decode.
    assert_eq!(
        crate::shared::serialization::decode_base64url_exact("QUJD", 2),
        Err(crate::shared::serialization::Base64UrlError::Length)
    );
}
