// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/file_highlighter.h` and `.cc`: finds the part of
//! a manifest or source file that an error message should highlight.
//!
//! The file contents are bytes, as the C++ `std::string` may hold any bytes.
//! Positions are byte offsets. `NPOS` stands for `std::string::npos`.

use std::ops::Deref;

/// `std::string::npos`.
const NPOS: usize = usize::MAX;

/// The byte at `index`, or 0 past the end. Every caller checks the index
/// first, so the 0 is never used.
fn byte_at(text: &[u8], index: usize) -> u8 {
    text.get(index).copied().unwrap_or(0)
}

/// `std::string::substr(pos, count)`: the bytes from `pos`, at most `count` of
/// them. `pos` is never past the end in the callers.
fn substr(text: &[u8], pos: usize, count: usize) -> &[u8] {
    let pos = pos.min(text.len());
    let end = pos.saturating_add(count).min(text.len());
    text.get(pos..end).unwrap_or_default()
}

/// `std::string::find(c, pos)`: the first `byte` at or after `pos`, or `NPOS`.
fn find_byte(text: &[u8], byte: u8, pos: usize) -> usize {
    if pos >= text.len() {
        return NPOS;
    }
    text.iter()
        .skip(pos)
        .position(|&b| b == byte)
        .map_or(NPOS, |offset| pos + offset)
}

/// `std::string::rfind(c)`: the last `byte`, or `NPOS`.
fn rfind_byte(text: &[u8], byte: u8) -> usize {
    text.iter().rposition(|&b| b == byte).unwrap_or(NPOS)
}

/// `std::string::find_last_not_of(chars, pos)`: the last byte at or before
/// `pos` that is not in `chars`, or `NPOS`. A `pos` of `NPOS` starts at the
/// end of the text.
fn find_last_not_of(text: &[u8], chars: &[u8], pos: usize) -> usize {
    if text.is_empty() {
        return NPOS;
    }
    let start = pos.min(text.len() - 1);
    (0..=start)
        .rev()
        .find(|&index| !chars.contains(&byte_at(text, index)))
        .unwrap_or(NPOS)
}

/// `QuoteIncrement`: moves `index`, at an opening quote, past the closing
/// quote. Escaped characters are skipped. If there is no closing quote, the
/// index becomes `NPOS`.
fn quote_increment(text: &[u8], index: &mut usize) {
    let mut i = index.wrapping_add(1); // Skip over the first quote.
    let mut found = false;
    while !found && i < text.len() {
        if byte_at(text, i) == b'\\' && i + 1 < text.len() {
            i += 2; // If we find an escaped character, skip it.
        } else if byte_at(text, i) == b'"' {
            found = true;
        } else {
            i += 1;
        }
    }
    *index = if found { i } else { NPOS };
}

/// `CommentSafeIncrement`: moves `index` past one character, or past a whole
/// single-line or multi-line comment that starts there.
fn comment_safe_increment(text: &[u8], index: &mut usize) {
    let mut i = *index;
    if byte_at(text, i) == b'/' && i + 1 < text.len() {
        // Eat a single-line comment.
        if byte_at(text, i + 1) == b'/' {
            i += 2; // Eat the '//'.
            while i < text.len() && byte_at(text, i) != b'\n' && byte_at(text, i) != b'\r' {
                i += 1;
            }
        } else if byte_at(text, i + 1) == b'*' {
            // Eat a multi-line comment. Eat "/*".
            i += 2;
            // Advance to the first possible comment end, if there are any
            // chars left.
            if i < text.len() {
                i += 1;
            }
            while i < text.len()
                && !(byte_at(text, i.saturating_sub(1)) == b'*' && byte_at(text, i) == b'/')
            {
                i += 1;
            }
        }
    }
    if i < text.len() {
        i += 1;
    }
    *index = i;
}

/// `ChunkIncrement`: moves `index` past a whole bracketed chunk, such as an
/// object or an array, without going past `end`.
fn chunk_increment(text: &[u8], index: &mut usize, end: usize) {
    let mut stack: Vec<u8> = Vec::new();
    loop {
        let c = byte_at(text, *index);
        if c == b'"' {
            quote_increment(text, index);
            if *index == NPOS {
                *index = end;
                break;
            }
        } else if c == b'[' {
            stack.push(b']');
        } else if c == b'{' {
            stack.push(b'}');
        } else if stack.last() == Some(&c) {
            stack.pop();
        }
        comment_safe_increment(text, index);
        if stack.is_empty() || *index >= end {
            break;
        }
    }
}

