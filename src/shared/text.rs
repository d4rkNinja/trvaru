//! Business-independent text sanitization helpers.

/// Whether a character can reorder or hide terminal text without being a
/// C0/C1 control: bidi embeddings, overrides and isolates, directional marks,
/// and Unicode line/paragraph separators.
fn is_terminal_format_control(character: char) -> bool {
    matches!(
        u32::from(character),
        0x061c | 0x200e | 0x200f | 0x2028 | 0x2029 | 0x202a..=0x202e | 0x2066..=0x2069
    )
}

/// Replaces terminal control characters with escaped forms.
///
/// C0 controls other than newline, DEL, C1 controls, and bidi format controls
/// are never emitted directly. This prevents command names, paths, labels,
/// and errors from smuggling terminal control sequences or direction
/// overrides into human output. Zero-width joiners are preserved because they
/// are legitimate emoji sequence components.
#[must_use]
pub fn sanitize_control_text(value: &str) -> String {
    use std::fmt::Write as _;
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        let code = u32::from(character);
        if code < 0x20 && character != '\n'
            || (0x7f..=0x9f).contains(&code)
            || is_terminal_format_control(character)
        {
            let _ = write!(output, "\\u{code:04x}");
        } else {
            output.push(character);
        }
    }
    output
}

/// Sanitizes untrusted text for interpolation into one output line.
///
/// Newline is valid multiline text in some domain values, but it is still a
/// terminal control boundary when a renderer prints a label/value pair. The
/// single-line form escapes it explicitly so stored metadata cannot forge
/// additional output lines.
#[must_use]
pub fn sanitize_control_text_single_line(value: &str) -> String {
    sanitize_control_text(value).replace('\n', "\\u000a")
}

/// Matches a user-supplied filter pattern against a value.
///
/// A pattern containing `*` or `?` is matched as a glob: `*` matches any
/// sequence (including none) and `?` matches exactly one character. Any other
/// pattern keeps the historical substring behavior. Unless `case_sensitive`
/// is set, both sides are folded with Unicode lowercase, so accented queries
/// match regardless of the case the user typed (for example `écl`, `ÉCL`, and
/// `Éclair` coincide). ASCII-only folding would leave `É` uppercase in the
/// value while folding a lowercase query to `é`, making search depend on
/// the case the user happened to type.
#[must_use]
pub fn matches_user_pattern(value: &str, pattern: &str, case_sensitive: bool) -> bool {
    let (value, pattern) = if case_sensitive {
        (value.to_owned(), pattern.to_owned())
    } else {
        (value.to_lowercase(), pattern.to_lowercase())
    };
    if !pattern.contains(['*', '?']) {
        return value.contains(&pattern);
    }
    let value = value.chars().collect::<Vec<_>>();
    let pattern = pattern.chars().collect::<Vec<_>>();
    glob_match(&value, &pattern)
}

/// Builds a comparison key for case-insensitive search.
///
/// Canonically equivalent spellings (a precomposed accent versus a base
/// character plus combining marks) must compare equal, so compatibility
/// normalization runs after Unicode lowercase. This key is for matching only:
/// stored display text and identifier equality are never replaced by it.
#[must_use]
pub fn normalized_search_key(value: &str) -> String {
    use unicode_normalization::UnicodeNormalization as _;
    value.to_lowercase().nfkc().collect()
}

/// Iterative glob match with backtracking to the most recent `*`.
///
/// The algorithm keeps one backtrack point, so it is linear in the value length
/// for each star and never recurses; adversarial patterns cannot overflow the
/// stack.
fn glob_match(value: &[char], pattern: &[char]) -> bool {
    let (mut value_index, mut pattern_index) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut star_value = 0usize;
    while value_index < value.len() {
        match pattern.get(pattern_index) {
            Some('*') => {
                star = Some(pattern_index);
                star_value = value_index;
                pattern_index += 1;
            }
            Some(&expected) if expected == '?' || expected == value[value_index] => {
                value_index += 1;
                pattern_index += 1;
            }
            _ => match star {
                Some(star_index) => {
                    pattern_index = star_index + 1;
                    star_value += 1;
                    value_index = star_value;
                }
                None => return false,
            },
        }
    }
    while pattern.get(pattern_index) == Some(&'*') {
        pattern_index += 1;
    }
    pattern_index == pattern.len()
}

#[cfg(test)]
mod tests {
    use super::{
        matches_user_pattern, normalized_search_key, sanitize_control_text,
        sanitize_control_text_single_line,
    };

    #[test]
    fn plain_patterns_keep_substring_matching() {
        assert!(matches_user_pattern("Burst-Prod", "Burst", false));
        assert!(matches_user_pattern("burst-prod", "BURST", false));
        assert!(matches_user_pattern("Burst-Prod", "Prod", true));
        assert!(!matches_user_pattern("Burst-Prod", "prod", true));
    }

