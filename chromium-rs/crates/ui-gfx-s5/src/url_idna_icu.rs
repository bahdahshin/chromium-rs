// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the function of `url/url_idna_icu.cc`: `IDNToASCII`, in part.
//!
//! The UTS 46 mapping is done by an implementation of
//! [`third_party_api::icu::Idna`], which the caller supplies. The ICU
//! handle, `CreateIDNA` and `GetUIDNA`, is part of that implementation, so
//! it is not here.
//!
//! Not ported: the ICU error filter of `IDNToASCII`. It clears the hyphen,
//! empty label, length and ContextJ errors that ICU reports, and it depends on
//! `IsUsingIDNAContextJRules`. The `Idna` trait only returns the ASCII name or
//! `None`, so the error bits are not visible here.

use third_party_api::icu::Idna;
use url_s1::url_canon::CanonOutputW;

/// `IDNToASCII`, without the ICU error filter: converts the host `src` to its
/// ASCII form, and writes it to `output`. Returns false when the name is not
/// valid, or when its ASCII form is empty, as the WHATWG URL Standard requires.
pub fn idn_to_ascii(idna: &dyn Idna, src: &[u16], output: &mut CanonOutputW) -> bool {
    let Some(ascii) = idna.to_ascii(src) else {
        return false;
    };
    // The ASCII form is empty if the name is empty. It is a failure, as the
    // WHATWG URL Standard says.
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
}
