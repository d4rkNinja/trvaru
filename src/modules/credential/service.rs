//! Shared credential application service.
//!
//! The service projects the simplified Vault-to-Credential product model onto
//! the authenticated legacy structured payload. Unlock state is explicitly
//! invocation-scoped in this injectable service instance: there is no global
//! session, no OS-keychain claim, and no plaintext persistence. Authoritative
//! database and vault records are re-read and re-authenticated for every
//! operation.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::core::context::AppContext;
use crate::core::contracts::{
    CommandInvocation, CommandOutcome, DeferredFeatureService, FeatureArea, FeatureService,
};
use crate::core::errors::AppError;
use crate::core::types::time::Clock;
use crate::modules::credential::clipboard::{ClipboardPort, MAX_CLIPBOARD_CLEAR_SECONDS};
use crate::modules::credential::domain::{
    CopyPolicy, CredentialDetails, CredentialError, CredentialFieldType, CredentialSort,
    CredentialSummary, EnvironmentMapValueInput, ExportPolicy, FieldValueInput,
    MAX_CREDENTIAL_FIELDS, MAX_CREDENTIAL_TAGS, MAX_LIST_LIMIT, MAX_LIST_OFFSET, MaskedUpdate,
    ReauthenticationPolicy, RevealPolicy, SortDirection, TagMatch, ValidationConstraints,
    validate_field_key, validate_label, validate_name, validate_opaque_id, validate_tag,
};
use crate::modules::credential::legacy::{
    LegacyFieldDefinition, LegacyGroup, LegacyItem, LegacyStoredFieldValue, LegacyTemplate,
    StructuredVaultPayload, empty_field_value, missing_field_value, parse_structured_payload,
    present_value_from_input, project_credential, structured_payload_to_value,
    validate_structured_payload,
};
use crate::modules::credential::organization::{
    descendant_folder_ids, ensure_tag_ids, folder_index, resolve_tag_ids,
};
/// Legacy group identifier for credentials created without a template.
/// The storage format requires every item to reference a group carrying an
/// embedded template object; new credentials use this single zero-field
/// group shape so stored data stays byte-compatible with existing vaults.
pub(crate) const CUSTOM_GROUP_ID: &str = "service.template.custom.v1";
/// Legacy template identifier stored on template-less items.
pub(crate) const CUSTOM_TEMPLATE_ID: &str = "template.custom";
/// Display name of the template-less group.
const CUSTOM_GROUP_NAME: &str = "Custom credential";
/// Bounded deadline for re-reading a snapshot that raced a concurrent
/// publication between the encrypted container and its revision anchor. The
/// writer holds the transition lock across both fsyncs, so under heavy
/// parallel load the mixed snapshot can persist far longer than a few
/// milliseconds; a genuine authentication failure still fails closed at the
/// deadline.
const UNLOCK_SNAPSHOT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);
/// Upper bound for the jittered delay between snapshot re-reads.
const UNLOCK_SNAPSHOT_MAX_DELAY: std::time::Duration = std::time::Duration::from_millis(100);
/// Bounded retry budget for vault-mutation contention. The cross-process
/// locks are intentionally non-blocking (`LockPort` has no wait primitive),
/// so independent parallel writers serialize by retrying the whole
/// lock → read → apply → seal → compare-and-swap → anchor sequence against
/// the latest committed revision. Only `Conflict` (revision precondition /
/// CAS) and `VaultContention` (lock busy) retry; every other error fails
/// immediately and is never retried into a duplicate write.
const MUTATION_CONTENTION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(180);
const MUTATION_CONTENTION_INITIAL_CAP: std::time::Duration = std::time::Duration::from_millis(50);
const MUTATION_CONTENTION_MAX_CAP: std::time::Duration = std::time::Duration::from_millis(500);
/// Bounded budget for re-reading after a transient mid-publication store
/// read. Shorter than the write budget: a read only waits for one peer
/// publication to land, and a stable failure must still surface promptly.
const READ_CONTENTION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Full-jitter backoff state. This decorrelates competing writers only; it
/// is never used for keys, identifiers, or authorization.
fn mutation_contention_delay(state: &mut u64, cap: std::time::Duration) -> std::time::Duration {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    let bound = u64::try_from(cap.as_millis()).unwrap_or(u64::MAX).max(1);
    std::time::Duration::from_millis(1 + (*state % bound))
}

fn mutation_contention_seed() -> u64 {
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x9e37_79b9_7f4a_7c15, |duration| {
            duration.as_secs().rotate_left(32) ^ u64::from(duration.subsec_nanos())
        });
    time ^ u64::from(std::process::id()).rotate_left(32) | 1
}

/// Builds the zero-field group every new credential belongs to.
fn custom_group(vault_id: &str, timestamp: &str) -> LegacyGroup {
    LegacyGroup {
        id: CUSTOM_GROUP_ID.to_owned(),
        vault_id: vault_id.to_owned(),
        project_context_id: "project.default".to_owned(),
        name: CUSTOM_GROUP_NAME.to_owned(),
        slug: None,
        aliases: Vec::new(),
        description: Some("A credential composed entirely of inline fields.".to_owned()),
        icon: None,
        color_token: None,
        tags: Vec::new(),
        notes: Vec::new(),
        template: LegacyTemplate {
            id: CUSTOM_TEMPLATE_ID.to_owned(),
            name: CUSTOM_GROUP_NAME.to_owned(),
            version: 1,
            fields: Vec::new(),
            created_at: timestamp.to_owned(),
            updated_at: timestamp.to_owned(),
        },
        sort_order: 1,
        revision: 0,
        created_at: timestamp.to_owned(),
        updated_at: timestamp.to_owned(),
        archived_at: None,
        deleted_at: None,
    }
}
use crate::modules::database::anchor::{
    logical_anchor_from_bootstrap, observed_anchor_metadata, publish_current_anchor,
    same_anchor_metadata, verify_anchor_file_against_observed, verify_anchor_transition,
    verify_current_anchor_exact,
};
use crate::modules::database::crypto::{
    DatabaseAad, VAULT_PAYLOAD_DIGEST_DOMAIN, metadata_digest, seal_envelope,
};
use crate::modules::database::documents::{DatabaseDocument, VaultDocument};
use crate::modules::database::factory::{verify_and_open_vault, verify_catalog, verify_owner_slot};
use crate::modules::database::keyfile::{
    KEYFILE_MAX_BYTES, KeyFilePayloadKind, OpenedKeyFile, open_key_file_rich,
    serialize_local_share_key_file,
};
use crate::modules::database::store::{
    DatabaseStoreFactoryPort, DatabaseStorePort, DatabaseVaultRead, StoreError,
};
use crate::modules::profile::access::{read_registry, registry_path, resolve_profile};
use crate::modules::profile::registry::{ProfileEntry, ProfileStorage};
use crate::modules::vault::payload::{VaultAad, vault_seal};
use crate::security::crypto::{CryptoPrimitives, KEY_BYTES};
use crate::security::protection::{
    LockGuard, LockPort, PathOccupant, ProtectedFileSystemPort, ProtectionErrorKind,
};
use crate::security::secrets::{SecretBytes, SecretString, constant_time_eq};
use crate::shared::identifiers::prefixed_uuid4_from_bytes;
use crate::shared::paths::ProtectedPathBuf;
use crate::shared::serialization::canonical_json;
use crate::shared::time::format_canonical_timestamp;
use crate::shared::validation::MAX_LEGACY_SAFE_REVISION;

fn invalid(message: impl Into<String>) -> CredentialError {
    CredentialError::Validation(message.into())
}

fn validate_optional_timestamp(value: Option<&str>, field: &str) -> Result<(), CredentialError> {
    if let Some(value) = value
        && !crate::shared::time::is_canonical_timestamp(value)
    {
        return Err(invalid(format!(
            "{field} must use the canonical timestamp shape"
        )));
    }
    Ok(())
}

fn validate_constraints_input(validation: &ValidationConstraints) -> Result<(), CredentialError> {
    if validation.min_length.is_some_and(|value| value > 1_048_576)
        || validation
            .max_length
            .is_some_and(|value| value == 0 || value > 1_048_576)
        || validation.allowed_schemes.len() > 16
        || validation
            .allowed_schemes
            .iter()
            .any(|scheme| scheme.is_empty() || scheme.len() > 32)
        || validation.minimum.is_some_and(|value| !value.is_finite())
        || validation.maximum.is_some_and(|value| !value.is_finite())
    {
        return Err(invalid(
            "field validation constraints are outside legacy bounds",
        ));
    }
    if let Some(pattern) = &validation.pattern
        && !matches!(
            pattern.as_str(),
            "ascii" | "lowercase-ascii" | "alphanumeric-ascii" | "hostname" | "ipv4" | "base64url"
        )
    {
        return Err(invalid("field named validation is unsupported"));
    }
    Ok(())
}

fn now_string(clock: &dyn Clock) -> String {
    format_canonical_timestamp(clock.now()).unwrap_or_else(|| "1970-01-01T00:00:00.000Z".into())
}

fn fresh_uuid(crypto: &dyn CryptoPrimitives, prefix: &str) -> Result<String, CredentialError> {
    let bytes = crypto
        .random_bytes(16)
        .map_err(|_| CredentialError::Crypto)?;
    let mut raw = [0u8; 16];
    raw.copy_from_slice(bytes.expose_secret());
    Ok(prefixed_uuid4_from_bytes(prefix, &raw))
}

/// Resolves the stable key for a new custom field.
///
/// Callers may supply a key explicitly (validated against the stable-key
/// grammar); an empty key means the service generates one, per
/// `docs/contracts/credential-fields.md`: derive from the label only when
/// the label already satisfies the grammar, otherwise generate a
/// collision-checked opaque key. `taken` carries every active key the new
/// key must not shadow (template and custom fields of the credential, plus
/// keys already assigned in the same request). Generated keys are
/// permanent once stored, exactly like caller-supplied ones.
fn resolve_field_key(
    requested: &str,
    label: &str,
    crypto: &dyn CryptoPrimitives,
    taken: &std::collections::BTreeSet<String>,
) -> Result<String, CredentialError> {
    if !requested.is_empty() {
        validate_field_key(requested)?;
        if taken.contains(requested) {
            return Err(CredentialError::DuplicateFieldKey);
        }
        return Ok(requested.to_owned());
    }
    if validate_field_key(label).is_ok() && !taken.contains(label) {
        return Ok(label.to_owned());
    }
    if validate_label(label, "field label").is_err() {
        return Err(invalid("field label is invalid"));
    }
    for attempt in 0..16u32 {
        let base = match attempt {
            0 => "field".to_owned(),
            _ => fresh_uuid(crypto, "field-")?,
        };
        let candidate = (1..=100u32)
            .map(|n| {
                if n == 1 {
                    base.clone()
                } else {
                    format!("{base}-{n}")
                }
            })
            .find(|candidate| !taken.contains(candidate));
        if let Some(candidate) = candidate {
            validate_field_key(&candidate)?;
            return Ok(candidate);
        }
    }
    Err(invalid("unable to generate a unique field key"))
}

/// Non-secret/secret routing needed to reopen zero-knowledge storage inside
/// this invocation. A MongoDB URI is never persisted in the profile; when one
/// is supplied for unlock it is held only in this zeroizing in-memory routing
/// value and dropped on lock/drop.
pub(crate) enum StorageRouting {
    File {
        data_file: String,
    },
    MongoDb {
        uri: SecretString,
        database: String,
        database_collection: String,
        vault_collection: String,
        allow_insecure_transport: bool,
    },
}

impl std::fmt::Debug for StorageRouting {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("StorageRouting(<redacted>)")
    }
}

pub(crate) struct UnlockedState {
    pub(crate) profile_id: String,
    pub(crate) database_id: String,
    // The selected vault, when one has been resolved for this invocation.
    // `None` means the authenticated catalog is open but no vault is active
    // yet (a profile without a default facing a multi-vault database):
    // listing and selecting vaults are available, credential operations are
    // not. Resolving an explicit target switches this to `Some`.
    pub(crate) vault_id: Option<String>,
    pub(crate) key_file: String,
    // Revision position proven at unlock. Post-unlock reads/writes refuse
    // to move backwards from it (or sideways at the same revision with a
    // different digest): another enrolled client may have advanced state,
    // but a rollback or fork must never be served or silently adopted.
    // While no vault is selected only the database revision is meaningful;
    // vault selection re-baselines the vault fields to the selected vault.
    pub(crate) unlock_database_revision: u64,
    pub(crate) unlock_vault_revision: u64,
    pub(crate) unlock_vault_metadata_digest: String,
    pub(crate) database_root: Zeroizing<[u8; KEY_BYTES]>,
    pub(crate) vault_root: Zeroizing<[u8; KEY_BYTES]>,
    pub(crate) routing: StorageRouting,
    pub(crate) config_dir: Option<String>,
}

impl std::fmt::Debug for UnlockedState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("UnlockedState")
            .field("profile_id", &self.profile_id)
            .field("database_id", &self.database_id)
            .field("vault_id", &self.vault_id)
            .field("database_root", &"<redacted>")
            .field("vault_root", &"<redacted>")
            .finish_non_exhaustive()
    }
}

impl UnlockedState {
    /// Switches the active vault to one whose catalog, wrapped root, and
    /// payload the caller just fully authenticated, re-baselining the
    /// session revision position to that vault's proven state. Without
    /// this, the previous vault's position would falsely read as a
    /// rollback against the new vault.
    pub(crate) fn switch_active_vault(
        &mut self,
        vault: &VaultDocument,
        vault_root: Zeroizing<[u8; KEY_BYTES]>,
    ) {
        self.vault_id = Some(vault.id.clone());
        self.vault_root = vault_root;
        self.unlock_database_revision = vault.database_revision;
        self.unlock_vault_revision = vault.revision;
        self.unlock_vault_metadata_digest
            .clone_from(&vault.payload_metadata_digest);
    }
}

/// One fully authenticated vault snapshot, including the local revision
/// anchor that is published separately from the encrypted container.
struct AuthenticatedSnapshot {
    database: DatabaseDocument,
    vault: VaultDocument,
    database_root: Zeroizing<[u8; KEY_BYTES]>,
    vault_root: Zeroizing<[u8; KEY_BYTES]>,
    plaintext: SecretBytes,
}

/// The result of authenticating a database catalog at unlock: either one
/// vault was resolved and fully opened, or the catalog is open with no
/// vault selected because this profile has no default and the database
/// holds multiple vaults. The selection-required arm carries no vault root
/// or payload — nothing past the catalog was authenticated for a specific
/// vault, and credential operations stay refused until a selection is made
/// through the fully authenticating vault service.
enum AuthenticatedCatalog {
    Vault(Box<AuthenticatedSnapshot>),
    SelectionRequired {
        database: Box<DatabaseDocument>,
        database_root: Zeroizing<[u8; KEY_BYTES]>,
    },
}

/// Unlock request. The passphrase is operation-scoped input; it is not stored
/// by the service after key derivation/unwrapping completes.
pub(crate) struct UnlockRequest {
    pub passphrase: SecretString,
    pub profile_id: Option<String>,
    pub config_dir: Option<String>,
    pub vault_id: Option<String>,
    pub mongo_uri: Option<SecretString>,
    pub allow_insecure_transport: bool,
}

impl std::fmt::Debug for UnlockRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("UnlockRequest(<redacted>)")
    }
}

/// Secret-free receipt for a verified encrypted vault migration snapshot.
/// The snapshot contains only the already-encrypted database/vault records;
/// decrypted payload plaintext is never written to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VaultMigrationBackupReceipt {
    pub path: String,
    pub database_id: String,
    pub vault_id: String,
    pub database_revision: u64,
    pub vault_revision: u64,
    pub bytes: u64,
    pub readback_verified: bool,
}

/// Internal restoration annotation consumed by the central mutation snapshot
/// engine. Interfaces never control whether snapshots are created.
#[derive(Debug, Clone)]
pub(crate) struct SnapshotMutationContext {
    pub(crate) change_category: String,
    pub(crate) change_summary: String,
    pub(crate) changed_fields: Vec<String>,
    pub(crate) changed_fields_override: bool,
    pub(crate) restored_from_version: Option<String>,
}

/// Secret-free access status.
///
/// `storage_kind`/`storage_location` name where the resolved profile's data
/// lives so the unlock screen can tell the user which vault on disk a locked
/// installation belongs to (local file path, or Mongo database/collection).
/// The location is routing metadata only: no URI, credentials, or key
/// material ever travels in this struct.
///
/// `storage_file_present` / `key_file_present` report whether the local
/// artifacts the resolved profile points at actually exist on disk right
/// now (`false` means verified absent or unsafe to inspect; `None` means
/// not applicable, e.g. MongoDB routing or no resolved profile). A profile
/// registry entry alone never proves a vault file exists — the unlock
/// surface must say so instead of claiming the vault is stored.
///
/// `vault_selection_required` is true when the catalog authenticated but no
/// vault could be resolved (no explicit target, no profile default, and
/// multiple vaults): `locked` stays false and `vault_id` stays `None`, and
/// the interface must offer a vault choice instead of treating the profile
/// as unlocked into a vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AccessStatus {
    pub locked: bool,
    pub profile_id: Option<String>,
    pub database_id: Option<String>,
    pub vault_id: Option<String>,
    pub vault_selection_required: bool,
    pub storage_kind: Option<String>,
    pub storage_location: Option<String>,
    pub storage_file_present: Option<bool>,
    pub key_file_present: Option<bool>,
}

struct ResolvedLockedProfile {
    profile_id: String,
    storage_kind: String,
    storage_location: String,
    storage_file_present: Option<bool>,
    key_file_present: Option<bool>,
}

/// Credential reference by opaque id or exact active name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CredentialReference {
    Id(String),
    Name(String),
    /// Legacy structured addressing: project-context name -> service/group
    /// name -> item title. Ambiguity and missing path segments fail closed.
    Structured {
        context: String,
        service: String,
        item: String,
    },
}

