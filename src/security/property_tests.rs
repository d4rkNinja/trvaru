//! Adversarial property-based and regression tests for redaction and crypto
//! parameter validation. These exercise only verified pure entry points:
//! `bounded_argv_preview`, `RedactionPolicy::mask`, and
//! `argon2id_parameters_supported` (plus the trait-default `random_bytes`
//! bound via a stub backend).

use proptest::prelude::*;

const MARKER_SECRET: &str = "S3CR3T-MARKER-canary-value";

fn hostile_argv() -> impl Strategy<Value = Vec<String>> {
    let fragment = prop_oneof![
        Just("ordinary".to_owned()),
        Just(MARKER_SECRET.to_owned()),
        Just("[REDACTED]".to_owned()),
        Just("\u{1b}[31mRED\u{1b}[0m".to_owned()),
        Just("\u{1b}]8;;https://example.invalid\u{7}".to_owned()),
        Just("\u{0}\u{1}\u{7}\u{8}\u{b}\u{c}\u{1f}\u{7f}".to_owned()),
        Just("p\u{85}q\u{a0}r".to_owned()),
        Just("caf\u{e9}-\u{4e2d}\u{6587}-\u{1f600}".to_owned()),
        ".*".prop_map(|s: String| s.chars().take(12).collect::<String>()),
    ];
    prop::collection::vec(
        prop::collection::vec(fragment, 0..6).prop_map(|parts| parts.join("-")),
        0..6,
    )
}

