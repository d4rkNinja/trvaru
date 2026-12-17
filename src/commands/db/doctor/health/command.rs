//! Execution adapter for `trvaru db doctor health`...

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
        "The 'trvaru db doctor health' command is unavailable in this build and performs no operation. Use 'trvaru security verify' and 'trvaru workspace verify' for integrity and health checks.",
    ))
}