/// Inline custom-field definition and optional initial value. `key` is the
/// caller-supplied stable key; an empty key asks the service to generate a
/// collision-checked one (derived from the label when it already satisfies
/// the stable-key grammar, otherwise opaque) — see
/// `docs/contracts/credential-fields.md`.
pub(crate) struct CustomFieldInput {
    pub key: String,
    pub label: String,
    pub description: Option<String>,
    pub field_type: CredentialFieldType,
    pub required: bool,
    pub repeatable: bool,
    /// `None` chooses the safe default: inherently sensitive types are
    /// sensitive, all other types start non-sensitive unless explicitly set.
    pub sensitive: Option<bool>,
    pub validation: ValidationConstraints,
    pub value: Option<FieldValueInput>,
}

impl std::fmt::Debug for CustomFieldInput {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CustomFieldInput")
            .field("key", &self.key)
            .field("field_type", &self.field_type)
            .field("value", &"<redacted>")
            .finish_non_exhaustive()
    }
}

/// Create request. Credentials are composed entirely of inline fields;
/// there is no template selection.
pub(crate) struct CreateCredentialRequest {
    pub vault_id: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub folder: Option<String>,
    pub tags: Vec<String>,
    pub expires_at: Option<String>,
    pub rotation_interval_days: Option<u32>,
    pub custom_fields: Vec<CustomFieldInput>,
}

impl std::fmt::Debug for CreateCredentialRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("CreateCredentialRequest(<redacted>)")
    }
}

/// List/query request.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct ListCredentialsRequest {
    pub vault_id: Option<String>,
    pub query: Option<String>,
    /// Match the query exactly instead of case-insensitively.
    pub case_sensitive: bool,
    pub tags: Vec<String>,
    pub tag_match: TagMatch,
    pub without_tags: bool,
    pub folder: Option<String>,
    pub unfiled: bool,
    pub include_descendants: bool,
    pub include_removed: bool,
    pub sort: CredentialSort,
    pub direction: SortDirection,
    pub offset: usize,
    pub limit: usize,
}

/// List result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CredentialListPage {
    pub items: Vec<CredentialSummary>,
    pub total: usize,
    pub offset: usize,
    pub limit: usize,
    /// Authenticated vault revision at the instant the page was read.
    pub vault_revision: u64,
}

/// Mutation receipt with both item and vault revisions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CredentialMutationReceipt {
    pub credential_id: String,
    pub credential_revision: u64,
    pub vault_revision: u64,
}

/// One typed field-value update.
pub(crate) struct FieldValueUpdate {
    pub key: String,
    pub value: MaskedUpdate<FieldValueInput>,
}

impl std::fmt::Debug for FieldValueUpdate {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("FieldValueUpdate(<redacted>)")
    }
}

/// Broad credential update. Every patch is independently Keep/Replace/Clear.
pub(crate) struct UpdateCredentialRequest {
    pub vault_id: Option<String>,
    pub reference: CredentialReference,
    pub expected_revision: u64,
    pub name: MaskedUpdate<String>,
    pub description: MaskedUpdate<String>,
    pub tags: MaskedUpdate<Vec<String>>,
    pub expires_at: MaskedUpdate<String>,
    pub rotation_interval_days: MaskedUpdate<u32>,
    pub field_updates: Vec<FieldValueUpdate>,
}

impl std::fmt::Debug for UpdateCredentialRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("UpdateCredentialRequest(<redacted>)")
    }
}

/// Rename request.
#[derive(Debug, Clone)]
pub(crate) struct RenameCredentialRequest {
    pub vault_id: Option<String>,
    pub reference: CredentialReference,
    pub expected_revision: u64,
    pub new_name: String,
}

/// Remove request. `confirmation_name` must exactly equal the current name.
#[derive(Debug, Clone)]
pub(crate) struct RemoveCredentialRequest {
    pub vault_id: Option<String>,
    pub reference: CredentialReference,
    pub expected_revision: u64,
    pub confirmation_name: String,
}

/// Duplicate request. Duplication copies secret-bearing values inside the
/// encrypted payload and therefore requires explicit authorization.
#[derive(Debug, Clone)]
pub(crate) struct DuplicateCredentialRequest {
    pub vault_id: Option<String>,
    pub reference: CredentialReference,
    pub new_name: String,
    pub explicitly_authorized: bool,
}

/// Reveal request.
#[derive(Debug, Clone)]
pub(crate) struct RevealFieldRequest {
    pub vault_id: Option<String>,
    pub reference: CredentialReference,
    pub field_key: String,
    pub confirmed: bool,
}

/// Revealed environment-map entry.
pub(crate) struct RevealedEnvironmentEntry {
    pub key: String,
    pub value: EnvironmentMapValueInput,
}

/// Exact typed plaintext return for an authorized reveal. `Debug` is redacted.
pub(crate) enum RevealedFieldValue {
    /// Explicit legacy empty state: a byte-for-byte zero-length value.
    Empty,
    Text(String),
    Secret(SecretString),
    Number(f64),
    Boolean(bool),
    MultipleText(Vec<String>),
    MultipleSecret(Vec<SecretString>),
    RecoveryCodes(Vec<SecretString>),
    EnvironmentMap(Vec<RevealedEnvironmentEntry>),
}

impl std::fmt::Debug for RevealedFieldValue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("RevealedFieldValue(<redacted>)")
    }
}

/// Add custom field request.
pub(crate) struct AddFieldRequest {
    pub vault_id: Option<String>,
    pub reference: CredentialReference,
    pub expected_revision: u64,
    pub field: CustomFieldInput,
}

/// Update one field value.
pub(crate) struct UpdateFieldRequest {
    pub vault_id: Option<String>,
    pub reference: CredentialReference,
    pub expected_revision: u64,
    pub field_key: String,
    pub value: MaskedUpdate<FieldValueInput>,
}

/// Update the display label of one inline custom field.
///
/// Template-owned labels are immutable because they belong to the shared
/// schema. Stable field IDs and machine keys never change.
pub(crate) struct UpdateCustomFieldLabelRequest {
    pub vault_id: Option<String>,
    pub reference: CredentialReference,
    pub expected_revision: u64,
    pub field_key: String,
    pub new_label: String,
}

/// Remove one inline custom field.
#[derive(Debug, Clone)]
pub(crate) struct RemoveFieldRequest {
    pub vault_id: Option<String>,
    pub reference: CredentialReference,
    pub expected_revision: u64,
    pub field_key: String,
    pub confirmed: bool,
}

/// Reorder active fields. Template/custom storage remains partitioned by the
/// legacy wire model; ordering is applied within each partition in the order
/// keys appear in this complete list.
#[derive(Debug, Clone)]
pub(crate) struct ReorderFieldsRequest {
    pub vault_id: Option<String>,
    pub reference: CredentialReference,
    pub expected_revision: u64,
    pub ordered_keys: Vec<String>,
}

/// Side-effect-free draft validation request. Secret-bearing values are used
/// only for validation inside this call and are never persisted.
pub(crate) struct CredentialDraftRequest {
    pub name: Option<String>,
    pub custom_fields: Vec<CustomFieldInput>,
}

impl std::fmt::Debug for CredentialDraftRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("CredentialDraftRequest(<redacted>)")
    }
}

/// One sanitized draft-validation finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CredentialValidationIssue {
    pub field: String,
    pub code: &'static str,
    pub message: String,
}

/// Aggregated side-effect-free draft validation result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CredentialDraftValidation {
    pub valid: bool,
    pub issues: Vec<CredentialValidationIssue>,
}

/// Secret-free vault selector entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VaultSummary {
    pub id: String,
    pub database_id: String,
    pub created_at: String,
}

/// Authorized clipboard copy request. The plaintext is placed on the OS
/// clipboard inside Rust and is never returned to the caller.
#[derive(Debug, Clone)]
pub(crate) struct CopyFieldRequest {
    pub vault_id: Option<String>,
    pub reference: CredentialReference,
    pub field_key: String,
    pub confirmed: bool,
    pub auto_clear_seconds: Option<u64>,
}

type AuthenticatedVaultParts<'a> = (
    Box<dyn DatabaseStorePort + 'a>,
    crate::modules::database::documents::DatabaseDocument,
    VaultDocument,
    StructuredVaultPayload,
    Zeroizing<[u8; KEY_BYTES]>,
);

/// Shared credential service. Concrete cryptography/filesystem/storage are
/// injected by bootstrap; feature logic never constructs infrastructure.
pub(crate) struct CredentialService {
    pub(crate) crypto: Arc<dyn CryptoPrimitives>,
    pub(crate) fs: Arc<dyn ProtectedFileSystemPort>,
    pub(crate) stores: Arc<dyn DatabaseStoreFactoryPort>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) locking: Arc<dyn LockPort>,
    pub(crate) state: Mutex<Option<UnlockedState>>,
    clipboard: Mutex<Option<Arc<dyn ClipboardPort>>>,
    deferred: DeferredFeatureService,
}

impl CredentialService {
    /// Constructs the service from explicitly composed inward ports.
    pub(crate) fn new(
        crypto: Arc<dyn CryptoPrimitives>,
        fs: Arc<dyn ProtectedFileSystemPort>,
        stores: Arc<dyn DatabaseStoreFactoryPort>,
        clock: Arc<dyn Clock>,
        locking: Arc<dyn LockPort>,
    ) -> Self {
        Self {
            crypto,
            fs,
            stores,
            clock,
            locking,
            state: Mutex::new(None),
            clipboard: Mutex::new(None),
            deferred: DeferredFeatureService::new(FeatureArea::Credential),
        }
    }

    /// Injects the platform clipboard adapter. When absent, copy operations
    /// fail closed as unsupported instead of claiming a copy succeeded.
    pub(crate) fn set_clipboard_port(&mut self, port: Arc<dyn ClipboardPort>) {
        if let Ok(mut guard) = self.clipboard.lock() {
            *guard = Some(port);
        }
    }

