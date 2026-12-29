// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `media/formats/hls/source_string.h` that the variable
//! dictionary uses: the string with its line and column, and the resolved
//! string. `SourceLineIterator` is not ported here.
//!
//! The strings are bytes, as the C++ `std::string_view` is.

/// `subtle::SourceStringBase`, for the operations that the variable dictionary
/// calls. `Substr` and `Consume` keep the line and move the column, as in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceString<'a> {
    /// `line_`.
    line: usize,
    /// `column_`.
    column: usize,
    /// `str_`.
    str: &'a [u8],
}

impl<'a> SourceString<'a> {
    /// `SourceStringBase::CreateForTesting(str)`: line 1, column 1.
    pub fn create_for_testing(str: &'a [u8]) -> Self {
        Self {
            line: 1,
            column: 1,
            str,
        }
    }

    /// `CreateForTesting(line, column, str)`.
    pub fn create_for_testing_at(line: usize, column: usize, str: &'a [u8]) -> Self {
        Self { line, column, str }
    }

    /// `Line`.
    pub fn line(&self) -> usize {
        self.line
    }

    /// `Column`.
    pub fn column(&self) -> usize {
        self.column
    }

    /// `Str`.
    pub fn str(&self) -> &'a [u8] {
        self.str
    }

    /// `Empty`.
    pub fn empty(&self) -> bool {
        self.str.is_empty()
    }

    /// `ContainsSubstitutions`: a source string has no substitutions yet.
    pub fn contains_substitutions(&self) -> bool {
        false
    }

    /// `Substr(pos, count)`: the part of the string from `pos`, at most `count`
    /// bytes. Positions past the end give an empty string, as `string_view`
    /// would not; callers keep `pos` within the string.
    pub fn substr(&self, pos: usize, count: usize) -> Self {
        let start = pos.min(self.str.len());
        let end = start.saturating_add(count).min(self.str.len());
        Self {
            line: self.line,
            column: self.column.saturating_add(pos),
            str: self.str.get(start..end).unwrap_or(&[]),
        }
    }

    /// `Consume(count)`: returns the first `count` bytes, and removes them from
    /// this string. `count` is at most the size of the string.
    pub fn consume(&mut self, count: usize) -> Self {
        let count = count.min(self.str.len());
        let consumed = self.substr(0, count);
        *self = self.substr(count, usize::MAX);
        consumed
    }
}

/// `ResolvedSourceString::SubstitutionState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubstitutionState {
    NoSubstitutions,
    ContainsSubstitutions,
}

/// `ResolvedSourceString`: a string whose variables have been replaced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedSourceString<'a> {
    line: usize,
    column: usize,
    str: &'a [u8],
    substitution_state: SubstitutionState,
}

impl<'a> ResolvedSourceString<'a> {
    /// `ResolvedSourceString::Create(PassKey<VariableDictionary>, line, column,
    /// str, substitution_state)`.
    pub fn create(
        line: usize,
        column: usize,
        str: &'a [u8],
        substitution_state: SubstitutionState,
    ) -> Self {
        Self {
            line,
            column,
            str,
            substitution_state,
        }
    }

    /// `ResolvedSourceString::Create(PassKey<SourceString>, line, column, str)`.
    pub fn create_without_substitutions(line: usize, column: usize, str: &'a [u8]) -> Self {
        Self::create(line, column, str, SubstitutionState::NoSubstitutions)
    }

    /// `Line`.
    pub fn line(&self) -> usize {
        self.line
    }

    /// `Column`.
    pub fn column(&self) -> usize {
        self.column
    }

    /// `Str`.
    pub fn str(&self) -> &'a [u8] {
        self.str
    }

    /// `ContainsSubstitutions`.
    pub fn contains_substitutions(&self) -> bool {
        self.substitution_state == SubstitutionState::ContainsSubstitutions
    }
}
