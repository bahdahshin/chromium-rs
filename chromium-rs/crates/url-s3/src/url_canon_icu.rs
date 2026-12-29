// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The character set converter of the canonicalizer: `url/url_canon_icu.cc`.
//!
//! ICU's converter is behind the [`third_party_api::icu::Charset`] trait. The
//! C++ class installs an ICU callback for characters the set lacks, and that
//! callback is part of the converter that implements the trait. The callback's
//! text is in [`append_url_escaped_char`], for that implementation to use.

use third_party_api::icu::Charset;
use url_s1::url_canon::CanonOutput;
use url_s1::url_canon::CharsetConverter;

/// `appendURLEscapedChar`: writes the character that a set does not have as
/// `%26%23` + the decimal code point + `%3B`. That is `&#1234;` with the
/// non-digits escaped, as Netscape did.
pub fn append_url_escaped_char(code_point: u32, output: &mut CanonOutput) {
    output.append(b"%26%23");
    output.append(code_point.to_string().as_bytes());
    output.append(b"%3B");
}

/// `IcuCharsetConverter`: a [`CharsetConverter`] over a character set.
///
/// The converter is not owned. Its lifetime must cover this value.
pub struct IcuCharsetConverter<'a> {
    converter: &'a dyn Charset,
}

impl<'a> IcuCharsetConverter<'a> {
    /// `IcuCharsetConverter(UConverter*)`.
    pub fn new(converter: &'a dyn Charset) -> Self {
        Self { converter }
    }
}

impl CharsetConverter for IcuCharsetConverter<'_> {
    /// `ConvertFromUtf16`: appends the converted text to `output`.
    fn convert_from_utf16(&mut self, input: &[u16], output: &mut CanonOutput) {
        output.append(&self.converter.encode_query(input));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Ascii;

    impl Charset for Ascii {
        fn encode_query(&self, text: &[u16]) -> Vec<u8> {
            let mut out = CanonOutput::new();
            for &unit in text {
                if unit < 0x80 {
                    out.push_back(unit as u8);
                } else {
                    append_url_escaped_char(u32::from(unit), &mut out);
                }
            }
            out.view().to_vec()
        }
    }

    #[test]
    fn escaped_character_reference() {
        let mut output = CanonOutput::new();
        append_url_escaped_char(0x4e2d, &mut output);
        assert_eq!(output.view(), b"%26%2320013%3B");
    }

    #[test]
    fn converter_appends_the_set_output() {
        let mut converter = IcuCharsetConverter::new(&Ascii);
        let mut output = CanonOutput::new();
        output.append(b"a=");
        let input: Vec<u16> = "b\u{4e2d}".encode_utf16().collect();
        converter.convert_from_utf16(&input, &mut output);
        assert_eq!(output.view(), b"a=b%26%2320013%3B");
    }
}
