//! Strongly typed credential-domain vocabulary projected over the legacy
//! structured item payload. Types in this module never carry plaintext secret
//! values in redacted detail projections.

use crate::security::secrets::SecretString;

/// Maximum fields on one credential.
pub(crate) const MAX_CREDENTIAL_FIELDS: usize = 100;
/// Maximum tags on one credential.
pub(crate) const MAX_CREDENTIAL_TAGS: usize = 100;
/// Maximum credentials returned by one list page.
pub(crate) const MAX_LIST_LIMIT: usize = 100;
/// Maximum list page-start offset accepted by the service.
pub(crate) const MAX_LIST_OFFSET: usize = 1_000_000;

/// Stable credential identifier.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CredentialId(String);

impl CredentialId {
    /// Validates and constructs an opaque legacy item identifier.
    pub(crate) fn new(value: impl Into<String>) -> Result<Self, CredentialError> {
        let value = value.into();
        validate_opaque_id(&value, "credential id")?;
        Ok(Self(value))
    }

    /// Borrows the identifier text.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// Vault identifier used by credential routing.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct VaultId(String);

impl VaultId {
    /// Validates and constructs an opaque legacy vault identifier.
    pub(crate) fn new(value: impl Into<String>) -> Result<Self, CredentialError> {
        let value = value.into();
        validate_opaque_id(&value, "vault id")?;
        Ok(Self(value))
    }

    /// Borrows the identifier text.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// Stable field key within a credential.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct FieldKey(String);

impl FieldKey {
    /// Validates and constructs a stable field key.
    pub(crate) fn new(value: impl Into<String>) -> Result<Self, CredentialError> {
        let value = value.into();
        validate_field_key(&value)?;
        Ok(Self(value))
    }

    /// Borrows the key text.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// Built-in or legacy template identifier.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TemplateId(String);

impl TemplateId {
    /// Validates and constructs a template identifier.
    pub(crate) fn new(value: impl Into<String>) -> Result<Self, CredentialError> {
        let value = value.into();
        validate_opaque_id(&value, "template id")?;
        Ok(Self(value))
    }

    /// Borrows the identifier text.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

fn invalid(message: impl Into<String>) -> CredentialError {
    CredentialError::Validation(message.into())
}

pub(crate) fn validate_opaque_id(value: &str, field: &str) -> Result<(), CredentialError> {
    if value.is_empty() || value.len() > 128 {
        return Err(invalid(format!("{field} must be 1-128 bytes")));
    }
    if !crate::shared::validation::is_legacy_opaque_id(value) {
        return Err(invalid(format!(
            "{field} has invalid opaque identifier syntax"
        )));
    }
    Ok(())
}

pub(crate) fn validate_name(value: &str) -> Result<(), CredentialError> {
    if value.is_empty() || value.len() > 256 || value.trim() != value || value.trim().is_empty() {
        return Err(invalid(
            "credential name must be 1-256 bytes without surrounding whitespace",
        ));
    }
    if value.chars().any(char::is_control) {
        return Err(invalid(
            "credential name must not contain control characters",
        ));
    }
    Ok(())
}

pub(crate) fn validate_label(value: &str, field: &str) -> Result<(), CredentialError> {
    if value.is_empty() || value.len() > 256 || value.trim().is_empty() {
        return Err(invalid(format!(
            "{field} must be 1-256 non-whitespace bytes"
        )));
    }
    if value.chars().any(char::is_control) {
        return Err(invalid(format!(
            "{field} must not contain control characters"
        )));
    }
    Ok(())
}

pub(crate) fn validate_tag(value: &str) -> Result<(), CredentialError> {
    if value.is_empty() || value.len() > 64 || value.trim() != value {
        return Err(invalid(
            "tag must be 1-64 bytes without surrounding whitespace",
        ));
    }
    if value.chars().any(char::is_control) {
        return Err(invalid("tag must not contain control characters"));
    }
    Ok(())
}

pub(crate) fn validate_field_key(value: &str) -> Result<(), CredentialError> {
    if value.is_empty() || value.len() > 128 {
        return Err(invalid("field key must be 1-128 bytes"));
    }
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return Err(invalid("field key must not be empty"));
    };
    if !first.is_ascii_lowercase() {
        return Err(invalid("field key must start with lowercase ASCII"));
    }
    let mut previous_separator = false;
    for ch in chars {
        let lowercase_or_digit = ch.is_ascii_lowercase() || ch.is_ascii_digit();
        let separator = matches!(ch, '_' | '-' | '.');
        if !lowercase_or_digit && !separator {
            return Err(invalid(
                "field key may contain only lowercase ASCII, digits, '.', '_' or '-'",
            ));
        }
        if separator && previous_separator {
            return Err(invalid("field key must not contain adjacent separators"));
        }
        previous_separator = separator;
    }
    if previous_separator {
        return Err(invalid("field key must not end with a separator"));
    }
    Ok(())
}

/// User-facing field type. The parenthesized legacy spellings required by
/// product documentation map inside `legacy_wire_name`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum CredentialFieldType {
    Text,
    Secret,
    Username,
    Password,
    ApiKey,
    Token,
    Url,
    ConnectionUri,
    Email,
    Number,
    Boolean,
    Date,
    MultilineText,
    Json,
    PrivateKey,
    PublicKey,
    Certificate,
    TotpSeed,
    RecoveryCodes,
    EnvironmentMap,
}

impl CredentialFieldType {
    /// All supported field types in stable order.
    pub(crate) const ALL: [Self; 20] = [
        Self::Text,
        Self::Secret,
        Self::Username,
        Self::Password,
        Self::ApiKey,
        Self::Token,
        Self::Url,
        Self::ConnectionUri,
        Self::Email,
        Self::Number,
        Self::Boolean,
        Self::Date,
        Self::MultilineText,
        Self::Json,
        Self::PrivateKey,
        Self::PublicKey,
        Self::Certificate,
        Self::TotpSeed,
        Self::RecoveryCodes,
        Self::EnvironmentMap,
    ];

