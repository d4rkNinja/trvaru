//! Portable workspace command group.

pub(crate) mod create;
pub(crate) mod export;
pub(crate) mod import;
pub(crate) mod info;
pub(crate) mod list;
#[path = "locate-key/mod.rs"]
pub(crate) mod locate_key;
pub(crate) mod migrate;
pub(crate) mod r#move;
pub(crate) mod open;
pub(crate) mod switch;
pub(crate) mod verify;

/// Builds this non-executing command group.
pub(crate) fn command() -> clap::Command {
    clap::Command::new("workspace")
        .about("Create, open, verify, move, and transfer portable Trvaru workspaces.")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(create::command())
        .subcommand(open::command())
        .subcommand(list::command())
        .subcommand(info::command())
        .subcommand(verify::command())
        .subcommand(switch::command())
        .subcommand(r#move::command())
        .subcommand(export::command())
        .subcommand(import::command())
        .subcommand(locate_key::command())
        .subcommand(migrate::command())
}
