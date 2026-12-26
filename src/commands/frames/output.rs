//! Static stdin-frame reference output.

pub(crate) const CONTRACTS: &[(&str, &str)] = &[
    (
        "init",
        "[database-url only with --datastore mongodb --database-url-stdin,] passphrase, passphrase-confirm, recovery-passphrase, recovery-passphrase-confirm (modern database-container init; recovery frames are mandatory and --legacy is unsupported)",
    ),
    ("auth status", "(none; reads no secrets)"),
    (
        "auth verify",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "auth change-passphrase",
        "current-passphrase, new-passphrase, new-passphrase-confirm, [database-url with --database-url-stdin]",
    ),
    (
        "auth recover",
        "recovery-passphrase, new-owner-passphrase, new-owner-passphrase-confirm, [database-url with --database-url-stdin]",
    ),
    (
        "destroy",
        "passphrase, DESTROY <databaseId>, DELETE REVISION <revision> (file-backed modern database only)",
    ),
    (
        "add",
        "passphrase, [database-url with --database-url-stdin,] then at most one command frame: value (--value-stdin/--value-stdin-base64), values-json (--values-stdin), or definition-json (--definition-stdin)",
    ),
    (
        "get",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    ("ls", "passphrase, [database-url with --database-url-stdin]"),
    (
        "list",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "edit",
        "passphrase, [database-url with --database-url-stdin,] values-json patch (only with --values-stdin)",
    ),
    (
        "remove",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "view",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "stats",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "has",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    ("rm", "passphrase, [database-url with --database-url-stdin]"),
    ("mv", "passphrase, [database-url with --database-url-stdin]"),
    (
        "credential create",
        "passphrase, [database-url with --database-url-stdin,] then at most one command frame: value (--value-stdin), values-json (--values-stdin), or definition-json (--definition-stdin)",
    ),
    (
        "credential list",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "credential show",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "credential edit",
        "passphrase, [database-url with --database-url-stdin,] values-json patch (only with --values-stdin)",
    ),
    (
        "credential rename",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "credential duplicate",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "credential remove",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "credential field add",
        "passphrase, [database-url with --database-url-stdin,] then at most one direct-value frame: value (--value-stdin) or base64-value (--value-stdin-base64)",
    ),
    (
        "credential field list",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "credential field get",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "credential field edit",
        "passphrase, [database-url with --database-url-stdin,] value (--value-stdin) or values-json patch (--values-stdin)",
    ),
    (
        "credential field remove",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    ("template list", "(none; reads no secrets)"),
    ("template show", "(none; reads no secrets)"),
    (
        "template validate",
        "definition-json draft (one frame with --definition-stdin; no unlock frames)",
    ),
    (
        "vault list",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "vault status",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "item create",
        "passphrase, [database-url with --database-url-stdin,] then at most one command frame: value (--value-stdin), values-json (--values-stdin), or definition-json (--definition-stdin)",
    ),
    (
        "item list",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "item show",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "item rename",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "item remove",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "field list",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "field get",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "field remove",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "doctor",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "doctor health",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    ("recovery create", "key-passphrase, recovery-passphrase"),
    ("recovery verify", "recovery-passphrase"),
    (
        "recovery use",
        "recovery-passphrase, new-key-passphrase, new-key-passphrase-confirm",
    ),
    ("recovery revoke", "key-passphrase"),
    ("recovery status", "(none; reads no secrets)"),
    (
        "key copy",
        "source-passphrase, new-passphrase, new-passphrase-confirm, [database-url with --database-url-stdin]",
    ),
    (
        "key rewrap",
        "old-passphrase, new-passphrase, new-passphrase-confirm, [database-url with --database-url-stdin]",
    ),
    (
        "db init",
        "[database-url,] label, passphrase, passphrase-confirm",
    ),
    ("db status", "passphrase, [database-url]"),
    ("db key status", "passphrase, [database-url]"),
    ("db doctor health", "passphrase, [database-url]"),
    ("db vault create", "passphrase, [database-url]"),
    ("db vault list", "passphrase, [database-url]"),
    ("db vault status", "passphrase, [database-url]"),
    ("db vault rename", "passphrase, [database-url]"),
    ("db vault remove", "passphrase, [database-url]"),
    ("db vault use", "passphrase, [database-url]"),
    (
        "db key create",
        "passphrase, share-passphrase, share-passphrase-confirm, [database-url]",
    ),
    (
        "db recovery create",
        "[database-url,] passphrase, rec-passphrase, rec-passphrase-confirm",
    ),
    (
        "db recovery verify",
        "[database-url,] passphrase, rec-passphrase",
    ),
    ("db recovery status", "[database-url,] passphrase"),
    ("db recovery revoke", "[database-url,] passphrase"),
    (
        "db recovery use",
        "routing frames, then recovery-passphrase, new-passphrase, new-passphrase-confirm",
    ),
    (
        "field set",
        "passphrase, [database-url with --database-url-stdin,] value (--value-stdin or --value-stdin-base64)",
    ),
    ("note add", "passphrase, note-content, [database-url]"),
    ("policy mode", "[database-url,] passphrase"),
    ("grant create", "[database-url,] passphrase"),
    ("audit", "[database-url,] passphrase"),
    ("run", "passphrase, [database-url]"),
    (
        "env variable add",
        "passphrase, [database-url with --database-url-stdin,] then at most one direct-value frame: value (--value-stdin) or base64-value (--value-stdin-base64)",
    ),
    (
        "env variable update",
        "passphrase, [database-url with --database-url-stdin,] then at most one direct-value frame: value (--value-stdin) or base64-value (--value-stdin-base64)",
    ),
    (
        "backup create",
        "backup-passphrase, backup-passphrase-confirm",
    ),
    ("backup verify", "backup-passphrase"),
    ("backup restore", "backup-passphrase"),
    (
        "backup restore-firewall",
        "[database-url with --database-url-stdin,] passphrase, archive-passphrase",
    ),
    (
        "import env",
        "passphrase, [database-url with --database-url-stdin]",
    ),
    (
        "import archive",
        "[database-url with --database-url-stdin,] passphrase, archive-passphrase",
    ),
    (
        "export",
        "[database-url with --database-url-stdin,] passphrase, archive-passphrase, archive-passphrase-confirm",
    ),
    (
        "generate",
        "[database-url with --database-url-stdin,] passphrase (only when storing under a name; --reveal reads no secrets)",
    ),
];

pub(crate) fn render_all() -> String {
    let mut output =
        String::from("Stdin frame contracts (--*-stdin flows read one frame per line):\n\n");
    for (command, frames) in CONTRACTS {
        output.push_str("  trvaru ");
        output.push_str(command);
        output.push_str("\n    ");
        output.push_str(frames);
        output.push('\n');
    }
    output.push_str("\nBracketed frames apply only to the MongoDB datastore.\n");
    output
}

pub(crate) fn render_one(command: &str) -> Option<String> {
    CONTRACTS
        .iter()
        .find(|(candidate, _)| *candidate == command)
        .map(|(candidate, frames)| format!("trvaru {candidate}\n  Frames: {frames}\n"))
}

#[cfg(test)]
mod tests {
    use super::{render_all, render_one};

    #[test]
    fn init_contract_is_modern_and_recovery_is_mandatory() {
        let rendered = render_one("init").expect("init frame contract");
        assert!(rendered.contains(
            "passphrase, passphrase-confirm, recovery-passphrase, recovery-passphrase-confirm"
        ));
        assert!(rendered.contains("modern database-container init"));
        assert!(rendered.contains("--database-url-stdin"));
        assert!(!rendered.contains("when --recovery-file"));
        assert!(!rendered.contains("init --legacy"));
    }

    #[test]
    fn all_contract_output_includes_modern_init_entry() {
        let rendered = render_all();
        assert!(rendered.contains("  trvaru init\n"));
        assert!(rendered.contains("recovery frames are mandatory"));
    }

    #[test]
    fn post_init_unlock_frames_place_mongo_after_command_secrets() {
        for command in ["auth verify", "run", "env variable add"] {
            let rendered = render_one(command).expect("frame contract");
            let passphrase = rendered
                .find("passphrase")
                .expect("passphrase frame documented");
            let mongo = rendered
                .find("database-url")
                .expect("MongoDB frame documented");
            assert!(
                passphrase < mongo,
                "{command} must document passphrase before the optional MongoDB frame: {rendered}"
            );
        }
    }
}
