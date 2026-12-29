// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the function of `url/url_idna_icu.cc`: `IDNToASCII`.
//!
//! The UTS 46 mapping is done by an implementation of
//! [`third_party_api::icu::Idna`], which the caller supplies. The ICU
//! handle, `CreateIDNA` and `GetUIDNA`, is part of that implementation, so
//! it is not here.
//!
//! The feature list is not given to the functions here, so the ContextJ rule
//! uses its default state, as the C++ does before a feature list exists.

use third_party_api::icu::{idna_error, Idna};
use url_4::url_features::is_using_idna_context_j_rules;
use url_s1::url_canon::CanonOutputW;

/// `IDNToASCII`: converts the host `src` to its ASCII form, and writes it to
/// `output`, which must be empty. Returns false when the name is not valid, or
/// when its ASCII form is empty, as the WHATWG URL Standard requires.
///
/// The errors that ICU reports for web compatibility are cleared first: the
/// hyphen rules, the DNS length rules and, unless the feature is off, the
/// ContextJ rule.
pub fn idn_to_ascii(idna: &dyn Idna, src: &[u16], output: &mut CanonOutputW) -> bool {
    // ICU failed.
    let Some((ascii, mut errors)) = idna.name_to_ascii(src) else {
        return false;
    };
    // Disable the "CheckHyphens" option of UTS #46, as in crbug.com/804688.
    errors &= !(idna_error::HYPHEN_3_4 | idna_error::LEADING_HYPHEN | idna_error::TRAILING_HYPHEN);
    // Disable the "VerifyDnsLength" option of UTS #46.
    errors &=
        !(idna_error::EMPTY_LABEL | idna_error::LABEL_TOO_LONG | idna_error::DOMAIN_NAME_TOO_LONG);
    // Clear any ContextJ error if the feature is not enabled.
    if !is_using_idna_context_j_rules(None) {
        errors &= !idna_error::CONTEXTJ;
    }
    if errors != 0 {
        return false;
    }
    // The ASCII form is empty if the name is empty. It is a failure, as the
    // WHATWG URL Standard says. `ICU` would report an empty label for this,
    // but `http://abc..def/` must still be allowed.
    if ascii.is_empty() {
        return false;
    }
    output.append(&ascii);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lowercases ASCII, and rejects the name "bad" and the empty name.
    struct TestIdna;

    impl Idna for TestIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            if host == "bad".encode_utf16().collect::<Vec<u16>>().as_slice() {
                return None;
            }
            Some(
                host.iter()
                    .map(|&c| {
                        if (0x41..=0x5a).contains(&c) {
                            c + 0x20
                        } else {
                            c
                        }
                    })
                    .collect(),
            )
        }
    }

    #[test]
    fn converts_a_valid_name() {
        let src: Vec<u16> = "EXAMPLE".encode_utf16().collect();
        let mut output = CanonOutputW::new();
        assert!(idn_to_ascii(&TestIdna, &src, &mut output));
        let expected: Vec<u16> = "example".encode_utf16().collect();
        assert_eq!(output.view(), expected.as_slice());
    }

    #[test]
    fn rejects_an_invalid_name() {
        let src: Vec<u16> = "bad".encode_utf16().collect();
        let mut output = CanonOutputW::new();
        assert!(!idn_to_ascii(&TestIdna, &src, &mut output));
    }

    #[test]
    fn rejects_an_empty_ascii_form() {
        let mut output = CanonOutputW::new();
        assert!(!idn_to_ascii(&TestIdna, &[], &mut output));
    }

    /// Returns the name with the given ICU `errors`, to test the error filter.
    struct ErrorIdna(u32);

    impl Idna for ErrorIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }

        fn name_to_ascii(&self, host: &[u16]) -> Option<(Vec<u16>, u32)> {
            Some((host.to_vec(), self.0))
        }
    }

    fn convert_with_errors(errors: u32) -> bool {
        let src: Vec<u16> = "a".encode_utf16().collect();
        let mut output = CanonOutputW::new();
        idn_to_ascii(&ErrorIdna(errors), &src, &mut output)
    }

    #[test]
    fn filters_the_hyphen_and_length_errors() {
        let filtered = idna_error::HYPHEN_3_4
            | idna_error::LEADING_HYPHEN
            | idna_error::TRAILING_HYPHEN
            | idna_error::EMPTY_LABEL
            | idna_error::LABEL_TOO_LONG
            | idna_error::DOMAIN_NAME_TOO_LONG;
        assert!(convert_with_errors(filtered));
    }

    #[test]
    fn contextj_error_fails_while_the_feature_is_on() {
        // The feature is enabled by default, so the ContextJ error is kept.
        assert!(!convert_with_errors(idna_error::CONTEXTJ));
    }

    #[test]
    fn other_errors_fail() {
        assert!(!convert_with_errors(idna_error::DISALLOWED));
        assert!(!convert_with_errors(idna_error::BIDI));
        assert!(!convert_with_errors(idna_error::LABEL_HAS_DOT));
        assert!(!convert_with_errors(idna_error::PUNYCODE));
        assert!(!convert_with_errors(
            idna_error::EMPTY_LABEL | idna_error::BIDI
        ));
    }
}