/// `FileHighlighter`: the file contents and the bounds of the part to
/// highlight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileHighlighter {
    /// The contents of the file we are parsing.
    contents: Vec<u8>,
    /// The start of the feature.
    start: usize,
    /// The end of the feature.
    end: usize,
}

impl FileHighlighter {
    /// `FileHighlighter(const std::string& contents)`: the whole text is the
    /// feature until a subclass narrows it.
    fn new(contents: &[u8]) -> Self {
        Self {
            contents: contents.to_vec(),
            start: 0,
            end: contents.len(),
        }
    }

    /// `GetBeforeFeature()`: the part that should not be highlighted and is
    /// before the feature.
    pub fn get_before_feature(&self) -> Vec<u8> {
        substr(&self.contents, 0, self.start).to_vec()
    }

    /// `GetFeature()`: the feature part of the file, which should be
    /// highlighted.
    pub fn get_feature(&self) -> Vec<u8> {
        substr(
            &self.contents,
            self.start,
            self.end.wrapping_sub(self.start),
        )
        .to_vec()
    }

    /// `GetAfterFeature()`: the part that should not be highlighted and is
    /// after the feature.
    pub fn get_after_feature(&self) -> Vec<u8> {
        substr(&self.contents, self.end, NPOS).to_vec()
    }
}

/// `ManifestHighlighter`: highlights a key, or one item of a key, in a
/// manifest (a JSON object).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestHighlighter {
    base: FileHighlighter,
}

impl Deref for ManifestHighlighter {
    type Target = FileHighlighter;

    fn deref(&self) -> &FileHighlighter {
        &self.base
    }
}

impl ManifestHighlighter {
    /// `ManifestHighlighter(manifest, key, specific)`. `specific` may be empty,
    /// as the C++ optional argument is.
    pub fn new(manifest: &[u8], key: &[u8], specific: &[u8]) -> Self {
        let mut base = FileHighlighter::new(manifest);
        let open = find_byte(manifest, b'{', 0);
        let close = rfind_byte(manifest, b'}');
        if open == NPOS || close == NPOS || open > close {
            base.start = base.contents.len();
            base.end = base.start;
        } else {
            base.start = open + 1;
            base.end = close;
        }
        let mut highlighter = Self { base };
        highlighter.parse(key, specific);
        highlighter
    }

    /// `Parse(key, specific)`: finds the bounds of the key, and of the
    /// specific item in it.
    fn parse(&mut self, key: &[u8], specific: &[u8]) {
        // First, try to find the bounds of the full key.
        if self.find_bounds(key, true) {
            // If we succeed, and we have a specific location, find the bounds
            // of the specific.
            if !specific.is_empty() {
                self.find_bounds(specific, false);
                if self.base.start > self.base.end {
                    self.base.start = self.base.end;
                }
            }
            // We may have found trailing whitespace. Keep it, but do not
            // highlight it.
            let trim = find_last_not_of(
                &self.base.contents,
                b" \t\n\r",
                self.base.end.wrapping_sub(1),
            );
            if trim < self.base.end && trim > self.base.start {
                self.base.end = trim + 1;
            }
        } else {
            // If we fail, then we set start to end so that the highlighted
            // portion is empty.
            self.base.start = self.base.end;
        }
    }

    /// `FindBounds(feature, enforce_at_top_level)`: finds the bounds of a
    /// feature, either a full key or a specific item within the key. Returns
    /// true on success.
    fn find_bounds(&mut self, feature: &[u8], enforce_at_top_level: bool) -> bool {
        let contents = &self.base.contents;
        let end = self.base.end;
        while self.base.start < end {
            let c = byte_at(contents, self.base.start);
            if c == b'"' {
                // The feature may be quoted.
                let mut quote_end = self.base.start;
                quote_increment(contents, &mut quote_end);
                if quote_end == NPOS {
                    return false;
                }
                let quoted = substr(
                    contents,
                    self.base.start + 1,
                    quote_end.wrapping_sub(1).wrapping_sub(self.base.start),
                );
                if quoted == feature {
                    find_bounds_end(contents, &mut self.base.end, quote_end + 1);
                    return true;
                } else {
                    // If it's not the feature, then we can skip the quoted
                    // section.
                    self.base.start = quote_end + 1;
                }
            } else if !feature.is_empty()
                && substr(contents, self.base.start, feature.len()) == feature
            {
                find_bounds_end(
                    contents,
                    &mut self.base.end,
                    self.base.start + feature.len() + 1,
                );
                return true;
            } else if enforce_at_top_level && (c == b'{' || c == b'[') {
                // If we don't have to be at the top level, then we can skip
                // any chunks we find.
                chunk_increment(contents, &mut self.base.start, end);
            } else {
                comment_safe_increment(contents, &mut self.base.start);
            }
        }
        false
    }
}