fn sanitized(arg: &str) -> String {
    arg.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

proptest! {
    /// Invariants of `bounded_argv_preview`: never panics, entry/char bounds
    /// hold, every control character (C0, DEL, C1) is neutralized to `?`,
    /// truncation is marked, and re-application is idempotent.
    #[test]
    fn prop_bounded_argv_preview_bounds_sanitizes_and_is_idempotent(
        argv in hostile_argv(),
        maximum_entries in 0usize..8,
        maximum_chars in 0usize..20,
    ) {
        let preview = crate::security::redaction::bounded_argv_preview(
            &argv,
            maximum_entries,
            maximum_chars,
        );
        prop_assert_eq!(preview.len(), argv.len().min(maximum_entries));
        for (entry, source) in preview.iter().zip(argv.iter()) {
            prop_assert!(
                entry.chars().all(|c| !c.is_control()),
                "control character survived sanitization: {:?}",
                entry.chars().filter(|c| c.is_control()).collect::<Vec<_>>()
            );
            let source_chars = source.chars().count();
            if source_chars > maximum_chars {
                prop_assert!(entry.ends_with("..."), "truncation unmarked: {:?}", entry);
                prop_assert_eq!(
                    entry.chars().count(),
                    maximum_chars + 3,
                    "truncated entry exceeds bound: {:?}",
                    entry
                );
                let expected_prefix: String =
                    sanitized(source).chars().take(maximum_chars).collect();
                prop_assert!(
                    entry.starts_with(&expected_prefix),
                    "truncated entry is not a sanitized prefix"
                );
            } else {
                prop_assert_eq!(entry, &sanitized(source));
            }
        }
        let reapplied = crate::security::redaction::bounded_argv_preview(
            &preview,
            maximum_entries,
            maximum_chars,
        );
        prop_assert_eq!(&reapplied, &preview, "preview masking is not idempotent");
    }

    /// A marker secret positioned beyond the char bound must never leak into
    /// the truncated preview.
    #[test]
    fn prop_bounded_argv_preview_never_leaks_secret_beyond_char_bound(
        padding_len in 1usize..32,
        maximum_chars in 0usize..16,
    ) {
        prop_assume!(padding_len > maximum_chars);
        let arg = format!("{}{}", "A".repeat(padding_len), MARKER_SECRET);
        let preview = crate::security::redaction::bounded_argv_preview(
            &[arg],
            1,
            maximum_chars,
        );
        prop_assert_eq!(preview.len(), 1);
        prop_assert!(
            !preview[0].contains(MARKER_SECRET),
            "secret beyond char bound leaked into preview: {:?}",
            preview[0]
        );
        prop_assert!(preview[0].ends_with("..."));
    }

    /// `RedactionPolicy::mask` is constant: it never echoes any input, which
    /// is the only redaction primitive returning a fixed mask.
    #[test]
    fn prop_redaction_mask_is_constant_and_never_echoes_input(
        _input in hostile_argv(),
    ) {
        use crate::security::redaction::RedactionPolicy;
        prop_assert_eq!(RedactionPolicy::default().mask(), "[REDACTED]");
        prop_assert_eq!(RedactionPolicy::MaskedByDefault.mask(), "[REDACTED]");
    }

    /// Argon2id parameter support must exactly match the documented
    /// persistence bounds for every (memory, passes, parallelism) triple.
    #[test]
    fn prop_argon2id_parameters_supported_matches_documented_bounds(
        memory_kib in any::<u32>(),
        passes in any::<u32>(),
        parallelism in any::<u32>(),
    ) {
        use crate::security::crypto::{
            ARGON2ID_MAX_MEMORY_KIB, ARGON2ID_MAX_PARALLELISM, ARGON2ID_MAX_PASSES,
            ARGON2ID_MIN_MEMORY_KIB, ARGON2ID_MIN_PARALLELISM, ARGON2ID_MIN_PASSES,
            argon2id_parameters_supported,
        };
        let expected = (ARGON2ID_MIN_MEMORY_KIB..=ARGON2ID_MAX_MEMORY_KIB).contains(&memory_kib)
            && (ARGON2ID_MIN_PASSES..=ARGON2ID_MAX_PASSES).contains(&passes)
            && (ARGON2ID_MIN_PARALLELISM..=ARGON2ID_MAX_PARALLELISM).contains(&parallelism);
        prop_assert_eq!(
            argon2id_parameters_supported(memory_kib, passes, parallelism),
            expected
        );
    }
}

#[test]
fn osc_escape_and_marker_secret_beyond_bound_neutralized_in_argv_preview() {
    // Hostile: OSC 8 hyperlink escape carrying a marker secret past the
    // char bound. The preview must contain no ESC, no secret, and must be
    // truncated with the explicit marker.
    let hostile = format!(
        "visible{}\u{1b}]8;;https://example.invalid\u{7}{}",
        "x".repeat(24),
        MARKER_SECRET
    );
    let preview = crate::security::redaction::bounded_argv_preview(&[hostile], 1, 24);
    assert_eq!(preview.len(), 1);
    assert!(
        !preview[0].contains('\u{1b}'),
        "ESC survived: {:?}",
        preview[0]
    );
    assert!(
        !preview[0].contains('\u{7}'),
        "BEL survived: {:?}",
        preview[0]
    );
    assert!(
        !preview[0].contains(MARKER_SECRET),
        "marker secret leaked: {:?}",
        preview[0]
    );
    assert!(preview[0].ends_with("..."));
    assert_eq!(preview[0].chars().count(), 27);
}

#[test]
fn redaction_marker_text_in_argv_is_not_special_cased_and_mask_never_echoes_input() {
    // Collision guard: argv text equal to the mask string is ordinary data
    // for the preview (no special-casing), while the actual masking
    // primitive remains a constant that cannot echo an attacker-supplied
    // secret resembling the mask.
    use crate::security::redaction::{RedactionPolicy, SECRET_MASK};
    let preview = crate::security::redaction::bounded_argv_preview(
        &["[REDACTED]".to_owned(), "[REDACTED]evil".to_owned()],
        8,
        64,
    );
    assert_eq!(preview, ["[REDACTED]", "[REDACTED]evil"]);
    assert_eq!(RedactionPolicy::default().mask(), SECRET_MASK);
    assert_eq!(SECRET_MASK, "[REDACTED]");
}

#[test]
fn argon2id_boundary_values_accepted_and_adjacent_values_rejected() {
    use crate::security::crypto::{
        ARGON2ID_MAX_MEMORY_KIB, ARGON2ID_MAX_PARALLELISM, ARGON2ID_MAX_PASSES,
        ARGON2ID_MIN_MEMORY_KIB, ARGON2ID_MIN_PARALLELISM, ARGON2ID_MIN_PASSES,
        argon2id_parameters_supported,
    };
    // Exact bounds accepted.
    assert!(argon2id_parameters_supported(
        ARGON2ID_MIN_MEMORY_KIB,
        ARGON2ID_MIN_PASSES,
        ARGON2ID_MIN_PARALLELISM
    ));
    assert!(argon2id_parameters_supported(
        ARGON2ID_MAX_MEMORY_KIB,
        ARGON2ID_MAX_PASSES,
        ARGON2ID_MAX_PARALLELISM
    ));
    assert!(argon2id_parameters_supported(
        ARGON2ID_MIN_MEMORY_KIB,
        ARGON2ID_MAX_PASSES,
        ARGON2ID_MIN_PARALLELISM
    ));
    // One step outside each bound rejected (saturating to avoid underflow).
    assert!(!argon2id_parameters_supported(
        ARGON2ID_MIN_MEMORY_KIB - 1,
        ARGON2ID_MIN_PASSES,
        ARGON2ID_MIN_PARALLELISM
    ));
    assert!(!argon2id_parameters_supported(
        ARGON2ID_MAX_MEMORY_KIB + 1,
        ARGON2ID_MIN_PASSES,
        ARGON2ID_MIN_PARALLELISM
    ));
    assert!(!argon2id_parameters_supported(
        ARGON2ID_MIN_MEMORY_KIB,
        ARGON2ID_MIN_PASSES - 1,
        ARGON2ID_MIN_PARALLELISM
    ));
    assert!(!argon2id_parameters_supported(
        ARGON2ID_MIN_MEMORY_KIB,
        ARGON2ID_MAX_PASSES + 1,
        ARGON2ID_MIN_PARALLELISM
    ));
    assert!(!argon2id_parameters_supported(
        ARGON2ID_MIN_MEMORY_KIB,
        ARGON2ID_MIN_PASSES,
        ARGON2ID_MIN_PARALLELISM - 1
    ));
    assert!(!argon2id_parameters_supported(
        ARGON2ID_MIN_MEMORY_KIB,
        ARGON2ID_MIN_PASSES,
        ARGON2ID_MAX_PARALLELISM + 1
    ));
}

/// Stub backend proving the trait-default `random_bytes` length bound
/// rejects oversized requests before touching the backend. All other
/// methods are unreachable in this test.
struct StubBackend {
    fill_calls: std::sync::atomic::AtomicUsize,
}

impl crate::security::crypto::CryptoPrimitives for StubBackend {
    fn fill_random(&self, _buffer: &mut [u8]) -> Result<(), crate::security::crypto::CryptoError> {
        self.fill_calls
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    fn xchacha20poly1305_seal(
        &self,
        _key: &[u8],
        _nonce: &[u8; crate::security::crypto::AEAD_NONCE_BYTES],
        _aad: &[u8],
        _plaintext: &[u8],
    ) -> Result<
        (Vec<u8>, [u8; crate::security::crypto::AEAD_TAG_BYTES]),
        crate::security::crypto::CryptoError,
    > {
        unreachable!("stub backend: seal not under test")
    }

    fn xchacha20poly1305_open(
        &self,
        _key: &[u8],
        _nonce: &[u8; crate::security::crypto::AEAD_NONCE_BYTES],
        _aad: &[u8],
        _ciphertext: &[u8],
        _tag: &[u8; crate::security::crypto::AEAD_TAG_BYTES],
    ) -> Result<crate::security::secrets::SecretBytes, crate::security::crypto::CryptoError> {
        unreachable!("stub backend: open not under test")
    }

    fn argon2id_derive(
        &self,
        _passphrase: &[u8],
        _salt: &[u8],
        _memory_kib: u32,
        _passes: u32,
        _parallelism: u32,
        _output_len: usize,
    ) -> Result<crate::security::secrets::SecretBytes, crate::security::crypto::CryptoError> {
        unreachable!("stub backend: argon2id not under test")
    }

    fn hkdf_sha256(
        &self,
        _ikm: &[u8],
        _salt: &[u8],
        _info: &[u8],
        _output_len: usize,
    ) -> Result<crate::security::secrets::SecretBytes, crate::security::crypto::CryptoError> {
        unreachable!("stub backend: hkdf not under test")
    }

    fn hmac_sha256(
        &self,
        _key: &[u8],
        _message: &[u8],
    ) -> Result<[u8; 32], crate::security::crypto::CryptoError> {
        unreachable!("stub backend: hmac not under test")
    }

    fn sha256(&self, _data: &[u8]) -> [u8; 32] {
        unreachable!("stub backend: sha256 not under test")
    }
}

#[test]
fn random_bytes_default_rejects_oversized_length_without_touching_backend() {
    use crate::security::crypto::{CryptoError, CryptoPrimitives as _};
    let stub = StubBackend {
        fill_calls: std::sync::atomic::AtomicUsize::new(0),
    };
    // 1024 is the documented trait-default bound; 1025 must be rejected
    // as InvalidInput before any backend call.
    assert_eq!(
        stub.random_bytes(1025).map(|_| ()),
        Err(CryptoError::InvalidInput)
    );
    assert_eq!(
        stub.fill_calls.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "backend touched for oversized request"
    );
    let accepted = stub.random_bytes(1024).expect("1024 within bound");
    assert_eq!(accepted.expose_secret().len(), 1024);
    assert_eq!(stub.fill_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    let empty = stub.random_bytes(0).expect("0-length within bound");
    assert_eq!(empty.expose_secret(), b"".as_slice());
}
