//! Execution adapter for `trvaru context create`...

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
        "The 'trvaru context create' command is unavailable in this build and performs no operation. Contexts are not available in this build. Organize credentials with folders and tags instead ('trvaru folder list', 'trvaru tag list') or projects ('trvaru project list').",
    ))
}