/// `FindBoundsEnd(feature, local_start)`: finds the end of the feature, which
/// is the first comma or closing bracket at this level, and stores it in
/// `end`. The C++ method takes the feature too, but does not use it.
fn find_bounds_end(contents: &[u8], end: &mut usize, local_start: usize) {
    let limit = *end;
    let mut local = local_start;
    while local < limit {
        let c = byte_at(contents, local);
        // We're done when we find a terminating character: a comma or an
        // ending bracket.
        if c == b',' || c == b'}' || c == b']' {
            *end = local;
            return;
        }
        // We can skip any chunks we find, since we are looking for the end of
        // the current feature, and don't want to go any deeper.
        if c == b'"' || c == b'{' || c == b'[' {
            chunk_increment(contents, &mut local, limit);
        } else {
            comment_safe_increment(contents, &mut local);
        }
    }
}

/// `SourceHighlighter`: highlights one line of a source file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceHighlighter {
    base: FileHighlighter,
}

impl Deref for SourceHighlighter {
    type Target = FileHighlighter;

    fn deref(&self) -> &FileHighlighter {
        &self.base
    }
}

impl SourceHighlighter {
    /// `SourceHighlighter(source, line_number)`. Line 1 is the first line. Line
    /// 0, and a line past the end, highlight nothing.
    pub fn new(contents: &[u8], line_number: usize) -> Self {
        let mut highlighter = Self {
            base: FileHighlighter::new(contents),
        };
        highlighter.parse(line_number);
        highlighter
    }