    pub(crate) fn open_store<'a>(
        &'a self,
        routing: &'a StorageRouting,
    ) -> Result<Box<dyn DatabaseStorePort + 'a>, CredentialError> {
        match routing {
            StorageRouting::File { data_file } => {
                let path =
                    ProtectedPathBuf::new(data_file).map_err(|_| CredentialError::Storage)?;
                Ok(self.stores.file_store(self.fs.as_ref(), path))
            }
            StorageRouting::MongoDb {
                uri,
                database,
                database_collection,
                vault_collection,
                allow_insecure_transport,
            } => self
                .stores
                .mongo_store(
                    uri.expose_secret(),
                    database,
                    database_collection,
                    vault_collection,
                    *allow_insecure_transport,
                )
                .map_err(CredentialError::from_store),
        }
    }

    /// Opens storage without borrowing the routing secret beyond this call. The
    /// returned file store may borrow the composed filesystem/self, but never
    /// the unlock-state mutex guard. Mongo construction copies what it needs
    /// into the client and does not retain the URI reference.
    pub(crate) fn open_store_independent(
        &self,
        routing: &StorageRouting,
    ) -> Result<Box<dyn DatabaseStorePort + '_>, CredentialError> {
        match routing {
            StorageRouting::File { data_file } => {
                let path =
                    ProtectedPathBuf::new(data_file).map_err(|_| CredentialError::Storage)?;
                Ok(self.stores.file_store(self.fs.as_ref(), path))
            }
            StorageRouting::MongoDb {
                uri,
                database,
                database_collection,
                vault_collection,
                allow_insecure_transport,
            } => self
                .stores
                .mongo_store(
                    uri.expose_secret(),
                    database,
                    database_collection,
                    vault_collection,
                    *allow_insecure_transport,
                )
                .map_err(CredentialError::from_store),
        }
    }

    /// Acquires the local transition lock that must span a revisioned storage
    /// commit and its revision-anchor/bootstrap publication. File backends key
    /// the lock to the encrypted container so onboarding and runtime mutations
    /// rendezvous on the same artifact. MongoDB commits are transaction-capable
    /// server-side, so the local anchor/key-file path is the shared rendezvous.
    pub(crate) fn acquire_revision_transition_lock(
        &self,
        routing: &StorageRouting,
        key_file: &str,
    ) -> Result<Box<dyn LockGuard>, CredentialError> {
        let path_text = match routing {
            StorageRouting::File { data_file } => format!("{data_file}.transition.lock"),
            StorageRouting::MongoDb { .. } => {
                format!("{key_file}.database-anchor.transition.lock")
            }
        };
        let path = ProtectedPathBuf::new(path_text).map_err(|_| CredentialError::Storage)?;
        let metadata = format!(
            "{{\"ownerPid\":{},\"purpose\":\"database-revision-transition\"}}\n",
            std::process::id()
        );
        self.locking
            .try_acquire(&path, metadata.as_bytes())
            .map_err(|error| match error.kind() {
                // Another writer is inside its mutation section, or the
                // lock rendezvous itself hit a transient OS contention
                // error under parallel load. Both are vault-level
                // contention (retryable by the bounded mutation loop,
                // which fails closed when the budget is exhausted), not a
                // hard datastore failure on the addressed credential.
                // Unsafe/InvalidPath keep their hard classification.
                ProtectionErrorKind::Busy
                | ProtectionErrorKind::Exists
                | ProtectionErrorKind::OperationFailed => CredentialError::VaultContention,
                _ => {
                    // Temporary contention diagnosis; remove with the
                    // TRVARU_CONTENTION_DEBUG hook in storage/mod.rs.
                    if std::env::var_os("TRVARU_CONTENTION_DEBUG").is_some() {
                        eprintln!(
                            "[contention-debug] site=transition_lock kind={:?} message={}",
                            error.kind(),
                            error.message()
                        );
                    }
                    CredentialError::Storage
                }
            })
    }

    fn acquire_profile_revision_transition_lock(
        &self,
        profile: &ProfileEntry,
    ) -> Result<Box<dyn LockGuard>, CredentialError> {
        let path_text = match &profile.storage {
            ProfileStorage::File { data_file } => format!("{data_file}.transition.lock"),
            ProfileStorage::MongoDb { .. } => {
                format!("{}.database-anchor.transition.lock", profile.key_file)
            }
        };
        let path = ProtectedPathBuf::new(path_text).map_err(|_| CredentialError::Storage)?;
        let metadata = format!(
            "{{\"ownerPid\":{},\"purpose\":\"database-revision-transition\"}}\n",
            std::process::id()
        );
        self.locking
            .try_acquire(&path, metadata.as_bytes())
            .map_err(|error| match error.kind() {
                // Another writer is inside its mutation section, or the
                // lock rendezvous itself hit a transient OS contention
                // error under parallel load. Both are vault-level
                // contention (retryable by the bounded mutation loop,
                // which fails closed when the budget is exhausted), not a
                // hard datastore failure on the addressed credential.
                // Unsafe/InvalidPath keep their hard classification.
                ProtectionErrorKind::Busy
                | ProtectionErrorKind::Exists
                | ProtectionErrorKind::OperationFailed => CredentialError::VaultContention,
                _ => {
                    // Temporary contention diagnosis; remove with the
                    // TRVARU_CONTENTION_DEBUG hook in storage/mod.rs.
                    if std::env::var_os("TRVARU_CONTENTION_DEBUG").is_some() {
                        eprintln!(
                            "[contention-debug] site=transition_lock kind={:?} message={}",
                            error.kind(),
                            error.message()
                        );
                    }
                    CredentialError::Storage
                }
            })
    }

    /// Re-reads the authenticated database state after a committed mutation
    /// and publishes the matching local revision anchor. Failure means the
    /// store mutation may already be committed; callers must invalidate the
    /// runtime context and report ambiguity rather than implying rollback.
    pub(crate) fn publish_anchor_after_commit(
        &self,
        state: &UnlockedState,
        store: &mut Box<dyn DatabaseStorePort + '_>,
    ) -> Result<(), CredentialError> {
        let Some((database, vaults)) = store
            .read_database_with_vaults(&state.database_id)
            .map_err(CredentialError::from_store)?
        else {
            return Err(CredentialError::AnchorMismatch);
        };
        let observed =
            observed_anchor_metadata(&database, &vaults).map_err(|_| CredentialError::Malformed)?;
        // The transition lock here is the mutation's own lock, held by the
        // caller across container write and anchor publish. Before adopting
        // the freshly read state into this device's anchor, require any
        // existing anchor to be an exact match or a monotonic predecessor
        // of it: a rollback or fork that landed between unlock and commit
        // must fail closed instead of being silently blessed. A missing
        // anchor is allowed (bootstrap healing handles first unlock, and
        // this only runs after a successful unlock established one, so an
        // absent anchor here means it was removed mid-session).
        let anchor_path_text = format!("{}.database-anchor", state.key_file);
        let anchor_path = ProtectedPathBuf::new(&anchor_path_text)
            .map_err(|_| CredentialError::AnchorMismatch)?;
        match self.fs.read_owner_only_file(
            &anchor_path,
            crate::modules::database::documents::REVISION_ANCHOR_MAX_BYTES,
        ) {
            Ok(bytes) => {
                // The verify helper authenticates the anchor and runs the
                // monotonic transition check against the state about to be
                // published: rollback, same-revision fork, and vault
                // regression all fail here, so a diverged history is never
                // adopted into this device's anchor. Equal or trailing
                // anchors (peers advanced state) pass.
                let _trusted = verify_anchor_file_against_observed(
                    self.crypto.as_ref(),
                    &state.database_root,
                    &bytes,
                    &observed,
                    false,
                )
                .map_err(|_| CredentialError::AnchorMismatch)?;
            }
            Err(error) if error.kind() == ProtectionErrorKind::NotFound => {}
            Err(_) => return Err(CredentialError::AnchorMismatch),
        }
        publish_current_anchor(
            self.crypto.as_ref(),
            self.fs.as_ref(),
            &state.key_file,
            &state.database_root,
            &observed,
        )
        .map_err(|_| CredentialError::StorageAmbiguous)
    }

    /// Verifies that the trusted local anchor exactly matches the currently
    /// authenticated database state. Missing, stale, forked, or regressed
    /// anchors fail closed.
    pub(crate) fn verify_anchor_for_state(
        &self,
        key_file: &str,
        database: &DatabaseDocument,
        vaults: &[VaultDocument],
        database_root: &[u8; KEY_BYTES],
    ) -> Result<(), CredentialError> {
        let observed =
            observed_anchor_metadata(database, vaults).map_err(|_| CredentialError::Malformed)?;
        verify_current_anchor_exact(
            self.crypto.as_ref(),
            self.fs.as_ref(),
            key_file,
            database_root,
            &observed,
        )
        .map_err(|_| CredentialError::AnchorMismatch)
    }

    fn open_profile_store(
        &self,
        profile: &ProfileEntry,
        mongo_uri: Option<&SecretString>,
        allow_insecure: bool,
    ) -> Result<(Box<dyn DatabaseStorePort + '_>, StorageRouting), CredentialError> {
        match &profile.storage {
            ProfileStorage::File { data_file } => {
                let path =
                    ProtectedPathBuf::new(data_file).map_err(|_| CredentialError::Storage)?;
                // Same honesty rule as the owner key: a verified-absent
                // vault file is a missing artifact, never an authentication
                // failure the user could fix by retyping a passphrase.
                if matches!(self.fs.inspect_path(&path), Ok(PathOccupant::Vacant)) {
                    return Err(CredentialError::ArtifactMissing);
                }
                Ok((
                    self.stores.file_store(self.fs.as_ref(), path),
                    StorageRouting::File {
                        data_file: data_file.clone(),
                    },
                ))
            }
            ProfileStorage::MongoDb {
                database,
                database_collection,
                vault_collection,
            } => {
                let Some(uri) = mongo_uri else {
                    return Err(invalid(
                        "MongoDB profile unlock requires a MongoDB URI for this invocation",
                    ));
                };
                let store = self
                    .stores
                    .mongo_store(
                        uri.expose_secret(),
                        database,
                        database_collection,
                        vault_collection,
                        allow_insecure,
                    )
                    .map_err(CredentialError::from_store)?;
                Ok((
                    store,
                    StorageRouting::MongoDb {
                        uri: uri.clone_secret(),
                        database: database.clone(),
                        database_collection: database_collection.clone(),
                        vault_collection: vault_collection.clone(),
                        allow_insecure_transport: allow_insecure,
                    },
                ))
            }
        }
    }

    /// Reconciles trusted revision-anchor state for owner keys and consumes
    /// the one-time bootstrap embedded in a version-2 local-share key. An
    /// existing invalid anchor is never overwritten by bootstrap material.
    /// Bootstrap healing is create-only: the authenticated observed state
    /// must be an exact match or a monotonic successor of the bootstrap
    /// snapshot (the issuing owner may have committed more state between
    /// share creation and this client's first unlock). An existing anchor
    /// that authenticates and is a strict monotonic predecessor of the
    /// observed state (another independently enrolled client committed
    /// newer state after this client's last anchor publish) is advanced
    /// under the transition lock; rollback, fork, or vault regression
    /// still fails closed inside the transition check. Every anchor
    /// failure here is `AnchorMismatch`, never a passphrase-blaming
    /// `Authentication`: the passphrase was already proven at key-open.
    #[allow(clippy::too_many_arguments)]
    // Authenticated bootstrap reconciliation needs the store, key, anchor, and secret context together.
    #[allow(clippy::too_many_lines)] // Ordered anchor reconcile stages (bootstrap heal, trailing-client advance, exact verify) stay explicit together.
    fn reconcile_key_file_anchor(
        &self,
        profile: &ProfileEntry,
        store: &mut Box<dyn DatabaseStorePort + '_>,
        opened_key: &crate::modules::database::keyfile::OpenedKeyFile,
        database: &DatabaseDocument,
        vaults: &[VaultDocument],
        database_root: &[u8; KEY_BYTES],
        passphrase: &SecretString,
    ) -> Result<(), CredentialError> {
        // The transition lock serializes anchor advancement against a
        // concurrent writer publishing the container and its own anchor.
        // It is required when unconsumed bootstrap material may heal an
        // anchor away, and whenever this client's anchor trails the
        // authenticated observed state (another enrolled client committed
        // since this client's last publish) and may be advanced. The
        // trailing case can only be proven by reading the local anchor
        // first, so that read happens before lock acquisition below; the
        // lock itself is taken up front for the bootstrap case.
        let transition_lock = if matches!(
            &opened_key.payload_kind,
            KeyFilePayloadKind::LocalShare { bootstrap: Some(_) }
        ) {
            Some(self.acquire_profile_revision_transition_lock(profile)?)
        } else {
            None
        };
        let observed =
            observed_anchor_metadata(database, vaults).map_err(|_| CredentialError::Malformed)?;
        if transition_lock.is_some() {
            // The first storage snapshot was necessarily taken before lock
            // acquisition. Refresh it inside the serialized section and require
            // bit-exact logical equality; otherwise a mutation won the race and
            // bootstrap snapshot acceptance must fail closed.
            let Some((fresh_database, fresh_vaults)) = store
                .read_database_with_vaults(&database.id)
                .map_err(CredentialError::from_store)?
            else {
                return Err(CredentialError::AnchorMismatch);
            };
            let fresh_observed = observed_anchor_metadata(&fresh_database, &fresh_vaults)
                .map_err(|_| CredentialError::Malformed)?;
            if !same_anchor_metadata(&fresh_observed, &observed) {
                return Err(CredentialError::AnchorMismatch);
            }
        }
        let anchor_path_text = format!("{}.database-anchor", profile.key_file);
        let anchor_path = ProtectedPathBuf::new(&anchor_path_text)
            .map_err(|_| CredentialError::AnchorMismatch)?;
        let mut anchor_read = self.fs.read_owner_only_file(
            &anchor_path,
            crate::modules::database::documents::REVISION_ANCHOR_MAX_BYTES,
        );
        // Advance a trailing-but-monotonic local anchor. The read above ran
        // before the transition lock for this case, so once the lock is
        // acquired the store is re-read and must still equal the snapshot
        // that was authenticated; a writer that committed meanwhile fails
        // closed (the caller's bounded snapshot retry re-reads afresh).
        // Advancement uses the non-exact monotonic transition check: a
        // peer may have created vaults or advanced the database past this
        // client, and requiring the exact same vault set here would strand
        // any client trailing a peer's catalog change. The transition
        // check itself rejects rollback, same-revision forks, and vault
        // regressions before anything is published, and the exact
        // verification after publishing still pins this read to precisely
        // the authenticated snapshot.
        if transition_lock.is_none()
            && matches!(anchor_read, Ok(ref bytes) if verify_anchor_file_against_observed(
                self.crypto.as_ref(),
                database_root,
                bytes,
                &observed,
                false,
            )
            .is_ok())
        {
            let Ok(anchor_bytes) = &anchor_read else {
                return Err(CredentialError::AnchorMismatch);
            };
            let trusted_precheck = verify_anchor_file_against_observed(
                self.crypto.as_ref(),
                database_root,
                anchor_bytes,
                &observed,
                false,
            )
            .map_err(|_| CredentialError::AnchorMismatch)?;
            if !same_anchor_metadata(&trusted_precheck, &observed) {
                let _transition_lock = self.acquire_profile_revision_transition_lock(profile)?;
                let Some((fresh_database, fresh_vaults)) = store
                    .read_database_with_vaults(&database.id)
                    .map_err(CredentialError::from_store)?
                else {
                    return Err(CredentialError::AnchorMismatch);
                };
                let fresh_observed = observed_anchor_metadata(&fresh_database, &fresh_vaults)
                    .map_err(|_| CredentialError::Malformed)?;
                if !same_anchor_metadata(&fresh_observed, &observed) {
                    return Err(CredentialError::AnchorMismatch);
                }
                publish_current_anchor(
                    self.crypto.as_ref(),
                    self.fs.as_ref(),
                    &profile.key_file,
                    database_root,
                    &observed,
                )
                .map_err(|_| CredentialError::AnchorMismatch)?;
                // The exact-verification arms below read the anchor bytes
                // captured before advancement; refresh them so they verify
                // the bytes just published instead of the stale trailing
                // anchor.
                anchor_read = self.fs.read_owner_only_file(
                    &anchor_path,
                    crate::modules::database::documents::REVISION_ANCHOR_MAX_BYTES,
                );
            }
        }
        // Bootstrap healing already holds the transition lock (and the
        // in-lock re-read above proved the observed state stable). A
        // previous interrupted unlock may have published an anchor but
        // crashed before consuming the bootstrap, leaving that anchor
        // trailing state the owner committed since. Advance it under the
        // lock already held so the exact-verification arm below can pass
        // and the bootstrap can be consumed; a non-monotonic anchor still
        // fails closed and is never overwritten.
        if transition_lock.is_some()
            && let Ok(bytes) = &anchor_read
        {
            let trusted = verify_anchor_file_against_observed(
                self.crypto.as_ref(),
                database_root,
                bytes,
                &observed,
                false,
            )
            .map_err(|_| CredentialError::AnchorMismatch)?;
            if !same_anchor_metadata(&trusted, &observed) {
                publish_current_anchor(
                    self.crypto.as_ref(),
                    self.fs.as_ref(),
                    &profile.key_file,
                    database_root,
                    &observed,
                )
                .map_err(|_| CredentialError::AnchorMismatch)?;
                anchor_read = self.fs.read_owner_only_file(
                    &anchor_path,
                    crate::modules::database::documents::REVISION_ANCHOR_MAX_BYTES,
                );
            }
        }
        match (&opened_key.payload_kind, anchor_read) {
            (KeyFilePayloadKind::Owner, Ok(bytes)) => {
                let trusted = verify_anchor_file_against_observed(
                    self.crypto.as_ref(),
                    database_root,
                    &bytes,
                    &observed,
                    true,
                )
                .map_err(|_| CredentialError::AnchorMismatch)?;
                if !same_anchor_metadata(&trusted, &observed) {
                    return Err(CredentialError::AnchorMismatch);
                }
            }
            (KeyFilePayloadKind::LocalShare { bootstrap }, Ok(bytes)) => {
                let trusted = verify_anchor_file_against_observed(
                    self.crypto.as_ref(),
                    database_root,
                    &bytes,
                    &observed,
                    true,
                )
                .map_err(|_| CredentialError::AnchorMismatch)?;
                if !same_anchor_metadata(&trusted, &observed) {
                    return Err(CredentialError::AnchorMismatch);
                }
                if bootstrap.is_some() {
                    self.consume_local_share_bootstrap(profile, opened_key, passphrase)?;
                }
            }
            (KeyFilePayloadKind::LocalShare { bootstrap }, Err(read_error))
                if read_error.kind() == ProtectionErrorKind::NotFound =>
            {
                let Some(bootstrap) = bootstrap else {
                    return Err(CredentialError::AnchorMismatch);
                };
                let logical = logical_anchor_from_bootstrap(bootstrap)
                    .map_err(|_| CredentialError::AnchorMismatch)?;
                // Accept the bootstrap snapshot itself or any monotonic
                // successor: the issuing owner may have committed writes
                // (including new vaults) between share creation and this
                // client's first unlock. The transition lock was taken up
                // front and the in-lock re-read above proved the observed
                // state stable since authentication; rollback below the
                // bootstrap or a same-revision fork still fails here.
                verify_anchor_transition(&logical, &observed, false)
                    .map_err(|_| CredentialError::AnchorMismatch)?;
                publish_current_anchor(
                    self.crypto.as_ref(),
                    self.fs.as_ref(),
                    &profile.key_file,
                    database_root,
                    &observed,
                )
                .map_err(|_| CredentialError::AnchorMismatch)?;
                self.consume_local_share_bootstrap(profile, opened_key, passphrase)?;
            }
            (KeyFilePayloadKind::Owner | KeyFilePayloadKind::LocalShare { .. }, Err(_)) => {
                return Err(CredentialError::AnchorMismatch);
            }
        }
        self.verify_anchor_for_state(&profile.key_file, database, vaults, database_root)
    }

    fn consume_local_share_bootstrap(
        &self,
        profile: &ProfileEntry,
        opened_key: &crate::modules::database::keyfile::OpenedKeyFile,
        passphrase: &SecretString,
    ) -> Result<(), CredentialError> {
        let serialized = serialize_local_share_key_file(
            self.crypto.as_ref(),
            opened_key.portable_key.expose_secret(),
            &opened_key.database_id,
            &opened_key.key_slot_id,
            passphrase.expose_secret().as_bytes(),
            None,
        )
        .map_err(|_| CredentialError::Crypto)?;
        let key_path = ProtectedPathBuf::new(&profile.key_file)
            .map_err(|_| CredentialError::Authentication)?;
        self.fs
            .replace_owner_only_file(&key_path, &serialized)
            .map_err(|_| CredentialError::Authentication)?;
        let readback = self
            .fs
            .read_owner_only_file(&key_path, KEYFILE_MAX_BYTES)
            .map_err(|_| CredentialError::Authentication)?;
        let consumed = open_key_file_rich(
            self.crypto.as_ref(),
            &readback,
            passphrase.expose_secret().as_bytes(),
        )
        .map_err(|_| CredentialError::Authentication)?;
        if matches!(
            consumed.payload_kind,
            KeyFilePayloadKind::LocalShare { bootstrap: None }
        ) {
            Ok(())
        } else {
            Err(CredentialError::Authentication)
        }
    }

    /// Authenticates the database catalog and, when a vault resolves,
    /// that vault's complete snapshot.
    ///
    /// Vault resolution order is unchanged: explicit target, then profile
    /// default, then the sole vault of a one-vault database. When none of
    /// those applies (no default, multiple vaults) the catalog still
    /// authenticates and opens without a vault so listing/selection can
    /// proceed; only credential access waits for a selection. The revision
    /// anchor is reconciled in both arms exactly as before.
    ///
    /// Returns owned records so a caller can retry after a concurrent
    /// transition without holding a borrow of the store.
    fn read_authenticated_snapshot(
        &self,
        store: &mut Box<dyn DatabaseStorePort + '_>,
        profile: &ProfileEntry,
        opened_key: &OpenedKeyFile,
        requested_vault_id: Option<&str>,
        passphrase: &SecretString,
    ) -> Result<AuthenticatedCatalog, CredentialError> {
        let Some((database, vaults)) = store
            .read_database_with_vaults(&opened_key.database_id)
            .map_err(CredentialError::from_store)?
        else {
            return Err(CredentialError::Authentication);
        };
        if database.key_slot.id != opened_key.key_slot_id {
            return Err(CredentialError::Authentication);
        }
        let root = verify_owner_slot(
            self.crypto.as_ref(),
            &database,
            opened_key.portable_key.expose_secret(),
        )
        .map_err(|_| CredentialError::Authentication)?;
        if root.len() != KEY_BYTES {
            return Err(CredentialError::Authentication);
        }
        let mut database_root = [0u8; KEY_BYTES];
        database_root.copy_from_slice(root.expose_secret());
        let database_root = Zeroizing::new(database_root);

        if let Some(explicit) = requested_vault_id {
            validate_opaque_id(explicit, "vault id")?;
        }
        // An empty database has no resolvable vault and no catalog entries
        // to offer; that corruption-shaped state keeps failing closed as
        // not-found rather than opening an empty selection session.
        let selected_vault_index = if let Some(explicit) = requested_vault_id {
            Some(vaults.iter().position(|vault| vault.id == explicit))
        } else if let Some(default) = &profile.default_vault_id {
            Some(vaults.iter().position(|vault| vault.id == *default))
        } else if vaults.len() == 1 {
            Some(Some(0))
        } else if vaults.is_empty() {
            Some(None)
        } else {
            None
        };
        let Some(selected_vault_index) = selected_vault_index else {
            // Catalog-only opening: the owner slot proved the database root
            // and the anchor still reconciles against the full vault set,
            // exactly as a resolved unlock. No vault payload is opened, so
            // no vault content is exposed before selection.
            self.reconcile_key_file_anchor(
                profile,
                store,
                opened_key,
                &database,
                &vaults,
                &database_root,
                passphrase,
            )?;
            return Ok(AuthenticatedCatalog::SelectionRequired {
                database: Box::new(database),
                database_root,
            });
        };
        let vault = vaults
            .get(selected_vault_index.ok_or(CredentialError::NotFound)?)
            .cloned()
            .ok_or(CredentialError::NotFound)?;
        verify_catalog(self.crypto.as_ref(), &database, &vault, &database_root)
            .map_err(|_| CredentialError::Authentication)?;
        let (vault_root, plaintext) =
            verify_and_open_vault(self.crypto.as_ref(), &database, &vault, &database_root)
                .map_err(|_| CredentialError::Authentication)?;
        self.reconcile_key_file_anchor(
            profile,
            store,
            opened_key,
            &database,
            &vaults,
            &database_root,
            passphrase,
        )?;
        Ok(AuthenticatedCatalog::Vault(Box::new(
            AuthenticatedSnapshot {
                database,
                vault,
                database_root,
                vault_root,
                plaintext,
            },
        )))
    }

    /// Unlocks owner access for this invocation-scoped service instance.
    #[allow(clippy::too_many_lines)] // Sequential unlock stages keep fail-closed authentication ordering explicit.
    pub(crate) fn unlock(&self, request: &UnlockRequest) -> Result<AccessStatus, CredentialError> {
        if request.passphrase.expose_secret().len() > 1_048_576 {
            return Err(CredentialError::Authentication);
        }
        let registry_file =
            registry_path(request.config_dir.as_deref()).map_err(|_| CredentialError::Storage)?;
        let registry = read_registry(self.fs.as_ref(), &registry_file)
            .map_err(|_| CredentialError::Storage)?;
        let profile = resolve_profile(&registry, request.profile_id.as_deref())
            .map_err(|_| CredentialError::NotFound)?
            .clone();
        let key_path = ProtectedPathBuf::new(&profile.key_file)
            .map_err(|_| CredentialError::Authentication)?;
        // A verified-absent owner key file is a missing artifact, not a
        // passphrase failure: never send the user retrying secrets for a
        // file that is not on this computer. Inspection errors and unsafe
        // occupants keep the conservative authentication failure below,
        // because only `Vacant` proves absence.
        if matches!(self.fs.inspect_path(&key_path), Ok(PathOccupant::Vacant)) {
            return Err(CredentialError::ArtifactMissing);
        }
        let key_bytes = self
            .fs
            .read_owner_only_file(&key_path, KEYFILE_MAX_BYTES)
            .map_err(|_| CredentialError::Authentication)?;
        let opened_key = open_key_file_rich(
            self.crypto.as_ref(),
            &key_bytes,
            request.passphrase.expose_secret().as_bytes(),
        )
        .map_err(|_| CredentialError::Authentication)?;
        let key_database_id = opened_key.database_id.clone();
        if key_database_id
            != profile
                .database_id
                .clone()
                .unwrap_or_else(|| key_database_id.clone())
        {
            return Err(CredentialError::Authentication);
        }
        let (mut store, routing) = self.open_profile_store(
            &profile,
            request.mongo_uri.as_ref(),
            request.allow_insecure_transport,
        )?;
        // The encrypted container and its local revision anchor are separate
        // files published one after the other. A concurrent writer can be
        // observed half-way through, and exact anchor verification correctly
        // rejects that mixed snapshot. Retry a bounded number of times so a
        // transient transition is not reported as an authentication failure;
        // stable inconsistency (tampering) still fails closed on the last
        // attempt. Advancing a trailing anchor also takes the transition
        // lock, so a busy lock surfaces as `VaultContention` here and must
        // retry the same way instead of escaping as a spurious conflict.
        // A transient mid-publication container read surfaces as `Conflict`
        // from the store layer and retries on the same budget — it is a
        // racing peer commit, not a revision precondition on this unlock.
        let snapshot_started = std::time::Instant::now();
        let mut snapshot_jitter = mutation_contention_seed();
        let snapshot = loop {
            match self.read_authenticated_snapshot(
                &mut store,
                &profile,
                &opened_key,
                request.vault_id.as_deref(),
                &request.passphrase,
            ) {
                Ok(snapshot) => break snapshot,
                Err(
                    CredentialError::Authentication
                    | CredentialError::AnchorMismatch
                    | CredentialError::Conflict
                    | CredentialError::VaultContention,
                ) if snapshot_started.elapsed() < UNLOCK_SNAPSHOT_TIMEOUT => {
                    // The writer holds the transition lock across container and
                    // anchor fsync, which can take far longer than a few
                    // milliseconds when many processes share few CPUs.
                    std::thread::sleep(mutation_contention_delay(
                        &mut snapshot_jitter,
                        UNLOCK_SNAPSHOT_MAX_DELAY,
                    ));
                }
                Err(error) => return Err(error),
            }
        };
        let (database, vault_id, vault_root, unlock_vault_revision, vault_digest, database_root) =
            match snapshot {
                AuthenticatedCatalog::Vault(snapshot) => {
                    let AuthenticatedSnapshot {
                        database,
                        vault,
                        database_root,
                        vault_root,
                        plaintext,
                    } = *snapshot;
                    let payload_json: Value = serde_json::from_slice(plaintext.expose_secret())
                        .map_err(|_| CredentialError::Malformed)?;
                    parse_structured_payload(&payload_json)?;
                    let state = UnlockedState {
                        profile_id: profile.id.clone(),
                        database_id: database.id.clone(),
                        vault_id: Some(vault.id.clone()),
                        key_file: profile.key_file.clone(),
                        unlock_database_revision: database.revision,
                        unlock_vault_revision: vault.revision,
                        unlock_vault_metadata_digest: vault.payload_metadata_digest.clone(),
                        database_root,
                        vault_root,
                        routing,
                        config_dir: request.config_dir.clone(),
                    };
                    let mut guard = self.state.lock().map_err(|_| CredentialError::Internal)?;
                    *guard = Some(state);
                    drop(guard);
                    return self.status();
                }
                AuthenticatedCatalog::SelectionRequired {
                    database,
                    database_root,
                } => (
                    *database,
                    None,
                    Zeroizing::new([0u8; KEY_BYTES]),
                    0,
                    String::new(),
                    database_root,
                ),
            };

        let mut guard = self.state.lock().map_err(|_| CredentialError::Internal)?;
        *guard = Some(UnlockedState {
            profile_id: profile.id.clone(),
            database_id: database.id.clone(),
            vault_id,
            key_file: profile.key_file.clone(),
            unlock_database_revision: database.revision,
            unlock_vault_revision,
            unlock_vault_metadata_digest: vault_digest,
            database_root,
            vault_root,
            routing,
            config_dir: request.config_dir.clone(),
        });
        drop(guard);
        self.status()
    }

    /// Explicitly locks and zeroizes invocation-scoped key material/routing.
    pub(crate) fn lock(&self) -> Result<(), CredentialError> {
        let mut guard = self.state.lock().map_err(|_| CredentialError::Internal)?;
        *guard = None;
        Ok(())
    }

    /// Returns secret-free lock/routing status.
    ///
    /// When locked, the profile is still resolved from the registry so the
    /// caller can show which stored vault this installation points at. A
    /// malformed or missing registry resolves to no routing (all `None`)
    /// rather than an error: status probes run before any passphrase exists
    /// and must never fail just because there is nothing to unlock yet.
    pub(crate) fn status(&self) -> Result<AccessStatus, CredentialError> {
        let guard = self.state.lock().map_err(|_| CredentialError::Internal)?;
        if let Some(state) = guard.as_ref() {
            let (storage_kind, storage_location) = match &state.routing {
                StorageRouting::File { data_file } => {
                    (Some("local".to_owned()), Some(data_file.clone()))
                }
                StorageRouting::MongoDb {
                    database,
                    database_collection,
                    ..
                } => (
                    Some("mongodb".to_owned()),
                    Some(format!("{database}/{database_collection}")),
                ),
            };
            return Ok(AccessStatus {
                locked: false,
                profile_id: Some(state.profile_id.clone()),
                database_id: Some(state.database_id.clone()),
                vault_id: state.vault_id.clone(),
                vault_selection_required: state.vault_id.is_none(),
                storage_kind,
                storage_location,
                // An unlocked session authenticated these artifacts moments
                // ago; re-inspecting them here would add I/O to every
                // status probe for no new information.
                storage_file_present: None,
                key_file_present: None,
            });
        }
        // Locked: still resolve the profile so callers can show which stored
        // vault this installation points at. Any resolution failure degrades
        // to no routing rather than an error (see the doc comment above).
        // Presence flags are computed from the same resolved entry: the
        // registry records intent, only the filesystem proves existence.
        Ok(if let Some(resolved) = self.resolve_locked_profile() {
            AccessStatus {
                locked: true,
                profile_id: Some(resolved.profile_id),
                database_id: None,
                vault_id: None,
                vault_selection_required: false,
                storage_kind: Some(resolved.storage_kind),
                storage_location: Some(resolved.storage_location),
                storage_file_present: resolved.storage_file_present,
                key_file_present: resolved.key_file_present,
            }
        } else {
            AccessStatus {
                locked: true,
                profile_id: None,
                database_id: None,
                vault_id: None,
                vault_selection_required: false,
                storage_kind: None,
                storage_location: None,
                storage_file_present: None,
                key_file_present: None,
            }
        })
    }

    fn resolve_locked_profile(&self) -> Option<ResolvedLockedProfile> {
        let registry_file = registry_path(None).ok()?;
        let registry = read_registry(self.fs.as_ref(), &registry_file).ok()?;
        let profile = resolve_profile(&registry, None).ok()?;
        let key_file_present = Some(
            ProtectedPathBuf::new(&profile.key_file)
                .ok()
                .and_then(|path| self.fs.inspect_path(&path).ok())
                .is_some_and(|occupant| matches!(occupant, PathOccupant::ProtectedFile { .. })),
        );
        let (kind, location, storage_file_present) = match &profile.storage {
            crate::modules::profile::registry::ProfileStorage::File { data_file } => {
                let present = ProtectedPathBuf::new(data_file)
                    .ok()
                    .and_then(|path| self.fs.inspect_path(&path).ok())
                    .is_some_and(|occupant| {
                        matches!(
                            occupant,
                            PathOccupant::ProtectedFile { .. } | PathOccupant::ExposedFile { .. }
                        )
                    });
                ("local", data_file.clone(), Some(present))
            }
            crate::modules::profile::registry::ProfileStorage::MongoDb {
                database,
                database_collection,
                ..
            } => ("mongodb", format!("{database}/{database_collection}"), None),
        };
        Some(ResolvedLockedProfile {
            profile_id: profile.id.clone(),
            storage_kind: kind.to_owned(),
            storage_location: location,
            storage_file_present,
            key_file_present,
        })
    }

    pub(crate) fn assert_vault_scope(
        state: &UnlockedState,
        requested: Option<&str>,
    ) -> Result<(), CredentialError> {
        // Credential operations need an active vault. A catalog-open session
        // (no default, multiple vaults) must select one explicitly first;
        // an explicit request matching no selection is a boundary mismatch.
        let Some(active) = state.vault_id.as_deref() else {
            return Err(CredentialError::VaultSelectionRequired);
        };
        if let Some(vault) = requested {
            validate_opaque_id(vault, "vault id")?;
            if vault != active {
                return Err(CredentialError::CrossVault);
            }
        }
        Ok(())
    }

    fn authenticated_payload<'a>(
        &'a self,
        state: &mut UnlockedState,
    ) -> Result<AuthenticatedVaultParts<'a>, CredentialError> {
        // `open_store_independent` ties the returned store to `&self` only,
        // so the session position in `state` can advance and stay usable
        // after this call while the store is still alive.
        let Some(active_vault_id) = state.vault_id.clone() else {
            return Err(CredentialError::VaultSelectionRequired);
        };
        let mut store = self.open_store_independent(&state.routing)?;
        let (database, vault) = match store
            .read_database_and_vault(&state.database_id, &active_vault_id)
            .map_err(CredentialError::from_store)?
        {
            DatabaseVaultRead::DatabaseMissing => return Err(CredentialError::Authentication),
            DatabaseVaultRead::VaultMissing => return Err(CredentialError::NotFound),
            DatabaseVaultRead::Found { database, vault } => (*database, *vault),
        };
        verify_catalog(
            self.crypto.as_ref(),
            &database,
            &vault,
            &state.database_root,
        )
        .map_err(|_| CredentialError::Authentication)?;
        let (vault_root, plaintext) = verify_and_open_vault(
            self.crypto.as_ref(),
            &database,
            &vault,
            &state.database_root,
        )
        .map_err(|_| CredentialError::Authentication)?;
        if !constant_time_eq(vault_root.as_slice(), state.vault_root.as_slice()) {
            return Err(CredentialError::Authentication);
        }
        // Revision-integrity guard for the unlocked session (reads and the
        // mutation base): state may have advanced past unlock (another
        // enrolled client committed), but it must never go backwards, and
        // at the same vault revision the metadata digest must be the one
        // proven at unlock. A decrease or same-revision digest change is
        // rollback/fork, reported as AnchorMismatch so the caller never
        // builds on untrusted history.
        if database.revision < state.unlock_database_revision
            || vault.revision < state.unlock_vault_revision
            || (vault.revision == state.unlock_vault_revision
                && vault.payload_metadata_digest != state.unlock_vault_metadata_digest)
        {
            return Err(CredentialError::AnchorMismatch);
        }
        state.unlock_database_revision = database.revision;
        state.unlock_vault_revision = vault.revision;
        state
            .unlock_vault_metadata_digest
            .clone_from(&vault.payload_metadata_digest);
        let payload_json: Value = serde_json::from_slice(plaintext.expose_secret())
            .map_err(|_| CredentialError::Malformed)?;
        let payload = parse_structured_payload(&payload_json)?;
        Ok((store, database, vault, payload, vault_root))
    }

    /// Creates and verifies an encrypted migration backup snapshot for the
    /// authenticated vault. This narrow additive boundary exists because the
    /// general backup service is still a deferred Phase 1 scaffold. The file
    /// contains ciphertext records only and is atomically create-only.
    pub(crate) fn write_verified_vault_migration_backup(
        &self,
        requested_vault: Option<&str>,
        destination: &str,
    ) -> Result<VaultMigrationBackupReceipt, CredentialError> {
        const BACKUP_READ_LIMIT_BYTES: u64 = 256 * 1024 * 1024;
        let mut guard = self.state.lock().map_err(|_| CredentialError::Internal)?;
        let state = guard.as_mut().ok_or(CredentialError::Locked)?;
        Self::assert_vault_scope(state, requested_vault)?;
        let (_store, database, vault, _payload, _vault_root) = self.authenticated_payload(state)?;
        let timestamp = format_canonical_timestamp(self.clock.now());
        let backup = json!({
            "format": "kavrix-vault-migration-backup",
            "version": 1,
            "createdAt": timestamp,
            "database": crate::modules::database::documents::database_document_to_json(&database),
            "vault": crate::modules::database::documents::vault_document_to_json(&vault),
            "verification": {
                "authenticatedSource": true,
                "databaseRevision": database.revision,
                "vaultRevision": vault.revision,
                "payloadMetadataDigest": vault.payload_metadata_digest,
            },
        });
        let canonical = canonical_json(&backup).map_err(|_| CredentialError::Internal)?;
        let path = ProtectedPathBuf::new(destination).map_err(|_| {
            invalid("backup destination must be a non-empty path without control characters")
        })?;
        self.fs
            .validate_new_file_destination(&path)
            .map_err(|_| invalid("backup destination is not a safe protected-file destination"))?;
        self.fs
            .create_owner_only_file(&path, canonical.as_bytes())
            .map_err(|error| match error.kind() {
                crate::security::protection::ProtectionErrorKind::Exists => {
                    invalid("backup destination already exists")
                }
                _ => CredentialError::Storage,
            })?;
        let verification = (|| -> Result<(), CredentialError> {
            let readback = self
                .fs
                .read_owner_only_file(&path, BACKUP_READ_LIMIT_BYTES)
                .map_err(|_| CredentialError::Storage)?;
            if readback != canonical.as_bytes() {
                return Err(CredentialError::Storage);
            }
            let parsed: Value =
                serde_json::from_slice(&readback).map_err(|_| CredentialError::Storage)?;
            let valid = parsed.get("format").and_then(Value::as_str)
                == Some("kavrix-vault-migration-backup")
                && parsed.get("version").and_then(Value::as_u64) == Some(1)
                && parsed
                    .get("database")
                    .and_then(crate::modules::database::documents::database_document_from_json)
                    == Some(database.clone())
                && parsed
                    .get("vault")
                    .and_then(crate::modules::database::documents::vault_document_from_json)
                    == Some(vault.clone());
            if valid {
                Ok(())
            } else {
                Err(CredentialError::Storage)
            }
        })();
        if let Err(error) = verification {
            // The artifact was conclusively created by this operation. Remove
            // it best-effort so a failed verification never masquerades as a
            // usable backup; deletion failure is secondary to the original
            // verification failure.
            let _cleanup = self.fs.delete_regular_file(&path);
            return Err(error);
        }
        Ok(VaultMigrationBackupReceipt {
            path: destination.to_owned(),
            database_id: database.id,
            vault_id: vault.id,
            database_revision: database.revision,
            vault_revision: vault.revision,
            bytes: canonical.len() as u64,
            readback_verified: true,
        })
    }

    pub(crate) fn group_for_item<'a>(
        payload: &'a StructuredVaultPayload,
        item: &LegacyItem,
    ) -> Result<&'a crate::modules::credential::legacy::LegacyGroup, CredentialError> {
        payload
            .groups
            .iter()
            .find(|group| group.id == item.group_id)
            .ok_or(CredentialError::Malformed)
    }

    pub(crate) fn resolve_item(
        payload: &StructuredVaultPayload,
        reference: &CredentialReference,
    ) -> Result<usize, CredentialError> {
        match reference {
            CredentialReference::Id(id) => {
                validate_opaque_id(id, "credential id")?;
                payload
                    .items
                    .iter()
                    .position(|item| item.id == *id && item.deleted_at.is_none())
                    .ok_or(CredentialError::NotFound)
            }
            CredentialReference::Name(name) => {
                validate_name(name)?;
                let mut found = None;
                for (index, candidate) in payload.items.iter().enumerate() {
                    if candidate.deleted_at.is_none()
                        && candidate.title == *name
                        && found.replace(index).is_some()
                    {
                        return Err(CredentialError::Ambiguous);
                    }
                }
                found.ok_or(CredentialError::NotFound)
            }
            CredentialReference::Structured {
                context,
                service,
                item,
            } => {
                validate_name(context)?;
                validate_name(service)?;
                validate_name(item)?;
                let context_ids: HashSet<&str> = payload
                    .project_contexts
                    .iter()
                    .filter(|entry| entry.name == *context)
                    .map(|entry| entry.id.as_str())
                    .collect();
                let group_ids: HashSet<&str> = payload
                    .groups
                    .iter()
                    .filter(|group| {
                        group.deleted_at.is_none()
                            && context_ids.contains(group.project_context_id.as_str())
                            && group.name == *service
                    })
                    .map(|group| group.id.as_str())
                    .collect();
                let mut found = None;
                for (index, candidate) in payload.items.iter().enumerate() {
                    if candidate.deleted_at.is_none()
                        && candidate.title == *item
                        && group_ids.contains(candidate.group_id.as_str())
                        && found.replace(index).is_some()
                    {
                        return Err(CredentialError::Ambiguous);
                    }
                }
                found.ok_or(CredentialError::NotFound)
            }
        }
    }

    fn duplicate_name_exists(
        payload: &StructuredVaultPayload,
        name: &str,
        except: Option<&str>,
    ) -> bool {
        payload.items.iter().any(|item| {
            item.deleted_at.is_none() && item.title == name && Some(item.id.as_str()) != except
        })
    }

    #[allow(clippy::too_many_arguments)] // Sealing one authenticated vault mutation requires the complete versioned encryption context.
    fn seal_mutated_vault(
        crypto: &dyn CryptoPrimitives,
        database: &DatabaseDocument,
        database_root: &[u8],
        vault: &VaultDocument,
        vault_root: &[u8],
        canonical: &[u8],
        next_revision: u64,
        updated_at: String,
    ) -> Result<VaultDocument, CredentialError> {
        let metadata = json!({
            "databaseId": vault.database_id,
            "id": vault.id,
            "schemaVersion": vault.schema_version,
            "cryptographicVersion": vault.cryptographic_version,
            "currentKeyVersion": vault.current_key_version,
            "databaseRevision": vault.database_revision,
            "revision": next_revision,
            "createdAt": vault.created_at,
            "updatedAt": updated_at,
        });
        let digest = metadata_digest(
            crypto,
            vault_root,
            VAULT_PAYLOAD_DIGEST_DOMAIN,
            &metadata,
            canonical,
        )
        .map_err(|_| CredentialError::Crypto)?;
        let payload_aad = VaultAad {
            version: 1,
            vault_id: vault.id.clone(),
            entity_type: "vault-preferences".into(),
            entity_id: vault.id.clone(),
            group_id: None,
            parent_id: None,
            purpose: "vault-preferences".into(),
            schema_version: vault.schema_version,
            key_version: vault.current_key_version,
        };
        let encrypted_payload = vault_seal(
            crypto,
            vault_root,
            payload_aad,
            next_revision,
            &digest,
            canonical,
        )
        .map_err(|_| CredentialError::Crypto)?;
        let wrap_aad = DatabaseAad {
            version: 1,
            database_id: database.id.clone(),
            vault_id: Some(vault.id.clone()),
            entity_type: "wrapped-vault-root".into(),
            entity_id: vault.id.clone(),
            purpose: "vault-root".into(),
            schema_version: vault.schema_version,
            key_version: vault.current_key_version,
            revision: vault.database_revision,
            metadata_digest: digest.clone(),
        };
        let wrapped_vault_root = seal_envelope(crypto, database_root, wrap_aad, vault_root)
            .map_err(|_| CredentialError::Crypto)?;
        Ok(VaultDocument {
            revision: next_revision,
            updated_at,
            wrapped_vault_root,
            encrypted_payload,
            payload_metadata_digest: digest,
            ..vault.clone()
        })
    }

    pub(crate) fn mutate<T>(
        &self,
        requested_vault: Option<&str>,
        operation: impl FnMut(
            &mut StructuredVaultPayload,
            &str,
            &dyn CryptoPrimitives,
        ) -> Result<T, CredentialError>,
    ) -> Result<(T, u64), CredentialError> {
        self.mutate_with_snapshot_context(requested_vault, None, operation)
    }

    /// Retries `attempt` on vault-level contention (`Conflict` /
    /// `VaultContention`) with capped jittered backoff. Each attempt must
    /// re-acquire the transition lock, re-read fresh state, and re-apply
    /// its operation; a failed attempt must commit nothing. All other
    /// errors fail immediately.
    pub(crate) fn retry_contention<T>(
        mut attempt: impl FnMut() -> Result<T, CredentialError>,
    ) -> Result<T, CredentialError> {
        let contention_started = std::time::Instant::now();
        let mut contention_cap = MUTATION_CONTENTION_INITIAL_CAP;
        let mut contention_jitter = mutation_contention_seed();
        loop {
            match attempt() {
                Ok(outcome) => return Ok(outcome),
                Err(error @ (CredentialError::Conflict | CredentialError::VaultContention)) => {
                    let elapsed = contention_started.elapsed();
                    if elapsed >= MUTATION_CONTENTION_TIMEOUT {
                        return Err(error);
                    }
                    let Some(remaining) = MUTATION_CONTENTION_TIMEOUT.checked_sub(elapsed) else {
                        return Err(error);
                    };
                    std::thread::sleep(
                        mutation_contention_delay(&mut contention_jitter, contention_cap)
                            .min(remaining),
                    );
                    contention_cap = (contention_cap * 2).min(MUTATION_CONTENTION_MAX_CAP);
                }
                Err(error) => return Err(error),
            }
        }
    }

    /// Mutation-shaped wrapper over `retry_contention`: each attempt
    /// re-acquires the transition lock, re-reads and re-authenticates the
    /// vault, and re-applies its operation to the fresh payload.
    fn retry_vault_contention<T>(
        attempt: impl FnMut() -> Result<(T, u64), CredentialError>,
    ) -> Result<(T, u64), CredentialError> {
        Self::retry_contention(attempt)
    }

    /// Runs a vault-catalog mutation body under the state lock and the
    /// revision-transition lock, retrying the whole attempt on vault
    /// contention. The body receives the locked state guard so it can
    /// invalidate the session on ambiguous commits exactly as a
    /// single-attempt caller would. Bodies must re-read store state per
    /// attempt and commit nothing before their final store write.
    pub(crate) fn retry_with_transition_lock<T>(
        &self,
        mut attempt: impl FnMut(
            &mut std::sync::MutexGuard<'_, Option<UnlockedState>>,
        ) -> Result<T, CredentialError>,
    ) -> Result<T, CredentialError> {
        Self::retry_contention(|| {
            let mut guard = self.state.lock().map_err(|_| CredentialError::Internal)?;
            let Some(state) = guard.as_mut() else {
                return Err(CredentialError::Locked);
            };
            let _transition_lock =
                self.acquire_revision_transition_lock(&state.routing, &state.key_file)?;
            attempt(&mut guard)
        })
    }

    /// Runs a factory-built mutation under contention retries. The factory
    /// must produce a fresh operation per attempt; use this when an attempt
    /// consumes one-shot inputs (secrets, owned evidence) that must be
    /// rebuilt from fresh copies. Per-item revision preconditions still fail
    /// closed, and a committed write is never applied twice.
    pub(crate) fn mutate_retrying<T, F, Op>(
        &self,
        requested_vault: Option<&str>,
        snapshot_context: Option<&SnapshotMutationContext>,
        mut factory: F,
    ) -> Result<(T, u64), CredentialError>
    where
        F: FnMut() -> Op,
        Op: FnMut(
            &mut StructuredVaultPayload,
            &str,
            &dyn CryptoPrimitives,
        ) -> Result<T, CredentialError>,
    {
        Self::retry_vault_contention(|| {
            let mut operation = factory();
            self.mutate_once(requested_vault, snapshot_context, &mut operation)
        })
    }

    /// Runs a reusable mutation under contention retries. The operation is
    /// re-applied to fresh vault state after every conflict, so it must be
    /// safe to repeat and must not re-run external side effects.
    pub(crate) fn mutate_retrying_reusable<T, Op>(
        &self,
        requested_vault: Option<&str>,
        mut operation: Op,
    ) -> Result<(T, u64), CredentialError>
    where
        Op: FnMut(
            &mut StructuredVaultPayload,
            &str,
            &dyn CryptoPrimitives,
        ) -> Result<T, CredentialError>,
    {
        Self::retry_vault_contention(|| self.mutate_once(requested_vault, None, &mut operation))
    }

    pub(crate) fn mutate_with_snapshot_context<T>(
        &self,
        requested_vault: Option<&str>,
        snapshot_context: Option<&SnapshotMutationContext>,
        mut operation: impl FnMut(
            &mut StructuredVaultPayload,
            &str,
            &dyn CryptoPrimitives,
        ) -> Result<T, CredentialError>,
    ) -> Result<(T, u64), CredentialError> {
        // Every mutation runs under the bounded contention loop: each
        // attempt re-acquires the transition lock, re-reads and
        // re-authenticates the vault, and re-applies the operation to the
        // fresh payload. A failed attempt commits nothing, so re-applying
        // is safe; per-item revision preconditions still fail closed on
        // the fresh state. Only `Conflict`/`VaultContention` retry —
        // validation, authentication, and ambiguous-storage errors fail
        // immediately and are never retried into a duplicate write.
        Self::retry_vault_contention(|| {
            self.mutate_once(requested_vault, snapshot_context, &mut operation)
        })
    }

    fn mutate_once<T>(
        &self,
        requested_vault: Option<&str>,
        snapshot_context: Option<&SnapshotMutationContext>,
        operation: &mut impl FnMut(
            &mut StructuredVaultPayload,
            &str,
            &dyn CryptoPrimitives,
        ) -> Result<T, CredentialError>,
    ) -> Result<(T, u64), CredentialError> {
        let mut guard = self.state.lock().map_err(|_| CredentialError::Internal)?;
        let Some(state) = guard.as_mut() else {
            return Err(CredentialError::Locked);
        };
        Self::assert_vault_scope(state, requested_vault)?;
        let _transition_lock =
            self.acquire_revision_transition_lock(&state.routing, &state.key_file)?;
        let (mut store, database, vault, mut payload, vault_root) =
            self.authenticated_payload(state)?;
        let before = Zeroizing::new(
            canonical_json(&structured_payload_to_value(&payload)?)
                .map_err(|_| CredentialError::Malformed)?
                .into_bytes(),
        );
        let before_snapshot_payload = payload.clone();
        let timestamp = now_string(self.clock.as_ref());
        let output = operation(&mut payload, &timestamp, self.crypto.as_ref())?;
        // Snapshot recording normalizes the snapshot field even when the
        // operation changed nothing, so compare before it: an unchanged
        // payload must not be re-encrypted, rewritten, or revision-bumped.
        let operation_value = structured_payload_to_value(&payload)?;
        let operation_canonical = Zeroizing::new(
            canonical_json(&operation_value)
                .map_err(|_| CredentialError::Malformed)?
                .into_bytes(),
        );
        if operation_canonical.as_slice() == before.as_slice() {
            return Ok((output, vault.revision));
        }
        crate::modules::credential::history::record_automatic_snapshots(
            &before_snapshot_payload,
            &mut payload,
            &timestamp,
            self.crypto.as_ref(),
            snapshot_context,
        )?;
        validate_structured_payload(&payload)?;
        let value = structured_payload_to_value(&payload)?;
        let canonical = Zeroizing::new(
            canonical_json(&value)
                .map_err(|_| CredentialError::Malformed)?
                .into_bytes(),
        );
        if canonical.as_slice() == before.as_slice() {
            return Ok((output, vault.revision));
        }
        let next_revision = vault
            .revision
            .checked_add(1)
            .filter(|revision| *revision <= MAX_LEGACY_SAFE_REVISION)
            .ok_or(CredentialError::Conflict)?;
        let updated_at = now_string(self.clock.as_ref());
        let updated_vault = Self::seal_mutated_vault(
            self.crypto.as_ref(),
            &database,
            state.database_root.as_slice(),
            &vault,
            vault_root.as_slice(),
            canonical.as_slice(),
            next_revision,
            updated_at,
        )?;
        let update_result = store.update_vault(&updated_vault, vault.revision);
        if let Err(error) = update_result {
            drop(store);
            if error == StoreError::Ambiguous {
                *guard = None;
            }
            return Err(CredentialError::from_store(error));
        }
        let anchor_result = self.publish_anchor_after_commit(state, &mut store);
        drop(store);
        if let Err(error) = anchor_result {
            *guard = None;
            // A diverged-history refusal is reported distinctly: the store
            // write committed, but the anchor was not advanced onto state
            // this device cannot prove monotonic. Every other publish
            // failure stays ambiguous — the commit may or may not be
            // durable, and the locked session must not imply rollback.
            return Err(match error {
                CredentialError::AnchorMismatch => CredentialError::AnchorMismatch,
                _ => CredentialError::StorageAmbiguous,
            });
        }
        Ok((output, next_revision))
    }

    pub(crate) fn read_payload<T>(
        &self,
        requested_vault: Option<&str>,
        operation: impl FnOnce(&StructuredVaultPayload) -> Result<T, CredentialError>,
    ) -> Result<T, CredentialError> {
        self.read_payload_with_revision(requested_vault, |payload, _revision| operation(payload))
    }

    /// Reads one authenticated payload together with the committed vault
    /// revision observed in the same decrypted envelope. List projections use
    /// this when a compatibility output must report the exact read revision.
    pub(crate) fn read_payload_with_revision<T>(
        &self,
        requested_vault: Option<&str>,
        operation: impl FnOnce(&StructuredVaultPayload, u64) -> Result<T, CredentialError>,
    ) -> Result<T, CredentialError> {
        let mut guard = self.state.lock().map_err(|_| CredentialError::Internal)?;
        let Some(state) = guard.as_mut() else {
            return Err(CredentialError::Locked);
        };
        Self::assert_vault_scope(state, requested_vault)?;
        // Reads are idempotent, so a transient mid-publication store read
        // (classified as Conflict/VaultContention by the store layer) is
        // safe to re-read under a bounded budget instead of failing the
        // whole invocation as a datastore failure. Stable errors
        // (authentication, malformed, anchor divergence) never retry.
        let read_started = std::time::Instant::now();
        let mut read_jitter = mutation_contention_seed();
        let (_store, _database, vault, payload, _root) = loop {
            match self.authenticated_payload(state) {
                Ok(parts) => break parts,
                Err(error @ (CredentialError::Conflict | CredentialError::VaultContention))
                    if read_started.elapsed() < READ_CONTENTION_TIMEOUT =>
                {
                    std::thread::sleep(mutation_contention_delay(
                        &mut read_jitter,
                        UNLOCK_SNAPSHOT_MAX_DELAY,
                    ));
                    let _ = &error;
                }
                Err(error) => return Err(error),
            }
        };
        operation(&payload, vault.revision)
    }

    /// Side-effect-free validation of a create draft composed of inline
    /// fields. All findings are aggregated and sanitized; nothing is
    /// decrypted or persisted.
    #[allow(clippy::too_many_lines)] // One cohesive aggregation pass keeps finding coverage explicit.
    pub(crate) fn validate_draft(
        &self,
        request: CredentialDraftRequest,
    ) -> CredentialDraftValidation {
        const DRAFT_TIMESTAMP: &str = "1970-01-01T00:00:00.000Z";
        let mut issues = Vec::new();
        if let Some(name) = &request.name
            && let Err(CredentialError::Validation(message)) = validate_name(name)
        {
            issues.push(CredentialValidationIssue {
                field: "name".to_owned(),
                code: "INVALID_NAME",
                message,
            });
        }
        if request.custom_fields.is_empty() {
            issues.push(CredentialValidationIssue {
                field: "customFields".to_owned(),
                code: "REQUIRED_FIELD_MISSING",
                message: "a credential requires at least one field".to_owned(),
            });
        }
        if request.custom_fields.len() > MAX_CREDENTIAL_FIELDS {
            issues.push(CredentialValidationIssue {
                field: "customFields".to_owned(),
                code: "INVALID_FIELD_DEFINITION",
                message: "credential exceeds the active field count bound".to_owned(),
            });
        }
        let mut seen_keys = std::collections::BTreeSet::new();
        for field in request.custom_fields {
            let field_ref = if field.key.is_empty() {
                field.label.clone()
            } else {
                field.key.clone()
            };
            let stable_key =
                match resolve_field_key(&field.key, &field.label, self.crypto.as_ref(), &seen_keys)
                {
                    Ok(key) => key,
                    Err(CredentialError::DuplicateFieldKey) => {
                        issues.push(CredentialValidationIssue {
                            field: field_ref,
                            code: "DUPLICATE_FIELD_KEY",
                            message: "the field key is supplied more than once".to_owned(),
                        });
                        continue;
                    }
                    Err(error) => {
                        issues.push(CredentialValidationIssue {
                            field: field_ref,
                            code: "INVALID_FIELD_KEY",
                            message: sanitized_issue_message(&error),
                        });
                        continue;
                    }
                };
            seen_keys.insert(stable_key.clone());
            let definition = match Self::custom_definition(
                &field,
                self.crypto.as_ref(),
                DRAFT_TIMESTAMP,
                &stable_key,
            ) {
                Ok(definition) => definition,
                Err(error) => {
                    issues.push(CredentialValidationIssue {
                        field: field_ref,
                        code: "INVALID_FIELD_DEFINITION",
                        message: sanitized_issue_message(&error),
                    });
                    continue;
                }
            };
            if field.required && field.value.is_none() {
                issues.push(CredentialValidationIssue {
                    field: field_ref.clone(),
                    code: "REQUIRED_FIELD_MISSING",
                    message: "a required custom field has no value".to_owned(),
                });
            }
            if let Some(value) = field.value
                && let Err(error) =
                    present_value_from_input(&definition, value, self.crypto.as_ref())
            {
                issues.push(CredentialValidationIssue {
                    field: field_ref,
                    code: "INVALID_VALUE",
                    message: sanitized_issue_message(&error),
                });
            }
        }
        CredentialDraftValidation {
            valid: issues.is_empty(),
            issues,
        }
    }
    fn custom_definition(
        input: &CustomFieldInput,
        crypto: &dyn CryptoPrimitives,
        timestamp: &str,
        stable_key: &str,
    ) -> Result<LegacyFieldDefinition, CredentialError> {
        validate_field_key(stable_key)?;
        validate_label(&input.label, "field label")?;
        validate_constraints_input(&input.validation)?;
        if let Some(description) = &input.description
            && description.len() > 1_024
        {
            return Err(invalid("field description exceeds bounds"));
        }
        let sensitive = input
            .sensitive
            .unwrap_or_else(|| input.field_type.inherently_sensitive());
        if input.field_type.inherently_sensitive() && !sensitive {
            return Err(invalid(
                "inherently sensitive field types cannot be downgraded in the legacy wire schema",
            ));
        }
        if input
            .validation
            .min_length
            .is_some_and(|min| input.validation.max_length.is_some_and(|max| min > max))
            || input
                .validation
                .minimum
                .is_some_and(|min| input.validation.maximum.is_some_and(|max| min > max))
        {
            return Err(invalid("field validation bounds are inverted"));
        }
        let mut rules = serde_json::Map::new();
        if let Some(value) = input.validation.min_length {
            rules.insert("minLength".into(), json!(value));
        }
        if let Some(value) = input.validation.max_length {
            rules.insert("maxLength".into(), json!(value));
        }
        if let Some(value) = &input.validation.pattern {
            rules.insert("namedValidation".into(), json!(value));
        }
        if let Some(value) = input.validation.minimum {
            rules.insert("min".into(), json!(value));
        }
        if let Some(value) = input.validation.maximum {
            rules.insert("max".into(), json!(value));
        }
        if !input.validation.allowed_schemes.is_empty() {
            rules.insert(
                "allowedSchemes".into(),
                json!(input.validation.allowed_schemes),
            );
        }
        Ok(LegacyFieldDefinition {
            id: fresh_uuid(crypto, "field_")?,
            stable_key: stable_key.to_owned(),
            label: input.label.clone(),
            description: input.description.clone(),
            field_type: input.field_type.legacy_wire_name().to_owned(),
            required: input.required,
            sensitive,
            repeatable: input.repeatable,
            copyable: true,
            searchable_locally: false,
            show_in_preview: false,
            default_value: None,
            placeholder: None,
            validation_rules: (!rules.is_empty()).then_some(Value::Object(rules)),
            select_options: None,
            environment_variable_name: None,
            copy_policy: CopyPolicy::Allowed.wire_name().to_owned(),
            reveal_policy: if sensitive {
                RevealPolicy::Confirm
            } else {
                RevealPolicy::Never
            }
            .wire_name()
            .to_owned(),
            reauthentication_policy: if sensitive {
                ReauthenticationPolicy::AfterLock
            } else {
                ReauthenticationPolicy::Never
            }
            .wire_name()
            .to_owned(),
            export_policy: ExportPolicy::Guarded.wire_name().to_owned(),
            sort_order: 0,
            created_at: timestamp.to_owned(),
            updated_at: timestamp.to_owned(),
        })
    }

    /// Adds managed organization projection to credential details. Legacy
    /// free-form item tags remain visible for compatibility; stable tag
    /// definitions are the canonical organization representation.
    fn enrich_organization_projection(
        payload: &StructuredVaultPayload,
        details: &mut CredentialDetails,
    ) {
        let mut names = details.tags.clone();
        for tag_id in &details.tag_ids {
            if let Some(tag) = payload
                .tag_definitions
                .iter()
                .find(|candidate| candidate.id == *tag_id)
                && !names.iter().any(|existing| existing == &tag.name)
            {
                names.push(tag.name.clone());
            }
        }
        details.tags = names;
    }

    /// Creates one credential item composed of inline fields.
    #[allow(clippy::too_many_lines)] // Creation validates and materializes one cohesive legacy item transactionally.
    #[allow(clippy::needless_pass_by_value)] // Owned request is the established caller contract; attempts clone inputs from it.
    pub(crate) fn create_credential(
        &self,
        request: CreateCredentialRequest,
    ) -> Result<CredentialMutationReceipt, CredentialError> {
        validate_name(&request.name)?;
        if request.tags.len() > MAX_CREDENTIAL_TAGS {
            return Err(invalid("too many credential tags"));
        }
        for tag in &request.tags {
            validate_tag(tag)?;
        }
        validate_optional_timestamp(request.expires_at.as_deref(), "expiration timestamp")?;
        if request
            .rotation_interval_days
            .is_some_and(|days| days == 0 || days > 36_500)
        {
            return Err(invalid("rotation interval is outside bounds"));
        }
        if request.custom_fields.is_empty() {
            return Err(invalid("a credential requires at least one inline field"));
        }
        if request.custom_fields.len() > MAX_CREDENTIAL_FIELDS {
            return Err(invalid("credential exceeds the active field count bound"));
        }
        let item_id = fresh_uuid(self.crypto.as_ref(), "item_")?;
        // Independent creates serialize by retrying vault contention against
        // the latest revision; the factory hands each attempt fresh input
        // copies (secret values via clone_secret) so a consumed attempt can
        // never leave the retry with drained inputs.
        let attempt_fields = request
            .custom_fields
            .iter()
            .map(|input| CustomFieldInput {
                key: input.key.clone(),
                label: input.label.clone(),
                description: input.description.clone(),
                field_type: input.field_type,
                required: input.required,
                repeatable: input.repeatable,
                sensitive: input.sensitive,
                validation: input.validation.clone(),
                value: input.value.as_ref().map(FieldValueInput::clone_for_attempt),
            })
            .collect::<Vec<_>>();
        let attempt_name = request.name.clone();
        let attempt_description = request.description.clone();
        let attempt_folder = request.folder.clone();
        let attempt_tags = request.tags.clone();
        let attempt_expires_at = request.expires_at.clone();
        let attempt_rotation = request.rotation_interval_days;
        let (receipt_item, vault_revision) =
            self.mutate_retrying(request.vault_id.as_deref(), None, || {
                let item_id = item_id.clone();
                let name = attempt_name.clone();
                let description = attempt_description.clone();
                let folder = attempt_folder.clone();
                let tags = attempt_tags.clone();
                let expires_at = attempt_expires_at.clone();
                let custom_fields = attempt_fields
                    .iter()
                    .map(|input| CustomFieldInput {
                        key: input.key.clone(),
                        label: input.label.clone(),
                        description: input.description.clone(),
                        field_type: input.field_type,
                        required: input.required,
                        repeatable: input.repeatable,
                        sensitive: input.sensitive,
                        validation: input.validation.clone(),
                        value: input.value.as_ref().map(FieldValueInput::clone_for_attempt),
                    })
                    .collect::<Vec<_>>();
                move |payload, timestamp, crypto| {
                    if Self::duplicate_name_exists(payload, &name, None) {
                        return Err(CredentialError::DuplicateName);
                    }
                    if !payload
                        .groups
                        .iter()
                        .any(|group| group.id == CUSTOM_GROUP_ID)
                    {
                        payload
                            .groups
                            .push(custom_group(&payload.vault_id, timestamp));
                    }
                    let mut custom_definitions = Vec::new();
                    let mut custom_values = Vec::new();
                    let mut custom_keys = std::collections::BTreeSet::new();
                    for (index, input) in custom_fields.iter().enumerate() {
                        let stable_key =
                            resolve_field_key(&input.key, &input.label, crypto, &custom_keys)?;
                        custom_keys.insert(stable_key.clone());
                        let mut definition =
                            Self::custom_definition(input, crypto, timestamp, &stable_key)?;
                        definition.sort_order = u32::try_from(index).map_err(|_| {
                            CredentialError::Validation("too many custom fields".into())
                        })?;
                        let value = if let Some(value_input) =
                            input.value.as_ref().map(FieldValueInput::clone_for_attempt)
                        {
                            present_value_from_input(&definition, value_input, crypto)?
                        } else if input.required {
                            return Err(invalid("required custom field is missing"));
                        } else {
                            missing_field_value()
                        };
                        custom_values.push(LegacyStoredFieldValue {
                            field_id: definition.id.clone(),
                            stable_key: definition.stable_key.clone(),
                            value,
                            updated_at: timestamp.to_owned(),
                        });
                        custom_definitions.push(definition);
                    }
                    let folder_id = folder
                        .as_deref()
                        .map(|folder| {
                            folder_index(payload, folder)
                                .map(|index| payload.folders[index].id.clone())
                        })
                        .transpose()?;
                    let tag_ids = ensure_tag_ids(payload, &tags, timestamp, crypto)?;
                    let item = LegacyItem {
                        version: 1,
                        id: item_id.clone(),
                        vault_id: payload.vault_id.clone(),
                        group_id: CUSTOM_GROUP_ID.to_owned(),
                        folder_id,
                        tag_ids,
                        template_id: CUSTOM_TEMPLATE_ID.to_owned(),
                        title: name.clone(),
                        slug: None,
                        aliases: vec![],
                        subtitle: description.clone(),
                        template_version: 1,
                        template_values: vec![],
                        item_fields: custom_definitions,
                        item_values: custom_values,
                        archived_field_values: vec![],
                        notes: vec![],
                        tags: vec![],
                        favorite: false,
                        environment: None,
                        owner: None,
                        purpose: None,
                        production_sensitive: true,
                        expires_at: expires_at.clone(),
                        rotation_interval_days: attempt_rotation,
                        last_rotated_at: None,
                        last_verified_at: None,
                        related_item_ids: vec![],
                        attachment_ids: vec![],
                        copy_sequences: vec![],
                        revision: 0,
                        created_at: timestamp.to_owned(),
                        updated_at: timestamp.to_owned(),
                        archived_at: None,
                        deleted_at: None,
                    };
                    payload.items.push(item);
                    Ok(item_id.clone())
                }
            })?;
        Ok(CredentialMutationReceipt {
            credential_id: receipt_item,
            credential_revision: 0,
            vault_revision,
        })
    }

    /// Gets redacted credential details; no plaintext values are returned.
    pub(crate) fn get_credential_details(
        &self,
        vault_id: Option<&str>,
        reference: &CredentialReference,
    ) -> Result<CredentialDetails, CredentialError> {
        self.read_payload(vault_id, |payload| {
            let index = Self::resolve_item(payload, reference)?;
            let item = &payload.items[index];
            let group = Self::group_for_item(payload, item)?;
            let mut details = project_credential(item, group)?;
            Self::enrich_organization_projection(payload, &mut details);
            Ok(details)
        })
    }

    /// Gets secret-free metadata for one credential.
    pub(crate) fn get_credential_metadata(
        &self,
        vault_id: Option<&str>,
        reference: &CredentialReference,
    ) -> Result<CredentialSummary, CredentialError> {
        let details = self.get_credential_details(vault_id, reference)?;
        Ok(summary(&details))
    }

    /// Lists/searches/filters/sorts and paginates redacted summaries.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn list_credentials(
        &self,
        request: &ListCredentialsRequest,
    ) -> Result<CredentialListPage, CredentialError> {
        if request.limit == 0 || request.limit > MAX_LIST_LIMIT {
            return Err(invalid("list limit must be 1-100"));
        }
        // Bound the page-start so a malformed offset fails closed rather
        // than skipping into undefined territory; any in-range offset past
        // the end simply yields an empty final page.
        if request.offset > MAX_LIST_OFFSET {
            return Err(invalid("list offset is out of range"));
        }
        for tag in &request.tags {
            validate_tag(tag)?;
        }
        if request.unfiled && request.folder.is_some() {
            return Err(invalid("--unfiled cannot be combined with a folder filter"));
        }
        self.read_payload_with_revision(request.vault_id.as_deref(), |payload, vault_revision| {
            let folder_ids = if let Some(folder) = request.folder.as_deref() {
                let index = folder_index(payload, folder)?;
                let id = payload.folders[index].id.clone();
                if request.include_descendants {
                    Some(descendant_folder_ids(payload, &id))
                } else {
                    Some(vec![id])
                }
            } else {
                None
            };
            let tag_ids = resolve_tag_ids(payload, &request.tags)?;
            let case_sensitive = request.case_sensitive;
            // A pattern containing glob metacharacters is matched as a glob;
            // any other pattern keeps the historical substring semantics.
            let matches_query = |value: &str| match request.query.as_deref() {
                None => true,
                Some(pattern) => {
                    crate::shared::text::matches_user_pattern(value, pattern, case_sensitive)
                }
            };
            let tag_names: HashMap<&str, String> = payload
                .tag_definitions
                .iter()
                .map(|tag| {
                    let name = if case_sensitive {
                        tag.name.clone()
                    } else {
                        tag.name.to_lowercase()
                    };
                    (tag.id.as_str(), name)
                })
                .collect();
            let mut groups = HashMap::new();
            for group in &payload.groups {
                groups.entry(group.id.as_str()).or_insert(group);
            }
            let mut rows = Vec::new();
            for item in &payload.items {
                if !request.include_removed && item.deleted_at.is_some() {
                    continue;
                }
                if let Some(folder_ids) = &folder_ids
                    && !item.folder_id.as_deref().is_some_and(|folder| {
                        folder_ids.iter().any(|candidate| candidate == folder)
                    })
                {
                    continue;
                }
                if request.unfiled && item.folder_id.is_some() {
                    continue;
                }
                let matches_tags = match request.tag_match {
                    TagMatch::All => tag_ids.iter().all(|id| item.tag_ids.contains(id)),
                    TagMatch::Any => {
                        tag_ids.is_empty()
                            || tag_ids.iter().any(|id| item.tag_ids.contains(id))
                            || item
                                .tags
                                .iter()
                                .any(|legacy| request.tags.iter().any(|wanted| wanted == legacy))
                    }
                };
                if !matches_tags
                    || (request.without_tags && (!item.tags.is_empty() || !item.tag_ids.is_empty()))
                {
                    continue;
                }
                let matches = matches_query(&item.title)
                    || item.subtitle.as_deref().is_some_and(&matches_query)
                    || item.tags.iter().any(|tag| matches_query(tag))
                    || item.tag_ids.iter().any(|tag_id| {
                        tag_names
                            .get(tag_id.as_str())
                            .is_some_and(|name| matches_query(name))
                    });
                if !matches {
                    continue;
                }
                let group = groups
                    .get(item.group_id.as_str())
                    .copied()
                    .ok_or(CredentialError::Malformed)?;
                let mut details = project_credential(item, group)?;
                Self::enrich_organization_projection(payload, &mut details);
                rows.push(summary(&details));
            }
            sort_summaries(&mut rows, request.sort);
            if request.direction == SortDirection::Descending {
                rows.reverse();
            }
            let total = rows.len();
            let items = rows
                .into_iter()
                .skip(request.offset)
                .take(request.limit)
                .collect();
            Ok(CredentialListPage {
                items,
                total,
                offset: request.offset,
                limit: request.limit,
                vault_revision,
            })
        })
    }

    /// Broad masked update with item-revision precondition.
    #[allow(clippy::too_many_lines)] // Masked update semantics are intentionally applied as one atomic item transition.
    #[allow(clippy::needless_pass_by_value)] // Owned request is the caller contract; retry attempts borrow it per attempt.
    pub(crate) fn update_credential(
        &self,
        request: UpdateCredentialRequest,
    ) -> Result<CredentialMutationReceipt, CredentialError> {
        let (credential_id, vault_revision) =
            self.mutate(request.vault_id.as_deref(), |payload, timestamp, crypto| {
                let index = Self::resolve_item(payload, &request.reference)?;
                if payload.items[index].revision != request.expected_revision {
                    return Err(CredentialError::Conflict);
                }
                let mut item = payload.items[index].clone();
                let mut changed = false;
                match &request.name {
                    MaskedUpdate::Keep => {}
                    MaskedUpdate::Replace(name) => {
                        validate_name(name)?;
                        if Self::duplicate_name_exists(payload, name, Some(&item.id)) {
                            return Err(CredentialError::DuplicateName);
                        }
                        item.title.clone_from(name);
                        changed = true;
                    }
                    MaskedUpdate::Clear => {
                        return Err(invalid("credential name cannot be cleared"));
                    }
                }
                match &request.description {
                    MaskedUpdate::Keep => {}
                    MaskedUpdate::Replace(value) => {
                        if value.len() > 512 {
                            return Err(invalid("description exceeds bounds"));
                        }
                        item.subtitle = Some(value.clone());
                        changed = true;
                    }
                    MaskedUpdate::Clear => {
                        item.subtitle = None;
                        changed = true;
                    }
                }
                match &request.tags {
                    MaskedUpdate::Keep => {}
                    MaskedUpdate::Replace(tags) => {
                        if tags.len() > MAX_CREDENTIAL_TAGS {
                            return Err(invalid("too many credential tags"));
                        }
                        for tag in tags {
                            validate_tag(tag)?;
                        }
                        item.tag_ids = ensure_tag_ids(payload, tags, timestamp, crypto)?;
                        changed = true;
                    }
                    MaskedUpdate::Clear => {
                        item.tag_ids.clear();
                        changed = true;
                    }
                }
                match &request.expires_at {
                    MaskedUpdate::Keep => {}
                    MaskedUpdate::Replace(value) => {
                        validate_optional_timestamp(Some(value), "expiration timestamp")?;
                        item.expires_at = Some(value.clone());
                        changed = true;
                    }
                    MaskedUpdate::Clear => {
                        item.expires_at = None;
                        changed = true;
                    }
                }
                match &request.rotation_interval_days {
                    MaskedUpdate::Keep => {}
                    MaskedUpdate::Replace(value) => {
                        if *value == 0 || *value > 36_500 {
                            return Err(invalid("rotation interval is outside bounds"));
                        }
                        item.rotation_interval_days = Some(*value);
                        changed = true;
                    }
                    MaskedUpdate::Clear => {
                        item.rotation_interval_days = None;
                        changed = true;
                    }
                }
                let group_index = payload
                    .groups
                    .iter()
                    .position(|group| group.id == item.group_id)
                    .ok_or(CredentialError::Malformed)?;
                let group = payload.groups[group_index].clone();
                let mut seen = std::collections::BTreeSet::new();
                for update in &request.field_updates {
                    validate_field_key(&update.key)?;
                    if !seen.insert(update.key.clone()) {
                        return Err(CredentialError::DuplicateFieldKey);
                    }
                    changed |= apply_masked_field_update(
                        &mut item,
                        &group,
                        &update.key,
                        match &update.value {
                            MaskedUpdate::Keep => MaskedUpdate::Keep,
                            MaskedUpdate::Replace(value) => {
                                MaskedUpdate::Replace(value.clone_for_attempt())
                            }
                            MaskedUpdate::Clear => MaskedUpdate::Clear,
                        },
                        timestamp,
                        crypto,
                    )?;
                }
                if changed {
                    item.revision = item
                        .revision
                        .checked_add(1)
                        .ok_or(CredentialError::Conflict)?;
                    timestamp.clone_into(&mut item.updated_at);
                }
                payload.items[index] = item.clone();
                Ok(item.id)
            })?;
        let revision = self
            .get_credential_metadata(
                request.vault_id.as_deref(),
                &CredentialReference::Id(credential_id.clone()),
            )?
            .revision;
        Ok(CredentialMutationReceipt {
            credential_id,
            credential_revision: revision,
            vault_revision,
        })
    }

    /// Renames a credential with vault-wide duplicate rejection.
    pub(crate) fn rename_credential(
        &self,
        request: RenameCredentialRequest,
    ) -> Result<CredentialMutationReceipt, CredentialError> {
        self.update_credential(UpdateCredentialRequest {
            vault_id: request.vault_id,
            reference: request.reference,
            expected_revision: request.expected_revision,
            name: MaskedUpdate::Replace(request.new_name),
            description: MaskedUpdate::Keep,
            tags: MaskedUpdate::Keep,
            expires_at: MaskedUpdate::Keep,
            rotation_interval_days: MaskedUpdate::Keep,
            field_updates: vec![],
        })
    }

    /// Soft-removes a credential while preserving its encrypted payload item,
    /// archived values, history, snapshots, and attachments for audit/recovery.
    pub(crate) fn remove_credential(
        &self,
        request: &RemoveCredentialRequest,
    ) -> Result<CredentialMutationReceipt, CredentialError> {
        let ((credential_id, credential_revision), vault_revision) = self.mutate(
            request.vault_id.as_deref(),
            |payload, timestamp, _crypto| {
                let index = Self::resolve_item(payload, &request.reference)?;
                let item = &mut payload.items[index];
                if item.revision != request.expected_revision {
                    return Err(CredentialError::Conflict);
                }
                if item.title != request.confirmation_name {
                    return Err(CredentialError::ConfirmationRequired);
                }
                let credential_id = item.id.clone();
                item.deleted_at = Some(timestamp.to_owned());
                item.revision = item
                    .revision
                    .checked_add(1)
                    .ok_or(CredentialError::Conflict)?;
                timestamp.clone_into(&mut item.updated_at);
                for note in &mut payload.secure_notes {
                    if note.credential_id.as_deref() == Some(credential_id.as_str())
                        && note.archived_at.is_none()
                    {
                        note.archived_at = Some(timestamp.to_owned());
                        note.revision = note
                            .revision
                            .checked_add(1)
                            .ok_or(CredentialError::Conflict)?;
                        timestamp.clone_into(&mut note.updated_at);
                    }
                }
                Ok((item.id.clone(), item.revision))
            },
        )?;
        Ok(CredentialMutationReceipt {
            credential_id,
            credential_revision,
            vault_revision,
        })
    }

    /// Duplicates a credential only when explicitly authorized.
    pub(crate) fn duplicate_credential(
        &self,
        request: &DuplicateCredentialRequest,
    ) -> Result<CredentialMutationReceipt, CredentialError> {
        if !request.explicitly_authorized {
            return Err(CredentialError::AuthorizationDenied);
        }
        validate_name(&request.new_name)?;
        let new_id = fresh_uuid(self.crypto.as_ref(), "item_")?;
        let ((credential_id, credential_revision), vault_revision) = self.mutate(
            request.vault_id.as_deref(),
            |payload, timestamp, _crypto| {
                let index = Self::resolve_item(payload, &request.reference)?;
                if Self::duplicate_name_exists(payload, &request.new_name, None) {
                    return Err(CredentialError::DuplicateName);
                }
                let mut copy = payload.items[index].clone();
                copy.id.clone_from(&new_id);
                copy.title.clone_from(&request.new_name);
                copy.revision = 0;
                timestamp.clone_into(&mut copy.created_at);
                timestamp.clone_into(&mut copy.updated_at);
                copy.deleted_at = None;
                copy.archived_at = None;
                // Attachment ciphertext records remain bound to their original
                // item. The duplicate therefore starts without attachment
                // references rather than creating an invalid cross-item binding.
                copy.attachment_ids.clear();
                payload.items.push(copy);
                Ok((new_id.clone(), 0))
            },
        )?;
        Ok(CredentialMutationReceipt {
            credential_id,
            credential_revision,
            vault_revision,
        })
    }

    /// Reveals one field after owner unlock plus reveal-policy enforcement.
    pub(crate) fn reveal_field(
        &self,
        request: &RevealFieldRequest,
    ) -> Result<RevealedFieldValue, CredentialError> {
        validate_field_key(&request.field_key)?;
        let (revealed, credential_id) =
            self.read_payload(request.vault_id.as_deref(), |payload| {
                let index = Self::resolve_item(payload, &request.reference)?;
                let item = &payload.items[index];
                let group = Self::group_for_item(payload, item)?;
                let (definition, stored) =
                    find_field(item, group, &request.field_key).ok_or(CredentialError::NotFound)?;
                if matches!(
                    ReauthenticationPolicy::from_wire(&definition.reauthentication_policy)
                        .ok_or(CredentialError::Malformed)?,
                    ReauthenticationPolicy::Always
                ) {
                    return Err(CredentialError::AuthorizationDenied);
                }
                if definition.sensitive {
                    match RevealPolicy::from_wire(&definition.reveal_policy)
                        .ok_or(CredentialError::Malformed)?
                    {
                        RevealPolicy::Never => return Err(CredentialError::AuthorizationDenied),
                        RevealPolicy::Confirm if !request.confirmed => {
                            return Err(CredentialError::ConfirmationRequired);
                        }
                        RevealPolicy::Confirm | RevealPolicy::Timed => {}
                    }
                }
                Ok((reveal_value(definition, &stored.value)?, item.id.clone()))
            })?;
        self.record_disclosure_best_effort(
            request.vault_id.as_deref(),
            "credential-reveal",
            "credential",
            &credential_id,
            Some(&credential_id),
            Some(&request.field_key),
        );
        Ok(revealed)
    }

    /// Adds one inline custom field. Template schemas are immutable.
    #[allow(clippy::needless_pass_by_value)] // Owned request is the caller contract; retry attempts borrow it per attempt.
    pub(crate) fn add_field(
        &self,
        request: AddFieldRequest,
    ) -> Result<CredentialMutationReceipt, CredentialError> {
        let ((credential_id, revision), vault_revision) =
            self.mutate(request.vault_id.as_deref(), |payload, timestamp, crypto| {
                let index = Self::resolve_item(payload, &request.reference)?;
                let mut item = payload.items[index].clone();
                if item.revision != request.expected_revision {
                    return Err(CredentialError::Conflict);
                }
                let group = Self::group_for_item(payload, &item)?.clone();
                if group.template.fields.len() + item.item_fields.len() >= MAX_CREDENTIAL_FIELDS {
                    return Err(invalid("credential exceeds the active field count bound"));
                }
                let mut taken_keys: std::collections::BTreeSet<String> = group
                    .template
                    .fields
                    .iter()
                    .map(|field| field.stable_key.clone())
                    .collect();
                taken_keys.extend(
                    item.item_fields
                        .iter()
                        .map(|field| field.stable_key.clone()),
                );
                let stable_key = resolve_field_key(
                    &request.field.key,
                    &request.field.label,
                    crypto,
                    &taken_keys,
                )?;
                let mut definition =
                    Self::custom_definition(&request.field, crypto, timestamp, &stable_key)?;
                definition.sort_order = u32::try_from(item.item_fields.len())
                    .map_err(|_| CredentialError::Validation("too many fields".into()))?;
                let value = if let Some(input) = &request.field.value {
                    present_value_from_input(&definition, input.clone_for_attempt(), crypto)?
                } else if definition.required {
                    return Err(invalid("required custom field is missing"));
                } else {
                    missing_field_value()
                };
                item.item_values.push(LegacyStoredFieldValue {
                    field_id: definition.id.clone(),
                    stable_key: definition.stable_key.clone(),
                    value,
                    updated_at: timestamp.to_owned(),
                });
                item.item_fields.push(definition);
                item.revision = item
                    .revision
                    .checked_add(1)
                    .ok_or(CredentialError::Conflict)?;
                timestamp.clone_into(&mut item.updated_at);
                let receipt = (item.id.clone(), item.revision);
                payload.items[index] = item;
                Ok(receipt)
            })?;
        Ok(CredentialMutationReceipt {
            credential_id,
            credential_revision: revision,
            vault_revision,
        })
    }

    /// Updates one field value with distinct Keep/Replace/Clear semantics.
    pub(crate) fn update_field(
        &self,
        request: UpdateFieldRequest,
    ) -> Result<CredentialMutationReceipt, CredentialError> {
        self.update_credential(UpdateCredentialRequest {
            vault_id: request.vault_id,
            reference: request.reference,
            expected_revision: request.expected_revision,
            name: MaskedUpdate::Keep,
            description: MaskedUpdate::Keep,
            tags: MaskedUpdate::Keep,
            expires_at: MaskedUpdate::Keep,
            rotation_interval_days: MaskedUpdate::Keep,
            field_updates: vec![FieldValueUpdate {
                key: request.field_key,
                value: request.value,
            }],
        })
    }

    /// Generates one secret value from the injected OS random source.
    ///
    /// Generation is vault-independent: it neither reads nor writes stored
    /// state, so the reveal-only path of `trvaru generate` can use it before
    /// (or without) unlocking. Storing the returned value goes through the
    /// ordinary create/update operations.
    pub(crate) fn generate_value(
        &self,
        options: &crate::modules::credential::generate::GenerateOptions,
    ) -> Result<crate::security::secrets::SecretString, CredentialError> {
        crate::modules::credential::generate::generate_secret(self.crypto.as_ref(), options)
    }

    /// Updates the display label of one inline custom field without changing
    /// its stable identity, machine key, type, sensitivity, or stored value.
    pub(crate) fn update_custom_field_label(
        &self,
        request: &UpdateCustomFieldLabelRequest,
    ) -> Result<CredentialMutationReceipt, CredentialError> {
        validate_field_key(&request.field_key)?;
        validate_label(&request.new_label, "field label")?;
        let ((credential_id, revision), vault_revision) = self.mutate(
            request.vault_id.as_deref(),
            |payload, timestamp, _crypto| {
                let index = Self::resolve_item(payload, &request.reference)?;
                let mut item = payload.items[index].clone();
                if item.revision != request.expected_revision {
                    return Err(CredentialError::Conflict);
                }
                let group = Self::group_for_item(payload, &item)?;
                if group
                    .template
                    .fields
                    .iter()
                    .any(|field| field.stable_key == request.field_key)
                {
                    return Err(CredentialError::Unsupported);
                }
                let field = item
                    .item_fields
                    .iter_mut()
                    .find(|field| field.stable_key == request.field_key)
                    .ok_or(CredentialError::NotFound)?;
                field.label.clone_from(&request.new_label);
                timestamp.clone_into(&mut field.updated_at);
                item.revision = item
                    .revision
                    .checked_add(1)
                    .ok_or(CredentialError::Conflict)?;
                timestamp.clone_into(&mut item.updated_at);
                let receipt = (item.id.clone(), item.revision);
                payload.items[index] = item;
                Ok(receipt)
            },
        )?;
        Ok(CredentialMutationReceipt {
            credential_id,
            credential_revision: revision,
            vault_revision,
        })
    }

    /// Removes one inline custom field and archives its prior value. Template
    /// fields cannot be removed because that would mutate the shared schema.
    pub(crate) fn remove_field(
        &self,
        request: &RemoveFieldRequest,
    ) -> Result<CredentialMutationReceipt, CredentialError> {
        if !request.confirmed {
            return Err(CredentialError::ConfirmationRequired);
        }
        let ((credential_id, revision), vault_revision) = self.mutate(
            request.vault_id.as_deref(),
            |payload, timestamp, _crypto| {
                let index = Self::resolve_item(payload, &request.reference)?;
                let mut item = payload.items[index].clone();
                if item.revision != request.expected_revision {
                    return Err(CredentialError::Conflict);
                }
                if item.archived_field_values.len() >= 10_000 {
                    return Err(invalid("credential exceeds the archived field count bound"));
                }
                let group = Self::group_for_item(payload, &item)?;
                if group
                    .template
                    .fields
                    .iter()
                    .any(|field| field.stable_key == request.field_key)
                {
                    return Err(CredentialError::Unsupported);
                }
                let field_position = item
                    .item_fields
                    .iter()
                    .position(|field| field.stable_key == request.field_key)
                    .ok_or(CredentialError::NotFound)?;
                let definition = item.item_fields.remove(field_position);
                let value_position = item
                    .item_values
                    .iter()
                    .position(|stored| stored.field_id == definition.id)
                    .ok_or(CredentialError::Malformed)?;
                let stored = item.item_values.remove(value_position);
                item.archived_field_values.push(
                    crate::modules::credential::legacy::LegacyArchivedFieldValue {
                        definition,
                        value: json!({"version":1,"state":"orphaned","originalValue":stored.value}),
                        source_template_id: item.template_id.clone(),
                        source_template_version: item.template_version,
                        archived_at: timestamp.to_owned(),
                        reason: "user-archived".to_owned(),
                    },
                );
                item.revision = item
                    .revision
                    .checked_add(1)
                    .ok_or(CredentialError::Conflict)?;
                timestamp.clone_into(&mut item.updated_at);
                let receipt = (item.id.clone(), item.revision);
                payload.items[index] = item;
                Ok(receipt)
            },
        )?;
        Ok(CredentialMutationReceipt {
            credential_id,
            credential_revision: revision,
            vault_revision,
        })
    }

    /// Reorders fields within the legacy template/custom partitions.
    pub(crate) fn reorder_fields(
        &self,
        request: &ReorderFieldsRequest,
    ) -> Result<CredentialMutationReceipt, CredentialError> {
        let ((credential_id, revision), vault_revision) = self.mutate(
            request.vault_id.as_deref(),
            |payload, timestamp, _crypto| {
                let index = Self::resolve_item(payload, &request.reference)?;
                let mut item = payload.items[index].clone();
                if item.revision != request.expected_revision {
                    return Err(CredentialError::Conflict);
                }
                let group = Self::group_for_item(payload, &item)?.clone();
                let mut active = group
                    .template
                    .fields
                    .iter()
                    .map(|field| field.stable_key.clone())
                    .collect::<Vec<_>>();
                active.extend(
                    item.item_fields
                        .iter()
                        .map(|field| field.stable_key.clone()),
                );
                let mut requested = request.ordered_keys.clone();
                requested.sort();
                requested.dedup();
                let mut expected = active.clone();
                expected.sort();
                if requested != expected || request.ordered_keys.len() != active.len() {
                    return Err(invalid(
                        "reorder must contain each active field key exactly once",
                    ));
                }
                let template_order = request
                    .ordered_keys
                    .iter()
                    .filter(|key| {
                        group
                            .template
                            .fields
                            .iter()
                            .any(|field| field.stable_key == **key)
                    })
                    .collect::<Vec<_>>();
                item.template_values.sort_by_key(|stored| {
                    template_order
                        .iter()
                        .position(|key| **key == stored.stable_key)
                        .unwrap_or(usize::MAX)
                });
                let custom_order = request
                    .ordered_keys
                    .iter()
                    .filter(|key| {
                        item.item_fields
                            .iter()
                            .any(|field| field.stable_key == **key)
                    })
                    .collect::<Vec<_>>();
                for field in &mut item.item_fields {
                    field.sort_order = u32::try_from(
                        custom_order
                            .iter()
                            .position(|key| **key == field.stable_key)
                            .unwrap_or(usize::MAX),
                    )
                    .map_err(|_| CredentialError::Validation("too many fields".into()))?;
                    timestamp.clone_into(&mut field.updated_at);
                }
                item.item_fields.sort_by_key(|field| field.sort_order);
                item.item_values.sort_by_key(|stored| {
                    custom_order
                        .iter()
                        .position(|key| **key == stored.stable_key)
                        .unwrap_or(usize::MAX)
                });
                item.revision = item
                    .revision
                    .checked_add(1)
                    .ok_or(CredentialError::Conflict)?;
                timestamp.clone_into(&mut item.updated_at);
                let receipt = (item.id.clone(), item.revision);
                payload.items[index] = item;
                Ok(receipt)
            },
        )?;
        Ok(CredentialMutationReceipt {
            credential_id,
            credential_revision: revision,
            vault_revision,
        })
    }

    /// Lists vault selector metadata for the unlocked profile storage. The
    /// response is secret-free and re-reads authoritative storage.
    pub(crate) fn list_vaults(&self) -> Result<Vec<VaultSummary>, CredentialError> {
        let guard = self.state.lock().map_err(|_| CredentialError::Internal)?;
        let Some(state) = guard.as_ref() else {
            return Err(CredentialError::Locked);
        };
        let mut store = self.open_store(&state.routing)?;
        let vaults = store
            .list_vaults(&state.database_id)
            .map_err(CredentialError::from_store)?;
        Ok(vaults
            .iter()
            .map(|vault| VaultSummary {
                id: vault.id.clone(),
                database_id: vault.database_id.clone(),
                created_at: vault.created_at.clone(),
            })
            .collect())
    }

    /// Reports active credentials whose name matches exactly. This is the
    /// read-only duplicate-check operation used before create/rename.
    pub(crate) fn duplicate_name_report(
        &self,
        vault_id: Option<&str>,
        name: &str,
    ) -> Result<Vec<CredentialSummary>, CredentialError> {
        validate_name(name)?;
        self.read_payload(vault_id, |payload| {
            let mut matches = Vec::new();
            for item in &payload.items {
                if item.deleted_at.is_none() && item.title == name {
                    let group = Self::group_for_item(payload, item)?;
                    matches.push(summary(&project_credential(item, group)?));
                }
            }
            Ok(matches)
        })
    }

    /// Copies already-authorized plaintext through the composed clipboard port.
    /// This helper performs no authorization decision itself; callers must
    /// authorize disclosure first. It centralizes clipboard capability and
    /// bounded auto-clear handling so note copying does not duplicate it.
    pub(crate) fn copy_secret_text_best_effort(
        &self,
        text: &SecretString,
        auto_clear_seconds: Option<u64>,
    ) -> Result<(), CredentialError> {
        if auto_clear_seconds
            .is_some_and(|seconds| seconds == 0 || seconds > MAX_CLIPBOARD_CLEAR_SECONDS)
        {
            return Err(invalid("clipboard auto-clear delay is outside bounds"));
        }
        let port = {
            let guard = self
                .clipboard
                .lock()
                .map_err(|_| CredentialError::Internal)?;
            guard.clone()
        };
        let Some(port) = port else {
            return Err(CredentialError::Unsupported);
        };
        port.copy_text(text, auto_clear_seconds)
    }

    /// Copies one field value to the OS clipboard. Authorization follows the
    /// field copy/reveal policies inside Rust; plaintext is never returned.
    pub(crate) fn copy_field(&self, request: &CopyFieldRequest) -> Result<(), CredentialError> {
        validate_field_key(&request.field_key)?;
        if request
            .auto_clear_seconds
            .is_some_and(|seconds| seconds == 0 || seconds > MAX_CLIPBOARD_CLEAR_SECONDS)
        {
            return Err(invalid("clipboard auto-clear delay is outside bounds"));
        }
        let (text, credential_id) = self.read_payload(request.vault_id.as_deref(), |payload| {
            let index = Self::resolve_item(payload, &request.reference)?;
            let item = &payload.items[index];
            let group = Self::group_for_item(payload, item)?;
            let (definition, stored) =
                find_field(item, group, &request.field_key).ok_or(CredentialError::NotFound)?;
            if matches!(
                ReauthenticationPolicy::from_wire(&definition.reauthentication_policy)
                    .ok_or(CredentialError::Malformed)?,
                ReauthenticationPolicy::Always
            ) {
                return Err(CredentialError::AuthorizationDenied);
            }
            if !definition.copyable {
                return Err(CredentialError::AuthorizationDenied);
            }
            match CopyPolicy::from_wire(&definition.copy_policy)
                .ok_or(CredentialError::Malformed)?
            {
                CopyPolicy::Never => return Err(CredentialError::AuthorizationDenied),
                CopyPolicy::Confirm if !request.confirmed => {
                    return Err(CredentialError::ConfirmationRequired);
                }
                CopyPolicy::Allowed | CopyPolicy::Confirm => {}
            }
            if definition.sensitive {
                match RevealPolicy::from_wire(&definition.reveal_policy)
                    .ok_or(CredentialError::Malformed)?
                {
                    RevealPolicy::Never => return Err(CredentialError::AuthorizationDenied),
                    RevealPolicy::Confirm if !request.confirmed => {
                        return Err(CredentialError::ConfirmationRequired);
                    }
                    RevealPolicy::Confirm | RevealPolicy::Timed => {}
                }
            }
            let revealed = reveal_value(definition, &stored.value)?;
            if matches!(revealed, RevealedFieldValue::Empty) {
                return Err(CredentialError::Unsupported);
            }
            Ok((revealed_to_clipboard_text(&revealed), item.id.clone()))
        })?;
        self.copy_secret_text_best_effort(&text, request.auto_clear_seconds)?;
        self.record_disclosure_best_effort(
            request.vault_id.as_deref(),
            "credential-copy",
            "credential",
            &credential_id,
            Some(&credential_id),
            Some(&request.field_key),
        );
        Ok(())
    }

    /// Executes one authorized feature operation through the generic command
    /// boundary. CLI command mapping remains outside this task and therefore
    /// this boundary intentionally stays fail-closed.
    pub(crate) fn execute_operation(
        &self,
        invocation: &CommandInvocation,
        context: &AppContext,
    ) -> Result<CommandOutcome, AppError> {
        self.deferred.execute(invocation, context)
    }
}

