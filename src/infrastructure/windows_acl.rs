//! Native Windows owner-only enforcement over the OS security API.
//!
//! The standard library exposes Windows file attributes but no DACL
//! inspection or modification API, and this package forbids `unsafe`, so raw
//! Win32 security-descriptor FFI is not an option. This module instead shells
//! the enforcement boundary to the OS-native `icacls.exe` through an argv
//! array (never a shell), keeping all Rust code safe. Process execution here
//! is privilege enforcement, not sandboxing: `icacls` runs as the current
//! user and can only harden objects that user already owns.
//!
//! Owner-only shape on Windows: the object DACL grants full control to
//! exactly the current user's SID, protected from inheritance (`D:PAI` with
//! one `(A;;FA;;;SID)` allow ACE), no deny ACEs, no other allow ACEs. This
//! matches the POSIX 0600/0700 posture: SYSTEM and Administrators entries are
//! removed, so backup/AV admin access is intentionally not preserved.
//!
//! `icacls /save` emits SDDL text, but its framing is locale and
//! version sensitive, so this module parses only the stable `D:` DACL core:
//! protection flag plus the ordered ACE list. Anything unparseable fails
//! closed.

use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// Resolves an OS helper binary without consulting the mutable process
/// search path. On Windows, `CreateProcess` searches the current directory
/// and `PATH` before some system locations, so a planted `icacls.exe` in a
/// user-controlled project directory could otherwise run with Trvaru's
/// authority. Helpers are OS components and always live in
/// `%SystemRoot%\System32`.
fn helper_program(program: &str) -> std::ffi::OsString {
    #[cfg(windows)]
    {
        let system_root = std::env::var_os("SystemRoot")
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| std::ffi::OsString::from(r"C:\Windows"));
        let mut path = std::path::PathBuf::from(system_root);
        path.push("System32");
        path.push(format!("{program}.exe"));
        path.into_os_string()
    }
    #[cfg(not(windows))]
    {
        std::ffi::OsString::from(program)
    }
}

/// Builds a helper-process command that never flashes a console window.
/// The desktop app is a GUI-subsystem binary with no console of its own, so
/// every console-subsystem helper spawn would otherwise surface a visible
/// terminal window that opens and closes per ACL operation.
fn helper_command(program: &str) -> Command {
    let mut command = Command::new(helper_program(program));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // CREATE_NO_WINDOW: suppress the console window for this child.
        command.creation_flags(0x0800_0000);
    }
    command
}

/// Current user's SID in `S-...` string form, resolved once per process
/// from `whoami /user /fo csv /nh` and cached. The SID is immutable for the
/// lifetime of a logon session; re-resolving it on every ACL operation
/// spawned a process per check, which is both slow and visible.
fn current_user_sid() -> Result<String, String> {
    static CACHED_SID: OnceLock<String> = OnceLock::new();
    if let Some(sid) = CACHED_SID.get() {
        return Ok(sid.clone());
    }
    let resolved = resolve_current_user_sid()?;
    let _ = CACHED_SID.set(resolved.clone());
    Ok(resolved)
}

fn resolve_current_user_sid() -> Result<String, String> {
    let output = helper_command("whoami")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .map_err(|e| format!("resolving current user SID: {}", e.kind()))?;
    if !output.status.success() {
        return Err("resolving current user SID: whoami failed".to_owned());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    // CSV shape: `"DOMAIN\user","S-1-5-..."`. The SID is the last field and
    // the only field that must start with `S-`.
    for field in text.trim().rsplit(',') {
        let candidate = field.trim().trim_matches('"').trim();
        if candidate.starts_with("S-")
            && candidate
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Ok(candidate.to_owned());
        }
    }
    Err("resolving current user SID: unparseable whoami output".to_owned())
}

/// Runs `icacls` with an argv array and returns stdout on success. Stderr and
/// exit status are mapped to operator-safe messages; the target path is never
/// echoed back, and `icacls` output is never surfaced (it contains paths and
/// account names).
fn run_icacls(args: &[&str]) -> Result<Vec<u8>, String> {
    let output = helper_command("icacls")
        .args(args)
        .output()
        .map_err(|e| format!("invoking icacls: {}", e.kind()))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err("icacls reported failure".to_owned())
    }
}

