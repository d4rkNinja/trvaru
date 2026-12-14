//! Argument shape for `trvaru run`.

use clap::Command;

pub(crate) const SPEC: crate::commands::support::CommandSpec =
    crate::commands::support::CommandSpec {
        name: "run",
        about: "Execute a command with selected credentials injected into its environment only.",
        hidden: false,
        positionals: &[],
        templates: &[crate::commands::support::OptionTemplate::ExecutionRouting],
        options: &[
            crate::commands::support::hidden_repeated_value(
                "secret",
                "secret",
                "mapping",
                "Destination variable and credential name (MYSECRET=NAME).",
            ),
            crate::commands::support::repeated_value_short_alias(
                "environment",
                "environment",
                "name",
                "Layer one project environment in order; repeat for multiple environments.",
                'e',
                "env",
            ),
            crate::commands::support::value(
                "config",
                "config",
                "path",
                "Non-secret project configuration file.",
            ),
            crate::commands::support::flag("no-config", "no-config", "Skip project configuration."),
            crate::commands::support::hidden_repeated_value(
                "policy",
                "policy",
                "id",
                "Require this stored or project policy for the child.",
            ),
            crate::commands::support::hidden_repeated_value(
                "grant",
                "grant",
                "ref",
                "Consume a temporary grant by id or credential name.",
            ),
            crate::commands::support::value_short(
                "project",
                "project",
                "project",
                "Project id or exact name.",
                'p',
            ),
            crate::commands::support::flag(
                "confirm",
                "confirm",
                "Explicitly confirm fields whose reveal policy requires confirmation.",
            ),
            crate::commands::support::value(
                "timeout-ms",
                "timeout-ms",
                "milliseconds",
                "Optional execution timeout in milliseconds.",
            ),
            crate::commands::support::value(
                "working-directory",
                "working-directory",
                "directory",
                "One-time child working directory (never persisted, never defaults to the Trvaru process directory).",
            ),
            crate::commands::support::value(
                "run-config",
                "run-config",
                "id-or-name",
                "Execute a saved run configuration for the project (its executable, arguments, environments, and timeout are authoritative).",
            ),
            crate::commands::support::value(
                "on-conflict",
                "on-conflict",
                "mode",
                "Environment conflict behavior: reject or lastWins.",
            ),
            crate::commands::support::flag(
                "dry-run",
                "dry-run",
                "Preview the resolved execution plan without starting a child or writing usage records.",
            ),
            crate::commands::support::hidden_value(
                "agent",
                "agent",
                "id",
                "Authenticated agent identity (fails closed until agent authorization exists).",
            ),
            crate::commands::support::flag("json", "json", "Emit machine-readable output."),
        ],
        trailing: Some(crate::commands::support::TrailingSpec::optional("child")),
        usage: Some("[options] [--run-config <id-or-name> | -- <executable> [args...]]"),
    };

/// Builds this command's clap shape for the centralized parser.
///
/// Short options are assigned deliberately and checked against the whole
/// command surface: `-v` vault, `-p` project, and `-e` environment (with
/// `--env` as a hidden long alias). `--profile` intentionally keeps no short
/// option so `-p` can mean project without ambiguity.
pub(crate) fn command() -> Command {
    crate::commands::support::build_command(&SPEC)
}

#[cfg(test)]
mod tests {
    #[test]
    fn unsupported_execution_flags_are_hidden_but_still_parse() {
        let built = super::command();
        for id in ["secret", "policy", "grant", "agent"] {
            let argument = built
                .get_arguments()
                .find(|argument| argument.get_id() == id)
                .expect("execution argument is registered");
            assert!(argument.is_hide_set(), "{id} should be hidden");
        }
        for id in ["environment", "project", "run-config"] {
            let argument = built
                .get_arguments()
                .find(|argument| argument.get_id() == id)
                .expect("supported argument is registered");
            assert!(!argument.is_hide_set(), "{id} must stay visible");
        }
        built
            .try_get_matches_from([
                "run", "--secret", "A=B", "--policy", "p", "--grant", "g", "--agent", "a", "--",
                "child",
            ])
            .expect("hidden flags remain parseable");
    }

    #[test]
    fn short_routing_forms_are_declarative() {
        let matches = super::command()
            .try_get_matches_from([
                "run",
                "-v",
                "vault_01234567-89ab-4cde-8f01-23456789abcd",
                "-p",
                "Project",
                "-e",
                "development",
                "--",
                "child",
            ])
            .expect("short forms parse");
        assert_eq!(
            matches.get_one::<String>("vault").map(String::as_str),
            Some("vault_01234567-89ab-4cde-8f01-23456789abcd")
        );
        assert_eq!(
            matches.get_one::<String>("project").map(String::as_str),
            Some("Project")
        );
        assert_eq!(
            matches
                .get_many::<String>("environment")
                .map(|values| values.cloned().collect::<Vec<_>>()),
            Some(vec!["development".to_string()])
        );
        let alias = super::command()
            .try_get_matches_from(["run", "--env", "development", "--", "child"])
            .expect("environment alias parses");
        assert_eq!(
            alias
                .get_many::<String>("environment")
                .map(|values| values.cloned().collect::<Vec<_>>()),
            Some(vec!["development".to_string()])
        );
        let layered = super::command()
            .try_get_matches_from(["run", "-e", "development", "-e", "staging", "--", "child"])
            .expect("repeated environment flags parse");
        assert_eq!(
            layered
                .get_many::<String>("environment")
                .map(|values| values.cloned().collect::<Vec<_>>()),
            Some(vec!["development".to_string(), "staging".to_string()])
        );
    }
}