/// Applies one documented list sort key. Template grouping orders by
/// template id and then by credential name so equal templates stay stable.
fn sort_summaries(rows: &mut [CredentialSummary], sort: CredentialSort) {
    match sort {
        CredentialSort::Name => rows.sort_by(|a, b| a.name.cmp(&b.name)),
        CredentialSort::CreatedAt => rows.sort_by(|a, b| a.created_at.cmp(&b.created_at)),
        CredentialSort::UpdatedAt => rows.sort_by(|a, b| a.updated_at.cmp(&b.updated_at)),
        CredentialSort::Template => rows.sort_by(|a, b| {
            a.template_id
                .cmp(&b.template_id)
                .then_with(|| a.name.cmp(&b.name))
        }),
    }
}

fn summary(details: &CredentialDetails) -> CredentialSummary {
    CredentialSummary {
        id: details.id.clone(),
        vault_id: details.vault_id.clone(),
        name: details.name.clone(),
        description: details.description.clone(),
        template_id: details.template_id.clone(),
        tags: details.tags.clone(),
        folder_id: details.folder_id.clone(),
        tag_ids: details.tag_ids.clone(),
        created_at: details.created_at.clone(),
        updated_at: details.updated_at.clone(),
        revision: details.revision,
        deleted_at: details.deleted_at.clone(),
        expires_at: details.expires_at.clone(),
    }
}