    /// Legacy wire type spelling.
    #[must_use]
    pub(crate) const fn legacy_wire_name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Secret => "secret",
            Self::Username => "username",
            Self::Password => "password",
            Self::ApiKey => "api-key",
            Self::Token => "access-token",
            Self::Url => "url",
            Self::ConnectionUri => "connection-string",
            Self::Email => "email",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::Date => "date",
            Self::MultilineText => "multiline",
            Self::Json => "json",
            Self::PrivateKey => "private-key",
            Self::PublicKey => "public-key",
            Self::Certificate => "certificate",
            Self::TotpSeed => "totp-secret",
            Self::RecoveryCodes => "recovery-code-list",
            Self::EnvironmentMap => "environment-map",
        }
    }

    /// Parses the legacy wire spelling.
    #[must_use]
    pub(crate) fn from_legacy_wire_name(value: &str) -> Option<Self> {
        Some(match value {
            "text" => Self::Text,
            "secret" => Self::Secret,
            "username" => Self::Username,
            "password" => Self::Password,
            "api-key" => Self::ApiKey,
            "access-token" => Self::Token,
            "url" => Self::Url,
            "connection-string" => Self::ConnectionUri,
            "email" => Self::Email,
            "number" => Self::Number,
            "boolean" => Self::Boolean,
            "date" => Self::Date,
            "multiline" => Self::MultilineText,
            "json" => Self::Json,
            "private-key" => Self::PrivateKey,
            "public-key" => Self::PublicKey,
            "certificate" => Self::Certificate,
            "totp-secret" => Self::TotpSeed,
            "recovery-code-list" => Self::RecoveryCodes,
            "environment-map" => Self::EnvironmentMap,
            _ => return None,
        })
    }

    /// Types whose value must remain sensitive in the legacy coherent schema.
    #[must_use]
    pub(crate) const fn inherently_sensitive(self) -> bool {
        matches!(
            self,
            Self::Secret
                | Self::Password
                | Self::ApiKey
                | Self::Token
                | Self::ConnectionUri
                | Self::PrivateKey
                | Self::TotpSeed
                | Self::RecoveryCodes
        )
    }

