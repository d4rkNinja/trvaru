//! Black-box CLI organization behavior and multi-process mutation evidence.
//!
//! The executable is the only public cross-interface surface in this package.
//! Internal organization services are intentionally `pub(crate)`, so this test
//! cannot make direct engine calls without changing production visibility.
//! It therefore proves executable observable consistency and concurrency
//! integrity; the raw IPC probe module covers the shared-service boundary.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

const MASTER: &str = "org-parity-master-passphrase-canary-001";
const RECOVERY: &str = "org-parity-recovery-passphrase-canary-001";

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(tag: &str) -> Self {
        let unique = format!(
            "org-parity-{tag}-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos()),
            NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed)
        );
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("trvaru-test-tmp")
            .join(unique);
        std::fs::create_dir_all(&path).expect("create organization test directory");
        Self { path }
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _result = std::fs::remove_dir_all(&self.path);
    }
}

fn frames(passphrase: &str, extra: &[&str]) -> Vec<u8> {
    let mut input = format!("{passphrase}\n");
    for frame in extra {
        input.push_str(frame);
        input.push('\n');
    }
    input.into_bytes()
}

fn spawn(args: &[String], input: &[u8]) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trvaru"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn trvaru");
    child
        .stdin
        .as_mut()
        .expect("piped child stdin")
        .write_all(input)
        .expect("write protected stdin frames");
    drop(child.stdin.take());
    child
}

fn run(args: &[String], input: &[u8]) -> Output {
    spawn(args, input)
        .wait_with_output()
        .expect("wait for trvaru")
}

