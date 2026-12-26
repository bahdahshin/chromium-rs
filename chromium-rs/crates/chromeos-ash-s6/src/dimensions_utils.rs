// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/demo_mode/utils/dimensions_utils.h` and
//! `.cc`.
//!
//! The C++ calls `icu::CaseMap::utf8Fold`, which is ICU. It is the trait
//! [`Utf8CaseFolder`], which the caller implements with ICU.

/// The one ICU call of `CanonicalizeDimension`: `icu::CaseMap::utf8Fold` with
/// options 0.
pub trait Utf8CaseFolder {
    /// Folds the case of UTF-8 `input`, and returns the result as bytes.
    fn utf8_fold(&self, input: &[u8]) -> Vec<u8>;
}

/// `absl::ascii_ispunct`.
fn ascii_ispunct(c: u8) -> bool {
    c.is_ascii_punctuation()
}

/// `absl::ascii_isspace`: space, tab, newline, vertical tab, form feed and carriage return.
fn ascii_isspace(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// `ash::demo_mode::CanonicalizeDimension`: folds the case of
/// `dimension_value`, then removes every ASCII punctuation and space byte.
/// The input and the result are bytes, as the C++ `std::string` is. The
/// folder decides what happens to bytes that are not UTF-8.
pub fn canonicalize_dimension(folder: &dyn Utf8CaseFolder, dimension_value: &[u8]) -> Vec<u8> {
    let mut canonicalized = folder.utf8_fold(dimension_value);
    canonicalized.retain(|&c| !(ascii_ispunct(c) || ascii_isspace(c)));
    canonicalized
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder that lowercases ASCII, for the tests only.
    struct AsciiFolder;

    impl Utf8CaseFolder for AsciiFolder {
        fn utf8_fold(&self, input: &[u8]) -> Vec<u8> {
            input.to_ascii_lowercase()
        }
    }

    #[test]
    fn removes_punctuation_and_spaces_after_folding() {
        assert_eq!(
            canonicalize_dimension(&AsciiFolder, b"Store-Name 1.2"),
            b"storename12".to_vec()
        );
    }

    #[test]
    fn keeps_bytes_that_are_not_utf8_and_removes_only_ascii_punctuation() {
        assert_eq!(
            canonicalize_dimension(&AsciiFolder, b"A\xff-\x80 B"),
            b"a\xff\x80b".to_vec()
        );
    }

    #[test]
    fn keeps_other_bytes() {
        assert_eq!(
            canonicalize_dimension(&AsciiFolder, "a\u{e9}_b".as_bytes()),
            "a\u{e9}b".as_bytes()
        );
    }
}
