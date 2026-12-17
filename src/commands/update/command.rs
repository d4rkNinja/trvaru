//! Execution adapter for `trvaru update`...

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
        "The 'trvaru update' command is unavailable in this build and performs no operation. The self-update command is not available in this build and nothing was checked or changed. Obtain builds through the project's recorded release channel.",
    ))
}