    /// `Parse(line_number)`: finds the bounds of the line in the source file.
    fn parse(&mut self, line_number: usize) {
        let contents = &self.base.contents;
        // If line 0 is requested, highlight nothing.
        if line_number == 0 {
            self.base.start = contents.len();
            return;
        }
        let mut start = self.base.start;
        for _ in 1..line_number {
            start = find_byte(contents, b'\n', start);
            if start == NPOS {
                break;
            }
            start += 1;
        }
        let end = find_byte(contents, b'\n', start);
        // If we went off the end of the string (i.e., the line number was
        // invalid), then move start and end to the end of the string, so that
        // the highlighted portion is empty.
        self.base.start = if start == NPOS { contents.len() } else { start };
        self.base.end = if end == NPOS { contents.len() } else { end };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The manifest of the C++ test. Written with `concat!` so that the
    /// leading spaces of each line are kept.
    const MANIFEST: &str = concat!(
        "{\n",
        "  \"name\": \"Content Scripts\",\n",
        "  \"version\": \"2.0\",\n",
        "  // this is a comment with the word permissions.\n",
        "  /* This is a multine\n",
        "     comment with the word permissions\n",
        "     that shouldn't be highlighted */\n",
        "  \"permissions\": [\n",
        "    /* This is a tricky comment because it has brackets }]*/\n",
        "    \"tabs\"\n",
        "  ],\n",
        "  \"content_scripts\": [\n",
        "    {\n",
        "      \"matches\": [\"*://aaronboodman.com/*\", \"*://rdcronin.com/*\"],\n",
        "      \"js\": [\"myscript.js\"]\n",
        "    }\n",
        "  ],\n",
        "  \"test_key\": {\n",
        "    \"escaped_quoted\\\"\",\n",
        "    \"/*foo*/\"\n",
        "  },\n",
        "  \"manifest_version\": 2,\n",
        "  \"international_key\": \"還是不要\"\n",
        "}",
    );

    fn feature(manifest: &str, key: &str, specific: &str) -> Vec<u8> {
        ManifestHighlighter::new(manifest.as_bytes(), key.as_bytes(), specific.as_bytes())
            .get_feature()
    }

    #[test]
    fn manifest_full_key() {
        assert_eq!(
            feature(MANIFEST, "permissions", ""),
            b"\"permissions\": [\n    /* This is a tricky comment because it has brackets }]*/\n    \"tabs\"\n  ]"
        );
    }

    #[test]
    fn manifest_specific_portion_of_a_key() {
        assert_eq!(feature(MANIFEST, "permissions", "tabs"), b"\"tabs\"");
    }

    #[test]
    fn manifest_single_character_unquoted_entity() {
        assert_eq!(feature(MANIFEST, "manifest_version", "2"), b"2");
    }

    #[test]
    fn manifest_compound_portion_with_quoted_slashes() {
        assert_eq!(
            feature(MANIFEST, "content_scripts", "matches"),
            b"\"matches\": [\"*://aaronboodman.com/*\", \"*://rdcronin.com/*\"]"
        );
    }

    #[test]
    fn manifest_missing_feature_is_empty() {
        assert_eq!(feature(MANIFEST, "a_fake_feature", ""), b"");
        assert_eq!(feature(MANIFEST, "permissions", "a_fake_feature"), b"");
    }

    #[test]
    fn manifest_escaped_quote_in_key() {
        assert_eq!(
            feature(MANIFEST, "test_key", "escaped_quoted\\\""),
            b"\"escaped_quoted\\\"\""
        );
    }

    #[test]
    fn manifest_comment_like_key() {
        assert_eq!(feature(MANIFEST, "test_key", "/*foo*/"), b"\"/*foo*/\"");
    }

    #[test]
    fn manifest_non_ascii_key() {
        assert_eq!(
            feature(MANIFEST, "international_key", ""),
            "\"international_key\": \"還是不要\"".as_bytes()
        );
    }

    #[test]
    fn malformed_manifests_do_not_crash_and_highlight_nothing() {
        for manifest in ["", "}{", "{\"}", "{}/*{", "\"{{\"/*}", "{//\n}", "{//\"\n}"] {
            assert_eq!(feature(manifest, "", ""), b"", "manifest {manifest:?}");
        }
    }

    #[test]
    fn before_and_after_parts_surround_the_feature() {
        let highlighter = ManifestHighlighter::new(MANIFEST.as_bytes(), b"manifest_version", b"2");
        let before = highlighter.get_before_feature();
        let after = highlighter.get_after_feature();
        assert_eq!(
            before.len() + highlighter.get_feature().len() + after.len(),
            MANIFEST.len()
        );
        assert!(before.ends_with(b"\"manifest_version\": "));
        assert!(after.starts_with(b",\n  \"international_key\""));
    }

    #[test]
    fn source_lines() {
        let text = b"line one\nline two\nline three";
        assert_eq!(SourceHighlighter::new(text, 1).get_feature(), b"line one");
        assert_eq!(SourceHighlighter::new(text, 2).get_feature(), b"line two");
        assert_eq!(SourceHighlighter::new(text, 3).get_feature(), b"line three");
    }

    #[test]
    fn source_without_newline_and_out_of_range_lines() {
        let text = b"thisisonelonglinewithnobreaksinit";
        assert_eq!(SourceHighlighter::new(text, 1).get_feature(), text);
        assert_eq!(SourceHighlighter::new(text, 0).get_feature(), b"");
        assert_eq!(SourceHighlighter::new(text, 2).get_feature(), b"");
    }

    #[test]
    fn source_parts_before_and_after_the_line() {
        let highlighter = SourceHighlighter::new(b"a\nbb\nc", 2);
        assert_eq!(highlighter.get_before_feature(), b"a\n");
        assert_eq!(highlighter.get_feature(), b"bb");
        assert_eq!(highlighter.get_after_feature(), b"\nc");
    }

    #[test]
    fn find_helpers() {
        assert_eq!(find_byte(b"abc", b'c', 0), 2);
        assert_eq!(find_byte(b"abc", b'c', 3), NPOS);
        assert_eq!(rfind_byte(b"a}b}", b'}'), 3);
        assert_eq!(find_last_not_of(b"ab  \n", b" \t\n\r", 4), 1);
        assert_eq!(find_last_not_of(b"   ", b" \t\n\r", 2), NPOS);
        assert_eq!(find_last_not_of(b"", b" ", NPOS), NPOS);
    }
}
