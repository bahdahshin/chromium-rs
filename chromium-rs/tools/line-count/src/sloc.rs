//! Counts source lines: lines with something other than whitespace or comments.

enum State {
    Code,
    LineComment,
    BlockComment,
    /// Inside a string or character literal ended by this quote.
    Quoted(u8),
    /// Inside a raw string ended by these bytes.
    Raw(Vec<u8>),
}

/// Counts the lines of `source` that contain code.
///
/// This is a lexer, not a preprocessor: code disabled with `#if 0` counts.
/// Blank lines inside raw strings do not count.
pub fn count(source: &[u8]) -> u64 {
    let mut state = State::Code;
    let mut lines = 0;
    let mut has_code = false;
    let mut i = 0;

    while i < source.len() {
        let byte = source[i];
        if byte == b'\n' {
            lines += u64::from(has_code);
            has_code = false;
            // An unmatched quote (such as an apostrophe in `#error`) must not
            // swallow the rest of the file.
            if matches!(state, State::LineComment | State::Quoted(_)) {
                state = State::Code;
            }
            i += 1;
            continue;
        }

        // A backslash-newline continues comments and literals.
        let continuation = match &source[i..] {
            [b'\\', b'\n', ..] => 2,
            [b'\\', b'\r', b'\n', ..] => 3,
            _ => 0,
        };
        if continuation > 0 && !matches!(state, State::Raw(_)) {
            has_code |= matches!(state, State::Code | State::Quoted(_));
            lines += u64::from(has_code);
            has_code = false;
            i += continuation;
            continue;
        }

        match &state {
            State::Code => match &source[i..] {
                [b'/', b'/', ..] => {
                    state = State::LineComment;
                    i += 2;
                    continue;
                }
                [b'/', b'*', ..] => {
                    state = State::BlockComment;
                    i += 2;
                    continue;
                }
                [b'"', ..] => {
                    has_code = true;
                    state = match raw_terminator(source, i) {
                        Some(terminator) => State::Raw(terminator),
                        None => State::Quoted(b'"'),
                    };
                }
                [b'\'', ..] => {
                    has_code = true;
                    if !is_digit_separator(source, i) {
                        state = State::Quoted(b'\'');
                    }
                }
                _ => has_code |= !byte.is_ascii_whitespace(),
            },
            State::LineComment => {}
            State::BlockComment => {
                if source[i..].starts_with(b"*/") {
                    state = State::Code;
                    i += 2;
                    continue;
                }
            }
            State::Quoted(quote) => {
                has_code |= !byte.is_ascii_whitespace();
                if byte == b'\\' {
                    i += 2;
                    continue;
                }
                if byte == *quote {
                    state = State::Code;
                }
            }
            State::Raw(terminator) => {
                has_code |= !byte.is_ascii_whitespace();
                if source[i..].starts_with(terminator) {
                    i += terminator.len();
                    state = State::Code;
                    continue;
                }
            }
        }
        i += 1;
    }
    lines + u64::from(has_code)
}

/// The identifier or number that ends just before `end`.
fn preceding_word(source: &[u8], end: usize) -> &[u8] {
    let start = source[..end]
        .iter()
        .rposition(|b| !(b.is_ascii_alphanumeric() || matches!(b, b'_' | b'\'')))
        .map_or(0, |p| p + 1);
    &source[start..end]
}

/// If the quote at `quote` opens a raw string, returns what closes it.
fn raw_terminator(source: &[u8], quote: usize) -> Option<Vec<u8>> {
    if !matches!(
        preceding_word(source, quote),
        b"R" | b"LR" | b"uR" | b"UR" | b"u8R"
    ) {
        return None;
    }
    // The standard limits delimiters to 16 characters.
    let rest = &source[quote + 1..];
    let length = rest.iter().take(17).position(|&b| b == b'(')?;
    let mut terminator = vec![b')'];
    terminator.extend_from_slice(&rest[..length]);
    terminator.push(b'"');
    Some(terminator)
}

/// Whether the apostrophe at `quote` separates digits, as in `1'000`.
fn is_digit_separator(source: &[u8], quote: usize) -> bool {
    preceding_word(source, quote)
        .first()
        .is_some_and(u8::is_ascii_digit)
}

#[cfg(test)]
mod tests {
    use super::count;

    #[track_caller]
    fn check(source: &str, expected: u64) {
        assert_eq!(count(source.as_bytes()), expected, "{source}");
        let crlf = source.replace('\n', "\r\n");
        assert_eq!(count(crlf.as_bytes()), expected, "with CRLF: {source}");
    }

    #[test]
    fn ignores_blank_lines_and_comments() {
        check("", 0);
        check("\n  \n\t\n", 0);
        check("// a\n/* b\n\n c */\n", 0);
        check("int a;\n\nint b;", 2);
    }

    #[test]
    fn counts_lines_that_mix_code_and_comments() {
        check(
            "int a;  // note\n/* x */ int b;\nint c; /* y\n*/ int d;\n",
            4,
        );
        check("a = b / c;\n", 1);
        check("/* // */ int a;\n", 1);
        check("/*/ still a comment\n*/\n", 0);
    }

    #[test]
    fn comment_markers_in_literals_are_code() {
        check("s = \"/*\";\nint a;\n// c\n", 2);
        check("s = \"http://x\"; /*\n*/\n", 1);
        check("s = \"\\\"/*\";\nint a;\n", 2);
        check("c = '\"'; // \"\nint a;\n", 2);
        check("c = '\\''; /*\n*/\n", 1);
    }

    #[test]
    fn handles_raw_strings() {
        check("s = R\"(\n// text\n\n/* text\n)\";\n// c\n", 4);
        check("s = u8R\"js(a)\" /* )js\"; // c\n/*\n*/\n", 1);
        check("s = FOOR\"(\"; // c\nint a;\n", 2);
    }

    #[test]
    fn handles_digit_separators_and_prefixed_chars() {
        check("n = 1'000; /*\n*/\n", 1);
        check("n = 0xFF'FF'FF; /*\n*/\n", 1);
        check("c = u'\"'; /*\n*/\n", 1);
    }

    #[test]
    fn handles_line_continuations() {
        check("#define A \\\n  1\n", 2);
        check("// comment \\\n  still comment\nint a;\n", 1);
        check("s = \"a\\\n/*b\";\nint a;\n", 3);
    }

    #[test]
    fn unmatched_quotes_end_at_the_line() {
        check("#error don't\n// c\nint a;\n", 2);
    }

    #[test]
    fn tolerates_invalid_or_truncated_input() {
        assert_eq!(count(b"\xff\xfe\n"), 1);
        for source in ["/*", "\"", "'", "\"\\", "R\"", "R\"(", "/", "\\"] {
            count(source.as_bytes());
        }
    }
}
