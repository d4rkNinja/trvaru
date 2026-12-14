//! Execution adapter for `trvaru import env`.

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
        "Credential import from .env files is unavailable in this build. For project environments use 'trvaru env import <project> <environment> <file>'; that imports environment variables, not credentials.",
    ))
}