    /// Whether the type uses the multiple-cardinality value representation.
    #[must_use]
    pub(crate) const fn uses_multiple_cardinality(self) -> bool {
        matches!(self, Self::RecoveryCodes | Self::EnvironmentMap)
    }
}

/// Legacy copy policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CopyPolicy {
    Allowed,
    Confirm,
    Never,
}

impl CopyPolicy {
    #[must_use]
    pub(crate) const fn wire_name(self) -> &'static str {
        match self {
            Self::Allowed => "allowed",
            Self::Confirm => "confirm",
            Self::Never => "never",
        }
    }

    #[must_use]
    pub(crate) fn from_wire(value: &str) -> Option<Self> {
        Some(match value {
            "allowed" => Self::Allowed,
            "confirm" => Self::Confirm,
            "never" => Self::Never,
            _ => return None,
        })
    }
}

/// Legacy reveal policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RevealPolicy {
    Never,
    Confirm,
    Timed,
}

impl RevealPolicy {
    #[must_use]
    pub(crate) const fn wire_name(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Confirm => "confirm",
            Self::Timed => "timed",
        }
    }

    #[must_use]
    pub(crate) fn from_wire(value: &str) -> Option<Self> {
        Some(match value {
            "never" => Self::Never,
            "confirm" => Self::Confirm,
            "timed" => Self::Timed,
            _ => return None,
        })
    }
}

/// Legacy reauthentication policy metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReauthenticationPolicy {
    Never,
    Always,
    AfterLock,
}

impl ReauthenticationPolicy {
    #[must_use]
    pub(crate) const fn wire_name(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Always => "always",
            Self::AfterLock => "after-lock",
        }
    }

    #[must_use]
    pub(crate) fn from_wire(value: &str) -> Option<Self> {
        Some(match value {
            "never" => Self::Never,
            "always" => Self::Always,
            "after-lock" => Self::AfterLock,
            _ => return None,
        })
    }
}

/// Legacy export policy metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExportPolicy {
    Never,
    EncryptedOnly,
    Guarded,
}

impl ExportPolicy {
    #[must_use]
    pub(crate) const fn wire_name(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::EncryptedOnly => "encrypted-only",
            Self::Guarded => "guarded",
        }
    }

    #[must_use]
    pub(crate) fn from_wire(value: &str) -> Option<Self> {
        Some(match value {
            "never" => Self::Never,
            "encrypted-only" => Self::EncryptedOnly,
            "guarded" => Self::Guarded,
            _ => return None,
        })
    }
}

/// Optional field validation constraints.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ValidationConstraints {
    pub min_length: Option<u64>,
    pub max_length: Option<u64>,
    pub pattern: Option<String>,
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    pub allowed_schemes: Vec<String>,
}

/// Whether a field was added inline to the item or comes from the stored
/// group template embedded in the legacy wire format. Existing vaults may
/// contain template fields; new credentials only create inline fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldOrigin {
    Template,
    Custom,
}

/// Secret-free field metadata and redacted value state.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // These are independent legacy policy/schema bits, not state-machine transitions.
pub(crate) struct CredentialField {
    pub id: String,
    pub key: FieldKey,
    pub label: String,
    pub description: Option<String>,
    pub field_type: CredentialFieldType,
    pub origin: FieldOrigin,
    pub required: bool,
    pub sensitive: bool,
    pub repeatable: bool,
    pub copyable: bool,
    pub searchable_locally: bool,
    pub show_in_preview: bool,
    pub copy_policy: CopyPolicy,
    pub reveal_policy: RevealPolicy,
    pub reauthentication_policy: ReauthenticationPolicy,
    pub export_policy: ExportPolicy,
    pub sort_order: u32,
    pub validation: ValidationConstraints,
    pub value_state: FieldValueState,
}

/// Secret-free state classification for one field value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldValueState {
    Missing,
    Empty,
    Present {
        redacted: bool,
        element_count: usize,
    },
    Inapplicable,
    Unreadable,
}

