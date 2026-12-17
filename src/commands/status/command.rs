//! Execution adapter for `trvaru status`...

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
        "The 'trvaru status' command is unavailable in this build and performs no operation. Use 'trvaru security status' for vault and profile state.",
    ))
}
