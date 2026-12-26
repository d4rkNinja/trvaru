//! Shared remote-probe failure classification and operator-facing messages.
//!
//! Both the `trvaru tui` unlock loop and the storage view's test-connection
//! action render the same typed `ProbeState` results through this module so
//! every interface shows identical, sanitized, actionable wording. Probe
//! detail strings are static (they never echo the URL), so rendering them
//! cannot leak secret material.

use crate::modules::database::store::ProbeState;
use crate::presentation::terminal::sanitize_control_text;

/// Why a remote connection probe failed, mapped from the typed
/// `ProbeState` the engine reports. The variants keep each truthful
/// distinction (malformed URL, timeout, TLS failure, rejected credentials,
/// missing database, missing privileges, transaction-incapable) as a
/// distinct, sanitized, actionable message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbeFailure {
    /// The connection URL itself was rejected (invalid syntax or
    /// disallowed transport), before any network contact.
    InvalidUrl,
    /// The server could not be reached at all.
    Unreachable,
    /// The server answered but rejected the supplied credentials.
    NotAuthorized,
    /// The server did not answer before the connect deadline.
    Timeout,
    /// TLS negotiation or certificate verification failed.
    TlsFailure,
    /// The server answered but the named database does not exist.
    DatabaseMissing,
    /// The role lacks the privileges the storage contract requires.
    PermissionDenied,
    /// The server answered but is not transaction-capable.
    Unsupported,
    /// Any other probe failure.
    Other,
}

/// Classifies a typed probe state (plus its transaction capability) into
/// the operator-facing failure vocabulary.
pub(crate) fn classify_probe_failure(state: ProbeState, transaction_capable: bool) -> ProbeFailure {
    match state {
        ProbeState::Invalid => ProbeFailure::InvalidUrl,
        ProbeState::Disconnected => ProbeFailure::Unreachable,
        ProbeState::NotAuthorized => ProbeFailure::NotAuthorized,
        ProbeState::Timeout => ProbeFailure::Timeout,
        ProbeState::TlsFailure => ProbeFailure::TlsFailure,
        ProbeState::DatabaseMissing => ProbeFailure::DatabaseMissing,
        ProbeState::PermissionDenied => ProbeFailure::PermissionDenied,
        ProbeState::Available if !transaction_capable => ProbeFailure::Unsupported,
        ProbeState::Available => ProbeFailure::Other,
    }
}

/// Sanitized, actionable message for one probe failure. `provider` is the
/// non-secret provider label ("MongoDB", "PostgreSQL", "Neon", "File").
pub(crate) fn probe_failure_message(provider: &str, failure: ProbeFailure, detail: &str) -> String {
    let detail = sanitize_control_text(detail);
    match failure {
        ProbeFailure::InvalidUrl => format!(
            "{provider} connection URL is invalid or its transport is not permitted ({detail}). Check the URL scheme, host, and transport options."
        ),
        ProbeFailure::Unreachable => {
            format!(
                "{provider} server is unreachable ({detail}). Check the host, port, and network path."
            )
        }
        ProbeFailure::NotAuthorized => format!(
            "{provider} server rejected the credentials ({detail}). Check the username and password in the connection URL."
        ),
        ProbeFailure::Timeout => format!(
            "{provider} server did not answer before the connect deadline ({detail}). Check reachability and retry; a sleeping compute can take time to wake."
        ),
        ProbeFailure::TlsFailure => format!(
            "{provider} TLS negotiation or certificate verification failed ({detail}). Check sslmode and the CA certificate file."
        ),
        ProbeFailure::DatabaseMissing => format!(
            "{provider} server answered, but the named database does not exist ({detail}). Create the database or fix the name in the URL."
        ),
        ProbeFailure::PermissionDenied => format!(
            "{provider} role lacks required privileges ({detail}). Grant the privileges shown, then retry."
        ),
        ProbeFailure::Unsupported => format!(
            "{provider} deployment is not transaction-capable; Trvaru requires a backend with proven transaction support ({detail})."
        ),
        ProbeFailure::Other => format!("{provider} connection failed ({detail})."),
    }
}

/// One-line result for a probe that returned a typed `StoreProbe` rather
/// than an error. `Available` is stated plainly; every other state reuses
/// the failure vocabulary so the storage view never claims a "connected"
/// state the probe did not prove.
pub(crate) fn probe_state_message(
    provider: &str,
    probe: &crate::modules::database::store::StoreProbe,
) -> String {
    if probe.state == ProbeState::Available && probe.transaction_capable {
        return format!(
            "{provider}: reachable and transaction-capable ({}).",
            sanitize_control_text(&probe.detail)
        );
    }
    probe_failure_message(
        provider,
        classify_probe_failure(probe.state, probe.transaction_capable),
        &probe.detail,
    )
}
