//! Portable single-vault transfer protection.
//!
//! A vault transfer package contains the decrypted structured vault payload
//! and non-secret identity metadata. It is always sealed with a
//! passphrase-derived key before it leaves the process: Argon2id parameters
//! match the owner-key format, and XChaCha20-Poly1305 authenticates the whole
//! envelope. No plaintext secret is ever written to the transfer artifact.

use serde_json::{Value, json};

use crate::modules::database::keyfile::PassphraseDerivation;
use crate::security::crypto::{
    AEAD_NONCE_BYTES, AEAD_TAG_BYTES, CryptoPrimitives, MAX_ENVELOPE_CIPHERTEXT_BYTES,
};
use crate::security::secrets::{SecretBytes, SecretString};
use crate::shared::serialization::{canonical_json, decode_base64url_exact, encode_base64url};

use crate::modules::credential::domain::CredentialError;

pub(crate) const TRANSFER_FORMAT: &str = "trvaru-vault-transfer";
pub(crate) const TRANSFER_VERSION: u32 = 1;
pub(crate) const TRANSFER_DOMAIN: &str = "trvaru/vault-transfer/v1";
pub(crate) const TRANSFER_MAX_BYTES: u64 = 16 * 1024 * 1024;
pub(crate) const TRANSFER_MEMORY_KIB: u32 = 65_536;
pub(crate) const TRANSFER_PASSES: u32 = 3;
pub(crate) const TRANSFER_PARALLELISM: u32 = 4;

fn aad(derivation: &Value, nonce: &str) -> Vec<u8> {
    canonical_json(&json!({
        "domain": TRANSFER_DOMAIN,
        "format": TRANSFER_FORMAT,
        "version": TRANSFER_VERSION,
        "derivation": derivation,
        "nonce": nonce,
    }))
    .unwrap_or_default()
    .into_bytes()
}

fn valid_passphrase(passphrase: &SecretString) -> bool {
    let length = passphrase.expose_secret().len();
    (8..=1_048_576).contains(&length)
}

/// Seals a canonical package with a transfer passphrase.
pub(crate) fn protect(
    crypto: &dyn CryptoPrimitives,
    plaintext: &[u8],
    passphrase: &SecretString,
) -> Result<Vec<u8>, CredentialError> {
    if plaintext.is_empty()
        || plaintext.len() > MAX_ENVELOPE_CIPHERTEXT_BYTES
        || !valid_passphrase(passphrase)
    {
        return Err(CredentialError::Validation(
            "vault transfer input is empty, oversized, or has a short passphrase".into(),
        ));
    }
    let salt: [u8; 16] = crypto
        .random_bytes(16)
        .map_err(|_| CredentialError::Crypto)?
        .try_into_array()
        .ok_or(CredentialError::Crypto)?;
    let derivation = PassphraseDerivation {
        salt,
        memory_kib: TRANSFER_MEMORY_KIB,
        passes: TRANSFER_PASSES,
        parallelism: TRANSFER_PARALLELISM,
    };
    let derivation_json = derivation.to_json();
    let kek = crypto
        .argon2id_derive(
            passphrase.expose_secret().as_bytes(),
            &salt,
            derivation.memory_kib,
            derivation.passes,
            derivation.parallelism,
            32,
        )
        .map_err(|_| CredentialError::Crypto)?;
    let nonce: [u8; AEAD_NONCE_BYTES] = crypto
        .random_bytes(AEAD_NONCE_BYTES)
        .map_err(|_| CredentialError::Crypto)?
        .try_into_array()
        .ok_or(CredentialError::Crypto)?;
    let nonce_b64 = encode_base64url(&nonce);
    let authenticated = aad(&derivation_json, &nonce_b64);
    let (ciphertext, tag) = crypto
        .xchacha20poly1305_seal(kek.expose_secret(), &nonce, &authenticated, plaintext)
        .map_err(|_| CredentialError::Crypto)?;
    let document = json!({
        "format": TRANSFER_FORMAT,
        "version": TRANSFER_VERSION,
        "derivation": derivation_json,
        "nonce": nonce_b64,
        "ciphertext": encode_base64url(&ciphertext),
        "authenticationTag": encode_base64url(&tag),
    });
    let mut out = canonical_json(&document).map_err(|_| CredentialError::Internal)?;
    out.push('\n');
    Ok(out.into_bytes())
}

