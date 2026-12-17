//! Execution adapter for `trvaru grant revoke`...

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
        "The 'trvaru grant revoke' command is unavailable in this build and performs no operation. Grants are not available in this build. No grant state exists in this build, so nothing can be listed, shown, or revoked here.",
    ))
}
