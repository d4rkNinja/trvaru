//! Strict dotenv parsing with multiline quoted values and conservative unsafe-input rejection.

use std::collections::{BTreeMap, BTreeSet};

use crate::modules::project::model::{
    MAX_DOTENV_ENTRIES, MAX_ENV_VALUE_BYTES, valid_environment_variable_name,
};

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub(crate) enum DotenvParseError {
    #[error("dotenv input exceeds the 1 MiB bound")]
    TooLarge,
    #[error("dotenv input is not valid UTF-8")]
    InvalidUtf8,
    #[error("line {line}: invalid variable name")]
    InvalidName { line: usize },
    #[error("line {line}: malformed assignment")]
    MalformedAssignment { line: usize },
    #[error("line {line}: unterminated quoted value")]
    UnterminatedQuote { line: usize },
    #[error("line {line}: unsupported interpolation")]
    UnsupportedInterpolation { line: usize },
    #[error("duplicate variable `{name}`")]
    Duplicate { name: String },
    #[error("dotenv file exceeds the 10000-entry input bound")]
    TooManyVariables,
    #[error("line {line}: value exceeds the per-variable bound or contains NUL")]
    InvalidValue { line: usize },
}

fn strip_inline_comment(raw: &str) -> &str {
    let mut escaped = false;
    let mut previous_whitespace = true;
    for (index, character) in raw.char_indices() {
        if character == '#' && previous_whitespace && !escaped {
            return &raw[..index];
        }
        previous_whitespace = character.is_whitespace();
        escaped = character == '\\' && !escaped;
        if character != '\\' {
            escaped = false;
        }
    }
    raw
}

fn parse_double_quoted(
    lines: &[&str],
    index: &mut usize,
    initial: &str,
) -> Result<(String, usize), DotenvParseError> {
    let start_line = *index + 1;
    let mut text = initial.to_owned();
    let mut output = String::new();
    loop {
        let chars = text.char_indices().collect::<Vec<_>>();
        let mut cursor = 0;
        while cursor < chars.len() {
            let (_, character) = chars[cursor];
            if character == '"' {
                let trailing = chars
                    .get(cursor + 1)
                    .map_or("", |_| &text[chars[cursor + 1].0..]);
                if strip_inline_comment(trailing).trim().is_empty() {
                    return Ok((output, *index));
                }
                return Err(DotenvParseError::MalformedAssignment { line: start_line });
            }
            if character == '\\' {
                cursor += 1;
                let Some((_, escaped)) = chars.get(cursor).copied() else {
                    output.push('\\');
                    break;
                };
                output.push(match escaped {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    '\\' => '\\',
                    '"' => '"',
                    '$' => '$',
                    other => other,
                });
            } else {
                output.push(character);
            }
            cursor += 1;
        }
        *index += 1;
        let Some(next) = lines.get(*index) else {
            return Err(DotenvParseError::UnterminatedQuote { line: start_line });
        };
        output.push('\n');
        (*next).clone_into(&mut text);
    }
}

fn parse_single_quoted(
    lines: &[&str],
    index: &mut usize,
    initial: &str,
) -> Result<(String, usize), DotenvParseError> {
    let start_line = *index + 1;
    let mut text = initial.to_owned();
    let mut output = String::new();
    loop {
        if let Some(position) = text.find('\'') {
            output.push_str(&text[..position]);
            let trailing = &text[position + 1..];
            if strip_inline_comment(trailing).trim().is_empty() {
                return Ok((output, *index));
            }
            return Err(DotenvParseError::MalformedAssignment { line: start_line });
        }
        output.push_str(&text);
        *index += 1;
        let Some(next) = lines.get(*index) else {
            return Err(DotenvParseError::UnterminatedQuote { line: start_line });
        };
        output.push('\n');
        (*next).clone_into(&mut text);
    }
}

