//! Secret generation for `trvaru generate`.
//!
//! Generation is unbiased rejection sampling over the OS random source
//! exposed through [`CryptoPrimitives`]: enough whole bytes to cover the
//! bound are drawn and values at or above the largest multiple of the bound
//! are discarded, so every outcome is equiprobable across the full 8-1024
//! length range. For the password format each enabled character class is
//! guaranteed to appear at least once and the result is shuffled, mirroring
//! the onboarding passphrase generator's class guarantee.

use crate::modules::credential::domain::CredentialError;
use crate::security::crypto::CryptoPrimitives;
use crate::security::secrets::SecretString;

/// Minimum generated secret length (legacy contract).
pub(crate) const MIN_GENERATED_LENGTH: usize = 8;
/// Maximum generated secret length (legacy contract).
pub(crate) const MAX_GENERATED_LENGTH: usize = 1024;

const LOWER: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
const UPPER: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &[u8] = b"0123456789";
const SYMBOLS: &[u8] = b"!@#$%^&*()-_=+[]{}:,.?/";
const HEX: &[u8] = b"0123456789abcdef";
const BASE64URL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
/// Look-alike characters removed by `--exclude-ambiguous`.
const AMBIGUOUS: &[u8] = b"Il1Oo0|";

/// Alphabet selection for generated secrets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GenerateFormat {
    /// Printable password characters from the enabled classes.
    Password,
    /// Lowercase hexadecimal digits.
    Hex,
    /// Base64url alphabet characters.
    Base64Url,
}

impl GenerateFormat {
    /// Parses the CLI format word.
    pub(crate) fn parse(raw: &str) -> Result<Self, CredentialError> {
        match raw {
            "password" => Ok(Self::Password),
            "hex" => Ok(Self::Hex),
            "base64url" => Ok(Self::Base64Url),
            other => Err(CredentialError::Validation(format!(
                "generation format '{other}' is not supported (expected password, hex, or base64url)"
            ))),
        }
    }
}

/// Options for one generated secret. Boolean fields name the character
/// classes included in the password alphabet; they are ignored by the hex
/// and base64url formats.
#[derive(Debug, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)] // Each bool mirrors one independent CLI class switch.
pub(crate) struct GenerateOptions {
    /// Exact output length in characters (8-1024).
    pub(crate) length: usize,
    /// Alphabet selection.
    pub(crate) format: GenerateFormat,
    /// Include lowercase letters (password format).
    pub(crate) lowercase: bool,
    /// Include uppercase letters (password format).
    pub(crate) uppercase: bool,
    /// Include digits (password format).
    pub(crate) digits: bool,
    /// Include symbols (password format).
    pub(crate) symbols: bool,
    /// Remove look-alike characters (password format).
    pub(crate) exclude_ambiguous: bool,
}

impl GenerateOptions {
    /// Validates the option combination before any randomness is drawn.
    fn validate(&self) -> Result<(), CredentialError> {
        if !(MIN_GENERATED_LENGTH..=MAX_GENERATED_LENGTH).contains(&self.length) {
            return Err(CredentialError::Validation(format!(
                "generated secret length must be {MIN_GENERATED_LENGTH}-{MAX_GENERATED_LENGTH}"
            )));
        }
        if self.format == GenerateFormat::Password {
            let classes = self.enabled_classes();
            if classes.is_empty() {
                let _ = classes;
                return Err(CredentialError::Validation(
                    "at least one character class must be enabled for password generation"
                        .to_owned(),
                ));
            }
            if self.length < classes.len() {
                return Err(CredentialError::Validation(format!(
                    "generated secret length {} cannot include all {} enabled character classes",
                    self.length,
                    classes.len()
                )));
            }
            if self.alphabet().is_empty() {
                return Err(CredentialError::Validation(
                    "character class selection leaves an empty alphabet".to_owned(),
                ));
            }
        }
        Ok(())
    }

