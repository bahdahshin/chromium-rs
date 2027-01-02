// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of components/url_pattern_index/string_splitter.h.

/// Splits a byte string into non-empty tokens separated by bytes for which
/// `IsSeparator` is true. Tokens are produced on demand by `iter()`.
#[derive(Clone, Copy, Debug)]
pub struct StringSplitter<'a, S> {
    text: &'a [u8],
    is_separator: S,
}

impl<'a, S: Fn(u8) -> bool> StringSplitter<'a, S> {
    /// Creates a splitter for the non-empty tokens of `text`.
    pub fn new(text: &'a [u8], is_separator: S) -> Self {
        Self { text, is_separator }
    }

    /// Returns an iterator over the tokens, from left to right.
    pub fn iter(&self) -> StringSplitterIterator<'a, '_, S> {
        StringSplitterIterator {
            splitter: self,
            remaining: self.text,
        }
    }
}

impl<'a, 's, S: Fn(u8) -> bool> IntoIterator for &'s StringSplitter<'a, S> {
    type Item = &'a [u8];
    type IntoIter = StringSplitterIterator<'a, 's, S>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// An iterator over the tokens of a `StringSplitter`.
#[derive(Clone, Copy, Debug)]
pub struct StringSplitterIterator<'a, 's, S> {
    splitter: &'s StringSplitter<'a, S>,
    /// The text that has not been returned yet.
    remaining: &'a [u8],
}

impl<'a, 's, S: Fn(u8) -> bool> Iterator for StringSplitterIterator<'a, 's, S> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        let is_separator = &self.splitter.is_separator;
        let start = self
            .remaining
            .iter()
            .position(|&c| !is_separator(c))
            .unwrap_or(self.remaining.len());
        let rest = self.remaining.get(start..).unwrap_or_default();
        let end = rest
            .iter()
            .position(|&c| is_separator(c))
            .unwrap_or(rest.len());
        let token = rest.get(..end).unwrap_or_default();
        self.remaining = rest.get(end..).unwrap_or_default();
        if token.is_empty() {
            None
        } else {
            Some(token)
        }
    }
}

/// Creates a `StringSplitter`, as `CreateStringSplitter` does in C++.
pub fn create_string_splitter<S: Fn(u8) -> bool>(
    text: &[u8],
    is_separator: S,
) -> StringSplitter<'_, S> {
    StringSplitter::new(text, is_separator)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_test_separator(c: u8) -> bool {
        c == b' ' || c == b'\t' || c == b','
    }

    #[test]
    fn split_with_empty_result() {
        let strings = ["", " ", "\t", ",", " \t ", ",,,,", "\t\t\t"];
        for string in strings {
            let splitter = create_string_splitter(string.as_bytes(), is_test_separator);
            assert!(splitter.iter().next().is_none());
        }
    }

    #[test]
    fn split_one_word() {
        let long_strings = [
            "word",
            " word ",
            " word",
            "word ",
            ",word,",
            "\tword\t",
            "  word  ",
            "word   ",
            "   word",
            ", word, \t",
        ];
        let short_strings = [
            "w", " w ", " w", "w ", "  w  ", "  w", "w  ", ", w, ", "w, \t",
        ];
        let expect_word = |text: &str, word: &str| {
            let splitter = create_string_splitter(text.as_bytes(), is_test_separator);
            let tokens: Vec<&[u8]> = splitter.iter().collect();
            assert_eq!(tokens, vec![word.as_bytes()], "text: {text:?}");
            let mut iterator = splitter.iter();
            assert_eq!(iterator.next(), Some(word.as_bytes()));
            assert_eq!(iterator.next(), None);
        };
        for string in long_strings {
            expect_word(string, "word");
        }
        for string in short_strings {
            expect_word(string, "w");
        }
    }

    #[test]
    fn split_three_words() {
        let strings = [
            "one two three",
            " one two three ",
            "   one  two, three",
            "one,two\t\t three",
            "one, two, three, ",
        ];
        let expected: Vec<&[u8]> = vec![b"one", b"two", b"three"];
        for string in strings {
            let splitter = create_string_splitter(string.as_bytes(), is_test_separator);
            let tokens: Vec<&[u8]> = splitter.iter().collect();
            assert_eq!(tokens, expected, "text: {string:?}");
        }
    }

    #[test]
    fn into_iterator_for_reference() {
        let splitter = create_string_splitter(b"a b", is_test_separator);
        let tokens: Vec<&[u8]> = (&splitter).into_iter().collect();
        assert_eq!(tokens, vec![b"a".as_slice(), b"b".as_slice()]);
    }
}
