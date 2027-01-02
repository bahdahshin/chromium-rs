// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/common/error_utils.{h,cc}`.

/// `ErrorUtils`: fills the `*` placeholders of an error message.
pub struct ErrorUtils;

impl ErrorUtils {
    /// `ErrorUtils::FormatErrorMessage`: replaces each `*` of `format` with the
    /// next argument.
    ///
    /// # Panics
    ///
    /// Panics if the number of placeholders and arguments differ, as the C++
    /// `CHECK`s do.
    pub fn format_error_message(format: &str, args: &[&str]) -> String {
        format_error_message_internal(format, args)
    }

    /// `ErrorUtils::FormatErrorMessageUTF16`: like
    /// [`ErrorUtils::format_error_message`], as UTF-16 code units.
    ///
    /// # Panics
    ///
    /// Panics as [`ErrorUtils::format_error_message`] does.
    pub fn format_error_message_utf16(format: &str, args: &[&str]) -> Vec<u16> {
        format_error_message_internal(format, args)
            .encode_utf16()
            .collect()
    }
}

/// `FormatErrorMessageInternal`. The text between the `*` characters is kept,
/// and every `*` takes the next argument.
fn format_error_message_internal(format: &str, args: &[&str]) -> String {
    let mut args = args.iter();
    let mut result = String::new();
    for (index, piece) in format.split('*').enumerate() {
        if index > 0 {
            let argument = args
                .next()
                .unwrap_or_else(|| panic!("More placeholders (*) than substitutions."));
            result.push_str(argument);
        }
        result.push_str(piece);
    }
    assert!(
        args.next().is_none(),
        "Fewer placeholders (*) than substitutions."
    );
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tests ErrorUtils::FormatErrorMessage which takes two placeholders.
    #[test]
    fn format_error_message_success() {
        let cases: [(&str, &str, &str, &str); 3] = [
            ("Hello * Bye *", "arg1", "arg2", "Hello arg1 Bye arg2"),
            // Ensure substitutions respect the size of the string.
            ("Hello * Bye *", &"12345"[..2], "3", "Hello 12 Bye 3"),
            // Regression test for crbug.com/41439160.
            ("Hello * Bye *", "*arg1", "*arg2", "Hello *arg1 Bye *arg2"),
        ];
        for (format, s1, s2, expected) in cases {
            assert_eq!(
                expected,
                ErrorUtils::format_error_message(format, &[s1, s2])
            );
            let expected_utf16: Vec<u16> = expected.encode_utf16().collect();
            assert_eq!(
                expected_utf16,
                ErrorUtils::format_error_message_utf16(format, &[s1, s2])
            );
        }
    }

    // Tests that we raise an error if the number of placeholders and
    // substitution arguments are not equal.
    #[test]
    #[should_panic(expected = "More placeholders")]
    fn format_error_message_more_placeholders() {
        ErrorUtils::format_error_message("Hello * Bye * *", &["arg1", "arg2"]);
    }

    #[test]
    #[should_panic(expected = "More placeholders")]
    fn format_error_message_utf16_more_placeholders() {
        ErrorUtils::format_error_message_utf16("Hello * Bye * *", &["arg1", "arg2"]);
    }

    #[test]
    #[should_panic(expected = "Fewer placeholders")]
    fn format_error_message_fewer_placeholders() {
        ErrorUtils::format_error_message("Hello * Bye", &["arg1", "arg2"]);
    }

    #[test]
    #[should_panic(expected = "Fewer placeholders")]
    fn format_error_message_utf16_fewer_placeholders() {
        ErrorUtils::format_error_message_utf16("Hello * Bye", &["arg1", "arg2"]);
    }
}