/// Builds one unpredictable, collision-proof ACL export path. The atomic
/// sequence makes names unique inside this process even when Windows clock
/// granularity hands two concurrent threads the same timestamp; the random
/// component keeps the sibling name unpredictable across processes in a
/// shared directory. `icacls /save` creates this artifact as a sibling of a
/// protected file, so a predictable timestamp-only name is both a concurrency
/// hazard and an unnecessary pre-planting oracle.
fn acl_export_staging_path(parent: &Path, name: &str) -> Result<std::path::PathBuf, String> {
    static NEXT_EXPORT_SEQUENCE: AtomicU64 = AtomicU64::new(0);

    let mut random_suffix = [0u8; 12];
    getrandom::getrandom(&mut random_suffix)
        .map_err(|_| "randomness failure while creating ACL export name".to_owned())?;
    let sequence = NEXT_EXPORT_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let suffix = crate::shared::serialization::encode_base64url(&random_suffix);
    Ok(parent.join(format!(
        ".{name}.trvaru-acl-{}-{sequence}-{suffix}.tmp",
        std::process::id()
    )))
}

/// Reads the raw SDDL of `path` through `icacls <path> /save <temp>`, then
/// deletes the temp file. The save file is UTF-16 with a short header; only
/// the `D:...` DACL line is returned.
///
/// The export target is a unique sibling derived from the path's *file name*
/// (not `with_extension`, which would collide for sibling files sharing a
/// stem) and is removed unconditionally afterwards.
fn read_dacl_sddl(path: &Path) -> Result<String, String> {
    let path_str = path.to_str().ok_or("path is not valid Unicode")?;
    let parent = path.parent().ok_or("ACL path has no parent directory")?;
    let name = path
        .file_name()
        .ok_or("ACL path has no file name")?
        .to_string_lossy();
    let staging = acl_export_staging_path(parent, name.as_ref())?;
    let staging_str = staging
        .to_str()
        .ok_or("staging path is not valid Unicode")?;
    let _ = std::fs::remove_file(&staging);
    let result = run_icacls(&[path_str, "/save", staging_str]).map(|_| ());
    let bytes = result.and_then(|()| {
        std::fs::read(&staging).map_err(|e| format!("reading ACL export: {}", e.kind()))
    });
    let _ = std::fs::remove_file(&staging);
    let bytes = bytes?;
    // `icacls /save` writes UTF-16LE. Decode manually to avoid a new
    // encoding dependency; a malformed export fails closed.
    if bytes.len() % 2 != 0 || bytes.len() > 65536 {
        return Err("ACL export is malformed".to_owned());
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    let text = String::from_utf16(&units).map_err(|_| "ACL export is malformed".to_owned())?;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("D:") {
            return Ok(trimmed.to_owned());
        }
    }
    Err("ACL export has no DACL".to_owned())
}

/// Splits the top-level parenthesized ACE list of a `D:...` SDDL string.
/// Nested parens are illegal in ACE syntax, so a depth counter suffices.
fn split_aces(dacl: &str) -> Result<Vec<&str>, String> {
    let mut aces = Vec::new();
    let mut depth = 0usize;
    let mut start = None;
    for (index, char) in dacl.char_indices() {
        match char {
            '(' => {
                if depth == 0 {
                    start = Some(index);
                }
                depth += 1;
            }
            ')' => {
                if depth == 0 {
                    return Err("ACL is malformed".to_owned());
                }
                depth -= 1;
                if depth == 0
                    && let Some(begin) = start.take()
                {
                    aces.push(&dacl[begin..=index]);
                }
            }
            _ => {}
        }
    }
    if depth != 0 || start.is_some() {
        return Err("ACL is malformed".to_owned());
    }
    Ok(aces)
}

/// Whether an ACE flags field contains only owner-inheritance propagation
/// bits (`OI` = object inherit, `CI` = container inherit), in any order or
/// combination, and nothing else. The inherited bit (`I`) is never allowed:
/// it would mean the ACE came from a parent object, not an explicit grant.
fn owners_inheritance_bits_only(flags: &str) -> bool {
    if !flags.len().is_multiple_of(2) {
        return false;
    }
    flags
        .as_bytes()
        .chunks(2)
        .all(|pair| pair == b"CI" || pair == b"OI")
}

/// Whether an ACE SID denotes the owner. SDDL renderings differ by source:
/// `whoami /user` always returns the numeric SID, while `icacls /save`
/// renders the built-in Administrator account (RID 500) as the alias `LA`.
/// The two forms name the same account, so `LA` matches exactly a numeric
/// owner SID ending in `-500` — and nothing else. (Observed on GitHub
/// Windows runners: DACL `D:PAI(A;;FA;;;LA)` for user `S-1-5-21-...-500`.)
fn sid_matches_owner(ace_sid: &str, owner_sid: &str) -> bool {
    ace_sid.eq_ignore_ascii_case(owner_sid)
        || (ace_sid.eq_ignore_ascii_case("LA") && owner_sid.ends_with("-500"))
        || (owner_sid.eq_ignore_ascii_case("LA") && ace_sid.ends_with("-500"))
}

