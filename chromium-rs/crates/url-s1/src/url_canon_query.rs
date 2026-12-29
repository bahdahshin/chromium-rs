// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Query canonicalization: `url/url_canon_query.cc`.
//!
//! The query is not unescaped. Characters that are not allowed in a query are
//! escaped, and the bytes of non-ASCII characters are escaped as UTF-8. When a
//! charset converter is given, the query is converted with it first, and the
//! result is escaped the same way.

use url_4::component::Component;

use crate::canon_internal::append_escaped_char;
use crate::canon_internal::append_string_of_type;
use crate::canon_internal::is_query_char;
use crate::canon_internal::CanonChar;
use crate::canon_internal::CHAR_QUERY;
use crate::parsed::offset_of;
use crate::url_canon::CanonOutput;
use crate::url_canon::CanonOutputT;
use crate::url_canon::CharsetConverter;

/// Appends the 8-bit output of a charset converter, escaping the characters
/// that are not allowed in a query. Like `AppendRaw8BitQueryString`.
fn append_raw_8bit_query_string(source: &[u8], output: &mut CanonOutput) {
    for &c in source {
        if !is_query_char(c) {
            append_escaped_char(c, output);
        } else {
            output.push_back(c);
        }
    }
}

/// Runs the converter on `input`, which is first converted to UTF-16 if it is
/// UTF-8. The converter must not fail. Like `RunConverter`.
fn run_converter<T: CanonChar>(
    input: &[T],
    converter: &mut dyn CharsetConverter,
    output: &mut CanonOutput,
) {
    // Bad UTF-8 becomes the replacement character here, so there is no error to
    // check.
    let utf16 = T::to_utf16_units(input);
    converter.convert_from_utf16(&utf16, output);
}

/// Appends the query text, converted and escaped. Like
/// `DoConvertToQueryEncoding`.
fn do_convert_to_query_encoding<T: CanonChar>(
    input: &[T],
    converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
) {
    if let Some(converter) = converter {
        // Run the converter to get 8-bit text, then append it, escaping what
        // is needed.
        let mut eight_bit = CanonOutputT::new_raw(1024);
        run_converter(input, converter, &mut eight_bit);
        append_raw_8bit_query_string(eight_bit.view(), output);
    } else {
        // No converter: do the UTF-8 conversion here.
        append_string_of_type(input, CHAR_QUERY, output);
    }
}

/// Appends `?` and the query, or nothing for a missing query. Like
/// `DoCanonicalizeQuery`.
fn do_canonicalize_query<T: CanonChar>(
    input: Option<&[T]>,
    converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    out_query: &mut Component,
) {
    let Some(input) = input else {
        *out_query = Component::default();
        return;
    };
    output.push_back(b'?');
    out_query.begin = offset_of(output.length());
    do_convert_to_query_encoding(input, converter, output);
    out_query.len = offset_of(output.length()) - out_query.begin;
}

/// `CanonicalizeQuery`: appends `?` and the canonical query of `input`, and sets
/// `out_query` to the query, not counting the `?`. A missing query leaves
/// `out_query` invalid. `converter` may be `None`, to use UTF-8.
pub fn canonicalize_query<T: CanonChar>(
    input: Option<&[T]>,
    converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    out_query: &mut Component,
) {
    do_canonicalize_query(input, converter, output, out_query);
}

/// `ConvertUTF16ToQueryEncoding`: converts UTF-16 `input` into the query
/// encoding and escapes it, without the `?`.
pub fn convert_utf16_to_query_encoding(
    input: &[u16],
    converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
) {
    do_convert_to_query_encoding(input, converter, output);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A converter that writes each UTF-16 unit as a hex escape of its low byte.
    struct LowByte;

    impl CharsetConverter for LowByte {
        fn convert_from_utf16(&mut self, input: &[u16], output: &mut CanonOutput) {
            for unit in input {
                output.push_back((*unit & 0xff) as u8);
            }
        }
    }

    #[test]
    fn query_without_converter_escapes_spaces_and_non_ascii() {
        let mut out = CanonOutput::new();
        let mut query = Component::default();
        canonicalize_query(Some(&b"a b\xc3\xa9"[..]), None, &mut out, &mut query);
        assert_eq!(b"?a%20b%C3%A9", out.view());
        assert_eq!(Component::new(1, 11), query);
    }

    #[test]
    fn missing_query_writes_nothing() {
        let mut out = CanonOutput::new();
        let mut query = Component::default();
        canonicalize_query::<u8>(None, None, &mut out, &mut query);
        assert_eq!(b"", out.view());
        assert_eq!(Component::default(), query);
    }

    #[test]
    fn empty_query_writes_only_the_mark() {
        let mut out = CanonOutput::new();
        let mut query = Component::default();
        canonicalize_query::<u8>(Some(&b""[..]), None, &mut out, &mut query);
        assert_eq!(b"?", out.view());
        assert_eq!(Component::new(1, 0), query);
    }

    #[test]
    fn utf16_query_is_escaped_as_utf8() {
        let mut out = CanonOutput::new();
        let mut query = Component::default();
        let wide: Vec<u16> = "a\u{e9}".encode_utf16().collect();
        canonicalize_query(Some(&wide[..]), None, &mut out, &mut query);
        assert_eq!(b"?a%C3%A9", out.view());
    }

    #[test]
    fn converter_output_is_escaped() {
        let mut out = CanonOutput::new();
        let mut query = Component::default();
        let mut converter = LowByte;
        canonicalize_query(
            Some(&b"x y"[..]),
            Some(&mut converter),
            &mut out,
            &mut query,
        );
        assert_eq!(b"?x%20y", out.view());
    }

    #[test]
    fn convert_utf16_without_converter_is_escaped() {
        let mut out = CanonOutput::new();
        let wide: Vec<u16> = "\"".encode_utf16().collect();
        convert_utf16_to_query_encoding(&wide, None, &mut out);
        assert_eq!(b"%22", out.view());
    }
}
