// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/stack_frame.{h,cc}`.
//!
//! The C++ matches the text with two RE2 patterns. Both are matched here by
//! hand with the same results: the source never contains parentheses, the
//! line and column are runs of ASCII digits, and `.` does not match a newline.

/// The name that a frame gets when it has no function name.
const ANONYMOUS_FUNCTION: &str = "(anonymous function)";

/// One frame of a stack trace. Mirrors `extensions::StackFrame`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackFrame {
    /// Line number. Stored as `uint32_t` because the frame is sent over IPC.
    pub line_number: u32,
    /// Column number. Stored as `uint32_t` because the frame is sent over IPC.
    pub column_number: u32,
    /// The source URL or name, as UTF-16 code units.
    pub source: Vec<u16>,
    /// The function name, as UTF-16 code units. Empty frames get
    /// `(anonymous function)`.
    pub function: Vec<u16>,
}

impl Default for StackFrame {
    /// `StackFrame::StackFrame()`: line 1, column 1, empty source and function.
    fn default() -> Self {
        Self {
            line_number: 1,
            column_number: 1,
            source: Vec::new(),
            function: Vec::new(),
        }
    }
}

/// `extensions::StackTrace`.
pub type StackTrace = Vec<StackFrame>;

impl StackFrame {
    /// `StackFrame(uint32_t, uint32_t, const std::u16string&, const std::u16string&)`.
    /// An empty `function` becomes `(anonymous function)`.
    pub fn new(line_number: u32, column_number: u32, source: &[u16], function: &[u16]) -> Self {
        let function = if function.is_empty() {
            ANONYMOUS_FUNCTION.encode_utf16().collect()
        } else {
            function.to_vec()
        };
        Self {
            line_number,
            column_number,
            source: source.to_vec(),
            function,
        }
    }

    /// `StackFrame::CreateFromText`. The text has one of two forms:
    /// `function_name (source:line_number:column_number)` or
    /// `source:line_number:column_number`. Returns `None` for other text.
    ///
    /// Line and column numbers are parsed as 64-bit values, as `size_t` is in
    /// the C++, and a value that does not fit makes the text invalid. They are
    /// then truncated to 32 bits, as the C++ does when it passes them on.
    pub fn create_from_text(frame_text: &[u16]) -> Option<StackFrame> {
        // base::UTF16ToUTF8 replaces unpaired surrogates with U+FFFD.
        let text = String::from_utf16_lossy(frame_text);

        let parsed = match_with_function(&text).or_else(|| match_source_only(&text))?;
        let (function, source, line, column) = parsed;
        Some(StackFrame::new(
            line as u32,
            column as u32,
            &source.encode_utf16().collect::<Vec<u16>>(),
            &function.encode_utf16().collect::<Vec<u16>>(),
        ))
    }
}

/// Matches `(.+) \(([^\(\)]+):(\d+):(\d+)\)` over the whole text.
/// Returns (function, source, line, column).
fn match_with_function(text: &str) -> Option<(String, String, u64, u64)> {
    let body = text.strip_suffix(')')?;
    // The source has no parentheses, so the opening parenthesis is the last
    // one in the body.
    let open = body.rfind('(')?;
    let before_open = body.get(..open)?;
    let function = before_open.strip_suffix(' ')?;
    // `.` does not match a newline, and the function must not be empty.
    if function.is_empty() || function.contains('\n') {
        return None;
    }
    let inside = body.get(open + 1..)?;
    let (source, line, column) = split_source_line_column(inside)?;
    Some((function.to_owned(), source.to_owned(), line, column))
}

/// Matches `([^\(\)]+):(\d+):(\d+)` over the whole text.
/// Returns (empty function, source, line, column).
fn match_source_only(text: &str) -> Option<(String, String, u64, u64)> {
    let (source, line, column) = split_source_line_column(text)?;
    Some((String::new(), source.to_owned(), line, column))
}

/// Splits `source:digits:digits` from the right. The source must not be empty
/// and must not contain parentheses. Returns `None` if the numbers do not fit
/// in 64 bits.
fn split_source_line_column(text: &str) -> Option<(&str, u64, u64)> {
    if text.contains('(') || text.contains(')') {
        return None;
    }
    let (rest, column) = text.rsplit_once(':')?;
    let (source, line) = rest.rsplit_once(':')?;
    if source.is_empty() {
        return None;
    }
    let column = parse_decimal(column)?;
    let line = parse_decimal(line)?;
    Some((source, line, column))
}