/// Whether the DACL grants full control to exactly `sid` and nobody else:
/// `D:` with the protected flag (`P`), one ACE, allow-only (`A`), full
/// access (`FA`), naming `sid` case-insensitively. Any deny ACE, any second
/// allow ACE, inherited-only shapes, or unparseable text fail closed.
pub(crate) fn is_owner_only_dacl(dacl: &str, sid: &str) -> bool {
    let Some(flags) = dacl.strip_prefix("D:") else {
        return false;
    };
    let flag_end = flags.find('(').unwrap_or(flags.len());
    if !flags[..flag_end].contains('P') {
        return false;
    }
    let Ok(aces) = split_aces(dacl) else {
        return false;
    };
    if aces.len() != 1 {
        return false;
    }
    let ace = aces[0];
    // ACE shape: (type;flags;rights;guid1;guid2;sid).
    let inner = ace.trim_matches(|c| c == '(' || c == ')');
    let fields: Vec<&str> = inner.split(';').collect();
    if fields.len() != 6 {
        return false;
    }
    // Reject inherited (ID/IH), object/callback, and audit ACEs: only an
    // explicit, simple allow ACE with full access and no GUID scopes is the
    // owner-only shape. Inheritance *propagation* bits (OI/CI) are accepted
    // because elevated `icacls /grant` writes them on directories
    // (`(A;OICI;FA;;;SID)`); they propagate the owner's own ACE to children
    // and grant nobody else anything. The inherited bit (I) and every other
    // flag remain rejected, and empty GUID fields are still required so a
    // crafted SDDL cannot smuggle rights.
    fields[0] == "A"
        && owners_inheritance_bits_only(fields[1])
        && fields[2].eq_ignore_ascii_case("FA")
        && fields[3].is_empty()
        && fields[4].is_empty()
        && sid_matches_owner(fields[5].trim(), sid)
}

/// Whether `path` is owner-only protected right now. Any I/O, parse, or
/// identity failure returns `false`; callers map that to `Unsafe`.
pub(crate) fn is_owner_only(path: &Path) -> bool {
    let Ok(sid) = current_user_sid() else {
        return false;
    };
    let Ok(dacl) = read_dacl_sddl(path) else {
        return false;
    };
    is_owner_only_dacl(&dacl, &sid)
}

/// Applies the owner-only DACL to `path`: disables inheritance (removing all
/// inherited entries) and grants full control to exactly the current user
/// SID. Verified by re-reading the DACL afterwards; a hardening call that
/// does not observe its own effect fails.
///
/// `icacls /inheritance:r /grant:r` does not reliably remove explicit
/// non-inherited entries added by the OS (notably `SYSTEM` full control and
/// the per-logon-session `S-1-5-5-*` read/execute ACE the sandbox attaches to
/// new files). After the grant, any residual ACE whose SID is not the owner
/// is removed by explicit SID, then the DACL is re-read until it is exactly
/// owner-only.
pub(crate) fn harden_owner_only(path: &Path) -> Result<(), String> {
    let sid = current_user_sid()?;
    let path_str = path.to_str().ok_or("path is not valid Unicode")?;
    let grant = format!("*{sid}:F");
    run_icacls(&[path_str, "/inheritance:r", "/grant:r", grant.as_str()])?;
    // Convergence loop: each pass re-reads the live DACL, removes every
    // residual non-owner ACE by SID *and* by the rights-mask form, then
    // re-grants the owner entry in case a removal pass disturbed it. The
    // loop exits only on an observed owner-only DACL; anything else after
    // the bound fails closed with the residual shape named (counts only,
    // never paths or account names).
    for _ in 0..8 {
        let dacl = read_dacl_sddl(path)?;
        if is_owner_only_dacl(&dacl, &sid) {
            return Ok(());
        }
        remove_residual_aces(path_str, &residual_sids(&dacl, &sid));
        run_icacls(&[path_str, "/grant:r", grant.as_str()])?;
    }
    let dacl = read_dacl_sddl(path)?;
    if is_owner_only_dacl(&dacl, &sid) {
        Ok(())
    } else {
        let residuals = residual_sids(&dacl, &sid).len();
        Err(format!(
            "hardening did not produce an owner-only DACL ({residuals} residual ACE(s) remain)"
        ))
    }
}

