// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/net_string_util_icu.cc`: the string conversions of
//! `net/base/net_string_util.h` that use ICU.
//!
//! The trait [`NetStringUtil`] of `net-base-s6` is implemented by
//! [`IcuNetStringUtil`]. The ICU calls are the trait [`IcuConversions`], which
//! the caller supplies: ICU converters by charset name, the normalization of
//! `base::ConvertToUtf8AndNormalize`, and `base::i18n::ToUpper`. No crate has
//! them.
//!
//! The charset conversions return `None` when the charset is unknown or the
//! conversion fails, as `U_FAILURE` does in C++. Then the output is left empty.

use net_base_s6::net_string_util::NetStringUtil;

/// The ICU calls of the net string conversions.
pub trait IcuConversions {
    /// `ucnv_open(charset)` and `ucnv_toAlgorithmic(UCNV_UTF8)`: the text in
    /// `charset`, as UTF-8. `None` if the converter cannot be opened or the
    /// conversion fails.
    fn charset_to_utf8(&self, text: &[u8], charset: &str) -> Option<String>;

    /// `base::CodepageToUTF16`. With `substitute` false, an invalid byte is a
    /// failure (`OnStringConversionError::FAIL`). With it true, the invalid bytes
    /// become U+FFFD (`SUBSTITUTE`).
    fn codepage_to_utf16(&self, text: &[u8], charset: &str, substitute: bool) -> Option<Vec<u16>>;

    /// The NFC normalization of `text`, as the bridge normalizer does it.
    fn normalize_nfc(&self, text: &[u16]) -> Vec<u16>;

    /// `base::i18n::ToUpper`: the full upper-case mapping of `text`.
    fn to_upper(&self, text: &[u16]) -> Vec<u16>;
}

/// `net::` string conversions that use ICU.
pub struct IcuNetStringUtil<C: IcuConversions> {
    conversions: C,
}

impl<C: IcuConversions> IcuNetStringUtil<C> {
    /// Creates the conversions over `conversions`.
    pub fn new(conversions: C) -> Self {
        Self { conversions }
    }
}

impl<C: IcuConversions> NetStringUtil for IcuNetStringUtil<C> {
    /// `ConvertToUtf8`: clears `output`, then writes the UTF-8 text on success.
    fn convert_to_utf8(&self, text: &[u8], charset: &str, output: &mut String) -> bool {
        output.clear();
        match self.conversions.charset_to_utf8(text, charset) {
            Some(converted) => {
                *output = converted;
                true
            }
            None => false,
        }
    }

    /// `ConvertToUtf8AndNormalize`: the text is converted to UTF-16 with failure
    /// on an invalid byte, normalized, and written as UTF-8. Lone surrogates
    /// become U+FFFD, as `base::UTF16ToUTF8` writes them.
    fn convert_to_utf8_and_normalize(
        &self,
        text: &[u8],
        charset: &str,
        output: &mut String,
    ) -> bool {
        output.clear();
        let Some(utf16) = self.conversions.codepage_to_utf16(text, charset, false) else {
            return false;
        };
        let normalized = self.conversions.normalize_nfc(&utf16);
        *output = String::from_utf16_lossy(&normalized);
        true
    }

    /// `ConvertToUTF16`: clears `output`, then writes the text on success. An
    /// invalid byte is a failure.
    fn convert_to_utf16(&self, text: &[u8], charset: &str, output: &mut Vec<u16>) -> bool {
        output.clear();
        match self.conversions.codepage_to_utf16(text, charset, false) {
            Some(converted) => {
                *output = converted;
                true
            }
            None => false,
        }
    }

    /// `ConvertToUTF16WithSubstitutions`: like [`Self::convert_to_utf16`], but an
    /// invalid byte becomes U+FFFD.
    fn convert_to_utf16_with_substitutions(
        &self,
        text: &[u8],
        charset: &str,
        output: &mut Vec<u16>,
    ) -> bool {
        output.clear();
        match self.conversions.codepage_to_utf16(text, charset, true) {
            Some(converted) => {
                *output = converted;
                true
            }
            None => false,
        }
    }

    /// `ToUpperUsingLocale`: always succeeds. The output is the upper-case text.
    fn to_upper_using_locale(&self, input: &[u16], output: &mut Vec<u16>) -> bool {
        *output = self.conversions.to_upper(input);
        true
    }
}
