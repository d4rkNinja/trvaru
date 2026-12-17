//! Execution adapter for `trvaru agent exec`...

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
        "The 'trvaru agent exec' command is unavailable in this build and performs no operation. Brokered agent execution is not available in this build. Use managed scoped execution instead: 'trvaru run --project <project> --environment <environment> -- <executable> [args...]'.",
    ))
}
