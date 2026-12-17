//! Execution adapter for `trvaru db init`...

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
        "The 'trvaru db init' command is unavailable in this build and performs no operation. Create vaults with 'trvaru workspace create' or register an existing workspace with the desktop onboarding flow; 'trvaru db profile list' shows datastore profiles.",
    ))
}