fn find_field<'a>(
    item: &'a LegacyItem,
    group: &'a crate::modules::credential::legacy::LegacyGroup,
    key: &str,
) -> Option<(&'a LegacyFieldDefinition, &'a LegacyStoredFieldValue)> {
    if let Some(definition) = group
        .template
        .fields
        .iter()
        .find(|field| field.stable_key == key)
    {
        let stored = item
            .template_values
            .iter()
            .find(|stored| stored.field_id == definition.id)?;
        return Some((definition, stored));
    }
    let definition = item
        .item_fields
        .iter()
        .find(|field| field.stable_key == key)?;
    let stored = item
        .item_values
        .iter()
        .find(|stored| stored.field_id == definition.id)?;
    Some((definition, stored))
}

fn apply_masked_field_update(
    item: &mut LegacyItem,
    group: &crate::modules::credential::legacy::LegacyGroup,
    key: &str,
    update: MaskedUpdate<FieldValueInput>,
    timestamp: &str,
    crypto: &dyn CryptoPrimitives,
) -> Result<bool, CredentialError> {
    let (template, definition) = if let Some(definition) = group
        .template
        .fields
        .iter()
        .find(|field| field.stable_key == key)
    {
        (true, definition.clone())
    } else if let Some(definition) = item
        .item_fields
        .iter()
        .find(|field| field.stable_key == key)
    {
        (false, definition.clone())
    } else {
        return Err(CredentialError::NotFound);
    };
    if matches!(update, MaskedUpdate::Keep) {
        return Ok(false);
    }
    let values = if template {
        &mut item.template_values
    } else {
        &mut item.item_values
    };
    let position = values
        .iter()
        .position(|stored| stored.field_id == definition.id);
    let value = match update {
        MaskedUpdate::Keep => return Err(CredentialError::Internal),
        MaskedUpdate::Replace(input) => present_value_from_input(&definition, input, crypto)?,
        MaskedUpdate::Clear => {
            if definition.required {
                return Err(invalid("required fields cannot be cleared"));
            }
            empty_field_value()
        }
    };
    if let Some(position) = position {
        values[position].value = value;
        timestamp.clone_into(&mut values[position].updated_at);
    } else {
        values.push(LegacyStoredFieldValue {
            field_id: definition.id,
            stable_key: definition.stable_key,
            value,
            updated_at: timestamp.to_owned(),
        });
    }
    Ok(true)
}

