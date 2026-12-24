// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of autofill_structured_address_constants.h.

/// List of name separators. The C++ value is the UTF-16 literal `u" -"`.
pub const NAME_SEPARATORS: &str = " -";

/// Regular expression pattern to match separators as used in CJK names.
/// Included separators: U+002D, U+30FB, U+00B7, U+3000 or a simple space.
pub const CJK_NAME_SEPARATORS_RE: &str = "(?:-|・|·|　|\\s+)";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_separators_are_space_and_hyphen() {
        assert_eq!(NAME_SEPARATORS, " -");
        assert_eq!(NAME_SEPARATORS.chars().collect::<Vec<_>>(), [' ', '-']);
    }

    #[test]
    fn cjk_separator_pattern_text() {
        assert_eq!(CJK_NAME_SEPARATORS_RE, "(?:-|・|·|　|\\s+)");
        assert!(CJK_NAME_SEPARATORS_RE.contains("\\s+"));
    }
}
