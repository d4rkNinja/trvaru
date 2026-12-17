//! Security and key-management overview. The first screen is deliberately
//! operational: whether the key file is present and protected, whether the
//! profile binding matches, whether authenticated verification has run, and
//! what needs attention. Cryptographic identifiers and KDF parameters are
//! available through an explicit disclosure rather than dominating the page.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::modules::key::KeyStatus;
use crate::modules::security::{
    CryptoInformation, PASSIVE_VERIFICATION_DISCLAIMER, SecurityInspection,
};

use super::super::components::{cell, pane_block};
use super::super::state::AppState;
use super::super::theme::Theme;

fn heading(theme: Theme) -> Style {
    theme.title()
}

fn flag(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn tri_state(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "matches",
        Some(false) => "does not match",
        None => "unknown",
    }
}

/// One authoritative verification status for the Security screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VerificationState {
    /// An authenticated check passed in this session.
    Authenticated,
    /// Only the passive, read-only inspection ran.
    StructureOnly,
    /// Nothing has inspected or verified the key material yet.
    NotChecked,
    /// An inspection or authenticated check failed.
    Failed,
}

impl VerificationState {
    fn style(self, theme: Theme) -> Style {
        match self {
            Self::Authenticated => theme.success_style(),
            Self::StructureOnly | Self::NotChecked => theme.hint(),
            Self::Failed => theme.danger_style(),
        }
    }
}

/// Derives the single verification status from presentation state. A failed
/// attempt always wins over an older receipt so the screen cannot claim
/// success after a later failure.
fn verification_state(state: &AppState) -> VerificationState {
    if state.security.verification_error.is_some()
        || state
            .security
            .integrity_verification
            .as_ref()
            .is_some_and(|verification| {
                verification.result != "verified"
                    || !verification.catalog_verified
                    || !verification.vaults_verified
                    || !verification.revision_anchor_verified
            })
        || state
            .security
            .key_verification
            .as_ref()
            .is_some_and(|verification| {
                !(verification.passphrase_authenticated
                    && verification.binding_verified
                    && verification.database_access_verified
                    && verification.catalog_verified
                    && verification.vaults_verified
                    && verification.anchor_verified)
            })
    {
        return VerificationState::Failed;
    }
    if state.security.integrity_verification.is_some() || state.security.key_verification.is_some()
    {
        return VerificationState::Authenticated;
    }
    if state.security.error.is_some() {
        return VerificationState::Failed;
    }
    if state.security.inspection.is_some() {
        return VerificationState::StructureOnly;
    }
    VerificationState::NotChecked
}

/// The one-line status text for the derived state. The passive inspection's
/// own disclaimer is never repeated here; it lives under technical details.
fn verification_description(state: &AppState) -> String {
    match verification_state(state) {
        VerificationState::Authenticated => match (
            state.security.key_verification.is_some(),
            state.security.integrity_verification.is_some(),
        ) {
            (true, true) => {
                "authenticated success · key file and security/integrity checks passed in this session"
                    .to_owned()
            }
            (true, false) => {
                "authenticated success · key file check passed in this session; press v for security and integrity"
                    .to_owned()
            }
            (false, true) => {
                "authenticated success · security and integrity check passed in this session"
                    .to_owned()
            }
            (false, false) => "authenticated success".to_owned(),
        },
        VerificationState::StructureOnly => {
            "structure-only check · read-only inspection; press v for authenticated verification"
                .to_owned()
        }
        VerificationState::NotChecked => "not checked · press R to inspect or v to verify".to_owned(),
        VerificationState::Failed => {
            if let Some(error) = state.security.verification_error.as_deref() {
                format!("failed · {error}; press v to retry")
            } else if state.security.error.is_some() {
                "inspection failed · press R to retry".to_owned()
            } else {
                "failed · an authenticated stage reported a mismatch; press v to retry".to_owned()
            }
        }
    }
}

fn line(label: &str, value: impl AsRef<str>, style: Style) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label}: "), style),
        Span::raw(cell(value.as_ref())),
    ])
}

fn section(lines: &mut Vec<Line<'static>>, title: &str, theme: Theme) {
    if !lines.is_empty() {
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(cell(title), heading(theme))));
}

