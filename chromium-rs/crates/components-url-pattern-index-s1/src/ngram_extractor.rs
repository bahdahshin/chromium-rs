// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of components/url_pattern_index/ngram_extractor.h.
//
// Extracts N-grams from a byte string. An N-gram is N consecutive non-separator
// bytes, stored in the lowest N non-zero bytes of an unsigned integer, with the
// earliest byte in the highest position. Lower-casing, when requested, uses
// ASCII rules.

use std::marker::PhantomData;

/// Whether N-grams are lower-cased before they are encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NGramCaseExtraction {
    CaseSensitive,
    LowerCase,
}

/// An unsigned integer type that can hold N-grams.
pub trait NGramInt: Copy + Default + PartialEq + std::fmt::Debug {
    /// Returns `v` truncated to the width of this type.
    fn from_u64_truncating(v: u64) -> Self;
    /// Returns the value as a `u64`.
    fn to_u64(self) -> u64;
    /// The width of the type in bytes.
    const BYTES: usize;
}

macro_rules! impl_ngram_int {
    ($($ty:ty),*) => {$(
        impl NGramInt for $ty {
            fn from_u64_truncating(v: u64) -> Self {
                v as $ty
            }
            fn to_u64(self) -> u64 {
                u64::from(self)
            }
            const BYTES: usize = std::mem::size_of::<$ty>();
        }
    )*};
}
impl_ngram_int!(u8, u16, u32, u64);

/// Extracts N-grams from `string`. `IsSeparator` decides which bytes are
/// separators; an N-gram never contains one.
#[derive(Clone, Copy, Debug)]
pub struct NGramExtractor<'a, const N: usize, T, S> {
    string: &'a [u8],
    case: NGramCaseExtraction,
    is_separator: S,
    _ngram: PhantomData<T>,
}

impl<'a, const N: usize, T: NGramInt, S: Fn(u8) -> bool> NGramExtractor<'a, N, T, S> {
    /// Creates an extractor for the N-grams of `string`.
    ///
    /// # Panics
    ///
    /// Panics if `N` is zero or if an N-gram does not fit into `T`.
    pub fn new(string: &'a [u8], case: NGramCaseExtraction, is_separator: S) -> Self {
        assert!(N > 0, "N should be positive");
        assert!(N <= T::BYTES, "N-gram doesn't fit into the type");
        Self {
            string,
            case,
            is_separator,
            _ngram: PhantomData,
        }
    }

    /// Returns an iterator over the N-grams, from left to right.
    pub fn iter(&self) -> NGramIterator<'_, 'a, N, T, S> {
        NGramIterator::new(self, 0)
    }
}