/// Removes every residual non-owner ACE by SID. Removal failures are not
/// fatal per call: the caller re-reads the DACL, re-grants the owner entry,
/// and either observes owner-only or reports the residual count.
fn remove_residual_aces(path_str: &str, residuals: &[String]) {
    for residual in residuals {
        let target = format!("*{residual}");
        let _ = run_icacls(&[path_str, "/remove", target.as_str()]);
    }
}

/// SIDs named by the DACL that are not `owner`: removal candidates. Entries
/// use either `S-...` SID form or well-known SDDL aliases (`SY` for Local
/// System, `BA` for Built-in Administrators, ...); both are returned
/// verbatim as `icacls /remove` targets.
fn residual_sids(dacl: &str, owner: &str) -> Vec<String> {
    const KNOWN_ALIASES: &[&str] = &[
        "SY", "BA", "AU", "BU", "IU", "NU", "SU", "ED", "AN", "WD", "RC", "OW", "PS", "CO", "LA",
    ];
    let mut out = Vec::new();
    let Ok(aces) = split_aces(dacl) else {
        return out;
    };
    for ace in aces {
        let inner = ace.trim_matches(|c| c == '(' || c == ')');
        let fields: Vec<&str> = inner.split(';').collect();
        if fields.len() != 6 {
            continue;
        }
        let sid = fields[5].trim();
        if sid_matches_owner(sid, owner) || sid.is_empty() {
            continue;
        }
        let known = sid.starts_with("S-") || KNOWN_ALIASES.contains(&sid);
        if known && !out.iter().any(|s| s == sid) {
            out.push(sid.to_owned());
        }
    }
    out
}