/// Renders the security/key-management overview. Every service projection is
/// secret-free by contract; rendered strings are still sanitized like every
/// other TUI surface.
#[allow(clippy::too_many_lines)] // One flat operational summary plus one disclosure.
pub(super) fn render(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    let block = pane_block(" Security and key management ", theme, true);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }

    let dim = theme.hint();
    let danger = theme.danger_style();
    let mut lines: Vec<Line<'static>> = Vec::new();

    // Exactly one status leads and is independent of the passive inspection,
    // which can be unavailable. It distinguishes authenticated success, a
    // structure-only check, an unchecked state, and failure; the passive
    // inspection's disclaimer is a read-only diagnostic rendered only under
    // technical details.
    let verification = verification_state(state);
    lines.push(line(
        "Verification",
        verification_description(state),
        verification.style(theme),
    ));

    if let Some(error) = &state.security.error {
        lines.push(Line::from(Span::styled(
            cell(&format!("Inspection error: {error}")),
            danger,
        )));
    }

    match &state.security.inspection {
        Some(inspection) => render_inspection(&mut lines, state, inspection, theme),
        None if state.security.error.is_none() => {
            lines.push(Line::from(Span::styled(
                "Security inspection is unavailable. Press R to retry.",
                dim,
            )));
        }
        None => {}
    }

    render_verification(&mut lines, state, theme);
    render_receipt(&mut lines, state, theme);

    section(&mut lines, "Next actions", theme);
    lines.push(Line::from(Span::styled(
        if state.security.details_expanded {
            "d hide technical details · v verify integrity · V verify key file · : key operations · Esc back"
        } else {
            "d show technical details · v verify integrity · V verify key file · : key operations · Esc back"
        },
        dim,
    )));

    let height = usize::from(inner.height);
    let max_scroll = lines.len().saturating_sub(height);
    state.security.clamp_scroll(max_scroll);
    let scroll = state.security.scroll.get().min(max_scroll);
    let visible: Vec<Line<'static>> = lines.into_iter().skip(scroll).take(height).collect();
    frame.render_widget(Paragraph::new(visible).wrap(Wrap { trim: false }), inner);
}

fn render_inspection(
    lines: &mut Vec<Line<'static>>,
    state: &AppState,
    inspection: &SecurityInspection,
    theme: Theme,
) {
    render_protection(lines, inspection, theme);
    render_warnings(lines, inspection, theme);
    if state.security.details_expanded {
        render_technical_details(lines, inspection, theme);
    }
}

fn render_protection(
    lines: &mut Vec<Line<'static>>,
    inspection: &SecurityInspection,
    theme: Theme,
) {
    let key = &inspection.status.key;
    section(lines, "Protection status", theme);
    lines.push(line(
        "Key file",
        format!(
            "{} · owner-only protection {} · armor valid {}",
            if key.file_exists {
                "present"
            } else {
                "missing"
            },
            flag(key.file_protected),
            flag(key.armor_valid)
        ),
        theme.body(),
    ));
    lines.push(line(
        "Profile binding",
        tri_state(key.database_binding_matches_profile),
        match key.database_binding_matches_profile {
            Some(true) => theme.body(),
            Some(false) => theme.danger_style(),
            None => theme.hint(),
        },
    ));
}

fn render_warnings(lines: &mut Vec<Line<'static>>, inspection: &SecurityInspection, theme: Theme) {
    // The passive inspection's disclaimer describes the diagnostic, not the
    // key material, so it belongs under technical details rather than in the
    // operational warning list beside real file findings.
    let warnings: Vec<&str> = inspection
        .status
        .warnings
        .iter()
        .map(String::as_str)
        .filter(|warning| *warning != PASSIVE_VERIFICATION_DISCLAIMER)
        .collect();
    if warnings.is_empty() {
        return;
    }
    section(lines, "Warnings", theme);
    for warning in warnings {
        lines.push(Line::from(Span::styled(
            format!("! {}", cell(warning)),
            theme.hint(),
        )));
    }
}

fn render_technical_details(
    lines: &mut Vec<Line<'static>>,
    inspection: &SecurityInspection,
    theme: Theme,
) {
    render_crypto_suite(lines, &inspection.status.crypto, theme);
    render_key_file_details(lines, &inspection.status.key, theme);
    render_protection_model(lines, inspection, theme);
}