/// Redacted credential detail projection.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CredentialDetails {
    pub id: CredentialId,
    pub vault_id: VaultId,
    pub name: String,
    pub description: Option<String>,
    pub template_id: TemplateId,
    pub template_version: u32,
    pub fields: Vec<CredentialField>,
    pub tags: Vec<String>,
    pub folder_id: Option<String>,
    pub tag_ids: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    pub expires_at: Option<String>,
    pub rotation_interval_days: Option<u32>,
    pub last_rotated_at: Option<String>,
    pub last_verified_at: Option<String>,
    pub revision: u64,
    pub deleted_at: Option<String>,
    pub favorite: bool,
    pub production_sensitive: bool,
}

/// Secret-free credential summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CredentialSummary {
    pub id: CredentialId,
    pub vault_id: VaultId,
    pub name: String,
    pub description: Option<String>,
    pub template_id: TemplateId,
    pub tags: Vec<String>,
    pub folder_id: Option<String>,
    pub tag_ids: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    pub revision: u64,
    pub deleted_at: Option<String>,
    pub expires_at: Option<String>,
}

/// Typed value input. The variant determines scalar/cardinality coercion;
/// the persisted representation remains the legacy field-value wire shape.
pub(crate) enum FieldValueInput {
    Text(String),
    Secret(SecretString),
    Number(f64),
    Boolean(bool),
    MultipleText(Vec<String>),
    MultipleSecret(Vec<SecretString>),
    RecoveryCodes(Vec<SecretString>),
    EnvironmentMap(Vec<EnvironmentMapEntryInput>),
}

impl FieldValueInput {
    /// Creates an explicit independently zeroized copy for one mutation
    /// attempt. Mutation retries re-apply the operation per attempt, so
    /// each attempt consumes its own copy; the source is never exposed.
    #[must_use]
    pub(crate) fn clone_for_attempt(&self) -> Self {
        match self {
            Self::Text(value) => Self::Text(value.clone()),
            Self::Secret(value) => Self::Secret(value.clone_secret()),
            Self::Number(value) => Self::Number(*value),
            Self::Boolean(value) => Self::Boolean(*value),
            Self::MultipleText(values) => Self::MultipleText(values.clone()),
            Self::MultipleSecret(values) => {
                Self::MultipleSecret(values.iter().map(SecretString::clone_secret).collect())
            }
            Self::RecoveryCodes(values) => {
                Self::RecoveryCodes(values.iter().map(SecretString::clone_secret).collect())
            }
            Self::EnvironmentMap(entries) => Self::EnvironmentMap(
                entries
                    .iter()
                    .map(|entry| EnvironmentMapEntryInput {
                        key: entry.key.clone(),
                        value: match &entry.value {
                            EnvironmentMapValueInput::Text(value) => {
                                EnvironmentMapValueInput::Text(value.clone())
                            }
                            EnvironmentMapValueInput::Secret(value) => {
                                EnvironmentMapValueInput::Secret(value.clone_secret())
                            }
                        },
                    })
                    .collect(),
            ),
        }
    }
}

impl std::fmt::Debug for FieldValueInput {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("FieldValueInput(<redacted>)")
    }
}

/// One environment-map input entry. `secret` selects the legacy secret scalar
/// for the value; the key remains non-secret text metadata inside the vault.
pub(crate) struct EnvironmentMapEntryInput {
    pub key: String,
    pub value: EnvironmentMapValueInput,
}

impl std::fmt::Debug for EnvironmentMapEntryInput {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("EnvironmentMapEntryInput(<redacted>)")
    }
}

/// Environment-map value input.
pub(crate) enum EnvironmentMapValueInput {
    Text(String),
    Secret(SecretString),
}

impl std::fmt::Debug for EnvironmentMapValueInput {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("EnvironmentMapValueInput(<redacted>)")
    }
}

/// Three-state masked update. Because this is a typed enum rather than a
/// sentinel string, the literal redaction mask can never be interpreted as a
/// persisted value by service code.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum MaskedUpdate<T> {
    #[default]
    Keep,
    Replace(T),
    Clear,
}

/// Tag matching mode for organization-aware filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TagMatch {
    Any,
    All,
}

