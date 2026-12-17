//! Execution adapter for `trvaru policy candidates`...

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
        "The 'trvaru policy candidates' command is unavailable in this build and performs no operation. Stored policies are not available in this build. Scope secrets with project environments instead ('trvaru project list', 'trvaru env list <project>').",
    ))
}
