// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the parts of `base::StringViewTokenizer` used by `net/http`.
//!
//! Delimiters are single bytes. A quote character opens a region in which
//! delimiters are ignored, and a backslash inside that region escapes the
//! next byte. Whitespace is never skipped. Empty tokens are dropped unless
//! [`Tokenizer::return_empty_tokens`] is called.

use std::ops::Range;

/// A set of bytes, stored as a 256-entry bitmap.
#[derive(Debug, Clone, Copy)]
struct ByteSet([bool; 256]);

impl ByteSet {
    fn from_bytes(bytes: &[u8]) -> Self {
        let mut set = [false; 256];
        for &b in bytes {
            if let Some(slot) = set.get_mut(usize::from(b)) {
                *slot = true;
            }
        }
        ByteSet(set)
    }

    fn contains(&self, b: u8) -> bool {
        self.0.get(usize::from(b)).copied().unwrap_or(false)
    }
}

/// Tokenizes a byte slice, reporting each token as a byte range.
#[derive(Debug, Clone)]
pub(crate) struct Tokenizer<'a> {
    input: &'a [u8],
    delims: ByteSet,
    quotes: ByteSet,
    return_empty: bool,
    token_begin: usize,
    token_end: usize,
    token_is_delim: bool,
}

/// Per-token state for quote handling.
#[derive(Default)]
struct AdvanceState {
    in_quote: bool,
    in_escape: bool,
    quote_char: u8,
}

impl<'a> Tokenizer<'a> {
    /// Creates a tokenizer over `input` that splits on any byte in `delims`.
    pub(crate) fn new(input: &'a [u8], delims: &[u8]) -> Self {
        Tokenizer {
            input,
            delims: ByteSet::from_bytes(delims),
            quotes: ByteSet::from_bytes(&[]),
            return_empty: false,
            token_begin: 0,
            token_end: 0,
            token_is_delim: true,
        }
    }

    /// Sets the bytes that open a quoted region.
    pub(crate) fn with_quote_chars(mut self, quotes: &[u8]) -> Self {
        self.quotes = ByteSet::from_bytes(quotes);
        self
    }

    /// Makes the tokenizer report empty tokens between adjacent delimiters.
    pub(crate) fn return_empty_tokens(mut self) -> Self {
        self.return_empty = true;
        self
    }

    /// Advances to the next token. Returns its byte range within the input,
    /// or `None` when there are no more tokens.
    pub(crate) fn next_range(&mut self) -> Option<Range<usize>> {
        if self.get_next() {
            Some(self.token_begin..self.token_end)
        } else {
            None
        }
    }

    /// Advances to the next token and returns its bytes.
    pub(crate) fn next_token(&mut self) -> Option<&'a [u8]> {
        let range = self.next_range()?;
        let input: &'a [u8] = self.input;
        input.get(range)
    }

    fn get_next(&mut self) -> bool {
        let mut state = AdvanceState::default();
        loop {
            if self.token_is_delim {
                // The next token is a non-delimiter run. It may be empty.
                self.token_is_delim = false;
                self.token_begin = self.token_end;
                while let Some(&c) = self.input.get(self.token_end) {
                    if !self.advance_one(&mut state, c) {
                        break;
                    }
                    self.token_end += 1;
                }
                if self.token_begin != self.token_end || self.return_empty {
                    return true;
                }
            }

            // The last token was a regular token, so the next one is a delimiter.
            self.token_is_delim = true;
            self.token_begin = self.token_end;
            if self.token_end >= self.input.len() {
                return false;
            }
            // Skip over the delimiter.
            self.token_end += 1;
        }
    }

    /// Returns false when `c` ends the current token.
    fn advance_one(&self, state: &mut AdvanceState, c: u8) -> bool {
        if state.in_quote {
            if state.in_escape {
                state.in_escape = false;
            } else if c == b'\\' {
                state.in_escape = true;
            } else if c == state.quote_char {
                state.in_quote = false;
            }
            true
        } else {
            if self.delims.contains(c) {
                return false;
            }
            state.quote_char = c;
            state.in_quote = self.quotes.contains(c);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_tokens(input: &[u8], delims: &[u8], quotes: &[u8], empty: bool) -> Vec<Vec<u8>> {
        let mut t = Tokenizer::new(input, delims).with_quote_chars(quotes);
        if empty {
            t = t.return_empty_tokens();
        }
        let mut out = Vec::new();
        while let Some(token) = t.next_token() {
            out.push(token.to_vec());
        }
        out
    }

    #[test]
    fn skips_empty_tokens_by_default() {
        assert_eq!(
            all_tokens(b"a,,b,", b",", b"", false),
            vec![b"a".to_vec(), b"b".to_vec()]
        );
        assert!(all_tokens(b"", b",", b"", false).is_empty());
    }

    #[test]
    fn returns_empty_tokens_when_asked() {
        assert_eq!(
            all_tokens(b"a,,b,", b",", b"", true),
            vec![b"a".to_vec(), b"".to_vec(), b"b".to_vec(), b"".to_vec()]
        );
        assert_eq!(all_tokens(b"", b",", b"", true), vec![b"".to_vec()]);
    }

    #[test]
    fn quotes_protect_delimiters() {
        assert_eq!(
            all_tokens(b"a=\"x,y\",b", b",", b"\"", false),
            vec![b"a=\"x,y\"".to_vec(), b"b".to_vec()]
        );
        // Backslash escapes the closing quote inside a quoted region.
        assert_eq!(
            all_tokens(b"\"a\\\",b\",c", b",", b"\"", false),
            vec![b"\"a\\\",b\"".to_vec(), b"c".to_vec()]
        );
    }

    #[test]
    fn unterminated_quote_runs_to_end() {
        assert_eq!(
            all_tokens(b"x,\"a,b", b",", b"\"", false),
            vec![b"x".to_vec(), b"\"a,b".to_vec()]
        );
    }
}