/// Whether `path` names a symlink, mount point, or other reparse point.
/// `std` symlink metadata reports reparse points through the readonly flag
/// combination, but the stable signal is the `FILE_ATTRIBUTE_REPARSE_POINT`
/// bit (`0x400`).
pub(crate) fn is_reparse_point(metadata: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt as _;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

/// Hard-link count from `GetFileInformationByHandle` through the safe
/// `winapi-util` wrapper. The count is a TOCTOU observation, not a stable
/// identity: callers must treat it as a hardening signal alongside the DACL
/// check, never as a same-object proof. Returns `None` when the count cannot
/// be determined; callers fail closed.
pub(crate) fn hard_link_count(path: &Path) -> Option<usize> {
    // Stable `std` does not expose `Metadata::number_of_links` on Windows
    // (`windows_by_handle`, rust#63010). Opening the object directly also
    // avoids `fsutil`'s legacy 260-character command-line path boundary, so
    // verbatim long paths are validated by the same rule as ordinary paths.
    let file = std::fs::File::open(path).ok()?;
    let information = winapi_util::file::information(&file).ok()?;
    usize::try_from(information.number_of_links()).ok()
}

/// Whether the current process is still alive, by process id. Used for
/// stale-lock adoption: `tasklist /FI "PID eq N"` lists exactly one data row
/// for a live pid. Unknown output fails closed to alive (never adopt).
pub(crate) fn pid_is_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let filter = format!("PID eq {pid}");
    let Ok(output) = helper_command("tasklist")
        .args(["/FI", filter.as_str(), "/FO", "CSV", "/NH"])
        .output()
    else {
        return true;
    };
    if !output.status.success() {
        return true;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let pid_text = pid.to_string();
    text.lines().any(|line| {
        let line = line.trim();
        // CSV row: "Image Name","PID","Session Name","Session#","Mem Usage".
        line.split(',')
            .nth(1)
            .is_some_and(|field| field.trim().trim_matches('"') == pid_text)
    })
}

#[cfg(test)]
pub(crate) fn harden_test_dir_for_windows(dir: &Path) {
    #[cfg(windows)]
    {
        harden_owner_only(dir).expect("harden test dir");
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
    }
}

#[cfg(test)]
mod tests {
    use super::{is_owner_only_dacl, residual_sids};

    #[cfg(windows)]
    #[test]
    fn helper_programs_resolve_to_existing_system_binaries() {
        for program in ["whoami", "icacls", "tasklist"] {
            let resolved = super::helper_program(program);
            let path = std::path::Path::new(&resolved);
            assert!(path.is_absolute(), "{program} must resolve absolutely");
            assert!(path.is_file(), "{program} must exist at {}", path.display());
        }
    }

    #[test]
    fn canonical_owner_only_dacl_is_accepted() {
        assert!(is_owner_only_dacl(
            "D:PAI(A;;FA;;;S-1-5-21-1-2-3-1001)",
            "S-1-5-21-1-2-3-1001"
        ));
    }

    #[test]
    fn inherited_or_multi_ace_dacls_are_rejected() {
        // Missing the protected flag: inheritance still active.
        assert!(!is_owner_only_dacl(
            "D:AI(A;;FA;;;S-1-5-21-1-2-3-1001)",
            "S-1-5-21-1-2-3-1001"
        ));
        // Second ACE for anyone else.
        assert!(!is_owner_only_dacl(
            "D:PAI(A;;FA;;;S-1-5-21-1-2-3-1001)(A;;FR;;;SY)",
            "S-1-5-21-1-2-3-1001"
        ));
        // Deny ACE.
        assert!(!is_owner_only_dacl(
            "D:PAI(D;;FA;;;S-1-5-21-9-9-9-1002)",
            "S-1-5-21-1-2-3-1001"
        ));
        // Read-only grant is not full control.
        assert!(!is_owner_only_dacl(
            "D:PAI(A;;FR;;;S-1-5-21-1-2-3-1001)",
            "S-1-5-21-1-2-3-1001"
        ));
        // Wrong SID.
        assert!(!is_owner_only_dacl(
            "D:PAI(A;;FA;;;S-1-5-21-1-2-3-1001)",
            "S-1-5-21-1-2-3-1002"
        ));
        // Malformed.
        assert!(!is_owner_only_dacl("not-a-dacl", "S-1-5-21-1-2-3-1001"));
        // `icacls /save` renders the built-in Administrator (RID 500) as the
        // alias `LA`; it must match the numeric whoami SID (GitHub runners).
        assert!(is_owner_only_dacl(
            "D:PAI(A;;FA;;;LA)",
            "S-1-5-21-305700462-3032579219-2959144209-500"
        ));
        assert!(!is_owner_only_dacl(
            "D:PAI(A;;FA;;;LA)",
            "S-1-5-21-1-2-3-1001"
        ));
        // Directory ACE with propagation bits.
        assert!(is_owner_only_dacl(
            "D:P(A;OICI;FA;;;S-1-5-21-1-2-3-1001)",
            "S-1-5-21-1-2-3-1001"
        ));
        // Inherited bit is never owner-only.
        assert!(!is_owner_only_dacl(
            "D:PAI(A;ID;FA;;;S-1-5-21-1-2-3-1001)",
            "S-1-5-21-1-2-3-1001"
        ));
    }

    #[cfg(windows)]
    #[test]
    fn acl_export_staging_names_are_unique_across_parallel_threads() {
        use std::collections::HashSet;
        use std::sync::{Arc, Barrier, Mutex};

        const THREADS: usize = 8;
        const ROUNDS: usize = 200;
        let parent = std::path::Path::new("acl-export-name-shape-only");
        let barrier = Arc::new(Barrier::new(THREADS));
        let seen = Arc::new(Mutex::new(HashSet::new()));
        let mut workers = Vec::new();
        for _ in 0..THREADS {
            let barrier = barrier.clone();
            let seen = seen.clone();
            workers.push(std::thread::spawn(move || {
                for _ in 0..ROUNDS {
                    barrier.wait();
                    let path = super::acl_export_staging_path(parent, "trvaru.vault")
                        .expect("ACL export staging name");
                    let name = path
                        .file_name()
                        .expect("staging file name")
                        .to_string_lossy()
                        .into_owned();
                    assert!(
                        seen.lock().expect("seen names").insert(name),
                        "ACL export staging names must never repeat across concurrent threads"
                    );
                    barrier.wait();
                }
            }));
        }
        for worker in workers {
            worker.join().expect("ACL staging name worker");
        }
        assert_eq!(
            seen.lock().expect("seen names").len(),
            THREADS * ROUNDS,
            "every generated staging name must be distinct"
        );
    }

    #[test]
    fn residual_sids_lists_non_owner_sids() {
        assert_eq!(
            residual_sids(
                "D:PAI(A;;FA;;;S-1-5-21-1-2-3-1001)(A;;FA;;;SY)(A;;0x1200a9;;;S-1-5-5-0-538454)",
                "S-1-5-21-1-2-3-1001",
            ),
            vec!["SY".to_owned(), "S-1-5-5-0-538454".to_owned()]
        );
        assert_eq!(
            residual_sids("D:PAI(A;;FA;;;S-1-5-21-1-2-3-1001)", "S-1-5-21-1-2-3-1001"),
            Vec::<String>::new()
        );
    }
}
