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

#[cfg(test)]
mod tests {
    use super::{sanitize_control_text, sanitize_control_text_single_line};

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