/// Parses a non-empty run of ASCII digits. Returns `None` on any other
/// character or on overflow.
fn parse_decimal(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.bytes().try_fold(0u64, |acc, b| {
        acc.checked_mul(10)?.checked_add(u64::from(b - b'0'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn assert_valid(text: &str, line: u32, column: u32, source: &str, function: &str) {
        let frame = match StackFrame::create_from_text(&utf16(text)) {
            Some(frame) => frame,
            None => panic!("Failed to create frame from '{text}'"),
        };
        assert_eq!(line, frame.line_number);
        assert_eq!(column, frame.column_number);
        assert_eq!(utf16(source), frame.source);
        assert_eq!(utf16(function), frame.function);
    }

    fn assert_invalid(text: &str) {
        assert_eq!(None, StackFrame::create_from_text(&utf16(text)), "'{text}'");
    }

    #[test]
    fn parse_stack_frames_from_text() {
        assert_valid(
            "function_name (https://www.url.com/foo.html:100:201)",
            100,
            201,
            "https://www.url.com/foo.html",
            "function_name",
        );
        assert_valid(
            "(anonymous function) (https://www.url.com/foo.html:100:201)",
            100,
            201,
            "https://www.url.com/foo.html",
            "(anonymous function)",
        );
        assert_valid(
            "Function.target.(anonymous function) (internals::SafeBuiltins:19:14)",
            19,
            14,
            "internals::SafeBuiltins",
            "Function.target.(anonymous function)",
        );
        assert_valid(
            "internal-item:://fpgohbggpmcpeedljibghijiclejiklo/script.js:6:12",
            6,
            12,
            "internal-item:://fpgohbggpmcpeedljibghijiclejiklo/script.js",
            "(anonymous function)",
        );
        // No delimiting ':' between line/column numbers.
        assert_invalid("function_name (https://www.url.com/foo.html:100201)");
        // No line number.
        assert_invalid("function_name (https://www.url.com/foo.html::201)");
        // No line number or delimiting ':'.
        assert_invalid("function_name (https://www.url.com/foo.html201)");
        // No leading '(' around url, line, column.
        assert_invalid("function_name https://www.url.com/foo.html:100:201)");
        // No trailing ')'.
        assert_invalid("function_name (https://www.url.com/foo.html:100:201");
        // Trailing ' '.
        assert_invalid("function_name (https://www.url.com/foo.html:100:201) ");
        // Invalid column number.
        assert_invalid("function_name (https://www.url.com/foo.html:100:201a)");
        // Negative column number.
        assert_invalid("function_name (https://www.url.com/foo.html:100:-201)");
        // Extra trailing ')'.
        assert_invalid("function_name (https://www.url.com/foo.html:100:201))");
    }

    #[test]
    fn default_frame_is_line_and_column_one() {
        let frame = StackFrame::default();
        assert_eq!(1, frame.line_number);
        assert_eq!(1, frame.column_number);
        assert!(frame.source.is_empty());
        assert!(frame.function.is_empty());
    }

    #[test]
    fn constructor_names_empty_function() {
        let frame = StackFrame::new(3, 4, &utf16("a.js"), &[]);
        assert_eq!(utf16("(anonymous function)"), frame.function);
        let named = StackFrame::new(3, 4, &utf16("a.js"), &utf16("f"));
        assert_eq!(utf16("f"), named.function);
    }

    #[test]
    fn line_number_beyond_32_bits_is_truncated() {
        // 4294967296 is 2^32. It fits in size_t, so the frame is created with
        // the truncated value, as in the C++.
        let frame = StackFrame::create_from_text(&utf16("f (a.js:4294967296:5)"));
        assert_eq!(Some(0), frame.map(|f| f.line_number));
    }

    #[test]
    fn number_beyond_64_bits_is_invalid() {
        assert_invalid("f (a.js:18446744073709551616:5)");
        assert_invalid("a.js:1:18446744073709551616");
    }

    #[test]
    fn leading_zeros_and_newline_in_source() {
        assert_valid("f (a\nb.js:007:0010)", 7, 10, "a\nb.js", "f");
        // A newline in the function name is not matched by '.'.
        assert_invalid("a\nb (x.js:1:2)");
    }

    #[test]
    fn unpaired_surrogate_becomes_replacement_character() {
        let text = [b'f' as u16, 0xD800, b' ' as u16];
        let mut input: Vec<u16> = text.to_vec();
        input.extend(utf16("(a.js:1:2)"));
        let frame = StackFrame::create_from_text(&input);
        let expected_function = utf16("f\u{FFFD}");
        assert_eq!(Some(expected_function), frame.map(|f| f.function));
    }

    #[test]
    fn equality_compares_all_fields() {
        let a = StackFrame::new(1, 2, &utf16("s"), &utf16("f"));
        let b = StackFrame::new(1, 2, &utf16("s"), &utf16("f"));
        let c = StackFrame::new(1, 3, &utf16("s"), &utf16("f"));
        assert_eq!(a, b);
        assert_ne!(a, c);
    }
}
