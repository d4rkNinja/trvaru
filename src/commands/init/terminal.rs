//! Terminal interaction boundary for guided onboarding.
//!
//! Visible prompts collect only non-secret routing/metadata. Passphrases and
//! remote connection URLs use dialoguer's masked terminal input and are moved
//! directly into zeroizing secret containers.

use std::io::Write as _;

use dialoguer::{Input, Password, Select};

use crate::security::secrets::SecretString;
use crate::shared::validation::is_terminal_safe_text;

/// Returns a prompt default only when it is safe to render verbatim on a
/// terminal. Control-bearing defaults are rejected rather than escaped because
/// accepting the escaped rendering as the real value would silently change the
/// path or metadata being collected.
pub(crate) fn safe_prompt_default(default: Option<&str>) -> Option<&str> {
    default.filter(|value| is_terminal_safe_text(value))
}

/// Terminal interaction failure containing no user input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TerminalError {
    /// The user asked to leave the current prompt and return to the
    /// previous step (typed `b` / `back` at a masked prompt).
    Back,
    Cancelled,
    Unavailable,
    Io,
}

impl TerminalError {
    pub(crate) const fn message(self) -> &'static str {
        match self {
            Self::Back => "Back requested.",
            Self::Cancelled => "Onboarding was cancelled before initialization.",
            Self::Unavailable => {
                "A terminal is required for guided onboarding; use --json --non-interactive with protected stdin frames instead."
            }
            Self::Io => "Terminal input or output failed during guided onboarding.",
        }
    }
}

/// Narrow terminal interaction surface. The trait is a genuine substitution
/// boundary for terminal capabilities and adapter tests; it is not a business
/// service abstraction.
pub(crate) trait TerminalInteraction {
    fn write_line(&mut self, text: &str) -> Result<(), TerminalError>;

    fn visible_line(
        &mut self,
        prompt: &str,
        default: Option<&str>,
        allow_empty: bool,
    ) -> Result<String, TerminalError>;

    fn secret_line(&mut self, prompt: &str) -> Result<SecretString, TerminalError>;

    /// Presents a visible, non-secret choice list and returns the selected
    /// index. The user never types free text into this prompt, so navigation
    /// after a secret-input failure (for example returning from the masked
    /// connection URL prompt to Storage) never depends on typing a word into a
    /// secret field. Ctrl-C maps to `Cancelled` like every other prompt.
    fn choice(
        &mut self,
        prompt: &str,
        options: &[&str],
        default_index: usize,
    ) -> Result<usize, TerminalError>;
}

/// Production stderr terminal using dialoguer.
pub(crate) struct DialoguerTerminal;

