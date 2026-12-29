// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/formats/hls/source_string.h` and `.cc`.
//!
//! The string types are those of `sql-s2` (`hls_source_string`), because the
//! variable dictionary there works on them. The operations that this header
//! adds (`Substr`, `Consume`, `ConsumeDelimiter`, `TrimStart`, `TrimEnd`,
//! `SkipVariableSubstitution` and the line iterator) are added here.

use sql_s2::hls_source_string::{ResolvedSourceString, SourceString, SubstitutionState};

use crate::parse_status::{ParseStatus, ParseStatusCode};

/// `subtle::SourceStringBase<Self>`: the operations that both string types
/// share.
pub trait SourceStringBase<'a>: Copy + Sized {
    /// The line, column and bytes of this string.
    fn parts(&self) -> (usize, usize, &'a [u8]);

    /// `SourceStringBase(line, column, str)`: a string from its parts, with
    /// no substitutions.
    fn create_at(line: usize, column: usize, str: &'a [u8]) -> Self;

    /// A string of the same kind as `self`, with the given parts. `Substr` and
    /// `Consume` use it, and keep the substitution state.
    fn rebuild(&self, line: usize, column: usize, str: &'a [u8]) -> Self {
        Self::create_at(line, column, str)
    }

    /// `CreateForTesting(str)`: line 1, column 1.
    fn create_for_testing(str: &'a [u8]) -> Self {
        Self::create_at(1, 1, str)
    }

    /// `CreateForTesting(line, column, str)`.
    fn create_for_testing_at(line: usize, column: usize, str: &'a [u8]) -> Self {
        Self::create_at(line, column, str)
    }

    /// `Str`.
    fn str_bytes(&self) -> &'a [u8] {
        self.parts().2
    }

    /// `Line`: the 1-based line of this string in the manifest.
    fn line_number(&self) -> usize {
        self.parts().0
    }

    /// `Column`: the 1-based column of the first character.
    fn column_number(&self) -> usize {
        self.parts().1
    }

    /// `ContainsSubstitutions()`. A source string has none, and a resolved
    /// string has them when its state says so.
    fn contains_substitutions(&self) -> bool {
        false
    }

    /// `Empty`.
    fn is_empty_str(&self) -> bool {
        self.str_bytes().is_empty()
    }

    /// `Size`.
    fn size(&self) -> usize {
        self.str_bytes().len()
    }

    /// `Substr(pos, count)`. `count` may be `usize::MAX` for `npos`.
    fn substr(&self, pos: usize, count: usize) -> Self {
        let (line, column, str) = self.parts();
        let start = pos.min(str.len());
        let end = start.saturating_add(count).min(str.len());
        self.rebuild(line, column.saturating_add(pos), &str[start..end])
    }

    /// `Consume(count)`: removes the first `count` bytes (at most the size)
    /// from this string, and returns them.
    fn consume(&mut self, count: usize) -> Self {
        let count = count.min(self.size());
        let consumed = self.substr(0, count);
        *self = self.substr(count, usize::MAX);
        consumed
    }

    /// `ConsumeDelimiter(c)`: consumes the prefix before the first `c`, then
    /// the `c` itself. Without a `c`, the whole string is consumed.
    fn consume_delimiter(&mut self, c: u8) -> Self {
        let index = self
            .str_bytes()
            .iter()
            .position(|&byte| byte == c)
            .unwrap_or(usize::MAX);
        let prefix = self.consume(index);
        self.consume(1);
        prefix
    }

    /// `TrimStart`: removes leading spaces and tabs. Other whitespace is kept.
    fn trim_start(&mut self) {
        let start = self
            .str_bytes()
            .iter()
            .position(|&byte| byte != b' ' && byte != b'\t')
            .unwrap_or(usize::MAX);
        self.consume(start);
    }

    /// `TrimEnd`: removes trailing ASCII whitespace (space, tab, carriage
    /// return, line feed, vertical tab and form feed).
    fn trim_end(&mut self) {
        let (line, column, str) = self.parts();
        let is_space = |byte: &u8| matches!(*byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C);
        let end = str
            .iter()
            .rposition(|byte| !is_space(byte))
            .map_or(0, |i| i + 1);
        *self = self.rebuild(line, column, &str[..end]);
    }
}

impl<'a> SourceStringBase<'a> for SourceString<'a> {
    fn parts(&self) -> (usize, usize, &'a [u8]) {
        (self.line(), self.column(), self.str())
    }

    fn contains_substitutions(&self) -> bool {
        SourceString::contains_substitutions(self)
    }

    fn create_at(line: usize, column: usize, str: &'a [u8]) -> Self {
        SourceString::create_for_testing_at(line, column, str)
    }
}

