//! Execution adapter for `trvaru db migrate`...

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
        "The 'trvaru db migrate' command is unavailable in this build and performs no operation. Legacy vault copy migration is not available in this build. Move a portable workspace with 'trvaru workspace export' and 'trvaru workspace import'.",
    ))
}
