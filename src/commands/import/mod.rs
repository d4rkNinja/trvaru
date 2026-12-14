pub(crate) mod archive;
pub(crate) mod env;

/// Builds this non-executing command group.
pub(crate) fn command() -> clap::Command {
    clap::Command::new("import")
        .about(
            "Credential import is unavailable in this build. Use 'trvaru env import <project> <environment> <file>' for project environment variables.",
        )
        .hide(false)
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(archive::command())
        .subcommand(env::command())
}
