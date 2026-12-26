// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parsing of UUID text, as `base::Uuid` does it for the loopback server.
//!
//! `base::Uuid` is not ported. The loopback server only needs to know whether a
//! string is a UUID, and its lowercase form, so those two are functions here.

/// `base::Uuid::ParseLowercase(text).is_valid()`: the canonical 8-4-4-4-12 form
/// with lowercase hex digits. Returns the text if it is valid.
pub fn parse_lowercase(text: &str) -> Option<String> {
    is_canonical(text, false).then(|| text.to_string())
}

/// `base::Uuid::ParseCaseInsensitive(text)` followed by `AsLowercaseString()`.
/// Returns the lowercase form if `text` is a UUID in either case.
pub fn parse_case_insensitive_lowercase(text: &str) -> Option<String> {
    is_canonical(text, true).then(|| text.to_ascii_lowercase())
}

fn is_canonical(text: &str, allow_uppercase: bool) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else if allow_uppercase {
                byte.is_ascii_hexdigit()
            } else {
                byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOWER: &str = "82b081ec-3dd3-529c-8475-ab6c344590dd";

    #[test]
    fn lowercase_uuid_is_valid() {
        assert_eq!(parse_lowercase(LOWER).as_deref(), Some(LOWER));
    }

    #[test]
    fn uppercase_uuid_is_not_lowercase_valid() {
        assert_eq!(parse_lowercase(&LOWER.to_uppercase()), None);
        assert_eq!(
            parse_case_insensitive_lowercase(&LOWER.to_uppercase()).as_deref(),
            Some(LOWER)
        );
    }

    #[test]
    fn wrong_length_or_separators_are_invalid() {
        assert_eq!(parse_lowercase(""), None);
        assert_eq!(parse_lowercase("32904_abc"), None);
        assert_eq!(parse_lowercase(&LOWER.replace('-', "_")), None);
        assert_eq!(parse_case_insensitive_lowercase(&format!("{LOWER}0")), None);
    }

    #[test]
    fn non_hex_digit_is_invalid() {
        assert_eq!(
            parse_case_insensitive_lowercase(&LOWER.replace('a', "g")),
            None
        );
    }
}