fn scalar_text(kind: &str, value: &str) -> RevealedFieldValue {
    if kind == "secret" {
        RevealedFieldValue::Secret(SecretString::new(value.to_owned()))
    } else {
        RevealedFieldValue::Text(value.to_owned())
    }
}

/// Draft-validation messages surface safe static validation text only; any
/// non-validation failure collapses to a generic finding.
fn sanitized_issue_message(error: &CredentialError) -> String {
    match error {
        CredentialError::Validation(message) => message.clone(),
        _ => "the supplied value does not satisfy the field definition".to_owned(),
    }
}

/// Serializes an authorized reveal into clipboard plaintext. Multi-valued
/// values join lines; environment maps serialize as `KEY=value` lines.
pub(crate) fn revealed_to_clipboard_text(value: &RevealedFieldValue) -> SecretString {
    let text = match value {
        RevealedFieldValue::Empty => String::new(),
        RevealedFieldValue::Text(text) => text.clone(),
        RevealedFieldValue::Secret(secret) => secret.expose_secret().to_owned(),
        RevealedFieldValue::Number(number) => number.to_string(),
        RevealedFieldValue::Boolean(flag) => flag.to_string(),
        RevealedFieldValue::MultipleText(texts) => texts.join("\n"),
        RevealedFieldValue::MultipleSecret(secrets)
        | RevealedFieldValue::RecoveryCodes(secrets) => secrets
            .iter()
            .map(|secret| secret.expose_secret().to_owned())
            .collect::<Vec<_>>()
            .join("\n"),
        RevealedFieldValue::EnvironmentMap(entries) => entries
            .iter()
            .map(|entry| {
                let value = match &entry.value {
                    EnvironmentMapValueInput::Text(text) => text.clone(),
                    EnvironmentMapValueInput::Secret(secret) => secret.expose_secret().to_owned(),
                };
                format!("{}={}", entry.key, value)
            })
            .collect::<Vec<_>>()
            .join("\n"),
    };
    SecretString::new(text)
}