    #[test]
    fn star_patterns_match_like_a_glob() {
        assert!(matches_user_pattern("Burst-Prod", "Burst-*", false));
        assert!(matches_user_pattern("Burst-Prod", "burst-*", false));
        assert!(matches_user_pattern("Burst-Prod", "*-Prod", false));
        assert!(matches_user_pattern("Burst-Prod", "*urst*", false));
        assert!(matches_user_pattern("Burst-Prod", "Burst-*", true));
        assert!(!matches_user_pattern("Burst-Prod", "burst-*", true));
        assert!(matches_user_pattern("anything", "*", false));
    }

    #[test]
    fn question_mark_matches_exactly_one_character() {
        assert!(matches_user_pattern("db-1", "db-?", false));
        assert!(!matches_user_pattern("db-12", "db-?", false));
        assert!(matches_user_pattern("db-12", "db-??", false));
        // Character-aware, not byte-aware, for non-ASCII names.
        assert!(matches_user_pattern("café-1", "caf?-1", false));
        assert!(!matches_user_pattern("café-1", "caf-?", false));
    }

    #[test]
    fn accented_names_match_case_insensitively_in_both_directions() {
        // Reported asymmetry: "Éclair QA" matched query "ÉCL" but not "écl"
        // under ASCII-only folding (É stayed uppercase in the value while
        // the query folded to é). Unicode folding on both sides makes the
        // typed case irrelevant.
        for query in ["écl", "ÉCL", "Écl", "éCL", "ÉCLAIR", "éclair qa"] {
            assert!(
                matches_user_pattern("Éclair QA", query, false),
                "query {query:?} must match Éclair QA case-insensitively"
            );
        }
        // Glob patterns fold the same way, and case-sensitive mode stays
        // exact for accented text.
        assert!(matches_user_pattern("Éclair QA", "écl*", false));
        assert!(matches_user_pattern("Éclair QA", "É*QA", false));
        assert!(matches_user_pattern("Éclair QA", "Écl", true));
        assert!(!matches_user_pattern("Éclair QA", "écl", true));
        assert!(!matches_user_pattern("Éclair QA", "écl*", true));
    }

    #[test]
    fn search_keys_treat_canonically_equivalent_text_as_equal() {
        let composed = "Café Résumé QA";
        let decomposed = "Cafe\u{301} Re\u{301}sume\u{301} QA";
        assert_eq!(
            normalized_search_key(composed),
            normalized_search_key(decomposed)
        );
        assert_eq!(
            normalized_search_key(composed),
            normalized_search_key("CAFÉ RÉSUMÉ QA")
        );
        assert!(normalized_search_key(composed).contains(&normalized_search_key("café")));
        // Canonical equivalence never strips accents.
        assert_ne!(
            normalized_search_key(composed),
            normalized_search_key("Cafe Resume QA")
        );
    }

    #[test]
    fn mixed_case_ascii_still_matches_case_insensitively() {
        for query in ["burst", "BURST", "BuRsT", "PROD", "prod"] {
            assert!(matches_user_pattern("Burst-Prod", query, false));
        }
        assert!(matches_user_pattern("Burst-Prod", "bUrSt-*", false));
        assert!(!matches_user_pattern("Burst-Prod", "burst", true));
    }

    #[test]
    fn pathological_star_patterns_terminate() {
        let value = "a".repeat(512);
        let failing = format!("{}b", "*a".repeat(64));
        assert!(!matches_user_pattern(&value, &failing, false));
        assert!(matches_user_pattern(&value, &"*".repeat(64), false));
    }

    #[test]
    fn sanitizes_control_sequences() {
        assert_eq!(
            sanitize_control_text("a\u{1b}\u{7f}\u{9b}"),
            "a\\u001b\\u007f\\u009b"
        );
    }

    #[test]
    fn preserves_newline_and_printable_text() {
        assert_eq!(sanitize_control_text("ok\nnext"), "ok\nnext");
    }

    #[test]
    fn escapes_bidi_format_controls_but_preserves_emoji_joiners() {
        assert_eq!(
            sanitize_control_text("invoice\u{202e}fdp.exe"),
            "invoice\\u202efdp.exe"
        );
        assert_eq!(
            sanitize_control_text("\u{2066}a\u{2069}\u{200f}"),
            "\\u2066a\\u2069\\u200f"
        );
        // Legitimate emoji sequences must not become unreadable escapes.
        assert_eq!(
            sanitize_control_text("\u{1f469}\u{200d}\u{1f4bb}"),
            "\u{1f469}\u{200d}\u{1f4bb}"
        );
    }

    #[test]
    fn single_line_sanitization_escapes_newline() {
        assert_eq!(
            sanitize_control_text_single_line("ok\nnext\u{1b}"),
            "ok\\u000anext\\u001b"
        );
    }
}