/// Opens a sealed transfer package. The returned plaintext stays in a
/// zeroizing buffer.
pub(crate) fn unprotect(
    crypto: &dyn CryptoPrimitives,
    bytes: &[u8],
    passphrase: &SecretString,
) -> Result<SecretBytes, CredentialError> {
    if bytes.is_empty() || bytes.len() as u64 > TRANSFER_MAX_BYTES || !valid_passphrase(passphrase)
    {
        return Err(CredentialError::Malformed);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| CredentialError::Malformed)?;
    let trimmed = text.strip_suffix('\n').ok_or(CredentialError::Malformed)?;
    if trimmed.ends_with('\n') {
        return Err(CredentialError::Malformed);
    }
    let value: Value = serde_json::from_str(trimmed).map_err(|_| CredentialError::Malformed)?;
    if canonical_json(&value).map_err(|_| CredentialError::Malformed)? != trimmed {
        return Err(CredentialError::Malformed);
    }
    let object = value.as_object().ok_or(CredentialError::Malformed)?;
    let allowed = [
        "format",
        "version",
        "derivation",
        "nonce",
        "ciphertext",
        "authenticationTag",
    ];
    if object.len() != allowed.len() || object.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(CredentialError::Malformed);
    }
    if object.get("format").and_then(Value::as_str) != Some(TRANSFER_FORMAT)
        || object.get("version").and_then(Value::as_u64) != Some(u64::from(TRANSFER_VERSION))
    {
        return Err(CredentialError::Malformed);
    }
    let derivation_value = object.get("derivation").ok_or(CredentialError::Malformed)?;
    let derivation =
        PassphraseDerivation::from_json(derivation_value).ok_or(CredentialError::Malformed)?;
    if !derivation.parameters_supported() {
        return Err(CredentialError::Malformed);
    }
    let nonce_vec = decode_base64url_exact(
        object
            .get("nonce")
            .and_then(Value::as_str)
            .ok_or(CredentialError::Malformed)?,
        AEAD_NONCE_BYTES,
    )
    .map_err(|_| CredentialError::Malformed)?;
    let nonce: [u8; AEAD_NONCE_BYTES] = nonce_vec
        .try_into()
        .map_err(|_| CredentialError::Malformed)?;
    let ciphertext = crate::shared::serialization::decode_base64url_bounded(
        object
            .get("ciphertext")
            .and_then(Value::as_str)
            .ok_or(CredentialError::Malformed)?,
        MAX_ENVELOPE_CIPHERTEXT_BYTES,
    )
    .map_err(|_| CredentialError::Malformed)?;
    let tag_vec = decode_base64url_exact(
        object
            .get("authenticationTag")
            .and_then(Value::as_str)
            .ok_or(CredentialError::Malformed)?,
        AEAD_TAG_BYTES,
    )
    .map_err(|_| CredentialError::Malformed)?;
    let tag: [u8; AEAD_TAG_BYTES] = tag_vec.try_into().map_err(|_| CredentialError::Malformed)?;
    let salt = derivation.salt;
    let kek = crypto
        .argon2id_derive(
            passphrase.expose_secret().as_bytes(),
            &salt,
            derivation.memory_kib,
            derivation.passes,
            derivation.parallelism,
            32,
        )
        .map_err(|_| CredentialError::Crypto)?;
    let nonce_b64 = encode_base64url(&nonce);
    let authenticated = aad(derivation_value, &nonce_b64);
    crypto
        .xchacha20poly1305_open(
            kek.expose_secret(),
            &nonce,
            &authenticated,
            &ciphertext,
            &tag,
        )
        .map_err(|_| CredentialError::Authentication)
}

/// Non-secret transfer metadata extracted for display after opening.
pub(crate) struct TransferMetadata {
    pub(crate) vault_id: String,
    pub(crate) label: String,
    pub(crate) created_at: String,
    pub(crate) payload: Value,
}

/// Strict package parser. Label validation is supplied by the vault service so
/// the transfer format shares exactly one product rule.
pub(crate) fn parse_package(
    plaintext: &SecretBytes,
    validate_label: impl Fn(&str) -> Result<(), CredentialError>,
) -> Result<TransferMetadata, CredentialError> {
    let value: Value = serde_json::from_slice(plaintext.expose_secret())
        .map_err(|_| CredentialError::Malformed)?;
    let object = value.as_object().ok_or(CredentialError::Malformed)?;
    let allowed = [
        "format",
        "version",
        "vaultId",
        "label",
        "createdAt",
        "exportedAt",
        "payload",
    ];
    if object.len() != allowed.len() || object.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(CredentialError::Malformed);
    }
    if object.get("format").and_then(Value::as_str) != Some("trvaru-vault-package")
        || object.get("version").and_then(Value::as_u64) != Some(1)
    {
        return Err(CredentialError::Malformed);
    }
    let vault_id = object
        .get("vaultId")
        .and_then(Value::as_str)
        .ok_or(CredentialError::Malformed)?
        .to_owned();
    crate::modules::credential::domain::validate_opaque_id(&vault_id, "vault id")
        .map_err(|_| CredentialError::Malformed)?;
    let label = object
        .get("label")
        .and_then(Value::as_str)
        .ok_or(CredentialError::Malformed)?
        .to_owned();
    validate_label(&label)?;
    let created_at = object
        .get("createdAt")
        .and_then(Value::as_str)
        .ok_or(CredentialError::Malformed)?
        .to_owned();
    if !crate::shared::time::is_canonical_timestamp(&created_at)
        || object
            .get("exportedAt")
            .and_then(Value::as_str)
            .is_none_or(|value| !crate::shared::time::is_canonical_timestamp(value))
    {
        return Err(CredentialError::Malformed);
    }
    let payload = object
        .get("payload")
        .cloned()
        .ok_or(CredentialError::Malformed)?;
    let parsed = crate::modules::credential::legacy::parse_structured_payload(&payload)?;
    if parsed.vault_id != vault_id {
        return Err(CredentialError::Malformed);
    }
    Ok(TransferMetadata {
        vault_id,
        label,
        created_at,
        payload,
    })
}

/// Builds the canonical package plaintext.
pub(crate) fn package_bytes(
    vault_id: &str,
    label: &str,
    created_at: &str,
    exported_at: &str,
    payload: &Value,
) -> Result<Vec<u8>, CredentialError> {
    let document = json!({
        "format": "trvaru-vault-package",
        "version": 1,
        "vaultId": vault_id,
        "label": label,
        "createdAt": created_at,
        "exportedAt": exported_at,
        "payload": payload,
    });
    canonical_json(&document)
        .map(String::into_bytes)
        .map_err(|_| CredentialError::Internal)
}
