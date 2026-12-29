// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/net_string_util.h`.
//!
//! The header declares functions whose implementation, `net_string_util.cc`,
//! is not in any slice. They are the trait [`NetStringUtil`], which the caller
//! implements with the charset converter (ICU) and the locale upper-casing of
//! `base`. The constant is ported in full.

/// `net::kCharsetLatin1`.
pub const CHARSET_LATIN1: &str = "ISO-8859-1";

/// The string conversions of `net/base/net_string_util.h`. Each returns
/// `false` on failure, as the C++ does. The output is written on success.
pub trait NetStringUtil {
    /// `ConvertToUtf8(text, charset, output)`.
    fn convert_to_utf8(&self, text: &[u8], charset: &str, output: &mut String) -> bool;

    /// `ConvertToUtf8AndNormalize(text, charset, output)`.
    fn convert_to_utf8_and_normalize(
        &self,
        text: &[u8],
        charset: &str,
        output: &mut String,
    ) -> bool;

    /// `ConvertToUTF16(text, charset, output)`.
    fn convert_to_utf16(&self, text: &[u8], charset: &str, output: &mut Vec<u16>) -> bool;

    /// `ConvertToUTF16WithSubstitutions(text, charset, output)`.
    fn convert_to_utf16_with_substitutions(
        &self,
        text: &[u8],
        charset: &str,
        output: &mut Vec<u16>,
    ) -> bool;

    /// `ToUpperUsingLocale(str, output)`.
    fn to_upper_using_locale(&self, input: &[u16], output: &mut Vec<u16>) -> bool;
}