fn render_crypto_suite(lines: &mut Vec<Line<'static>>, crypto: &CryptoInformation, theme: Theme) {
    section(lines, "Technical details · cryptographic suite", theme);
    lines.push(line(
        "Algorithms",
        format!(
            "AEAD {} · KDF {} · HKDF {} · revision {}",
            crypto.authenticated_encryption,
            crypto.key_derivation,
            crypto.purpose_derivation,
            crypto.revision_authentication
        ),
        theme.hint(),
    ));
    lines.push(line(
        "Primitives",
        format!(
            "digest {} · randomness {} · key {} bytes · nonce {} · tag {}",
            crypto.integrity_digest,
            crypto.randomness,
            crypto.key_bytes,
            crypto.nonce_bytes,
            crypto.authentication_tag_bytes
        ),
        theme.hint(),
    ));
    lines.push(line(
        "Argon2id bounds",
        format!(
            "memory {}-{} KiB · passes {}-{} · parallelism {}-{}",
            crypto.argon2id_memory_kib_range.0,
            crypto.argon2id_memory_kib_range.1,
            crypto.argon2id_passes_range.0,
            crypto.argon2id_passes_range.1,
            crypto.argon2id_parallelism_range.0,
            crypto.argon2id_parallelism_range.1
        ),
        theme.hint(),
    ));
    lines.push(line(
        "Formats",
        format!(
            "database envelope {} · owner key versions {} / {} · anchor v{} · salt {} / {}",
            crypto.database_envelope_format,
            crypto.owner_key_file_versions[0],
            crypto.owner_key_file_versions[1],
            crypto.revision_anchor_format_version,
            crypto.argon2id_salt_bytes,
            crypto.hkdf_salt_bytes
        ),
        theme.hint(),
    ));
    lines.push(line(
        "Envelope bound",
        format!(
            "maximum ciphertext {} bytes",
            crypto.maximum_envelope_ciphertext_bytes
        ),
        theme.hint(),
    ));
}

fn render_key_file_details(lines: &mut Vec<Line<'static>>, key: &KeyStatus, theme: Theme) {
    section(lines, "Technical details · key file", theme);
    lines.push(line(
        "Identity",
        format!(
            "profile {} · key file {} · database {} · slot {}",
            key.profile_id,
            key.key_file,
            key.database_id.as_deref().unwrap_or("unknown"),
            key.key_slot_id.as_deref().unwrap_or("unknown")
        ),
        theme.hint(),
    ));
    lines.push(line(
        "Key parameters",
        format!(
            "format {} · KDF memory {} KiB · passes {} · parallelism {} · supported {}",
            key.format_version
                .map_or_else(|| "unknown".to_owned(), |version| format!("v{version}")),
            key.kdf_memory_kib
                .map_or_else(|| "unknown".to_owned(), |value| value.to_string()),
            key.kdf_passes
                .map_or_else(|| "unknown".to_owned(), |value| value.to_string()),
            key.kdf_parallelism
                .map_or_else(|| "unknown".to_owned(), |value| value.to_string()),
            flag(key.kdf_parameters_supported)
        ),
        theme.hint(),
    ));
    lines.push(line(
        "Revision anchor",
        format!(
            "{} · exists {} · protected {}",
            key.anchor_file,
            flag(key.anchor_exists),
            flag(key.anchor_protected)
        ),
        theme.hint(),
    ));
    lines.push(line("Key authentication", key.authentication, theme.hint()));
}

fn render_protection_model(
    lines: &mut Vec<Line<'static>>,
    inspection: &SecurityInspection,
    theme: Theme,
) {
    section(lines, "Technical details · protection model", theme);
    lines.push(Line::from(Span::styled(
        cell(inspection.vault_isolation),
        theme.hint(),
    )));
    lines.push(Line::from(Span::styled(
        cell(inspection.key_hierarchy),
        theme.hint(),
    )));
    lines.push(line(
        "Structural snapshot",
        format!(
            "read-only inspection · authenticated {} · snapshot integrity status {}",
            flag(inspection.inspection_authenticated),
            inspection.status.integrity_verification
        ),
        theme.hint(),
    ));
    lines.push(line(
        "Read-only diagnostic",
        PASSIVE_VERIFICATION_DISCLAIMER,
        theme.hint(),
    ));
}

fn render_verification(lines: &mut Vec<Line<'static>>, state: &AppState, theme: Theme) {
    let key = state.security.key_verification.as_ref();
    let integrity = state.security.integrity_verification.as_ref();
    if key.is_none() && integrity.is_none() {
        return;
    }

    section(lines, "Authenticated verification", theme);
    if let Some(verification) = key {
        lines.push(line(
            "Key file",
            format!(
                "passphrase {} · binding {} · database access {} · catalog {} · vaults {} ({}) · anchor {}",
                flag(verification.passphrase_authenticated),
                flag(verification.binding_verified),
                flag(verification.database_access_verified),
                flag(verification.catalog_verified),
                flag(verification.vaults_verified),
                verification.vault_count,
                flag(verification.anchor_verified)
            ),
            theme.body(),
        ));
        if state.security.details_expanded {
            lines.push(line(
                "Key identity",
                format!(
                    "profile {} · database {} · slot {} · format v{} · revision {}",
                    verification.profile_id,
                    verification.database_id,
                    verification.key_slot_id,
                    verification.format_version,
                    verification.database_revision
                ),
                theme.hint(),
            ));
        }
    }
    if let Some(verification) = integrity {
        lines.push(line(
            "Security and integrity",
            format!(
                "{} · catalog {} · vaults {} · revision anchor {}",
                verification.result,
                flag(verification.catalog_verified),
                flag(verification.vaults_verified),
                flag(verification.revision_anchor_verified)
            ),
            theme.body(),
        ));
        if state.security.details_expanded {
            lines.push(line(
                "Verified database",
                format!(
                    "{} · revision {} · vaults {}",
                    verification.key.database_id,
                    verification.key.database_revision,
                    verification.key.vault_count
                ),
                theme.hint(),
            ));
        }
    }
}