impl<'e, 'a, const N: usize, T: NGramInt, S: Fn(u8) -> bool> IntoIterator
    for &'e NGramExtractor<'a, N, T, S>
{
    type Item = T;
    type IntoIter = NGramIterator<'e, 'a, N, T, S>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// An iterator over the N-grams of an extractor.
#[derive(Debug)]
pub struct NGramIterator<'e, 'a, const N: usize, T, S> {
    extractor: &'e NGramExtractor<'a, N, T, S>,
    /// The index of the last byte included in `ngram`. Equal to the length of
    /// the string when there is no N-gram left.
    head: usize,
    /// The N-gram at `head`. Undefined once the iterator is at the end.
    ngram: u64,
    /// Whether `head` is at the end of the string.
    at_end: bool,
}

impl<'e, 'a, const N: usize, T: NGramInt, S: Fn(u8) -> bool> NGramIterator<'e, 'a, N, T, S> {
    /// Creates an iterator that points at the leftmost N-gram starting at
    /// `head`.
    fn new(extractor: &'e NGramExtractor<'a, N, T, S>, head: usize) -> Self {
        let mut iterator = Self {
            extractor,
            head,
            ngram: 0,
            at_end: false,
        };
        iterator.complete_ngram_from(0);
        iterator
    }

    /// Returns the byte at the current head and lower-cases it when required.
    fn extract_head_byte(&self, byte: u8) -> u8 {
        match self.extractor.case {
            NGramCaseExtraction::CaseSensitive => byte,
            NGramCaseExtraction::LowerCase => byte.to_ascii_lowercase(),
        }
    }

    /// Consumes bytes starting at `head` until `ngram` has `N` bytes, starting
    /// from `current_length`. Leaves `head` at the last byte consumed.
    fn complete_ngram_from(&mut self, mut current_length: usize) {
        let string = self.extractor.string;
        let mut index = self.head;
        while index < string.len() {
            let Some(&byte) = string.get(index) else {
                break;
            };
            self.head = index;
            if (self.extractor.is_separator)(byte) {
                current_length = 0;
                self.ngram = 0;
            } else {
                let encoded = u64::from(self.extract_head_byte(byte));
                self.ngram = T::from_u64_truncating((self.ngram << 8) | encoded).to_u64();
                current_length += 1;
                if current_length == N {
                    return;
                }
            }
            index += 1;
        }
        self.head = string.len();
        self.at_end = true;
    }
}

impl<'e, 'a, const N: usize, T: NGramInt, S: Fn(u8) -> bool> Iterator
    for NGramIterator<'e, 'a, N, T, S>
{
    type Item = T;

    fn next(&mut self) -> Option<T> {
        if self.at_end {
            return None;
        }
        let current = T::from_u64_truncating(self.ngram);
        // Remove the earliest byte, then shift in the next byte.
        let top_byte_shift = 8 * (N - 1);
        let mask = !(0xFFu64 << top_byte_shift);
        self.ngram &= mask;
        self.head += 1;
        if self.head >= self.extractor.string.len() {
            self.head = self.extractor.string.len();
            self.at_end = true;
            return Some(current);
        }
        self.complete_ngram_from(N - 1);
        Some(current)
    }
}

/// Creates an `NGramExtractor` for `string`, as `CreateNGramExtractor` does in
/// C++. The case policy is a value here, not a template argument.
pub fn create_ngram_extractor<const N: usize, T: NGramInt, S: Fn(u8) -> bool>(
    string: &[u8],
    case: NGramCaseExtraction,
    is_separator: S,
) -> NGramExtractor<'_, N, T, S> {
    NGramExtractor::new(string, case, is_separator)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_separator_true(_: u8) -> bool {
        true
    }

    fn is_separator_false(_: u8) -> bool {
        false
    }

    fn is_special_char(c: u8) -> bool {
        c == b'*' || c == b'^'
    }

    fn encode_string_to_integer(data: &[u8]) -> u64 {
        assert!(data.len() <= 8);
        data.iter()
            .fold(0u64, |acc, &byte| (acc << 8) | u64::from(byte))
    }

    fn encode_strings<T: NGramInt>(ngrams: &[&str]) -> Vec<T> {
        ngrams
            .iter()
            .map(|ngram| T::from_u64_truncating(encode_string_to_integer(ngram.as_bytes())))
            .collect()
    }

    #[test]
    fn empty_string() {
        let extractor = create_ngram_extractor::<3, u32, _>(
            b"",
            NGramCaseExtraction::LowerCase,
            is_special_char,
        );
        assert!(extractor.iter().next().is_none());
    }

    #[test]
    fn short_string() {
        let extractor = create_ngram_extractor::<7, u64, _>(
            b"abacab",
            NGramCaseExtraction::LowerCase,
            is_separator_false,
        );
        assert!(extractor.iter().next().is_none());
    }

    #[test]
    fn short_pieces() {
        let extractor = create_ngram_extractor::<6, u64, _>(
            b"1**abac*abc*abcd*00",
            NGramCaseExtraction::LowerCase,
            is_special_char,
        );
        assert!(extractor.iter().next().is_none());
    }

    #[test]
    fn is_separator_always_true() {
        let extractor = create_ngram_extractor::<3, u32, _>(
            b"abacaba",
            NGramCaseExtraction::LowerCase,
            is_separator_true,
        );
        assert!(extractor.iter().next().is_none());
    }

    #[test]
    fn is_separator_always_false() {
        let extractor = create_ngram_extractor::<3, u32, _>(
            b"abacaba123",
            NGramCaseExtraction::LowerCase,
            is_separator_false,
        );
        let expected =
            encode_strings::<u32>(&["aba", "bac", "aca", "cab", "aba", "ba1", "a12", "123"]);
        let actual: Vec<u32> = extractor.iter().collect();
        assert_eq!(expected, actual);
    }

    #[test]
    fn lower_case_extraction() {
        let extractor = create_ngram_extractor::<3, u32, _>(
            b"aBcDEFG",
            NGramCaseExtraction::LowerCase,
            is_separator_false,
        );
        let expected = encode_strings::<u32>(&["abc", "bcd", "cde", "def", "efg"]);
        let actual: Vec<u32> = extractor.iter().collect();
        assert_eq!(expected, actual);
    }

    #[test]
    fn case_sensitive_extraction() {
        let extractor = create_ngram_extractor::<3, u32, _>(
            b"aBcDEFG",
            NGramCaseExtraction::CaseSensitive,
            is_separator_false,
        );
        let expected = encode_strings::<u32>(&["aBc", "BcD", "cDE", "DEF", "EFG"]);
        let actual: Vec<u32> = extractor.iter().collect();
        assert_eq!(expected, actual);
    }

    #[test]
    fn ngrams_are_present() {
        const N: usize = 6;
        let test_cases = [
            "abcdef",
            "abacaba",
            "*abacaba",
            "abacaba*",
            "*abacaba*",
            "*abacaba*abc^1005001*",
        ];
        for string in test_cases {
            let bytes = string.as_bytes();
            let mut expected: Vec<u64> = Vec::new();
            for begin in 0..=bytes.len().saturating_sub(N) {
                let Some(window) = bytes.get(begin..begin + N) else {
                    continue;
                };
                if window.iter().all(|&c| !is_special_char(c)) {
                    expected.push(encode_string_to_integer(window));
                }
            }
            let extractor = create_ngram_extractor::<N, u64, _>(
                bytes,
                NGramCaseExtraction::LowerCase,
                is_special_char,
            );
            let actual: Vec<u64> = extractor.iter().collect();
            assert_eq!(expected, actual, "String: {string}");
        }
    }

    #[test]
    fn into_iterator_for_reference() {
        let extractor = create_ngram_extractor::<2, u16, _>(
            b"abc",
            NGramCaseExtraction::CaseSensitive,
            is_separator_false,
        );
        let collected: Vec<u16> = (&extractor).into_iter().collect();
        assert_eq!(collected, encode_strings::<u16>(&["ab", "bc"]));
    }
}