fn json_stdout(output: &Output, context: &str) -> serde_json::Value {
    assert!(
        output.status.success(),
        "{context} failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("command stdout must be one JSON value")
}

fn config_arg(dir: &TestDir) -> String {
    dir.path.join("config").to_string_lossy().into_owned()
}

fn init_vault(dir: &TestDir) -> String {
    let artifacts = dir.path.join("artifacts");
    std::fs::create_dir_all(&artifacts).expect("create artifact directory");
    let config = config_arg(dir);
    let args = [
        "init".to_owned(),
        "--json".to_owned(),
        "--non-interactive".to_owned(),
        "--datastore".to_owned(),
        "file".to_owned(),
        "--data-file".to_owned(),
        artifacts
            .join("trvaru.vault")
            .to_string_lossy()
            .into_owned(),
        "--key-file".to_owned(),
        artifacts.join("trvaru.key").to_string_lossy().into_owned(),
        "--recovery-file".to_owned(),
        artifacts
            .join("trvaru.recovery")
            .to_string_lossy()
            .into_owned(),
        "--config-dir".to_owned(),
        config.clone(),
        "--vault-name".to_owned(),
        "Personal".to_owned(),
        "--profile".to_owned(),
        "default".to_owned(),
    ];
    let output = run(
        &args,
        format!("{MASTER}\n{MASTER}\n{RECOVERY}\n{RECOVERY}\n").as_bytes(),
    );
    assert!(
        output.status.success(),
        "vault initialization failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    config
}

fn org_args(config: &str, route: &[&str]) -> Vec<String> {
    let mut args = route
        .iter()
        .map(|part| (*part).to_owned())
        .collect::<Vec<_>>();
    args.extend([
        "--passphrase-stdin".to_owned(),
        "--config-dir".to_owned(),
        config.to_owned(),
        "--json".to_owned(),
    ]);
    args
}

fn assert_no_canaries(output: &Output, canaries: &[&str]) {
    for canary in canaries {
        assert!(
            !output
                .stdout
                .windows(canary.len())
                .any(|window| window == canary.as_bytes()),
            "stdout echoed secret canary"
        );
        assert!(
            !output
                .stderr
                .windows(canary.len())
                .any(|window| window == canary.as_bytes()),
            "stderr echoed secret canary"
        );
    }
}

fn contains_key_recursive(value: &serde_json::Value, key: &str) -> bool {
    match value {
        serde_json::Value::Object(map) => {
            map.contains_key(key) || map.values().any(|child| contains_key_recursive(child, key))
        }
        serde_json::Value::Array(rows) => {
            rows.iter().any(|child| contains_key_recursive(child, key))
        }
        _ => false,
    }
}

#[test]
#[allow(clippy::too_many_lines)] // Ordered black-box evidence intentionally exercises one end-to-end workflow.
fn cli_organization_round_trips_keep_revisioned_engine_state_coherent() {
    let dir = TestDir::new("roundtrip");
    let config = init_vault(&dir);
    let pass_frames = frames(MASTER, &[]);

    // Folder creation, lookup, nesting, and revision receipts cohere across CLI reads.
    let root_output = run(
        &org_args(&config, &["folder", "create", "Operations"]),
        &pass_frames,
    );
    let root = json_stdout(&root_output, "create root folder");
    let root_id = root["folderId"].as_str().expect("root folder id");
    assert_eq!(root["folderRevision"].as_u64(), Some(0));
    assert_eq!(root["vaultRevision"].as_u64(), Some(1));

    let child_args = org_args(&config, &["folder", "create", "Production"]);
    let mut child_args = child_args;
    child_args.extend(["--parent".to_owned(), root_id.to_owned()]);
    let child_output = run(&child_args, &pass_frames);
    let child = json_stdout(&child_output, "create child folder");
    let child_id = child["folderId"].as_str().expect("child folder id");
    assert_eq!(child["vaultRevision"].as_u64(), Some(2));

    let show_output = run(
        &org_args(&config, &["folder", "show", root_id]),
        &pass_frames,
    );
    let shown = json_stdout(&show_output, "show root folder");
    assert_eq!(shown["id"].as_str(), Some(root_id));
    assert_eq!(shown["path"].as_str(), Some("Operations"));
    assert_eq!(shown["childCount"].as_u64(), Some(1));

    let tree_output = run(&org_args(&config, &["folder", "tree"]), &pass_frames);
    let tree = json_stdout(&tree_output, "folder tree");
    assert_eq!(tree["items"][0]["folder"]["id"].as_str(), Some(root_id));
    assert_eq!(
        tree["items"][0]["children"][0]["folder"]["id"].as_str(),
        Some(child_id)
    );

    // Tag creation and standalone secure-note metadata cohere without content disclosure.
    let tag_output = run(
        &org_args(&config, &["tag", "create", "production"]),
        &pass_frames,
    );
    let tag = json_stdout(&tag_output, "create tag");
    assert_eq!(tag["tagRevision"].as_u64(), Some(0));

    let note_secret = "org-parity-note-content-canary-001";
    let note_args = org_args(&config, &["note", "create", "launch-runbook"]);
    let mut note_args = note_args;
    note_args.extend([
        "--content-stdin".to_owned(),
        "--format".to_owned(),
        "markdown".to_owned(),
        "--folder".to_owned(),
        root_id.to_owned(),
        "--tag".to_owned(),
        "production".to_owned(),
        "--pin".to_owned(),
    ]);
    let note_output = run(&note_args, &frames(MASTER, &[note_secret]));
    assert_no_canaries(&note_output, &[MASTER, RECOVERY, note_secret]);
    let note = json_stdout(&note_output, "create secure note");
    let note_id = note["noteId"].as_str().expect("note id");
    assert_eq!(note["noteRevision"].as_u64(), Some(0));
    assert!(!contains_key_recursive(&note, "content"));

    let metadata_output = run(&org_args(&config, &["note", "show", note_id]), &pass_frames);
    assert_no_canaries(&metadata_output, &[MASTER, RECOVERY, note_secret]);
    let metadata = json_stdout(&metadata_output, "note metadata");
    assert_eq!(metadata["id"].as_str(), Some(note_id));
    assert_eq!(metadata["title"].as_str(), Some("launch-runbook"));
    assert_eq!(metadata["format"].as_str(), Some("markdown"));
    assert_eq!(metadata["sensitivity"].as_str(), Some("sensitive"));
    assert_eq!(metadata["folderId"].as_str(), Some(root_id));
    assert_eq!(metadata["tags"], serde_json::json!(["production"]));
    assert_eq!(metadata["pinned"].as_bool(), Some(true));
    assert!(!contains_key_recursive(&metadata, "content"));

    // Unconfirmed reveal fails before disclosure; explicit confirmation returns
    // exactly the protected content through the intentional reveal boundary.
    let unconfirmed_args = org_args(&config, &["note", "show", note_id]);
    let mut unconfirmed_args = unconfirmed_args;
    unconfirmed_args.push("--reveal".to_owned());
    let unconfirmed = run(&unconfirmed_args, &pass_frames);
    assert!(!unconfirmed.status.success());
    assert_no_canaries(&unconfirmed, &[MASTER, RECOVERY, note_secret]);

    let reveal_args = org_args(&config, &["note", "show", note_id]);
    let mut reveal_args = reveal_args;
    reveal_args.extend(["--reveal".to_owned(), "--confirm".to_owned()]);
    let revealed_output = run(&reveal_args, &pass_frames);
    let revealed = json_stdout(&revealed_output, "confirmed note reveal");
    assert_eq!(revealed["content"].as_str(), Some(note_secret));

    // Pin/unpin and edit operations are revisioned engine mutations observed
    // through receipts and subsequent metadata rather than adapter-local state.
    let unpin_output = run(
        &org_args(&config, &["note", "unpin", note_id]),
        &pass_frames,
    );
    let unpin = json_stdout(&unpin_output, "unpin note");
    assert_eq!(unpin["noteRevision"].as_u64(), Some(1));
    let edit_args = org_args(&config, &["note", "edit", note_id]);
    let mut edit_args = edit_args;
    edit_args.extend(["--new-title".to_owned(), "launch-runbook-v2".to_owned()]);
    let edit_output = run(&edit_args, &pass_frames);
    let edit = json_stdout(&edit_output, "rename note");
    assert_eq!(edit["noteRevision"].as_u64(), Some(2));
    let after_output = run(
        &org_args(&config, &["note", "show", "launch-runbook-v2"]),
        &pass_frames,
    );
    let after = json_stdout(&after_output, "post-edit metadata");
    assert_eq!(after["revision"].as_u64(), Some(2));
    assert_eq!(after["pinned"].as_bool(), Some(false));
}

#[test]
fn concurrent_cli_note_mutations_are_exactly_once_and_fail_closed() {
    let dir = TestDir::new("concurrency");
    let config = init_vault(&dir);
    let titles = (0..6)
        .map(|index| format!("race-note-{index}"))
        .collect::<Vec<_>>();
    let contents = (0..6)
        .map(|index| format!("race-content-canary-{index}"))
        .collect::<Vec<_>>();

    // Spawn all writers before waiting so their independent unlock/read/check/publish
    // sequences overlap at the vault mutation lock.
    let children = titles
        .iter()
        .zip(&contents)
        .map(|(title, content)| {
            let mut args = org_args(&config, &["note", "create", title]);
            args.push("--content-stdin".to_owned());
            (
                title.clone(),
                content.clone(),
                spawn(&args, &frames(MASTER, &[content])),
            )
        })
        .collect::<Vec<_>>();

    let mut successful_titles = Vec::new();
    let mut outcomes = Vec::new();
    let mut failure_envelopes = Vec::new();
    for (title, content, child) in children {
        let output = child
            .wait_with_output()
            .expect("wait for concurrent writer");
        assert_no_canaries(&output, &[MASTER, RECOVERY, &content]);
        assert!(
            !String::from_utf8_lossy(&output.stderr).contains("panicked"),
            "concurrent writer must not panic"
        );
        if output.status.success() {
            let receipt: serde_json::Value =
                serde_json::from_slice(&output.stdout).expect("success receipt JSON");
            assert_eq!(receipt["noteRevision"].as_u64(), Some(0));
            successful_titles.push(title.clone());
        } else {
            // Unique valid mutations may only fail as typed machine errors. In
            // particular they must not produce partial success output or plaintext.
            let envelope: serde_json::Value =
                serde_json::from_slice(&output.stdout).expect("failure envelope JSON");
            assert!(
                envelope.get("error").is_some(),
                "failure is typed: {envelope}"
            );
            failure_envelopes.push(envelope);
        }
        outcomes.push((title, output.status.code()));
    }

    eprintln!("concurrent writer outcomes: {outcomes:?}");
    eprintln!("concurrent failure envelopes: {failure_envelopes:?}");
    assert!(
        !successful_titles.is_empty(),
        "at least one valid unique writer should complete: {outcomes:?}"
    );
    successful_titles.sort();
    successful_titles.dedup();

    let list_output = run(
        &org_args(&config, &["note", "list", "--limit", "100"]),
        &frames(MASTER, &[]),
    );
    let list = json_stdout(&list_output, "post-concurrency note list");
    let mut persisted = list["items"]
        .as_array()
        .expect("note list items")
        .iter()
        .filter_map(|item| item["title"].as_str().map(str::to_owned))
        .collect::<Vec<_>>();
    persisted.sort();
    assert_eq!(
        persisted, successful_titles,
        "successful mutations must be exactly the persisted mutations; no partial or lost writes: {outcomes:?}"
    );
    assert!(!contains_key_recursive(&list, "content"));
}

/// Regression: independent parallel credential creates against one vault
/// serialize through the mutation retry instead of failing with a spurious
/// per-credential revision conflict. Every acknowledged create persists
/// exactly once.
#[test]
#[allow(clippy::too_many_lines)] // Ordered black-box evidence keeps spawn/collect/verify explicit.
fn parallel_credential_creates_with_distinct_names_all_persist_exactly_once() {
    let dir = TestDir::new("parallel-creates");
    let config = init_vault(&dir);
    let value = "parallel-create-value-canary-001";

    // Eight workers, two sets of 24 creates with 48 unique names. All are
    // spawned before any wait so their unlock/read/apply/publish sequences
    // genuinely overlap at the vault mutation lock.
    let names = (0..48)
        .map(|index| format!("parallel-cred-{index:03}"))
        .collect::<Vec<_>>();
    let children = names
        .iter()
        .map(|name| {
            let args = [
                "credential".to_owned(),
                "create".to_owned(),
                "--name".to_owned(),
                name.clone(),
                "--value-stdin".to_owned(),
                "--passphrase-stdin".to_owned(),
                "--config-dir".to_owned(),
                config.clone(),
                "--json".to_owned(),
            ];
            (name.clone(), spawn(&args, &frames(MASTER, &[value])))
        })
        .collect::<Vec<_>>();

    let mut outcomes = Vec::new();
    for (name, child) in children {
        let output = child.wait_with_output().expect("wait for parallel create");
        assert_no_canaries(&output, &[MASTER, RECOVERY, value]);
        outcomes.push((name, output.status.code(), output));
    }

    let failures = outcomes
        .iter()
        .filter(|(_, _, output)| !output.status.success())
        .map(|(name, code, output)| {
            format!(
                "{name} code={code:?} stdout={}",
                String::from_utf8_lossy(&output.stdout)
            )
        })
        .collect::<Vec<_>>();
    assert!(
        failures.is_empty(),
        "distinct-name parallel creates must all succeed: {failures:?}"
    );

    // Every accepted row is present exactly once (48 rows fit one page).
    let list_output = run(
        &org_args(&config, &["credential", "list", "--limit", "100"]),
        &frames(MASTER, &[]),
    );
    let list = json_stdout(&list_output, "post-parallel credential list");
    let items = list["items"].as_array().expect("credential list items");
    let mut persisted = items
        .iter()
        .filter_map(|item| item["name"].as_str().map(str::to_owned))
        .filter(|name| name.starts_with("parallel-cred-"))
        .collect::<Vec<_>>();
    persisted.sort();
    assert_eq!(
        persisted, names,
        "every acknowledged create must persist exactly once"
    );
    assert!(!contains_key_recursive(&list, value));
}

fn create_notes_for_pagination(config: &str) -> Vec<String> {
    let mut created = Vec::new();
    for index in 0..6 {
        // Alternate a repeated title with unique titles so page boundaries
        // cross notes whose sort keys tie.
        let title = if index % 2 == 0 {
            "shared-title".to_owned()
        } else {
            format!("note-{index}")
        };
        let content = format!("note-content-canary-{index}");
        let mut args = org_args(config, &["note", "create", title.as_str()]);
        args.push("--content-stdin".to_owned());
        if index % 2 == 0 {
            args.push("--pin".to_owned());
        }
        let output = run(&args, &frames(MASTER, &[content.as_str()]));
        assert_no_canaries(&output, &[MASTER, RECOVERY, content.as_str()]);
        let receipt = json_stdout(&output, "create paged note");
        created.push(receipt["noteId"].as_str().expect("note id").to_owned());
    }
    created
}

fn assert_note_page_walk(config: &str, created: &[String], limit: usize) {
    let pass_frames = frames(MASTER, &[]);
    let limit_text = limit.to_string();
    let mut cursor: Option<String> = None;
    let mut generation = None;
    let mut seen = Vec::new();
    loop {
        let mut args = org_args(config, &["note", "list", "--limit", limit_text.as_str()]);
        if let Some(cursor) = cursor.as_deref() {
            args.push("--cursor".to_owned());
            args.push(cursor.to_owned());
        }
        let output = run(&args, &pass_frames);
        assert_no_canaries(&output, &[MASTER, RECOVERY]);
        let page = json_stdout(&output, "note page");
        assert_eq!(page["total"].as_u64(), Some(6));
        assert_eq!(page["limit"].as_u64(), Some(u64::try_from(limit).unwrap()));
        match generation {
            Some(established) => assert_eq!(page["vaultRevision"].as_u64(), Some(established)),
            None => generation = page["vaultRevision"].as_u64(),
        }
        for item in page["items"].as_array().expect("note page items") {
            assert!(!contains_key_recursive(item, "content"));
            let id = item["id"].as_str().expect("note id").to_owned();
            assert!(
                !seen.contains(&id),
                "note {id} appeared twice at limit {limit}"
            );
            seen.push(id);
        }
        match page["nextCursor"].as_str() {
            Some(next) => cursor = Some(next.to_owned()),
            None => break,
        }
        assert!(seen.len() <= 6, "pagination must terminate");
    }
    assert_eq!(seen.len(), 6, "every note enumerated at limit {limit}");
    seen.sort();
    let mut expected = created.to_vec();
    expected.sort();
    assert_eq!(seen, expected);
}

fn assert_text_note_pagination(config: &str) {
    // Human text names the readable range and the continuation.
    let text_args = [
        "note".to_owned(),
        "list".to_owned(),
        "--limit".to_owned(),
        "2".to_owned(),
        "--passphrase-stdin".to_owned(),
        "--config-dir".to_owned(),
        config.to_owned(),
    ];
    let text_output = run(&text_args, &frames(MASTER, &[]));
    assert!(
        text_output.status.success(),
        "text list failed: {}",
        String::from_utf8_lossy(&text_output.stderr)
    );
    let text = String::from_utf8_lossy(&text_output.stdout);
    assert!(text.contains("showing 1-2 of 6 notes"), "got: {text}");
    assert!(text.contains("run again with --cursor"), "got: {text}");
}

fn assert_unknown_note_cursor_is_usage_error(config: &str) {
    // An unknown cursor is a typed usage failure, not a shifted window.
    let stale_args = org_args(config, &["note", "list", "--cursor", "note_missing"]);
    let stale_output = run(&stale_args, &frames(MASTER, &[]));
    assert_eq!(stale_output.status.code(), Some(2));
    let error: serde_json::Value =
        serde_json::from_slice(&stale_output.stdout).expect("error envelope");
    assert_eq!(error["error"]["code"].as_str(), Some("USAGE_ERROR"));
}

fn assert_stale_note_cursor_contract(config: &str) {
    let pass_frames = frames(MASTER, &[]);
    // A mutation committed by a second CLI invocation is a typed stale-cursor
    // failure. The machine contract tells automation to discard the partial
    // enumeration and restart without --cursor rather than patching rows.
    let first_page = json_stdout(
        &run(
            &org_args(config, &["note", "list", "--limit", "2"]),
            &pass_frames,
        ),
        "first generation-bound CLI page",
    );
    let cursor = first_page["nextCursor"]
        .as_str()
        .expect("generation-bound continuation");
    let first_generation = first_page["vaultRevision"]
        .as_u64()
        .expect("first CLI generation");
    let boundary_id = first_page["items"][1]["id"]
        .as_str()
        .expect("page boundary id");
    let pin_output = run(
        &org_args(config, &["note", "unpin", boundary_id]),
        &pass_frames,
    );
    assert_no_canaries(&pin_output, &[MASTER, RECOVERY]);
    assert!(
        pin_output.status.success(),
        "second-client unpin failed: {}",
        String::from_utf8_lossy(&pin_output.stderr)
    );
    let stale_continuation = run(
        &org_args(
            config,
            &["note", "list", "--limit", "2", "--cursor", cursor],
        ),
        &pass_frames,
    );
    assert_eq!(stale_continuation.status.code(), Some(19));
    assert_no_canaries(&stale_continuation, &[MASTER, RECOVERY]);
    let stale_error: serde_json::Value =
        serde_json::from_slice(&stale_continuation.stdout).expect("stale error envelope");
    assert_eq!(stale_error["error"]["code"].as_str(), Some("STALE_CURSOR"));
    assert!(
        stale_error["error"]["message"]
            .as_str()
            .expect("stale message")
            .contains("retry from the first page"),
        "stale CLI error must document recovery: {stale_error}"
    );

    let rebuilt = json_stdout(
        &run(
            &org_args(config, &["note", "list", "--limit", "2"]),
            &pass_frames,
        ),
        "rebuilt first CLI page",
    );
    assert!(
        rebuilt["vaultRevision"]
            .as_u64()
            .expect("rebuilt generation")
            > first_generation,
        "rebuild must observe the committed mutation generation"
    );
    assert_eq!(rebuilt["total"].as_u64(), Some(6));
}

#[test]
fn note_list_pagination_reports_total_and_continuation_without_duplicates() {
    let dir = TestDir::new("note-pages");
    let config = init_vault(&dir);
    let created = create_notes_for_pagination(&config);

    for limit in [1usize, 2, 6] {
        assert_note_page_walk(&config, &created, limit);
    }
    assert_text_note_pagination(&config);
    assert_unknown_note_cursor_is_usage_error(&config);
    assert_stale_note_cursor_contract(&config);
}

fn create_note_for_label(config: &str, title: &str, content: &str) -> serde_json::Value {
    let mut args = org_args(config, &["note", "create", title]);
    args.push("--content-stdin".to_owned());
    let output = run(&args, &frames(MASTER, &[content]));
    assert_no_canaries(&output, &[MASTER, RECOVERY, content]);
    json_stdout(&output, "create note for archived label")
}

fn list_notes_json(config: &str, extra: &[&str]) -> serde_json::Value {
    let mut route = vec!["note", "list"];
    route.extend(extra.iter().copied());
    let output = run(&org_args(config, &route), &frames(MASTER, &[]));
    assert_no_canaries(&output, &[MASTER, RECOVERY]);
    json_stdout(&output, "note list with archived state")
}

fn list_notes_text(config: &str, extra: &[&str]) -> String {
    let mut args = vec![
        "note".to_owned(),
        "list".to_owned(),
        "--passphrase-stdin".to_owned(),
        "--config-dir".to_owned(),
        config.to_owned(),
    ];
    args.extend(extra.iter().map(|part| (*part).to_owned()));
    let output = run(&args, &frames(MASTER, &[]));
    assert_no_canaries(
        &output,
        &[
            MASTER,
            RECOVERY,
            "alpha-content-canary",
            "beta-content-canary",
        ],
    );
    assert!(
        output.status.success(),
        "text note list failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn notes_by_id(page: &serde_json::Value) -> std::collections::BTreeMap<String, serde_json::Value> {
    page["items"]
        .as_array()
        .expect("note list items")
        .iter()
        .map(|item| {
            (
                item["id"].as_str().expect("note id").to_owned(),
                item.clone(),
            )
        })
        .collect()
}

///Inclusive listings label archived rows without changing filtering, paging,
/// or masking: default listing excludes the archived note, `--include-archived`
/// shows both rows with an explicit archived state in text and JSON, and
/// restoring clears the label while the row count stays stable.
#[test]
fn note_list_labels_archived_rows_in_text_and_json() {
    let dir = TestDir::new("note-archived-labels");
    let config = init_vault(&dir);
    let pass_frames = frames(MASTER, &[]);

    let create = |title: &str, content: &str| create_note_for_label(&config, title, content);
    let archived_receipt = create("alpha-archived", "alpha-content-canary");
    let active_receipt = create("beta-active", "beta-content-canary");
    let archived_id = archived_receipt["noteId"]
        .as_str()
        .expect("archived note id");
    let active_id = active_receipt["noteId"].as_str().expect("active note id");

    let list_json = |extra: &[&str]| list_notes_json(&config, extra);
    let list_text = |extra: &[&str]| list_notes_text(&config, extra);
    let by_id = |page: &serde_json::Value| notes_by_id(page);

    // Both live: default and inclusive listings agree (2 rows, no archived).
    let page = list_json(&[]);
    assert_eq!(page["total"].as_u64(), Some(2));
    let rows = by_id(&page);
    assert_eq!(rows.len(), 2);
    for row in rows.values() {
        assert_eq!(row["archived"].as_bool(), Some(false));
        assert!(
            row["archivedAt"].is_null(),
            "live note must carry null archivedAt"
        );
    }

    // Archive alpha; default listing must still exclude it.
    let remove_args = org_args(&config, &["note", "remove", "alpha-archived", "--confirm"]);
    let remove_output = run(&remove_args, &pass_frames);
    assert_no_canaries(&remove_output, &[MASTER, RECOVERY]);
    let _ = json_stdout(&remove_output, "archive note");
    let page = list_json(&[]);
    assert_eq!(
        page["total"].as_u64(),
        Some(1),
        "default list excludes archived"
    );
    assert!(list_text(&[]).contains("beta-active"));
    assert!(!list_text(&[]).contains("alpha-archived"));

    // Inclusive JSON: both rows, alpha explicitly archived, beta not; no dupes.
    let page = list_json(&["--include-archived"]);
    assert_eq!(page["total"].as_u64(), Some(2));
    let rows = by_id(&page);
    assert_eq!(rows.len(), 2, "inclusive rows must not duplicate");
    let alpha = &rows[archived_id];
    assert_eq!(alpha["archived"].as_bool(), Some(true));
    let archived_at = alpha["archivedAt"].as_str().expect("archivedAt timestamp");
    assert_ne!(archived_at, "");
    let beta = &rows[active_id];
    assert_eq!(beta["archived"].as_bool(), Some(false));
    assert!(beta["archivedAt"].is_null());

    // Inclusive text: the badge appears on alpha's row only.
    let text = list_text(&["--include-archived"]);
    let alpha_row = text
        .lines()
        .find(|line| line.contains("alpha-archived"))
        .expect("archived row in text list");
    assert!(alpha_row.contains("[archived]"), "got: {text}");
    let beta_row = text
        .lines()
        .find(|line| line.contains("beta-active"))
        .expect("active row in text list");
    assert!(!beta_row.contains("[archived]"), "got: {text}");

    // Restore: inclusive rows unchanged in count, archived state cleared.
    let restore_args = org_args(&config, &["note", "restore", "alpha-archived", "--confirm"]);
    let restore_output = run(&restore_args, &pass_frames);
    assert_no_canaries(&restore_output, &[MASTER, RECOVERY]);
    let _ = json_stdout(&restore_output, "restore note");
    let page = list_json(&["--include-archived"]);
    assert_eq!(page["total"].as_u64(), Some(2));
    let rows = by_id(&page);
    assert_eq!(rows.len(), 2);
    for row in rows.values() {
        assert_eq!(row["archived"].as_bool(), Some(false));
        assert!(row["archivedAt"].is_null());
    }
    let text = list_text(&["--include-archived"]);
    assert!(!text.contains("[archived]"), "got: {text}");
    let page = list_json(&[]);
    assert_eq!(
        page["total"].as_u64(),
        Some(2),
        "restored note is live again"
    );
}

fn suggested_confirmation_flag(output: &std::process::Output, context: &str) -> String {
    let envelope: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("error envelope stdout");
    assert_eq!(
        envelope["error"]["code"].as_str(),
        Some("CONFIRMATION_REQUIRED"),
        "{context}: {envelope}"
    );
    let message = envelope["error"]["message"]
        .as_str()
        .expect("confirmation message")
        .to_owned();
    // The diagnostic must recommend exactly the flag the route accepts:
    // copying it verbatim has to work, so an unaccepted suggestion (the
    // shipped --yes wording on a --confirm-only route) fails here.
    let flag = message
        .split("pass ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .expect("message must suggest a flag")
        .trim_end_matches([')', ','])
        .to_owned();
    assert!(
        !message.contains("--yes") || flag == "--yes",
        "{context}: message suggests an unaccepted flag: {message}"
    );
    flag
}

fn archived_note_by_id(config: &str, note_id: &str) -> serde_json::Value {
    let page = json_stdout(
        &run(
            &org_args(config, &["note", "list", "--include-archived"]),
            &frames(MASTER, &[]),
        ),
        "list notes for restore check",
    );
    page["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["id"].as_str() == Some(note_id))
        .expect("note still listed")
        .clone()
}

///Drives the archived-note restore accept loop: deny without confirmation,
/// prove no mutation, then copy the diagnosed flag exactly and restore.
fn exercise_archived_restore(config: &str, note_id: &str, pass_frames: &[u8]) {
    let denied = run(
        &org_args(config, &["note", "restore", "restore-me"]),
        pass_frames,
    );
    assert_no_canaries(&denied, &[MASTER, RECOVERY]);
    assert_eq!(denied.status.code(), Some(17), "exit must stay 17");
    let flag = suggested_confirmation_flag(&denied, "note restore");
    assert_eq!(flag, "--confirm", "restore accepts only --confirm");

    let after_denial = archived_note_by_id(config, note_id);
    assert_eq!(after_denial["archived"].as_bool(), Some(true));

    let restored = run(
        &org_args(config, &["note", "restore", "restore-me", flag.as_str()]),
        pass_frames,
    );
    assert_no_canaries(&restored, &[MASTER, RECOVERY]);
    let _ = json_stdout(&restored, "restore with suggested flag");
    let after_restore = archived_note_by_id(config, note_id);
    assert_eq!(after_restore["archived"].as_bool(), Some(false));
    assert!(after_restore["archivedAt"].is_null());
}

///Drives the history-restore accept loop on the live note: edit once for a
/// prior version, deny without confirmation, prove the revision is
/// unchanged, then copy the diagnosed flag exactly and restore.
fn exercise_history_restore(config: &str, pass_frames: &[u8]) {
    let edit_args = org_args(config, &["note", "edit", "restore-me", "--content-stdin"]);
    let edited = run(&edit_args, &frames(MASTER, &["restore-canary-v2"]));
    assert_no_canaries(&edited, &[MASTER, RECOVERY, "restore-canary-v2"]);
    let edited = json_stdout(&edited, "edit note to create history");
    let edited_revision = edited["noteRevision"].as_u64().expect("edited revision");

    let history = json_stdout(
        &run(
            &org_args(config, &["note", "history", "list", "restore-me"]),
            pass_frames,
        ),
        "list note history",
    );
    let version_id = history["items"]
        .as_array()
        .expect("history items")
        .first()
        .expect("history version")["versionId"]
        .as_str()
        .expect("version id")
        .to_owned();

    let denied_restore = run(
        &org_args(
            config,
            &[
                "note",
                "history",
                "restore",
                "restore-me",
                version_id.as_str(),
            ],
        ),
        pass_frames,
    );
    assert_no_canaries(&denied_restore, &[MASTER, RECOVERY]);
    assert_eq!(denied_restore.status.code(), Some(17));
    let history_flag = suggested_confirmation_flag(&denied_restore, "note history restore");
    assert_eq!(history_flag, "--confirm");

    let shown = json_stdout(
        &run(
            &org_args(config, &["note", "show", "restore-me"]),
            pass_frames,
        ),
        "show after denied history restore",
    );
    assert_eq!(
        shown["revision"].as_u64(),
        Some(edited_revision),
        "denied history restore must not change the note"
    );

    let history_restored = run(
        &org_args(
            config,
            &[
                "note",
                "history",
                "restore",
                "restore-me",
                version_id.as_str(),
                history_flag.as_str(),
            ],
        ),
        pass_frames,
    );
    assert_no_canaries(&history_restored, &[MASTER, RECOVERY]);
    let _ = json_stdout(&history_restored, "history restore with suggested flag");
    let shown = json_stdout(
        &run(
            &org_args(config, &["note", "show", "restore-me"]),
            pass_frames,
        ),
        "show after history restore",
    );
    assert_eq!(
        shown["revision"].as_u64(),
        Some(edited_revision + 1),
        "accepted flag must perform the history restore"
    );
}

///The terminal is piped in these tests, so an unconfirmed restore must fail
/// closed with a diagnostic whose suggested flag — copied exactly — is the
/// one the route accepts, and the note must stay archived until then. The
/// same wording audit covers `note history restore`, which accepts only
/// `--confirm` and must keep its confirmation requirement.
#[test]
fn note_restore_diagnostic_suggests_only_the_accepted_flag() {
    let dir = TestDir::new("note-restore-confirmation");
    let config = init_vault(&dir);
    let pass_frames = frames(MASTER, &[]);

    let mut create_args = org_args(&config, &["note", "create", "restore-me"]);
    create_args.push("--content-stdin".to_owned());
    let created = run(&create_args, &frames(MASTER, &["restore-canary-v1"]));
    assert_no_canaries(&created, &[MASTER, RECOVERY, "restore-canary-v1"]);
    let created = json_stdout(&created, "create note to restore");
    let note_id = created["noteId"].as_str().expect("note id").to_owned();

    let archived = run(
        &org_args(&config, &["note", "remove", "restore-me", "--confirm"]),
        &pass_frames,
    );
    let _ = json_stdout(&archived, "archive note to restore");

    exercise_archived_restore(&config, &note_id, &pass_frames);
    exercise_history_restore(&config, &pass_frames);
}

/// A live note may reuse an archived note's title. Restore operations must
/// resolve the archived record only, then mutate by its stable id; a
/// live+archived title scan would incorrectly report the target as
/// ambiguous (or, worse, target the wrong note).
#[test]
fn note_restore_and_history_restore_ignore_a_live_title_twin() {
    let dir = TestDir::new("note-restore-title-twin");
    let config = init_vault(&dir);
    let pass_frames = frames(MASTER, &[]);
    let create = |title: &str, body: &str| {
        let mut args = org_args(&config, &["note", "create", title]);
        args.push("--content-stdin".to_owned());
        let output = run(&args, &frames(MASTER, &[body]));
        assert_no_canaries(&output, &[MASTER, RECOVERY, body]);
        json_stdout(&output, "create title-twin note")
    };

    let first = create("twin-runbook", "archived-body");
    let first_id = first["noteId"].as_str().expect("first note id").to_owned();
    let archive = |id: &str| {
        let archived = run(
            &org_args(&config, &["note", "remove", id, "--confirm"]),
            &pass_frames,
        );
        let _ = json_stdout(&archived, "archive title twin");
    };
    archive(&first_id);
    let second = create("twin-runbook", "live-body");
    let second_id = second["noteId"]
        .as_str()
        .expect("second note id")
        .to_owned();
    assert_ne!(first_id, second_id);

    // A live title twin must not make the archived restore ambiguous.
    let restored = run(
        &org_args(&config, &["note", "restore", "twin-runbook", "--confirm"]),
        &pass_frames,
    );
    assert_no_canaries(&restored, &[MASTER, RECOVERY]);
    let restored = json_stdout(&restored, "restore archived title twin");
    assert_eq!(restored["noteId"].as_str(), Some(first_id.as_str()));

    // Re-archive by stable id, then exercise history against the archived row
    // while its live twin keeps the same title.
    archive(&first_id);
    let history = json_stdout(
        &run(
            &org_args(
                &config,
                &["note", "history", "list", &first_id, "--include-archived"],
            ),
            &pass_frames,
        ),
        "list archived twin history by stable id",
    );
    let version_id = history["items"]
        .as_array()
        .expect("history items")
        .first()
        .expect("archive history entry")["versionId"]
        .as_str()
        .expect("version id")
        .to_owned();
    let history_restored = run(
        &org_args(
            &config,
            &[
                "note",
                "history",
                "restore",
                &first_id,
                &version_id,
                "--include-archived",
                "--confirm",
            ],
        ),
        &pass_frames,
    );
    assert_no_canaries(&history_restored, &[MASTER, RECOVERY]);
    let history_restored = json_stdout(&history_restored, "restore history by stable id");
    assert_eq!(history_restored["noteId"].as_str(), Some(first_id.as_str()));

    // Both notes are live and the title is now genuinely ambiguous for
    // ordinary operations; stable ids remain usable.
    let listed = json_stdout(
        &run(
            &org_args(&config, &["note", "list", "--include-archived"]),
            &pass_frames,
        ),
        "list title-twin notes",
    );
    assert_eq!(listed["total"].as_u64(), Some(2));
    let first_shown = json_stdout(
        &run(
            &org_args(&config, &["note", "show", &first_id]),
            &pass_frames,
        ),
        "stable id still resolves a title twin",
    );
    assert_eq!(first_shown["id"].as_str(), Some(first_id.as_str()));
    let shown = json_stdout(
        &run(
            &org_args(&config, &["note", "show", &second_id]),
            &pass_frames,
        ),
        "stable id still resolves a title twin",
    );
    assert_eq!(shown["id"].as_str(), Some(second_id.as_str()));
}