/// Sort keys for list operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CredentialSort {
    Name,
    CreatedAt,
    UpdatedAt,
    Template,
}

/// Sort direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SortDirection {
    Ascending,
    Descending,
}

/// Credential feature error. Messages are deliberately value-free and safe to
/// render; they may identify a field key or object class but never plaintext.
#[derive(Debug, thiserror::Error)]
pub(crate) enum CredentialError {
    /// Caller input or projected persisted data violates validation.
    #[error("validation failed: {0}")]
    Validation(String),
    /// Credential access is locked for this invocation.
    #[error("credential access is locked")]
    Locked,
    /// Unlock/authentication failed without differentiating the cause.
    #[error("credential unlock authentication failed")]
    Authentication,
    /// The passphrase/key authenticated, but current revision state could
    /// not be established against this device's trusted revision anchor:
    /// rollback, fork, tampered anchors, or a concurrent writer still
    /// publishing past the bounded snapshot budget. Deliberately distinct
    /// from `Authentication` — the passphrase may be correct, and retrying
    /// it cannot fix diverged history. Freshness must be reported honestly
    /// instead of blaming the passphrase.
    #[error("revision state could not be verified against the trusted anchor")]
    AnchorMismatch,
    /// The profile's vault or owner key artifact is absent from this device,
    /// so no passphrase can unlock anything. Deliberately distinct from
    /// Authentication: retrying a passphrase cannot fix a missing file.
    #[error("vault artifact is missing from this device")]
    ArtifactMissing,
    /// The requested object is absent.
    #[error("credential object not found")]
    NotFound,
    /// The supervised executable is absent or cannot be started. This is
    /// deliberately distinct from a missing credential object because the
    /// stable CLI taxonomy uses the supervised-execution failure class.
    #[error("managed executable was not found")]
    ExecutableNotFound,
    /// Preflight could not resolve the requested executable to a usable
    /// file. Distinct from `ExecutableNotFound` (a spawn-time failure
    /// after a usage record exists): this is validation-class, so a
    /// dry-run surfaces it before anything is written.
    #[error("executable could not be resolved during preflight")]
    ExecutableUnresolved,
    /// The combined argv + environment launch block exceeds the OS size
    /// limit, detected by preflight estimation or by the OS rejecting the
    /// spawn. The payload carries counts and byte totals only, never a
    /// value. Deliberately distinct from `Validation` (a caller-input
    /// problem) and from the generic spawn failure: the fix is fewer
    /// layers or smaller values, not a corrected path.
    #[error("launch block exceeds the OS size limit: {0}")]
    LaunchTooLarge(String),
    /// The requested non-id reference is ambiguous.
    #[error("credential reference is ambiguous")]
    Ambiguous,
    /// The database catalog is authenticated and open, but this profile has
    /// no active vault selected yet: no default vault is configured and the
    /// database holds more than one vault. Vault listing/selection are
    /// available; credential operations require an explicit selection first.
    #[error("no vault is selected for this profile")]
    VaultSelectionRequired,
    /// An active credential with the same normalized name already exists in the vault.
    #[error("an active credential with this name already exists in the vault")]
    DuplicateName,
    /// A field key is duplicated within the credential.
    #[error("field key is duplicated within the credential")]
    DuplicateFieldKey,
    /// Durable caller/object revision precondition conflict. Transient
    /// compare-and-swap or publication races are `VaultContention` instead.
    #[error("credential revision conflict")]
    Conflict,
    /// A well-formed pagination cursor was bound to a different authenticated
    /// vault generation. This is not malformed input and not a durable item
    /// revision precondition: the caller must discard the partial page set and
    /// restart enumeration from the first page at the current generation.
    #[error(
        "pagination cursor belongs to vault revision {cursor_revision}, but the current vault revision is {current_revision}"
    )]
    StaleCursor {
        /// Generation captured when the cursor was issued.
        cursor_revision: u64,
        /// Authenticated generation observed while validating the cursor.
        current_revision: u64,
    },
    /// Another writer held the vault mutation/transition lock or committed
    /// while this operation was reading/publishing its vault revision. This
    /// is vault-level contention, not a durable caller precondition failure;
    /// it is retryable once the other writer commits and the operation is
    /// re-applied to fresh state.
    #[error("vault is busy with a concurrent writer")]
    VaultContention,
    /// The same environment variable name is defined by more than one merged
    /// environment under the reject strategy. This is a durable configuration
    /// conflict, not a retryable revision conflict, so the message names the
    /// variable and the environments but never a value.
    #[error("environment variable conflict: {0}")]
    EnvironmentVariableConflict(String),
    /// Retained execution or usage history still references the object, so
    /// removal would orphan records. This is a durable state refusal, not a
    /// retryable revision conflict.
    #[error("object is referenced by execution history and cannot be removed")]
    ReferencedByHistory,
    /// Policy or explicit authorization denied the operation.
    #[error("credential authorization denied")]
    AuthorizationDenied,
    /// Explicit confirmation is required.
    #[error("explicit confirmation is required")]
    ConfirmationRequired,
    /// Operation attempted to cross the selected vault boundary.
    #[error("credential vault boundary mismatch")]
    CrossVault,
    /// Encrypted payload or persisted record is malformed/corrupt.
    #[error("credential payload is malformed or corrupt")]
    Malformed,
    /// Operation is outside the simplified Vault-to-Credential projection.
    #[error("operation is unsupported by the credential projection")]
    Unsupported,
    /// Storage state or mutation outcome is ambiguous and must be reconciled before retrying.
    #[error("credential storage state or mutation outcome is ambiguous")]
    StorageAmbiguous,
    /// Storage backend failure.
    #[error("credential storage failed")]
    Storage,
    /// Cryptographic operation failed.
    #[error("credential cryptography failed")]
    Crypto,
    /// Unexpected internal inconsistency.
    #[error("internal credential service error")]
    Internal,
}