#[allow(clippy::too_many_lines)] // Exact typed plaintext reconstruction is kept in one fail-closed conversion boundary.
fn reveal_value(
    definition: &LegacyFieldDefinition,
    value: &Value,
) -> Result<RevealedFieldValue, CredentialError> {
    match value.get("state").and_then(Value::as_str) {
        Some("present") => {}
        Some("empty") => return Ok(RevealedFieldValue::Empty),
        _ => return Err(CredentialError::NotFound),
    }
    let Some(content) = value.get("content").and_then(Value::as_object) else {
        return Err(CredentialError::Malformed);
    };
    let scalars = if content.get("cardinality").and_then(Value::as_str) == Some("single") {
        vec![
            content
                .get("value")
                .ok_or(CredentialError::Malformed)?
                .clone(),
        ]
    } else {
        content
            .get("elements")
            .and_then(Value::as_array)
            .ok_or(CredentialError::Malformed)?
            .iter()
            .filter_map(|element| element.get("value").cloned())
            .collect()
    };
    let field_type = CredentialFieldType::from_legacy_wire_name(&definition.field_type)
        .ok_or(CredentialError::Malformed)?;
    if field_type == CredentialFieldType::RecoveryCodes {
        let mut output = Vec::new();
        for scalar in scalars {
            let text = scalar
                .get("value")
                .and_then(Value::as_str)
                .ok_or(CredentialError::Malformed)?;
            output.push(SecretString::new(text.to_owned()));
        }
        return Ok(RevealedFieldValue::RecoveryCodes(output));
    }
    if field_type == CredentialFieldType::EnvironmentMap {
        let mut output = Vec::new();
        for scalar in scalars {
            let key = scalar
                .get("key")
                .and_then(Value::as_str)
                .ok_or(CredentialError::Malformed)?
                .to_owned();
            let nested = scalar.get("value").ok_or(CredentialError::Malformed)?;
            let classification = nested
                .get("classification")
                .and_then(Value::as_str)
                .ok_or(CredentialError::Malformed)?;
            let text = nested
                .get("value")
                .and_then(Value::as_str)
                .ok_or(CredentialError::Malformed)?;
            output.push(RevealedEnvironmentEntry {
                key,
                value: if classification == "secret" {
                    EnvironmentMapValueInput::Secret(SecretString::new(text.to_owned()))
                } else {
                    EnvironmentMapValueInput::Text(text.to_owned())
                },
            });
        }
        return Ok(RevealedFieldValue::EnvironmentMap(output));
    }
    if scalars.len() == 1 && !definition.repeatable {
        let scalar = &scalars[0];
        return match scalar
            .get("kind")
            .and_then(Value::as_str)
            .ok_or(CredentialError::Malformed)?
        {
            "text" => Ok(scalar_text(
                "text",
                scalar
                    .get("value")
                    .and_then(Value::as_str)
                    .ok_or(CredentialError::Malformed)?,
            )),
            "secret" => Ok(scalar_text(
                "secret",
                scalar
                    .get("value")
                    .and_then(Value::as_str)
                    .ok_or(CredentialError::Malformed)?,
            )),
            "number" => Ok(RevealedFieldValue::Number(
                scalar
                    .get("value")
                    .and_then(Value::as_f64)
                    .ok_or(CredentialError::Malformed)?,
            )),
            "boolean" => Ok(RevealedFieldValue::Boolean(
                scalar
                    .get("value")
                    .and_then(Value::as_bool)
                    .ok_or(CredentialError::Malformed)?,
            )),
            _ => Err(CredentialError::Malformed),
        };
    }
    let mut texts = Vec::new();
    let mut secrets = Vec::new();
    for scalar in scalars {
        match scalar
            .get("kind")
            .and_then(Value::as_str)
            .ok_or(CredentialError::Malformed)?
        {
            "text" => texts.push(
                scalar
                    .get("value")
                    .and_then(Value::as_str)
                    .ok_or(CredentialError::Malformed)?
                    .to_owned(),
            ),
            "secret" => secrets.push(SecretString::new(
                scalar
                    .get("value")
                    .and_then(Value::as_str)
                    .ok_or(CredentialError::Malformed)?
                    .to_owned(),
            )),
            _ => return Err(CredentialError::Malformed),
        }
    }
    if !secrets.is_empty() && texts.is_empty() {
        Ok(RevealedFieldValue::MultipleSecret(secrets))
    } else if secrets.is_empty() {
        Ok(RevealedFieldValue::MultipleText(texts))
    } else {
        Err(CredentialError::Malformed)
    }
}

