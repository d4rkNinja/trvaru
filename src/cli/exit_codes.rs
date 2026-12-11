//! Process exit-code conversion boundaries.

/// Preserves the native application or child exit code for `std::process::exit`.
///
/// The CLI cannot use `std::process::ExitCode` for child mirroring because that
/// portable type only represents `u8` values, while Windows process exit codes
/// use the full 32-bit native range.
pub(crate) fn process_exit(code: i32) -> i32 {
    code
}
