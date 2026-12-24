// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A single pattern for [`crate::SubstringSetMatcher`]: a byte string and the
//! identifier reported when it matches.

use std::cmp::Ordering;

/// A byte pattern together with the ID that is reported when it matches.
///
/// The pattern is treated as raw bytes; no character encoding is assumed.
/// IDs are returned by matchers so that callers can tell which patterns
/// matched a text. Pattern IDs should be unique within a matcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatcherStringPattern {
    pattern: Vec<u8>,
    id: usize,
}

impl MatcherStringPattern {
    /// An ID value that callers must not use. A pattern with this ID is
    /// rejected by [`crate::SubstringSetMatcher::build`].
    pub const INVALID_ID: usize = usize::MAX;

    /// Creates a pattern from `pattern` and `id`.
    ///
    /// This does not validate `id`. Passing [`Self::INVALID_ID`] or an ID that
    /// is too large for the matcher is reported when the pattern is built.
    pub fn new(pattern: impl Into<Vec<u8>>, id: usize) -> Self {
        Self {
            pattern: pattern.into(),
            id,
        }
    }

    /// The bytes that this pattern matches.
    pub fn pattern(&self) -> &[u8] {
        &self.pattern
    }

    /// The ID reported when this pattern matches.
    pub fn id(&self) -> usize {
        self.id
    }
}

/// Patterns are ordered by ID first, then by their bytes. This is the same
/// ordering as the C++ `operator<`.
impl PartialOrd for MatcherStringPattern {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for MatcherStringPattern {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.id, &self.pattern).cmp(&(other.id, &other.pattern))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matcher_string_pattern() {
        let r1 = MatcherStringPattern::new("Test", 2);
        assert_eq!(r1.pattern(), b"Test");
        assert_eq!(r1.id(), 2);

        assert!(!(r1 < r1));
        let r2 = MatcherStringPattern::new("Test", 3);
        assert!(r1 < r2);
        let r3 = MatcherStringPattern::new("ZZZZ", 2);
        assert!(r1 < r3);
    }
}