impl FeatureService for CredentialService {
    fn execute(
        &self,
        invocation: &CommandInvocation,
        context: &AppContext,
    ) -> Result<CommandOutcome, AppError> {
        self.execute_operation(invocation, context)
    }
}

/// Narrow crate-visible wrapper used only by the authenticated history engine.
pub(crate) fn reveal_value_public(
    definition: &LegacyFieldDefinition,
    value: &Value,
) -> Result<RevealedFieldValue, CredentialError> {
    reveal_value(definition, value)
}

#[cfg(test)]
mod retry_tests {
    use super::{CredentialError, CredentialService};

    #[test]
    fn contention_retries_reapply_the_operation_until_it_commits() {
        let mut attempts = 0u32;
        let outcome = CredentialService::retry_vault_contention(|| {
            attempts += 1;
            if attempts < 3 {
                Err(CredentialError::Conflict)
            } else {
                Ok((attempts, 1u64))
            }
        });
        assert_eq!(outcome.expect("third attempt commits"), (3, 1));
        assert_eq!(attempts, 3, "every attempt must run the operation again");
    }

    #[test]
    fn non_contention_errors_are_not_retried() {
        let mut attempts = 0u32;
        let outcome = CredentialService::retry_vault_contention(|| {
            attempts += 1;
            Err::<(u32, u64), _>(CredentialError::Validation("malformed".to_owned()))
        });
        assert!(matches!(outcome, Err(CredentialError::Validation(_))));
        assert_eq!(attempts, 1);
    }
}

#[cfg(test)]
mod sort_tests {
    use super::{CredentialSort, CredentialSummary, sort_summaries};
    use crate::modules::credential::domain::{CredentialId, TemplateId, VaultId};

    fn summary(name: &str, template: &str) -> CredentialSummary {
        CredentialSummary {
            id: CredentialId::new("item_1").expect("credential id"),
            vault_id: VaultId::new("vault_1").expect("vault id"),
            name: name.into(),
            description: None,
            template_id: TemplateId::new(template).expect("template id"),
            tags: Vec::new(),
            folder_id: None,
            tag_ids: Vec::new(),
            created_at: "2026-01-01T00:00:00.000Z".into(),
            updated_at: "2026-01-01T00:00:00.000Z".into(),
            revision: 0,
            deleted_at: None,
            expires_at: None,
        }
    }

    fn names(rows: &[CredentialSummary]) -> Vec<&str> {
        rows.iter().map(|row| row.name.as_str()).collect()
    }

    #[test]
    fn template_sort_groups_by_template_then_name() {
        let mut rows = vec![
            summary("zeta", "login"),
            summary("beta", "api"),
            summary("alpha", "login"),
            summary("gamma", "api"),
        ];
        sort_summaries(&mut rows, CredentialSort::Template);
        assert_eq!(names(&rows), ["beta", "gamma", "alpha", "zeta"]);
    }

    #[test]
    fn name_sort_remains_alphabetical() {
        let mut rows = vec![summary("zeta", "login"), summary("alpha", "api")];
        sort_summaries(&mut rows, CredentialSort::Name);
        assert_eq!(names(&rows), ["alpha", "zeta"]);
    }
}