impl CredentialError {
    /// Maps a zero-knowledge store error conservatively.
    #[must_use]
    pub(crate) fn from_store(error: crate::modules::database::store::StoreError) -> Self {
        use crate::modules::database::store::StoreError;
        match error {
            // Store conflicts are vault/database revision or publication
            // contention at this boundary. Durable caller preconditions are
            // checked by the credential/vault operation itself and remain
            // `Conflict`; conflating those two cases would make a stale
            // caller revision wait out the entire contention budget even
            // though retrying can never satisfy it.
            StoreError::Conflict => Self::VaultContention,
            StoreError::Invalid => Self::Malformed,
            StoreError::Authentication => Self::Authentication,
            StoreError::Ambiguous => Self::StorageAmbiguous,
            StoreError::Connection | StoreError::Unsupported | StoreError::Operation => {
                Self::Storage
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CredentialError, CredentialFieldType, FieldKey, validate_name};

    #[test]
    fn store_conflicts_are_transient_vault_contention_not_caller_preconditions() {
        assert!(matches!(
            CredentialError::from_store(crate::modules::database::store::StoreError::Conflict),
            CredentialError::VaultContention
        ));
    }

    #[test]
    fn all_twenty_field_types_have_legacy_wire_names() {
        assert_eq!(CredentialFieldType::ALL.len(), 20);
        assert_eq!(
            CredentialFieldType::Token.legacy_wire_name(),
            "access-token"
        );
        assert_eq!(
            CredentialFieldType::ConnectionUri.legacy_wire_name(),
            "connection-string"
        );
        assert_eq!(
            CredentialFieldType::RecoveryCodes.legacy_wire_name(),
            "recovery-code-list"
        );
        assert!(CredentialFieldType::Password.inherently_sensitive());
        assert!(!CredentialFieldType::Text.inherently_sensitive());
    }

    #[test]
    fn stable_key_and_name_validation_fail_closed() {
        assert!(FieldKey::new("api_key").is_ok());
        assert!(FieldKey::new("BadKey").is_err());
        assert!(validate_name("credential").is_ok());
        assert!(validate_name(" credential").is_err());
        assert!(validate_name("bad\nname").is_err());
    }
}
