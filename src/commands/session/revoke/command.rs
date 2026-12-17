//! Execution adapter for `trvaru session revoke`...

use clap::ArgMatches;

use crate::core::context::AppContext;
use crate::core::contracts::{CommandInvocation, CommandOutcome};
use crate::core::errors::AppError;

pub(crate) fn execute(
    _matches: &ArgMatches,
    _invocation: &CommandInvocation,
    _context: &AppContext,
) -> Result<CommandOutcome, AppError> {
    Err(AppError::usage(
        "The 'trvaru session revoke' command is unavailable in this build and performs no operation. OS session unlock is not available in this build. Unlock with the vault passphrase instead ('--passphrase-stdin' or the interactive prompt).",
    ))
}
