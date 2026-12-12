#![no_main]

use libfuzzer_sys::fuzz_target;
use trvaru::security::redaction::{SECRET_MASK, bounded_argv_preview};

fuzz_target!(|data: &[u8]| {
    // Redaction must never panic, leak control characters into previews, or
    // exceed its bounds, whatever text it is given.
    let text = String::from_utf8_lossy(data).into_owned();
    let policy = trvaru::security::redaction::RedactionPolicy::default();
    assert_eq!(policy.mask(), SECRET_MASK);

    let argv = vec![text];
    for maximum_entries in [0_usize, 1, 4] {
        for maximum_chars in [0_usize, 1, 4, 64] {
            let preview = bounded_argv_preview(&argv, maximum_entries, maximum_chars);
            assert!(preview.len() <= maximum_entries);
            for entry in &preview {
                assert!(
                    !entry.chars().any(char::is_control),
                    "preview leaked a control character: {entry:?}"
                );
                // Bounded to maximum_chars visible chars plus the "..." marker.
                assert!(entry.chars().count() <= maximum_chars + 3);
            }
        }
    }
});
