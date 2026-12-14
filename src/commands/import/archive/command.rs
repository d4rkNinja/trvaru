//! Execution adapter for `trvaru import archive`.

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
        "Credential import from export archives is unavailable in this build. To restore a portable workspace archive use 'trvaru workspace import <archive> --destination <directory>'.",
    ))
}