    /// Enabled password classes in canonical order.
    fn enabled_classes(&self) -> Vec<&'static [u8]> {
        let mut classes = Vec::new();
        if self.lowercase {
            classes.push(LOWER);
        }
        if self.uppercase {
            classes.push(UPPER);
        }
        if self.digits {
            classes.push(DIGITS);
        }
        if self.symbols {
            classes.push(SYMBOLS);
        }
        classes
    }

    /// The full sampling alphabet for this option set.
    fn alphabet(&self) -> Vec<u8> {
        match self.format {
            GenerateFormat::Hex => HEX.to_vec(),
            GenerateFormat::Base64Url => BASE64URL.to_vec(),
            GenerateFormat::Password => {
                let mut alphabet = Vec::new();
                for class in self.enabled_classes() {
                    alphabet.extend_from_slice(class);
                }
                if self.exclude_ambiguous {
                    alphabet.retain(|byte| !AMBIGUOUS.contains(byte));
                }
                alphabet
            }
        }
    }
}

/// Draws one unbiased index in `0..bound` by rejection sampling.
///
/// Enough whole bytes are drawn to represent `bound - 1`, so bounds above
/// one byte (the full shuffle range) stay unbiased instead of looping on an
/// empty acceptance window.
fn sample_index(crypto: &dyn CryptoPrimitives, bound: usize) -> Result<usize, CredentialError> {
    if bound == 0 {
        return Err(CredentialError::Internal);
    }
    if bound == 1 {
        return Ok(0);
    }
    // Smallest whole number of bytes that can represent the largest index.
    let width = ((usize::BITS - (bound - 1).leading_zeros()) as usize).div_ceil(8);
    // u128 keeps the space exact even when `usize` needs all eight bytes.
    let space = 1u128 << (width * 8);
    let bound_wide = bound as u128;
    let limit = space - (space % bound_wide);
    let mut buffer = [0u8; 8];
    loop {
        crypto
            .fill_random(&mut buffer[..width])
            .map_err(|_| CredentialError::Crypto)?;
        let value = buffer[..width].iter().fold(0u128, |accumulated, byte| {
            (accumulated << 8) | u128::from(*byte)
        });
        if value < limit {
            return usize::try_from(value % bound_wide).map_err(|_| CredentialError::Internal);
        }
    }
}

/// Picks one character from `alphabet`.
fn sample_char(crypto: &dyn CryptoPrimitives, alphabet: &[u8]) -> Result<u8, CredentialError> {
    Ok(alphabet[sample_index(crypto, alphabet.len())?])
}

