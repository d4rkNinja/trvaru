//! Execution adapter for `trvaru audit`.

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
        "The legacy 'trvaru audit' command is unavailable in this build and returns no audit data. Use 'trvaru usage list' (add --json for machine-readable output) for recorded usage and security events.",
    ))
}
