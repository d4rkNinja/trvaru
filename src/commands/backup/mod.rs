pub(crate) mod create;
pub(crate) mod restore;
#[path = "restore-firewall/mod.rs"]
pub(crate) mod restore_firewall;
pub(crate) mod verify;

/// Builds this non-executing command group.
pub(crate) fn command() -> clap::Command {
    clap::Command::new("backup")
        .about("Passphrase-sealed backup of one local-file database container.")
        .hide(true)
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(create::command())
        .subcommand(restore::command())
        .subcommand(restore_firewall::command())
        .subcommand(verify::command())
}

#[cfg(test)]
mod tests {
    #[test]
    fn beta_help_hides_the_whole_backup_surface() {
        let built = super::command();
        assert!(built.is_hide_set(), "backup group should be hidden");
        let names = built
            .get_subcommands()
            .map(clap::Command::get_name)
            .collect::<Vec<_>>();
        assert!(names.contains(&"restore-firewall"));
        for subcommand in built.get_subcommands() {
            assert!(
                subcommand.is_hide_set(),
                "{} should be hidden",
                subcommand.get_name()
            );
        }
    }
}
