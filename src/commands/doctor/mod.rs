pub(crate) mod args;
pub(crate) mod command;
pub(crate) mod health;

/// Builds this executable command and its executable subcommands.
pub(crate) fn command() -> clap::Command {
    args::command().subcommand(health::command())
}

pub(crate) use command::execute;

#[cfg(test)]
mod tests {
    #[test]
    fn deferred_doctor_routes_are_hidden() {
        let built = super::command();
        assert!(built.is_hide_set(), "doctor should be hidden");
        let health = built
            .get_subcommands()
            .find(|subcommand| subcommand.get_name() == "health")
            .expect("health is registered");
        assert!(health.is_hide_set(), "doctor health should be hidden");
    }
}