/// Parses one bounded dotenv document. Values are never interpolated and never
/// executed. `export` prefixes are accepted as syntax, not authority.
pub(crate) fn parse_dotenv(input: &[u8]) -> Result<BTreeMap<String, String>, DotenvParseError> {
    if input.len() > MAX_ENV_VALUE_BYTES {
        return Err(DotenvParseError::TooLarge);
    }
    let text = std::str::from_utf8(input).map_err(|_| DotenvParseError::InvalidUtf8)?;
    // Editor-saved UTF-8 files may carry a byte-order mark (U+FEFF). Strip
    // exactly one leading BOM so it cannot poison the first variable name;
    // a BOM anywhere else still fails closed on its own line.
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let lines = text.lines().collect::<Vec<_>>();
    let mut output = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut index = 0;
    while index < lines.len() {
        let original = lines[index];
        let line_number = index + 1;
        let trimmed = original.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            index += 1;
            continue;
        }
        let content = trimmed
            .strip_prefix("export ")
            .map_or(trimmed, |rest| rest.trim_start());
        let Some(equal) = content.find('=') else {
            return Err(DotenvParseError::MalformedAssignment { line: line_number });
        };
        let name = content[..equal].trim();
        if !valid_environment_variable_name(name) {
            return Err(DotenvParseError::InvalidName { line: line_number });
        }
        if !seen.insert(name.to_ascii_lowercase()) {
            return Err(DotenvParseError::Duplicate {
                name: name.to_owned(),
            });
        }
        let remainder = content[equal + 1..].trim_start();
        let value = if let Some(rest) = remainder.strip_prefix('"') {
            parse_double_quoted(&lines, &mut index, rest)?.0
        } else if let Some(rest) = remainder.strip_prefix('\'') {
            parse_single_quoted(&lines, &mut index, rest)?.0
        } else {
            strip_inline_comment(remainder).trim_end().to_owned()
        };
        if value.len() > MAX_ENV_VALUE_BYTES || value.contains('\0') {
            return Err(DotenvParseError::InvalidValue { line: line_number });
        }
        if value.contains("${") || value.contains("$(") {
            return Err(DotenvParseError::UnsupportedInterpolation { line: line_number });
        }
        output.insert(name.to_owned(), value);
        index += 1;
        if output.len() > MAX_DOTENV_ENTRIES {
            return Err(DotenvParseError::TooManyVariables);
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::{DotenvParseError, parse_dotenv};

    #[test]
    fn multiline_and_comments_parse_without_interpolation() {
        let parsed =
            parse_dotenv(b"# hi\nA=one # trailing\nexport B='x\ny'\nC=\"line\\nnext\"\nEMPTY=\n")
                .unwrap();
        assert_eq!(parsed["A"], "one");
        assert_eq!(parsed["B"], "x\ny");
        assert_eq!(parsed["C"], "line\nnext");
        assert_eq!(parsed["EMPTY"], "");
    }

    #[test]
    fn destination_cap_is_not_a_parse_bound_but_the_input_bound_is() {
        // 1,001 entries parse fine: the 1,000-variable destination cap is
        // evaluated later, against the selected subset, so a small
        // selection from an oversized file stays importable.
        let over_destination = (0..1001)
            .map(|index| format!("VAR_{index:04}=value-{index}"))
            .collect::<Vec<_>>()
            .join("\n");
        let parsed = parse_dotenv(over_destination.as_bytes()).expect("1001 entries parse");
        assert_eq!(parsed.len(), 1001);

        // The independent input-file safety bound still fails closed with
        // its numeric limit stated.
        let over_input = (0..10_001)
            .map(|index| format!("VAR_{index:05}=value-{index}"))
            .collect::<Vec<_>>()
            .join("\n");
        let error = parse_dotenv(over_input.as_bytes()).expect_err("input bound must fail");
        assert_eq!(
            error.to_string(),
            "dotenv file exceeds the 10000-entry input bound"
        );
    }

    #[test]
    fn leading_utf8_bom_is_stripped_for_lf_and_crlf() {
        // Editor-saved UTF-8 files (commonly from Windows tools) may start
        // with EF BB BF. Without stripping, U+FEFF becomes part of the
        // first variable name and import fails on line 1 even though the
        // content is otherwise identical to a working file.
        let lf = parse_dotenv(b"\xEF\xBB\xBFA=one\nB=two\n").expect("LF BOM fixture parses");
        assert_eq!(lf["A"], "one");
        assert_eq!(lf["B"], "two");

        let crlf =
            parse_dotenv(b"\xEF\xBB\xBFA=one\r\nB=two\r\n").expect("CRLF BOM fixture parses");
        assert_eq!(crlf["A"], "one");
        assert_eq!(crlf["B"], "two");

        // A BOM-only document is an empty, valid import rather than a
        // line-one name error.
        let only_bom = parse_dotenv(b"\xEF\xBB\xBF").expect("BOM-only document parses empty");
        assert!(only_bom.is_empty());

        // Only the leading BOM is stripped: a BOM before a later variable
        // still fails closed as an invalid name on its own line.
        assert!(matches!(
            parse_dotenv(b"A=one\n\xEF\xBB\xBFB=two"),
            Err(DotenvParseError::InvalidName { line: 2 })
        ));
    }

    #[test]
    fn interpolation_and_duplicates_fail_closed() {
        assert!(matches!(
            parse_dotenv(b"A=${B}"),
            Err(DotenvParseError::UnsupportedInterpolation { .. })
        ));
        assert!(matches!(
            parse_dotenv(b"A=1\na=2"),
            Err(DotenvParseError::Duplicate { .. })
        ));
    }
}