impl<'a> SourceStringBase<'a> for ResolvedSourceString<'a> {
    fn parts(&self) -> (usize, usize, &'a [u8]) {
        (self.line(), self.column(), self.str())
    }

    fn create_at(line: usize, column: usize, str: &'a [u8]) -> Self {
        ResolvedSourceString::create_without_substitutions(line, column, str)
    }

    fn contains_substitutions(&self) -> bool {
        ResolvedSourceString::contains_substitutions(self)
    }

    fn rebuild(&self, line: usize, column: usize, str: &'a [u8]) -> Self {
        // `Substr` and `Consume` keep the substitution state, as the C++ copy
        // of `*this` does.
        let state = if self.contains_substitutions() {
            SubstitutionState::ContainsSubstitutions
        } else {
            SubstitutionState::NoSubstitutions
        };
        ResolvedSourceString::create(line, column, str, state)
    }
}

/// `SourceString::SkipVariableSubstitution`: a resolved string that has the
/// same parts and no substitutions.
pub trait SkipVariableSubstitution<'a> {
    /// The C++ `SkipVariableSubstitution() const`.
    fn skip_variable_substitution(&self) -> ResolvedSourceString<'a>;
}

impl<'a> SkipVariableSubstitution<'a> for SourceString<'a> {
    fn skip_variable_substitution(&self) -> ResolvedSourceString<'a> {
        ResolvedSourceString::create_without_substitutions(self.line(), self.column(), self.str())
    }
}

/// `SourceString::Create(PassKey<SourceLineIterator>, line, str)`: column 1.
pub fn source_string_create(line: usize, str: &[u8]) -> SourceString<'_> {
    SourceString::create_for_testing_at(line, 1, str)
}

/// `ResolvedSourceString::Create(PassKey<VariableDictionary>, line, column, str,
/// substitution_state)`.
pub fn resolved_source_string_create(
    line: usize,
    column: usize,
    str: &[u8],
    substitution_state: SubstitutionState,
) -> ResolvedSourceString<'_> {
    ResolvedSourceString::create(line, column, str, substitution_state)
}

/// `ResolvedSourceString::Create(PassKey<SourceString>, line, column, str)`:
/// the string has no substitutions.
pub fn resolved_source_string_create_from_source(
    line: usize,
    column: usize,
    str: &[u8],
) -> ResolvedSourceString<'_> {
    ResolvedSourceString::create_without_substitutions(line, column, str)
}

/// `SourceLineIterator`: splits a manifest into lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceLineIterator<'a> {
    current_line: usize,
    source: &'a [u8],
}

impl<'a> SourceLineIterator<'a> {
    /// `SourceLineIterator(std::string_view source)`.
    pub fn new(source: &'a [u8]) -> Self {
        Self {
            current_line: 1,
            source,
        }
    }

    /// `Next()`: moves to the next line, and returns the contents of the line
    /// that was current. Fails with `kInvalidEOL` for a carriage return that
    /// is not followed by a line feed, and with `kReachedEOF` when there are no
    /// more lines.
    pub fn next_line(&mut self) -> Result<SourceString<'a>, ParseStatus> {
        if self.source.is_empty() {
            return Err(ParseStatus::from_code(ParseStatusCode::ReachedEOF));
        }

        let Some(line_end) = self.source.iter().position(|&b| b == b'\r' || b == b'\n') else {
            // The parser deviates from the HLS spec here: a last line without a
            // line ending is accepted, as other browser implementations do.
            let result = source_string_create(self.current_line, self.source);
            self.source = &[];
            self.current_line += 1;
            return Ok(result);
        };

        let line_content = &self.source[..line_end];
        let following = &self.source[line_end..];

        // Trim (and validate) the newline sequence from the following text.
        if let Some(rest) = following.strip_prefix(b"\n") {
            self.source = rest;
        } else if let Some(rest) = following.strip_prefix(b"\r\n") {
            self.source = rest;
        } else {
            return Err(ParseStatus::from_code(ParseStatusCode::InvalidEOL));
        }

        let line_number = self.current_line;
        self.current_line += 1;
        Ok(source_string_create(line_number, line_content))
    }

    /// `CurrentLineForTesting`.
    pub fn current_line_for_testing(&self) -> usize {
        self.current_line
    }

    /// `SourceForTesting`.
    pub fn source_for_testing(&self) -> &'a [u8] {
        self.source
    }
}