fn render_receipt(lines: &mut Vec<Line<'static>>, state: &AppState, theme: Theme) {
    let Some(receipt) = &state.security.operation_receipt else {
        return;
    };
    section(lines, "Last key operation", theme);
    lines.push(line(
        "Result",
        format!(
            "verified {} · {}",
            flag(receipt.verified),
            receipt.semantics
        ),
        theme.body(),
    ));
    if state.security.details_expanded {
        lines.push(line(
            "Destination",
            format!(
                "profile {} · database {} · slot {} · key file {} · format v{}",
                receipt.profile_id,
                receipt.database_id,
                receipt.key_slot_id,
                receipt.key_file,
                receipt.format_version
            ),
            theme.hint(),
        ));
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::super::super::state::{AppState, View};
    use super::super::super::theme::{Theme, ThemeId};
    use super::tri_state;
    use crate::modules::key::{KeyStatus, KeyVerification};
    use crate::modules::security::{
        CryptoInformation, SecurityInspection, SecurityStatus, SecurityVerification,
    };

    #[test]
    fn binding_tri_state_is_explicit_not_inferred() {
        assert_eq!(tri_state(Some(true)), "matches");
        assert_eq!(tri_state(Some(false)), "does not match");
        assert_eq!(tri_state(None), "unknown");
    }

    fn theme() -> Theme {
        Theme::resolve(ThemeId::Gold, true, false)
    }

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    fn render_text(state: &AppState, width: u16, height: u16) -> String {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| super::super::render(frame, state, theme()))
            .unwrap();
        buffer_text(&terminal)
    }

    fn inspection_with_passive_warning() -> SecurityInspection {
        SecurityInspection {
            status: SecurityStatus {
                crypto: CryptoInformation {
                    authenticated_encryption: "xchacha20-poly1305-ietf",
                    key_derivation: "argon2id",
                    purpose_derivation: "hkdf-sha256",
                    revision_authentication: "hmac-sha256",
                    integrity_digest: "sha256",
                    randomness: "operating-system-csprng",
                    key_bytes: 32,
                    nonce_bytes: 24,
                    authentication_tag_bytes: 16,
                    argon2id_salt_bytes: 16,
                    hkdf_salt_bytes: 32,
                    argon2id_memory_kib_range: (65_536, 262_144),
                    argon2id_passes_range: (2, 4),
                    argon2id_parallelism_range: (1, 4),
                    maximum_envelope_ciphertext_bytes: 1_048_576,
                    database_envelope_format: "kavrix-database-envelope-v1",
                    owner_key_file_versions: [1, 2],
                    revision_anchor_format_version: 1,
                },
                key: KeyStatus {
                    profile_id: "default".to_owned(),
                    key_file: "owner.key".to_owned(),
                    file_exists: true,
                    file_protected: true,
                    format_version: Some(2),
                    database_id: Some("database_1".to_owned()),
                    key_slot_id: Some("slot_1".to_owned()),
                    database_binding_matches_profile: Some(true),
                    kdf_memory_kib: Some(65_536),
                    kdf_passes: Some(3),
                    kdf_parallelism: Some(1),
                    kdf_parameters_supported: true,
                    armor_valid: true,
                    anchor_file: "anchor.json".to_owned(),
                    anchor_exists: true,
                    anchor_protected: true,
                    authentication: "not-authenticated",
                    warnings: vec![],
                },
                integrity_verification: "not-run",
                warnings: vec![
                    "cryptographic verification has not been performed by this read-only status operation"
                        .to_owned(),
                ],
            },
            vault_isolation: "vault root keys are independently generated",
            key_hierarchy: "owner key unwraps database root key",
            inspection_authenticated: false,
        }
    }

    fn authenticated_verification() -> SecurityVerification {
        SecurityVerification {
            key: KeyVerification {
                profile_id: "default".to_owned(),
                database_id: "database_1".to_owned(),
                key_slot_id: "slot_1".to_owned(),
                format_version: 2,
                file_validated: true,
                passphrase_authenticated: true,
                binding_verified: true,
                database_access_verified: true,
                catalog_verified: true,
                vault_count: 1,
                vaults_verified: true,
                anchor_verified: true,
                database_revision: 7,
            },
            revision_anchor_verified: true,
            catalog_verified: true,
            vaults_verified: true,
            result: "verified",
        }
    }

    #[test]
    fn authenticated_result_leads_and_passive_snapshot_is_labeled_separately() {
        let mut state = AppState::new(Some("vault_1".to_owned()));
        state.org.view = View::Security;
        state.security.inspection = Some(inspection_with_passive_warning());
        state.security.integrity_verification = Some(authenticated_verification());

        let text = render_text(&state, 110, 40);
        assert!(
            text.contains("Verification: authenticated success"),
            "the authenticated status must lead, got: {text}"
        );
        assert!(
            !text.contains("cryptographic verification has not been performed"),
            "the passive disclaimer must leave the main view, got: {text}"
        );
        assert!(
            !text.contains("not run; press v to verify"),
            "the not-run prompt must not survive a successful verification, got: {text}"
        );

        // The expanded technical disclosure names the snapshot and carries
        // the passive disclaimer as a separately labeled diagnostic.
        state.security.details_expanded = true;
        let text = render_text(&state, 110, 40);
        assert!(
            text.contains("Structural snapshot: read-only inspection"),
            "the technical row must label the snapshot, got: {text}"
        );
        assert!(
            text.contains(
                "Read-only diagnostic: cryptographic verification has not been performed"
            ),
            "the read-only diagnostic must be labeled in technical details, got: {text}"
        );
        assert!(
            text.contains("Key authentication: not-authenticated"),
            "passive key authentication belongs under technical details, got: {text}"
        );
        let status_at = text.find("Verification: authenticated success").unwrap();
        let diagnostic_at = text.find("Read-only diagnostic").unwrap();
        assert!(
            status_at < diagnostic_at,
            "the authenticated status must appear before the passive diagnostic"
        );
    }

    #[test]
    fn one_verification_status_is_unambiguous_at_minimum_sizes() {
        for (width, height) in [(80u16, 24u16), (56, 12)] {
            let mut state = AppState::new(Some("vault_1".to_owned()));
            state.org.view = View::Security;

            let text = render_text(&state, width, height);
            assert!(
                text.contains("Verification: not checked"),
                "{width}x{height} not-checked: {text}"
            );

            state.security.inspection = Some(inspection_with_passive_warning());
            let text = render_text(&state, width, height);
            assert!(
                text.contains("Verification: structure-only check"),
                "{width}x{height} structure-only: {text}"
            );
            assert!(
                !text.contains("cryptographic verification has not been performed"),
                "{width}x{height} passive disclaimer leaked into the main view: {text}"
            );

            state.security.integrity_verification = Some(authenticated_verification());
            let text = render_text(&state, width, height);
            assert!(
                text.contains("Verification: authenticated success"),
                "{width}x{height} authenticated: {text}"
            );
            assert!(
                !text.contains("cryptographic verification has not been performed"),
                "{width}x{height} passive disclaimer leaked after success: {text}"
            );

            // A later failure supersedes the earlier receipt.
            state.security.integrity_verification = None;
            state.security.verification_error = Some("passphrase authentication failed".to_owned());
            let text = render_text(&state, width, height);
            assert!(
                text.contains("Verification: failed"),
                "{width}x{height} failure: {text}"
            );
            assert!(
                !text.contains("Verification: authenticated success"),
                "{width}x{height} failure must supersede success: {text}"
            );
        }
    }

    #[test]
    fn real_warnings_stay_in_the_main_view_while_the_passive_disclaimer_moves() {
        let mut state = AppState::new(Some("vault_1".to_owned()));
        state.org.view = View::Security;
        let mut inspection = inspection_with_passive_warning();
        inspection
            .status
            .warnings
            .push("revision anchor is not protected".to_owned());
        state.security.inspection = Some(inspection);
        state.security.integrity_verification = Some(authenticated_verification());

        let text = render_text(&state, 110, 40);
        assert!(text.contains("Warnings"), "got: {text}");
        assert!(
            text.contains("revision anchor is not protected"),
            "real warnings must stay visible, got: {text}"
        );
        assert!(
            !text.contains("cryptographic verification has not been performed"),
            "the passive disclaimer is not an operational warning, got: {text}"
        );
    }
}
