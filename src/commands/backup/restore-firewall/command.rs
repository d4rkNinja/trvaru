//! Execution adapter for `trvaru backup restore-firewall`...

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
        "The 'trvaru backup restore-firewall' command is unavailable in this build and performs no operation. Use 'trvaru workspace export' to produce a portable encrypted workspace archive.",
    ))
}