impl DialoguerTerminal {
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl TerminalInteraction for DialoguerTerminal {
    fn write_line(&mut self, text: &str) -> Result<(), TerminalError> {
        let mut stderr = std::io::stderr().lock();
        writeln!(stderr, "{text}").map_err(|_| TerminalError::Io)
    }

    fn visible_line(
        &mut self,
        prompt: &str,
        default: Option<&str>,
        allow_empty: bool,
    ) -> Result<String, TerminalError> {
        let mut input = Input::<String>::new()
            .with_prompt(prompt)
            .report(false)
            .allow_empty(allow_empty);
        if let Some(default) = safe_prompt_default(default) {
            input = input.default(default.to_owned());
        }
        input.interact().map_err(map_dialoguer_error)
    }

    fn secret_line(&mut self, prompt: &str) -> Result<SecretString, TerminalError> {
        let raw = Password::new()
            .with_prompt(prompt)
            .report(false)
            .allow_empty_password(true)
            .interact()
            .map_err(map_dialoguer_error)?;
        // A masked prompt cannot offer a Back keybinding, so the literal
        // answers `b` / `back` are the visible return route. A real URI or
        // passphrase never equals those single answers. No secret is copied:
        // the check runs on the borrowed string before it moves.
        if matches!(raw.trim(), "b" | "back" | "Back" | "BACK") {
            return Err(TerminalError::Back);
        }
        // Moving the String avoids an additional adapter-owned copy. Residual
        // terminal/library copies are documented residual secret-input risk.
        Ok(SecretString::new(raw))
    }

    fn choice(
        &mut self,
        prompt: &str,
        options: &[&str],
        default_index: usize,
    ) -> Result<usize, TerminalError> {
        Select::with_theme(&dialoguer::theme::SimpleTheme)
            .with_prompt(prompt)
            .items(options)
            .default(default_index)
            .interact()
            .map_err(map_dialoguer_error)
    }
}

fn map_dialoguer_error(error: dialoguer::Error) -> TerminalError {
    let io = std::io::Error::from(error);
    match io.kind() {
        std::io::ErrorKind::NotConnected => TerminalError::Unavailable,
        std::io::ErrorKind::Interrupted => TerminalError::Cancelled,
        _ => TerminalError::Io,
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::collections::VecDeque;

    use super::{TerminalError, TerminalInteraction, safe_prompt_default};
    use crate::security::secrets::SecretString;

    /// Scripted terminal for adapter tests. It never touches the host terminal,
    /// home directory, config directory, or filesystem.
    pub(crate) struct ScriptedTerminal {
        visible_inputs: VecDeque<String>,
        secret_inputs: VecDeque<String>,
        choice_inputs: VecDeque<usize>,
        written: Vec<String>,
        fail_writes: bool,
    }

    impl ScriptedTerminal {
        pub(crate) fn new(
            visible_inputs: impl IntoIterator<Item = impl Into<String>>,
            secret_inputs: impl IntoIterator<Item = impl Into<String>>,
        ) -> Self {
            Self {
                visible_inputs: visible_inputs.into_iter().map(Into::into).collect(),
                secret_inputs: secret_inputs.into_iter().map(Into::into).collect(),
                choice_inputs: VecDeque::new(),
                written: Vec::new(),
                fail_writes: false,
            }
        }

        pub(crate) fn with_choices(
            visible_inputs: impl IntoIterator<Item = impl Into<String>>,
            secret_inputs: impl IntoIterator<Item = impl Into<String>>,
            choice_inputs: impl IntoIterator<Item = usize>,
        ) -> Self {
            Self {
                choice_inputs: choice_inputs.into_iter().collect(),
                ..Self::new(visible_inputs, secret_inputs)
            }
        }

        pub(crate) fn written_text(&self) -> String {
            self.written.join("\n")
        }
    }

    impl TerminalInteraction for ScriptedTerminal {
        fn write_line(&mut self, text: &str) -> Result<(), TerminalError> {
            if self.fail_writes {
                return Err(TerminalError::Io);
            }
            self.written.push(text.to_owned());
            Ok(())
        }

        fn visible_line(
            &mut self,
            _prompt: &str,
            default: Option<&str>,
            allow_empty: bool,
        ) -> Result<String, TerminalError> {
            let value = self.visible_inputs.pop_front().ok_or(TerminalError::Io)?;
            if value.is_empty() {
                if let Some(default) = safe_prompt_default(default) {
                    return Ok(default.to_owned());
                }
                if !allow_empty {
                    return Err(TerminalError::Io);
                }
            }
            Ok(value)
        }

        fn secret_line(&mut self, _prompt: &str) -> Result<SecretString, TerminalError> {
            let raw = self.secret_inputs.pop_front().ok_or(TerminalError::Io)?;
            // Mirror the production masked-prompt Back answers so flow tests
            // exercise the same route.
            if matches!(raw.trim(), "b" | "back" | "Back" | "BACK") {
                return Err(TerminalError::Back);
            }
            Ok(SecretString::new(raw))
        }

        fn choice(
            &mut self,
            _prompt: &str,
            options: &[&str],
            _default_index: usize,
        ) -> Result<usize, TerminalError> {
            let index = self.choice_inputs.pop_front().ok_or(TerminalError::Io)?;
            if index >= options.len() {
                return Err(TerminalError::Io);
            }
            Ok(index)
        }
    }

    #[test]
    fn prompt_defaults_are_rejected_when_control_bearing() {
        assert_eq!(
            safe_prompt_default(Some("safe-default")),
            Some("safe-default")
        );
        assert_eq!(safe_prompt_default(Some("bad\u{1b}[2K")), None);
        assert_eq!(safe_prompt_default(Some("bad\u{85}")), None);
        assert_eq!(safe_prompt_default(None), None);
    }
}
