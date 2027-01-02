// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/language_detection/core/ngram_hash_ops_utils.{h,cc}`.
//!
//! The input is bytes, as in C++, because it may not be valid UTF-8. Decoding
//! stops at the first byte sequence that is not valid UTF-8, as `charntorune`
//! returning zero does in C++. `isalpharune` is `char::is_alphabetic`, and
//! `tolowerrune` is the single-character lowercase mapping: a character whose
//! lowercase form is more than one character is left as it is.

/// `kPrefix`.
const PREFIX: &str = "^";
/// `kSuffix`.
const SUFFIX: &str = "$";
/// `kReplacementToken`.
const REPLACEMENT_TOKEN: &str = " ";

/// `TokenizedOutput`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenizedOutput {
    /// The processed string, with the prefix, suffix, and skipped tokens.
    pub str: String,
    /// For each token, its start byte in `str` and its length in bytes.
    pub tokens: Vec<(usize, usize)>,
}

/// Decodes the character at the start of `bytes`. Returns the character and its
/// length in bytes, or `None` if the bytes do not start with a valid character.
fn decode_char(bytes: &[u8]) -> Option<(char, usize)> {
    let head = &bytes[..bytes.len().min(4)];
    let valid = match std::str::from_utf8(head) {
        Ok(s) => s,
        Err(e) => std::str::from_utf8(&head[..e.valid_up_to()]).ok()?,
    };
    let c = valid.chars().next()?;
    Some((c, c.len_utf8()))
}

/// `LowercaseUnicodeStr`.
pub fn lowercase_unicode_str(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let Some((c, len)) = decode_char(&input[i..]) else {
            break;
        };
        if c.is_alphabetic() {
            let mut lower = c.to_lowercase();
            match (lower.next(), lower.next()) {
                (Some(l), None) => out.push(l),
                _ => out.push(c),
            }
        } else {
            out.push(c);
        }
        i += len;
    }
    out
}

/// `Tokenize`. Splits `input` into characters, and adds a prefix and a suffix.
/// At most `max_tokens` tokens are produced, the suffix included.
pub fn tokenize(
    input: &[u8],
    max_tokens: usize,
    exclude_nonalphaspace_tokens: bool,
    lower_case_input: bool,
) -> TokenizedOutput {
    let lower_cased;
    let input = if lower_case_input && !input.is_empty() {
        lower_cased = lowercase_unicode_str(input).into_bytes();
        lower_cased.as_slice()
    } else {
        input
    };

    let mut output = TokenizedOutput {
        str: String::with_capacity(input.len() + 2),
        tokens: Vec::with_capacity(input.len() + 2),
    };
    let mut token_start = 0;
    output.str.push_str(PREFIX);
    output.tokens.push((token_start, PREFIX.len()));
    token_start += PREFIX.len();

    let mut i = 0;
    while i < input.len() && output.tokens.len() + 1 < max_tokens {
        // Stop if no more characters can be read. One token is kept for the suffix.
        let Some((c, bytes_read)) = decode_char(&input[i..]) else {
            break;
        };
        if exclude_nonalphaspace_tokens && !c.is_alphabetic() {
            output.str.push_str(REPLACEMENT_TOKEN);
            output.tokens.push((token_start, REPLACEMENT_TOKEN.len()));
            token_start += REPLACEMENT_TOKEN.len();
            i += bytes_read;
            continue;
        }
        output.str.push(c);
        output.tokens.push((token_start, bytes_read));
        token_start += bytes_read;
        i += bytes_read;
    }

    output.str.push_str(SUFFIX);
    output.tokens.push((token_start, SUFFIX.len()));
    output
}

#[cfg(test)]
#[path = "ngram_hash_ops_utils_tests.rs"]
mod tests;