/// Generates one secret honoring the class guarantee for the password
/// format (one character per enabled class, shuffled into place).
pub(crate) fn generate_secret(
    crypto: &dyn CryptoPrimitives,
    options: &GenerateOptions,
) -> Result<SecretString, CredentialError> {
    options.validate()?;
    let mut characters: Vec<u8> = Vec::with_capacity(options.length);
    if options.format == GenerateFormat::Password {
        for class in options.enabled_classes() {
            let class_alphabet: Vec<u8> = if options.exclude_ambiguous {
                class
                    .iter()
                    .copied()
                    .filter(|byte| !AMBIGUOUS.contains(byte))
                    .collect()
            } else {
                class.to_vec()
            };
            if class_alphabet.is_empty() {
                return Err(CredentialError::Validation(
                    "character class selection leaves an empty alphabet".to_owned(),
                ));
            }
            characters.push(sample_char(crypto, &class_alphabet)?);
        }
    }
    let alphabet = options.alphabet();
    while characters.len() < options.length {
        characters.push(sample_char(crypto, &alphabet)?);
    }
    // Fisher-Yates so the guaranteed class characters are not predictably
    // positioned at the front of the secret. Hex and base64url draw every
    // character independently from a uniform alphabet, so a shuffle adds no
    // value there.
    if options.format == GenerateFormat::Password {
        for index in (1..characters.len()).rev() {
            let swap_with = sample_index(crypto, index + 1)?;
            characters.swap(index, swap_with);
        }
    }
    let text = String::from_utf8(characters).map_err(|_| CredentialError::Internal)?;
    Ok(SecretString::new(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::crypto::{CryptoError, CryptoPrimitives};
    use crate::security::secrets::SecretBytes;

    /// Deterministic byte source: cycles a fixed pattern. Rejection paths
    /// are exercised by patterns containing bytes above the alphabet bound.
    /// The remaining primitives are never called by generation; they fail
    /// closed instead of pretending to be a real backend (modules may not
    /// reference infrastructure, so delegation is not an option here).
    struct StubCrypto {
        pattern: Vec<u8>,
        cursor: std::sync::atomic::AtomicUsize,
    }

    impl StubCrypto {
        fn new(pattern: &[u8]) -> Self {
            Self {
                pattern: pattern.to_vec(),
                cursor: std::sync::atomic::AtomicUsize::new(0),
            }
        }
    }

    impl CryptoPrimitives for StubCrypto {
        fn fill_random(&self, buffer: &mut [u8]) -> Result<(), CryptoError> {
            for slot in buffer {
                let index = self
                    .cursor
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                *slot = self.pattern[index % self.pattern.len()];
            }
            Ok(())
        }

        fn xchacha20poly1305_seal(
            &self,
            key: &[u8],
            nonce: &[u8; crate::security::crypto::AEAD_NONCE_BYTES],
            aad: &[u8],
            plaintext: &[u8],
        ) -> Result<(Vec<u8>, [u8; crate::security::crypto::AEAD_TAG_BYTES]), CryptoError> {
            let _ = (key, nonce, aad, plaintext);
            Err(CryptoError::OperationFailed)
        }

        fn xchacha20poly1305_open(
            &self,
            key: &[u8],
            nonce: &[u8; crate::security::crypto::AEAD_NONCE_BYTES],
            aad: &[u8],
            ciphertext: &[u8],
            tag: &[u8; crate::security::crypto::AEAD_TAG_BYTES],
        ) -> Result<SecretBytes, CryptoError> {
            let _ = (key, nonce, aad, ciphertext, tag);
            Err(CryptoError::OperationFailed)
        }

        fn argon2id_derive(
            &self,
            passphrase: &[u8],
            salt: &[u8],
            memory_kib: u32,
            passes: u32,
            parallelism: u32,
            output_len: usize,
        ) -> Result<SecretBytes, CryptoError> {
            let _ = (
                passphrase,
                salt,
                memory_kib,
                passes,
                parallelism,
                output_len,
            );
            Err(CryptoError::OperationFailed)
        }

        fn hkdf_sha256(
            &self,
            ikm: &[u8],
            salt: &[u8],
            info: &[u8],
            output_len: usize,
        ) -> Result<SecretBytes, CryptoError> {
            let _ = (ikm, salt, info, output_len);
            Err(CryptoError::OperationFailed)
        }

        fn hmac_sha256(&self, key: &[u8], message: &[u8]) -> Result<[u8; 32], CryptoError> {
            let _ = (key, message);
            Err(CryptoError::OperationFailed)
        }

        fn sha256(&self, data: &[u8]) -> [u8; 32] {
            let _ = data;
            [0u8; 32]
        }
    }

    fn options() -> GenerateOptions {
        GenerateOptions {
            length: 32,
            format: GenerateFormat::Password,
            lowercase: true,
            uppercase: true,
            digits: true,
            symbols: true,
            exclude_ambiguous: false,
        }
    }

    #[test]
    fn generated_password_has_exact_length_and_every_enabled_class() {
        let crypto = StubCrypto::new(&[7, 42, 200, 13, 99, 250, 3, 128, 64, 21]);
        let secret = generate_secret(&crypto, &options()).expect("generation succeeds");
        let text = secret.expose_secret();
        assert_eq!(text.len(), 32);
        // Failure messages name the missing class only; the generated
        // value itself is never interpolated into test output.
        assert!(
            text.bytes().any(|b| b.is_ascii_lowercase()),
            "generated password must contain a lowercase letter"
        );
        assert!(
            text.bytes().any(|b| b.is_ascii_uppercase()),
            "generated password must contain an uppercase letter"
        );
        assert!(
            text.bytes().any(|b| b.is_ascii_digit()),
            "generated password must contain a digit"
        );
        assert!(
            text.bytes()
                .any(|b| !b.is_ascii_alphanumeric() && b.is_ascii_graphic()),
            "generated password must contain a symbol"
        );
    }

    #[test]
    fn hex_and_base64url_formats_stay_inside_their_alphabets() {
        let crypto = StubCrypto::new(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
        let hex = GenerateOptions {
            format: GenerateFormat::Hex,
            length: 16,
            ..options()
        };
        let value = generate_secret(&crypto, &hex).expect("hex generation succeeds");
        assert_eq!(value.expose_secret().len(), 16);
        assert!(
            value
                .expose_secret()
                .bytes()
                .all(|b| b"0123456789abcdef".contains(&b))
        );

        let b64 = GenerateOptions {
            format: GenerateFormat::Base64Url,
            length: 24,
            ..options()
        };
        let value = generate_secret(&crypto, &b64).expect("base64url generation succeeds");
        assert_eq!(value.expose_secret().len(), 24);
        assert!(
            value
                .expose_secret()
                .bytes()
                .all(|b| BASE64URL.contains(&b))
        );
    }

    #[test]
    fn advertised_length_range_generates_for_every_format() {
        let crypto = StubCrypto::new(&(0..=255u8).collect::<Vec<_>>());
        for format in [
            GenerateFormat::Password,
            GenerateFormat::Hex,
            GenerateFormat::Base64Url,
        ] {
            for length in [MIN_GENERATED_LENGTH, 256, 257, MAX_GENERATED_LENGTH] {
                let secret = generate_secret(
                    &crypto,
                    &GenerateOptions {
                        length,
                        format,
                        ..options()
                    },
                )
                .expect("generation succeeds");
                assert_eq!(
                    secret.expose_secret().len(),
                    length,
                    "{format:?} generation at {length} characters"
                );
            }
        }
    }

    #[test]
    fn exclude_ambiguous_removes_lookalike_characters() {
        let crypto = StubCrypto::new(&[5, 17, 63, 120, 201, 33, 77, 99]);
        let value = GenerateOptions {
            exclude_ambiguous: true,
            ..options()
        };
        let secret = generate_secret(&crypto, &value).expect("generation succeeds");
        for ch in b"Il1Oo0|" {
            assert!(
                !secret.expose_secret().bytes().any(|b| b == *ch),
                "ambiguous character {ch} leaked into the generated value"
            );
        }
    }

    #[test]
    fn disabled_classes_never_appear() {
        let crypto = StubCrypto::new(&[9, 31, 55, 71, 91, 130, 170, 210]);
        let value = GenerateOptions {
            lowercase: false,
            symbols: false,
            ..options()
        };
        let secret = generate_secret(&crypto, &value).expect("generation succeeds");
        assert!(
            secret
                .expose_secret()
                .bytes()
                .all(|b| b.is_ascii_alphanumeric())
        );
        assert!(
            secret
                .expose_secret()
                .bytes()
                .any(|b| b.is_ascii_uppercase())
        );
        assert!(secret.expose_secret().bytes().any(|b| b.is_ascii_digit()));
    }

    #[test]
    fn invalid_option_combinations_fail_validation() {
        let crypto = StubCrypto::new(&[1]);
        let too_short = GenerateOptions {
            length: 7,
            ..options()
        };
        assert!(matches!(
            generate_secret(&crypto, &too_short),
            Err(CredentialError::Validation(_))
        ));
        let too_long = GenerateOptions {
            length: 1025,
            ..options()
        };
        assert!(matches!(
            generate_secret(&crypto, &too_long),
            Err(CredentialError::Validation(_))
        ));
        let no_classes = GenerateOptions {
            lowercase: false,
            uppercase: false,
            digits: false,
            symbols: false,
            ..options()
        };
        assert!(matches!(
            generate_secret(&crypto, &no_classes),
            Err(CredentialError::Validation(_))
        ));
        let bad_format = GenerateFormat::parse("rot13");
        assert!(matches!(bad_format, Err(CredentialError::Validation(_))));
    }

    #[test]
    fn consecutive_generations_differ_with_varied_randomness() {
        let crypto = StubCrypto::new(&(0..=255u8).collect::<Vec<_>>());
        let first = generate_secret(&crypto, &options()).expect("generation succeeds");
        let second = generate_secret(&crypto, &options()).expect("generation succeeds");
        assert_ne!(first.expose_secret(), second.expose_secret());
    }
}
