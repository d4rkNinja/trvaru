//! Execution adapter for `trvaru db recovery create`...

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
        "The 'trvaru db recovery create' command is unavailable in this build and performs no operation. Standalone recovery-kit maintenance is not available in this build. Use 'trvaru workspace verify' to check recovery material, or re-onboard from a workspace archive with 'trvaru workspace import'.",
    ))
}
