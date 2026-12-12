#![no_main]

use libfuzzer_sys::fuzz_target;
use trvaru::config::project::parse_project_config_bytes_for_fuzz;

// Exercises the real strict project-config parser through the crate-private
// byte-level helper exposed only under the root package's `fuzzing` feature
// (enabled by this crate's dependency on trvaru). Both JSON and YAML-subset
// branches are covered by splitting the input on a leading tag byte.
// The invariant: arbitrary bytes never panic, and a successful parse
// re-renders without panicking (discovery output stays well-formed).
fuzz_target!(|data: &[u8]| {
    if data.is_empty() {
        return;
    }
    let is_json = data[0] % 2 == 0;
    let bytes = &data[1..];
    if let Ok(config) = parse_project_config_bytes_for_fuzz(is_json, bytes) {
        let _ = format!("{config:?}");
    }
});
