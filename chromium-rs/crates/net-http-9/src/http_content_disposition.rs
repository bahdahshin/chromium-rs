// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_content_disposition.{h,cc}`.
//!
//! Charset conversion and Unicode normalization are not part of this crate.
//! The caller supplies them through `CharsetConverter`.

use chromium_base::strings::base64_decode;
use chromium_base::strings::is_string_utf8;
use http_util::{is_token, trim_lws, NameValuePairsIterator, ValuesIterator};

use crate::headers::ResponseHeaders;

/// The response header that carries the disposition.
const CONTENT_DISPOSITION_HEADER: &str = "Content-Disposition";

/// Charset conversion. These functions correspond to `net/base/net_string_util.h`
/// and `base/strings/sys_string_conversions.h`. The caller supplies them.
pub trait CharsetConverter {
    /// `ConvertToUTF16`: decodes `text` in `charset`. Returns `None` if the
    /// charset is unknown or the text is not valid in it.
    fn convert_to_utf16(&self, text: &[u8], charset: &str) -> Option<Vec<u16>>;

    /// `ConvertToUtf8`: decodes `text` in `charset` to UTF-8.
    fn convert_to_utf8(&self, text: &[u8], charset: &str) -> Option<String>;

    /// `ConvertToUtf8AndNormalize`: like [`Self::convert_to_utf8`], then Unicode
    /// NFC normalization.
    fn convert_to_utf8_and_normalize(&self, text: &[u8], charset: &str) -> Option<String>;

    /// `WideToUTF8(SysNativeMBToWide(text))`: decodes `text` in the native
    /// multibyte encoding. Invalid input is replaced.
    fn native_mb_to_utf8(&self, text: &[u8]) -> String;
}

/// `HttpContentDisposition::Type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispositionType {
    Inline,
    Attachment,
}

/// Bits for [`HttpContentDisposition::parse_result_flags`]. These are used for
/// download metrics. The values are combined with `|`.
pub mod flags {
    /// No flags. The header is invalid.
    pub const INVALID: u32 = 0;
    /// A valid disposition-type is present.
    pub const HAS_DISPOSITION_TYPE: u32 = 1 << 0;
    /// The disposition-type is not "inline" or "attachment".
    pub const HAS_UNKNOWN_DISPOSITION_TYPE: u32 = 1 << 1;
    /// Has a valid non-empty "filename" attribute.
    pub const HAS_FILENAME: u32 = 1 << 2;
    /// Has a valid non-empty "filename*" attribute.
    pub const HAS_EXT_FILENAME: u32 = 1 << 3;
    /// The "filename" value contains non-ASCII characters.
    pub const HAS_NON_ASCII_STRINGS: u32 = 1 << 4;
    /// The "filename" value contains percent-encoding.
    pub const HAS_PERCENT_ENCODED_STRINGS: u32 = 1 << 5;
    /// The "filename" value contains RFC 2047 encoded words.
    pub const HAS_RFC2047_ENCODED_STRINGS: u32 = 1 << 6;
    /// The filename starts with a single quote.
    pub const HAS_SINGLE_QUOTED_FILENAME: u32 = 1 << 7;
}

/// The parsed Content-Disposition header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpContentDisposition {
    type_: DispositionType,
    filename: String,
    parse_result_flags: u32,
}

impl HttpContentDisposition {
    /// Uses the first Content-Disposition header of `headers`. Only the first
    /// one is read. The HTTP code guarantees that all of them are identical,
    /// but other sources may not guarantee it.
    ///
    /// With no header, or an empty one, the result is inline with no filename.
    pub fn from_headers(
        headers: &impl ResponseHeaders,
        referrer_charset: &str,
        converter: &impl CharsetConverter,
    ) -> Self {
        let mut result = Self::initial();
        if let Some(header) = headers.enumerate_header(CONTENT_DISPOSITION_HEADER) {
            result.parse(header, referrer_charset, converter);
        }
        result
    }

    /// For when no [`ResponseHeaders`] is available. The result is the same as
    /// [`Self::from_headers`]. Pass either the first header, or all headers
    /// joined with ", ". Do not pass a later header on its own, even if the first
    /// one is invalid.
    pub fn from_header_value(
        header: &[u8],
        referrer_charset: &str,
        converter: &impl CharsetConverter,
    ) -> Self {
        let mut result = Self::initial();
        // The first comma-separated value, empty values included.
        if let Some(first) = ValuesIterator::new(header, b',', false).next() {
            result.parse(first, referrer_charset, converter);
        }
        result
    }

    fn initial() -> Self {
        HttpContentDisposition {
            type_: DispositionType::Inline,
            filename: String::new(),
            parse_result_flags: flags::INVALID,
        }
    }

    /// True for an attachment.
    pub fn is_attachment(&self) -> bool {
        self.type_ == DispositionType::Attachment
    }

    /// The disposition type.
    pub fn disposition_type(&self) -> DispositionType {
        self.type_
    }

    /// The filename. Empty if there is none.
    pub fn filename(&self) -> &str {
        &self.filename
    }

    /// A combination of the values in [`flags`].
    pub fn parse_result_flags(&self) -> u32 {
        self.parse_result_flags
    }

    /// Parses `header` (RFC 6266 section 4.1):
    ///
    /// ```text
    /// content-disposition = "Content-Disposition" ":"
    ///                        disposition-type *( ";" disposition-parm )
    /// ```
    fn parse(&mut self, header: &[u8], referrer_charset: &str, converter: &impl CharsetConverter) {
        let params = self.consume_disposition_type(header);

        let mut filename: String = String::new();
        let mut ext_filename: String = String::new();

        let mut iter = NameValuePairsIterator::new(params, b';');
        while iter.get_next() {
            if filename.is_empty() && iter.name().eq_ignore_ascii_case(b"filename") {
                if let Some(decoded) = decode_filename_value(
                    iter.value(),
                    referrer_charset,
                    &mut self.parse_result_flags,
                    converter,
                ) {
                    filename = decoded;
                }
                if !filename.is_empty() {
                    self.parse_result_flags |= flags::HAS_FILENAME;
                    if filename.starts_with('\'') {
                        self.parse_result_flags |= flags::HAS_SINGLE_QUOTED_FILENAME;
                    }
                }
            } else if ext_filename.is_empty() && iter.name().eq_ignore_ascii_case(b"filename*") {
                // The result is ignored. On failure, `ext_filename` stays empty.
                if let Some(decoded) = decode_ext_value(iter.raw_value(), converter) {
                    ext_filename = decoded;
                }
                if !ext_filename.is_empty() {
                    self.parse_result_flags |= flags::HAS_EXT_FILENAME;
                }
            }
        }

        // The extended name wins over the plain one.
        self.filename = if ext_filename.is_empty() {
            filename.clone()
        } else {
            ext_filename
        };

        if filename.starts_with('\'') {
            self.parse_result_flags |= flags::HAS_SINGLE_QUOTED_FILENAME;
        }
    }

    /// Reads the disposition-type from the start of `header`. Sets `type_`.
    /// Returns the rest of `header` after the first ';', or an empty slice when
    /// there is none.
    fn consume_disposition_type<'a>(&mut self, header: &'a [u8]) -> &'a [u8] {
        let mut parts = header.splitn(2, |&b| b == b';');
        let type_part = parts.next().unwrap_or(&[]);
        let rest = parts.next();

        let disposition = trim_lws(type_part);

        // If the disposition-type is not a valid token, the header is malformed
        // and the whole value is treated as parameters.
        if disposition.is_empty() || !is_token(disposition) {
            return header;
        }

        self.parse_result_flags |= flags::HAS_DISPOSITION_TYPE;

        if disposition.eq_ignore_ascii_case(b"inline") {
            self.type_ = DispositionType::Inline;
        } else if disposition.eq_ignore_ascii_case(b"attachment") {
            self.type_ = DispositionType::Attachment;
        } else {
            self.parse_result_flags |= flags::HAS_UNKNOWN_DISPOSITION_TYPE;
            self.type_ = DispositionType::Attachment;
        }

        rest.unwrap_or(&[])
    }
}

/// One piece of a string split by a set of delimiters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Token<'a> {
    is_delim: bool,
    piece: &'a [u8],
}

/// Splits `input` into runs of non-delimiter bytes. Every delimiter byte is a
/// token of its own. Empty runs are not returned. This is
/// `StringViewTokenizer` with `RETURN_DELIMS`.
fn tokens_with_delims<'a>(input: &'a [u8], delims: &[u8]) -> Vec<Token<'a>> {
    let mut tokens = Vec::new();
    let mut start = 0;
    for (i, b) in input.iter().enumerate() {
        if delims.contains(b) {
            if start < i {
                tokens.push(Token {
                    is_delim: false,
                    piece: sub(input, start, i),
                });
            }
            tokens.push(Token {
                is_delim: true,
                piece: sub(input, i, i + 1),
            });
            start = i + 1;
        }
    }
    if start < input.len() {
        tokens.push(Token {
            is_delim: false,
            piece: sub(input, start, input.len()),
        });
    }
    tokens
}

/// The non-empty runs of `input` between `delims`. This is `StringViewTokenizer`
/// with default options.
fn split_nonempty<'a>(input: &'a [u8], delims: &[u8]) -> Vec<&'a [u8]> {
    input
        .split(|b| delims.contains(b))
        .filter(|piece| !piece.is_empty())
        .collect()
}

/// `input[start..end]`, or an empty slice if the range is not valid.
fn sub(input: &[u8], start: usize, end: usize) -> &[u8] {
    input.get(start..end).unwrap_or(&[])
}

/// Decodes a "Q" encoded string (RFC 2047 section 4.2). It is like
/// quoted-printable. Returns `None` if the input is not valid.
fn decode_q_encoding(input: &[u8]) -> Option<Vec<u8>> {
    let mut output = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let c = *input.get(i)?;
        if c == b'_' {
            output.push(b' ');
            i += 1;
        } else if c == b'=' {
            // The '=' needs two hex digits after it.
            if input.len() - i < 3 {
                return None;
            }
            let high = char::from(*input.get(i + 1)?).to_digit(16)?;
            let low = char::from(*input.get(i + 2)?).to_digit(16)?;
            output.push(u8::try_from(high * 16 + low).ok()?);
            i += 3;
        } else if 0x20 < c && c < 0x7F && c != b'?' {
            // In a Q-encoded word, only printable ASCII represents itself.
            output.push(c);
            i += 1;
        } else {
            return None;
        }
    }
    Some(output)
}

/// Decodes a "Q" or "B" encoded string (RFC 2047 section 4). `charset` is the
/// charset of the decoded bytes.
fn decode_bq_encoding(
    part: &[u8],
    is_b_encoding: bool,
    charset: &str,
    converter: &impl CharsetConverter,
) -> Option<String> {
    let decoded: Vec<u8> = if is_b_encoding {
        base64_decode(std::str::from_utf8(part).ok()?)?
    } else {
        decode_q_encoding(part)?
    };

    if decoded.is_empty() {
        return Some(String::new());
    }
    converter.convert_to_utf8(&decoded, charset)
}

/// Decodes one word of a filename value. Returns whether it was an RFC 2047
/// encoded word, and the decoded text. Returns `None` if the word is not valid.
/// This may add flags to `parse_result_flags`, which the caller ignores when
/// the value fails.
fn decode_word(
    encoded_word: &[u8],
    referrer_charset: &str,
    parse_result_flags: &mut u32,
    converter: &impl CharsetConverter,
) -> Option<(bool, String)> {
    if encoded_word.is_empty() {
        return Some((false, String::new()));
    }

    if !encoded_word.is_ascii() {
        // Try UTF-8, then the referrer charset, then the native charset.
        let utf8 = std::str::from_utf8(encoded_word)
            .ok()
            .filter(|text| is_string_utf8(text));
        let output = if let Some(text) = utf8 {
            text.to_owned()
        } else {
            let from_referrer = if referrer_charset.is_empty() {
                None
            } else {
                converter
                    .convert_to_utf16(encoded_word, referrer_charset)
                    .map(|units| String::from_utf16_lossy(&units))
            };
            from_referrer.unwrap_or_else(|| converter.native_mb_to_utf8(encoded_word))
        };
        *parse_result_flags |= flags::HAS_NON_ASCII_STRINGS;
        return Some((false, output));
    }

    // RFC 2047: =?charset?<E>?<encoded string>?= where <E> is "B" or "Q". The
    // length limit of 72 bytes is not enforced, because many servers send
    // longer words.
    let mut decoded_word = String::new();
    let mut is_rfc2047 = true;
    let mut part_index = 0;
    let mut charset = String::new();
    let mut is_b_encoding = false;
    // Empty tokens are skipped, as in the C++ tokenizer.
    for part in split_nonempty(encoded_word, b"?") {
        if !is_rfc2047 {
            break;
        }
        match part_index {
            0 => {
                if part != b"=" {
                    is_rfc2047 = false;
                } else {
                    part_index += 1;
                }
            }
            1 => {
                // The charset is checked when it is used.
                charset = String::from_utf8_lossy(part).into_owned();
                part_index += 1;
            }
            2 => match part {
                [b'b' | b'B'] => {
                    is_b_encoding = true;
                    part_index += 1;
                }
                [b'q' | b'Q'] => {
                    part_index += 1;
                }
                _ => {
                    is_rfc2047 = false;
                }
            },
            3 => {
                // An invalid B or Q encoding fails the whole word. It is not
                // passed through.
                decoded_word = decode_bq_encoding(part, is_b_encoding, &charset, converter)?;
                part_index += 1;
            }
            4 => {
                // Two encoded words in a row, or an encoded word followed by
                // plain text, are an error.
                if part != b"=" {
                    return None;
                }
                part_index += 1;
            }
            _ => {
                return None;
            }
        }
    }

    if is_rfc2047 {
        if encoded_word.last() == Some(&b'=') {
            *parse_result_flags |= flags::HAS_RFC2047_ENCODED_STRINGS;
            return Some((true, decoded_word));
        }
        // The encoded word ends early with '?', or has an extra '?'.
        return None;
    }

    // Not handling 'especial' characters quoted with '\' is fine here. This is
    // a web browser, not an email client.
    //
    // This is what IE6/7 does: %-escaped UTF-8.
    let decoded = unescape_binary_url_component(encoded_word);
    if decoded != encoded_word {
        *parse_result_flags |= flags::HAS_PERCENT_ENCODED_STRINGS;
    }
    // Other charsets could be tried here. IE does not support them, but some
    // servers send %-escaped text in the origin charset. This is not done.
    let text = String::from_utf8(decoded)
        .ok()
        .filter(|text| is_string_utf8(text))?;
    Some((false, text))
}

/// Decodes a "filename" or "name" value. It may be a token or a quoted-string.
/// RFC 2047 encoding and non-ASCII text are also accepted. Non-ASCII text is
/// read with `referrer_charset`. Returns `None` if the value is not valid.
///
/// Flags for the value are added to `parse_result_flags` only on success, and
/// only when the decoded value is not empty.
fn decode_filename_value(
    input: &[u8],
    referrer_charset: &str,
    parse_result_flags: &mut u32,
    converter: &impl CharsetConverter,
) -> Option<String> {
    let mut current_parse_result_flags: u32 = 0;
    let mut decoded_value = String::new();
    let mut is_previous_token_rfc2047 = true;

    // Tokenize on whitespace. The delimiters are kept.
    for token in tokens_with_delims(input, b" \t\n\r") {
        if token.is_delim {
            // After a plain token, a delimiter becomes a space. After an
            // RFC 2047 word it is dropped.
            if !is_previous_token_rfc2047 {
                decoded_value.push(' ');
            }
            continue;
        }
        // A single multibyte character split across adjacent encoded words is
        // not supported. Firefox and Thunderbird do not support it either.
        let (is_rfc2047, decoded) = decode_word(
            token.piece,
            referrer_charset,
            &mut current_parse_result_flags,
            converter,
        )?;
        is_previous_token_rfc2047 = is_rfc2047;
        decoded_value.push_str(&decoded);
    }

    if !decoded_value.is_empty() {
        *parse_result_flags |= current_parse_result_flags;
    }
    Some(decoded_value)
}

/// Splits an ext-value into its charset and value-chars. The language is
/// ignored. Returns `None` if the structure is wrong.
///
///   ext-value = charset "'" [ language ] "'" value-chars
fn parse_ext_value_components(input: &[u8]) -> Option<(&[u8], &[u8])> {
    let mut charset: &[u8] = &[];
    let mut value: &[u8] = &[];
    let mut num_delims_seen = 0;
    for token in tokens_with_delims(input, b"'") {
        if token.is_delim {
            num_delims_seen += 1;
            continue;
        }
        match num_delims_seen {
            0 => charset = token.piece,
            1 => {} // The language is ignored.
            2 => value = token.piece,
            _ => return None,
        }
    }
    if num_delims_seen != 2 {
        return None;
    }
    if charset.is_empty() || value.is_empty() {
        return None;
    }
    Some((charset, value))
}

/// Decodes an RFC 5987 ext-value (the value of "filename*").
///
/// Returns `None` on failure. Returns an empty string when the value is not
/// ASCII, which is accepted but gives no filename.
///
/// The grammar is in RFC 5987 section 3.2:
///
///   ext-value     = charset  "'" [ language ] "'" value-chars
///   value-chars   = *( pct-encoded / attr-char )
///   pct-encoded   = "%" HEXDIG HEXDIG
fn decode_ext_value(param_value: &[u8], converter: &impl CharsetConverter) -> Option<String> {
    if param_value.contains(&b'"') {
        return None;
    }

    let (charset, value) = parse_ext_value_components(param_value)?;
    // The charset is a name, so it must be text. A name that is not text is
    // not a charset the converter knows.
    let charset = std::str::from_utf8(charset).ok()?;

    // RFC 5987 values are ASCII.
    if !value.is_ascii() {
        return Some(String::new());
    }

    let unescaped = unescape_binary_url_component(value);
    converter.convert_to_utf8_and_normalize(&unescaped, charset)
}

/// Decodes each %XX escape to its byte. Other bytes are kept, and a '+' is not
/// changed to a space. This is `base::UnescapeBinaryURLComponent` with
/// `UnescapeRule::NORMAL`.
fn unescape_binary_url_component(input: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if let (Some(&b'%'), Some(high), Some(low)) = (
            input.get(i),
            input.get(i + 1).and_then(|&c| char::from(c).to_digit(16)),
            input.get(i + 2).and_then(|&c| char::from(c).to_digit(16)),
        ) {
            // Both digits are below 16, so the sum fits in a byte.
            output.push(u8::try_from(high * 16 + low).unwrap_or(0));
            i += 3;
        } else {
            output.push(*input.get(i).unwrap_or(&0));
            i += 1;
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_util::trim_lws;

    /// A test double for charset conversion. It converts only UTF-8. It does
    /// not normalize. Tests that need another charset, or NFC normalization,
    /// are not ported. See the crate documentation.
    struct Utf8Only;

    impl CharsetConverter for Utf8Only {
        fn convert_to_utf16(&self, text: &[u8], charset: &str) -> Option<Vec<u16>> {
            if !charset.eq_ignore_ascii_case("utf-8") {
                return None;
            }
            let text = std::str::from_utf8(text).ok()?;
            Some(text.encode_utf16().collect())
        }

        fn convert_to_utf8(&self, text: &[u8], charset: &str) -> Option<String> {
            if !charset.eq_ignore_ascii_case("utf-8") {
                return None;
            }
            String::from_utf8(text.to_vec()).ok()
        }

        fn convert_to_utf8_and_normalize(&self, text: &[u8], charset: &str) -> Option<String> {
            // The fake does not normalize.
            self.convert_to_utf8(text, charset)
        }

        fn native_mb_to_utf8(&self, text: &[u8]) -> String {
            String::from_utf8_lossy(text).into_owned()
        }
    }

    /// Response headers for the tests. Values have their LWS trimmed, as the
    /// HTTP header parser does.
    #[derive(Default)]
    struct Headers(Vec<(&'static str, Vec<u8>)>);

    impl Headers {
        fn with(mut self, name: &'static str, value: &[u8]) -> Self {
            self.0.push((name, trim_lws(value).to_vec()));
            self
        }
    }

    impl ResponseHeaders for Headers {
        fn header_values(&self, name: &str) -> Vec<&[u8]> {
            self.0
                .iter()
                .filter(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_slice())
                .collect()
        }
    }

    /// Builds the value both ways that the C++ test does, from headers and from
    /// the string. The results must be equal.
    fn create(header_value: &[u8], charset: &str) -> [HttpContentDisposition; 2] {
        let headers = Headers::default().with(CONTENT_DISPOSITION_HEADER, header_value);
        let from_headers = HttpContentDisposition::from_headers(&headers, charset, &Utf8Only);
        let normalized = headers
            .get_normalized_header(CONTENT_DISPOSITION_HEADER)
            .unwrap_or_default();
        let from_string =
            HttpContentDisposition::from_header_value(&normalized, charset, &Utf8Only);
        [from_headers, from_string]
    }

    #[test]
    fn filename() {
        // (header, referrer charset, expected filename). Cases that need a charset
        // other than UTF-8, or NFC normalization, are left out.
        let tests: &[(&[u8], &str, &str)] = &[
            // Forms of Content-Disposition that web servers send.
            (b"inline; filename=\"abcde.pdf\"", "", "abcde.pdf"),
            (b"inline;filename=\"abcde.pdf\"", "", "abcde.pdf"),
            (b"  inline   ; filename=\"abcde.pdf\"", "", "abcde.pdf"),
            (b"\t\tinline\t\t; filename=\"abcde.pdf\"", "", "abcde.pdf"),
            (b"attachment; filename=abcde.pdf", "", "abcde.pdf"),
            (b"attachment; filename=abc,de.pdf", "", "abc"),
            (b"filename=abcde.pdf", "", "abcde.pdf"),
            (b"filename= abcde.pdf", "", "abcde.pdf"),
            (b"filename =abcde.pdf", "", "abcde.pdf"),
            (b"filename = abcde.pdf", "", "abcde.pdf"),
            (b"filename\t=abcde.pdf", "", "abcde.pdf"),
            (b"filename \t\t  =abcde.pdf", "", "abcde.pdf"),
            (b"inline; filename=\"abc%20de.pdf\"", "", "abc de.pdf"),
            // Name values are not synonyms for filename.
            (b"inline; name=\"abcde.pdf\"", "", ""),
            (b"attachment; name=abcde.pdf", "", ""),
            (b"name=abcde.pdf", "", ""),
            // Unbalanced quotation mark.
            (b"filename=\"abcdef.pdf", "", "abcdef.pdf"),
            // Whitespace is converted to a space.
            (b"inline; filename=\"abc  \tde.pdf\"", "", "abc   de.pdf"),
            // %-escaped UTF-8.
            (
                b"attachment; filename=\"%EC%98%88%EC%88%A0%20%EC%98%88%EC%88%A0.jpg\"",
                "",
                "\u{c608}\u{c220} \u{c608}\u{c220}.jpg",
            ),
            (
                b"attachment; filename=\"%F0%90%8C%B0%F0%90%8C%B1abc.jpg\"",
                "",
                "\u{10330}\u{10331}abc.jpg",
            ),
            (
                b"attachment; filename=\"%EC%98%88%EC%88%A0 \t%EC%98%88%EC%88%A0.jpg\"",
                "",
                "\u{c608}\u{c220}  \u{c608}\u{c220}.jpg",
            ),
            // Characters that should not be displayed are still decoded.
            (
                b"attachment; filename=%E5%B2%A1%E3%80%80%E5%B2%A1.txt",
                "",
                "\u{5ca1}\u{3000}\u{5ca1}.txt",
            ),
            // RFC 2047 with UTF-8 and the Q and B encodings.
            (
                b"attachment; filename==?utf-8?Q?=E8=8A=B8=E8=A1=93_3=2Epng?=",
                "",
                "\u{82b8}\u{8853} 3.png",
            ),
            (
                b"attachment; filename==?utf-8?Q?=F0=90=8C=B0_3=2Epng?=",
                "",
                "\u{10330} 3.png",
            ),
            // A space after an encoded word is removed.
            // Non-ASCII that is valid UTF-8 is used as is, whatever the referrer
            // charset.
            (b"attachment; filename=caf\xc3\xa9.png", "iso-8859-1", "caf\u{e9}.png"),
            (b"attachment; filename=caf\xc3\xa9.png", "", "caf\u{e9}.png"),
            // Failure cases. Each gives an empty filename.
            (b"attachment; filename==?iiso88591?Q?caf=EG?=", "", ""),
            (b"attachment; filename==?iso88591?Q?caf=E3?", "", ""),
            (b"attachment; filename==?iso88591?Q?caf=E3?==", "", ""),
            (b"attachment; filename==?iso88591?Q?caf=E3?=?", "", ""),
            (b"attachment; filename==?iso88591?Q?caf=E3?=?=", "", ""),
            (b"attachment; filename==?windows-1252?Q?=63=61=E?=", "", ""),
            (b"attachment; filename=%EC%98%88%EC%88%A", "", ""),
            (b"attachment; filename=%B7%DD%BD%D1.png", "", ""),
            (
                b"attachment; filename==?windows-1252?Q?caf=E3?=                =?iso-8859-7?b?4eIucG5nCg==?=",
                "",
                "",
            ),
            // RFC 5987 tests. See http://tools.ietf.org/html/rfc5987.
            (b"attachment; filename*=foo.html", "", ""),
            (b"attachment; filename*=foo'.html", "", ""),
            (b"attachment; filename*=''foo'.html", "", ""),
            (b"attachment; filename*=''foo.html'", "", ""),
            (b"attachment; filename*=''f\"oo\".html'", "", ""),
            (b"attachment; filename*=bogus_charset''foo.html'", "", ""),
            (b"attachment; filename*='en'foo.html'", "", ""),
            (b"attachment; filename*=utf-8'en'foo.html", "", "foo.html"),
            (
                b"attachment; filename*=utf-8'en'%E5%B2%A1%E3%80%80%E5%B2%A1.txt",
                "",
                "\u{5ca1}\u{3000}\u{5ca1}.txt",
            ),
            // A charset cannot be omitted.
            (b"attachment; filename*='es'f\xfa.html'", "", ""),
            // Non-ASCII bytes are not allowed in the value.
            (b"attachment; filename*=iso-8859-1'es'f\xfa.html", "", ""),
            (b"attachment; filename*=utf-8'es'f\xce\xba.html", "", ""),
            // Filename* converted from the Q-encoded tests above.
            (
                b"attachment; filename*=utf-8''%E8%8A%B8%E8%A1%93%203%2Epng",
                "",
                "\u{82b8}\u{8853} 3.png",
            ),
            (
                b"attachment; filename*=utf-8''%F0%90%8C%B0 3.png",
                "",
                "\u{10330} 3.png",
            ),
            // Several filename, filename* and name parameters.
            (b"attachment; name=\"foo\"; filename=\"bar\"", "", "bar"),
            (b"attachment; filename=\"bar\"; name=\"foo\"", "", "bar"),
            (b"attachment; filename=\"bar\"; filename*=utf-8''baz", "", "baz"),
            // http://greenbytes.de/tech/tc2231/ filename* cases.
            (b"attachment; filename*=UTF-8''foo-%c3%a4-%e2%82%ac.html", "", "foo-\u{e4}-\u{20ac}.html"),
            // No charset: the value is not decoded.
            (b"attachment; filename*=''foo-%c3%a4-%e2%82%ac.html", "", ""),
            // A space before the '=' makes the name "filename *", which does not match.
            (b"attachment; filename *=UTF-8''foo-%c3%a4.html", "", ""),
            (b"attachment; filename*= UTF-8''foo-%c3%a4.html", "", "foo-\u{e4}.html"),
            (b"attachment; filename* =UTF-8''foo-%c3%a4.html", "", "foo-\u{e4}.html"),
            // A quoted ext-value is an error.
            (b"attachment; filename*=\"UTF-8''foo-%c3%a4.html\"", "", ""),
            (
                b"attachment; filename=\"foo-ae.html\"; filename*=UTF-8''foo-%c3%a4.html",
                "",
                "foo-\u{e4}.html",
            ),
            (
                b"attachment; filename*=UTF-8''foo-%c3%a4.html; filename=\"foo-ae.html\"",
                "",
                "foo-\u{e4}.html",
            ),
            (b"attachment; foobar=x; filename=\"foo.html\"", "", "foo.html"),
        ];
        for (header, referrer_charset, expected) in tests {
            for cd in create(header, referrer_charset) {
                assert_eq!(
                    *expected,
                    cd.filename(),
                    "Failed on input: {}",
                    String::from_utf8_lossy(header)
                );
            }
        }
    }

    // Test cases from http://greenbytes.de/tech/tc2231/.
    #[test]
    fn tc2231() {
        let tests: &[(&[u8], DispositionType, &str)] = &[
            // inlonly
            (b"inline", DispositionType::Inline, ""),
            // inlonlyquoted
            (b"\"inline\"", DispositionType::Inline, ""),
            // inlwithasciifilename
            (
                b"inline; filename=\"foo.html\"",
                DispositionType::Inline,
                "foo.html",
            ),
            // inlwithfnattach
            (
                b"inline; filename=\"Not an attachment!\"",
                DispositionType::Inline,
                "Not an attachment!",
            ),
            // inlwithasciifilenamepdf
            (
                b"inline; filename=\"foo.pdf\"",
                DispositionType::Inline,
                "foo.pdf",
            ),
            // attonly
            (b"attachment", DispositionType::Attachment, ""),
            // attonlyquoted
            (b"\"attachment\"", DispositionType::Inline, ""),
            // attonlyucase
            (b"ATTACHMENT", DispositionType::Attachment, ""),
            // attwithasciifilename
            (
                b"attachment; filename=\"foo.html\"",
                DispositionType::Attachment,
                "foo.html",
            ),
            // attwithasciifnescapedchar
            (
                b"attachment; filename=\"f\\oo.html\"",
                DispositionType::Attachment,
                "foo.html",
            ),
            // attwithasciifnescapedquote
            (
                b"attachment; filename=\"\\\"quoting\\\" tested.html\"",
                DispositionType::Attachment,
                "\"quoting\" tested.html",
            ),
            // attwithquotedsemicolon
            (
                b"attachment; filename=\"Here's a semicolon;.html\"",
                DispositionType::Attachment,
                "Here's a semicolon;.html",
            ),
            // attwithfilenameandextparam
            (
                b"attachment; foo=\"bar\"; filename=\"foo.html\"",
                DispositionType::Attachment,
                "foo.html",
            ),
            // attwithfilenameandextparamescaped
            (
                b"attachment; foo=\"\\\"\\\\\";filename=\"foo.html\"",
                DispositionType::Attachment,
                "foo.html",
            ),
            // attwithasciifilenameucase
            (
                b"attachment; FILENAME=\"foo.html\"",
                DispositionType::Attachment,
                "foo.html",
            ),
            // attwithasciifilenamenq
            (
                b"attachment; filename=foo.html",
                DispositionType::Attachment,
                "foo.html",
            ),
            // attwithasciifilenamenqs. tc2231 says this should fail to parse.
            (
                b"attachment; filename=foo.html ;",
                DispositionType::Attachment,
                "foo.html",
            ),
            // attemptyparam. tc2231 says this should fail to parse.
            (
                b"attachment; ;filename=foo",
                DispositionType::Attachment,
                "foo",
            ),
            // attwithasciifilenamenqws. tc2231 says this should fail to parse.
            (
                b"attachment; filename=foo bar.html",
                DispositionType::Attachment,
                "foo bar.html",
            ),
            // attwithfntokensq
            (
                b"attachment; filename='foo.bar'",
                DispositionType::Attachment,
                "'foo.bar'",
            ),
            // attwithutf8fnplain. The UTF-8 name is decoded even though tc2231 says not to.
            (
                b"attachment; filename=\"foo-\xC3\xA4.html\"",
                DispositionType::Attachment,
                "foo-\u{e4}.html",
            ),
            // attwithfnrawpctenca. The C++ comment says this should be "foo-%41.html".
            (
                b"attachment; filename=\"foo-%41.html\"",
                DispositionType::Attachment,
                "foo-A.html",
            ),
            // attwithfnusingpct
            (
                b"attachment; filename=\"50%.html\"",
                DispositionType::Attachment,
                "50%.html",
            ),
            // attwithfnrawpctencaq
            (
                b"attachment; filename=\"foo-%\\41.html\"",
                DispositionType::Attachment,
                "foo-A.html",
            ),
            // attwithnamepct. The value is skipped, as in other browsers.
            (
                b"attachment; name=\"foo-%41.html\"",
                DispositionType::Attachment,
                "",
            ),
            // attwithfnrawpctenclong
            (
                b"attachment; filename=\"foo-%c3%a4-%e2%82%ac.html\"",
                DispositionType::Attachment,
                "foo-\u{e4}-\u{20ac}.html",
            ),
            // attwithasciifilenamews1
            (
                b"attachment; filename =\"foo.html\"",
                DispositionType::Attachment,
                "foo.html",
            ),
            // attwith2filenames. tc2231 says this should fail to parse.
            (
                b"attachment; filename=\"foo.html\"; filename=\"bar.html\"",
                DispositionType::Attachment,
                "foo.html",
            ),
            // attfnbrokentoken
            (
                b"attachment; filename=foo[1](2).html",
                DispositionType::Attachment,
                "foo[1](2).html",
            ),
            // attfnbrokentokenutf. tc2231 says this should fail to parse.
            (
                b"attachment; filename=foo-\xC3\xA4.html",
                DispositionType::Attachment,
                "foo-\u{e4}.html",
            ),
            // attmissingdisposition. tc2231 says this should fail to parse.
            (b"filename=foo.html", DispositionType::Inline, "foo.html"),
            // attmissingdisposition2
            (
                b"x=y; filename=foo.html",
                DispositionType::Inline,
                "foo.html",
            ),
            // attmissingdisposition3. Firefox gets "qux".
            (
                b"\"foo; filename=bar;baz\"; filename=qux",
                DispositionType::Inline,
                "",
            ),
            // attmissingdisposition4
            (
                b"filename=foo.html, filename=bar.html",
                DispositionType::Inline,
                "foo.html",
            ),
            // emptydisposition
            (b"; filename=foo.html", DispositionType::Inline, "foo.html"),
            // attandinline
            (
                b"inline; attachment; filename=foo.html",
                DispositionType::Inline,
                "",
            ),
            // attandinline2
            (
                b"attachment; inline; filename=foo.html",
                DispositionType::Attachment,
                "",
            ),
            // attbrokenquotedfn
            (
                b"attachment; filename=\"foo.html\".txt",
                DispositionType::Attachment,
                "foo.html\".txt",
            ),
            // attbrokenquotedfn2
            (
                b"attachment; filename=\"bar",
                DispositionType::Attachment,
                "bar",
            ),
            // attbrokenquotedfn3
            (
                b"attachment; filename=foo\"bar;baz\"qux",
                DispositionType::Attachment,
                "foo\"bar;baz\"qux",
            ),
            // attmultinstances. tc2231 says this should fail to parse.
            (
                b"attachment; filename=foo.html, attachment; filename=bar.html",
                DispositionType::Attachment,
                "foo.html",
            ),
            // attmissingdelim
            (
                b"attachment; foo=foo filename=bar",
                DispositionType::Attachment,
                "",
            ),
            // attreversed. tc2231 says this should fail to parse.
            (
                b"filename=foo.html; attachment",
                DispositionType::Inline,
                "foo.html",
            ),
            // attconfusedparam
            (
                b"attachment; xfilename=foo.html",
                DispositionType::Attachment,
                "",
            ),
            // attabspath
            (
                b"attachment; filename=\"/foo.html\"",
                DispositionType::Attachment,
                "/foo.html",
            ),
            // attabspathwin
            (
                b"attachment; filename=\"\\\\foo.html\"",
                DispositionType::Attachment,
                "\\foo.html",
            ),
            // dispext
            (b"foobar", DispositionType::Attachment, ""),
            // dispextbadfn
            (
                b"attachment; example=\"filename=example.txt\"",
                DispositionType::Attachment,
                "",
            ),
            // attnewandfn
            (
                b"attachment; foobar=x; filename=\"foo.html\"",
                DispositionType::Attachment,
                "foo.html",
            ),
        ];
        for (header, expected_type, expected_filename) in tests {
            for cd in create(header, "") {
                assert_eq!(
                    *expected_type,
                    cd.disposition_type(),
                    "Failed on input: {}",
                    String::from_utf8_lossy(header)
                );
                assert_eq!(
                    *expected_filename,
                    cd.filename(),
                    "Failed on input: {}",
                    String::from_utf8_lossy(header)
                );
            }
        }
    }

    #[test]
    fn parse_result() {
        use flags::*;
        let tests: &[(&[u8], u32)] = &[
            // Basic feature tests.
            (b"", INVALID),
            (b"example=x", INVALID),
            (b"attachment; filename=", HAS_DISPOSITION_TYPE),
            (b"attachment; name=", HAS_DISPOSITION_TYPE),
            (b"attachment; filename*=", HAS_DISPOSITION_TYPE),
            // The "?" is escaped in the C++ string, so this is "Q??=".
            (b"attachment; filename==?utf-8?Q??=", HAS_DISPOSITION_TYPE),
            (b"filename=x", HAS_FILENAME),
            (
                b"example; filename=x",
                HAS_DISPOSITION_TYPE | HAS_UNKNOWN_DISPOSITION_TYPE | HAS_FILENAME,
            ),
            (
                b"attachment; filename=x",
                HAS_DISPOSITION_TYPE | HAS_FILENAME,
            ),
            (
                b"attachment; filename='x'",
                HAS_DISPOSITION_TYPE | HAS_FILENAME | HAS_SINGLE_QUOTED_FILENAME,
            ),
            (
                b"attachment; filename=x; name=y",
                HAS_DISPOSITION_TYPE | HAS_FILENAME,
            ),
            (
                b"attachment; name=y; filename*=utf-8''foo; name=x",
                HAS_DISPOSITION_TYPE | HAS_EXT_FILENAME,
            ),
            // Feature tests for the "filename" attribute.
            (
                b"filename=foo\xcc\x88",
                HAS_FILENAME | HAS_NON_ASCII_STRINGS,
            ),
            (
                b"filename=foo%cc%88",
                HAS_FILENAME | HAS_PERCENT_ENCODED_STRINGS,
            ),
            (
                b"filename==?utf-8?Q?foo?=",
                HAS_FILENAME | HAS_RFC2047_ENCODED_STRINGS,
            ),
            (
                b"filename=\"=?utf-8?Q?foo?=\"",
                HAS_FILENAME | HAS_RFC2047_ENCODED_STRINGS,
            ),
            (b"filename==?utf-8?Q?foo?", INVALID),
            // "name" is not a synonym for "filename".
            (b"name=foo\xcc\x88", INVALID),
            // The "name" attribute does not set has_non_ascii_strings.
            (b"filename=x; name=foo\xcc\x88", HAS_FILENAME),
            (
                b"filename=foo\xcc\x88 foo%cc%88 =?utf-8?Q?foo?=",
                HAS_FILENAME
                    | HAS_NON_ASCII_STRINGS
                    | HAS_PERCENT_ENCODED_STRINGS
                    | HAS_RFC2047_ENCODED_STRINGS,
            ),
            // An invalid "filename" gives no flags for it.
            (b"filename=foo\xcc\x88 foo%cc%88 =?utf-8?Q?foo?", INVALID),
            (
                b"filename=foo\xcc\x88 foo%cc%88 =?utf-8?Q?foo?; name=x",
                INVALID,
            ),
        ];
        for (i, (header, expected_flags)) in tests.iter().enumerate() {
            for cd in create(header, "utf-8") {
                assert_eq!(
                    *expected_flags,
                    cd.parse_result_flags(),
                    "Test case {i} with header {}",
                    String::from_utf8_lossy(header)
                );
            }
        }
    }

    // The C++ test runs this only for the string form. The headers form cannot
    // hold a NUL, so it is skipped there.
    #[test]
    fn contains_nul() {
        let header = b"filename=ab\0c";
        let cd = HttpContentDisposition::from_header_value(header, "utf-8", &Utf8Only);
        assert_eq!("ab\0c", cd.filename());
    }

    #[test]
    fn no_content_disposition() {
        let headers = Headers::default();
        for cd in [
            HttpContentDisposition::from_headers(&headers, "utf-8", &Utf8Only),
            HttpContentDisposition::from_header_value(b"", "utf-8", &Utf8Only),
        ] {
            assert_eq!(flags::INVALID, cd.parse_result_flags());
            assert!(!cd.is_attachment());
            assert_eq!("", cd.filename());
        }
    }

    #[test]
    fn multiple_content_disposition() {
        // Only the first header is used.
        let headers = Headers::default()
            .with(CONTENT_DISPOSITION_HEADER, b"inline; filename=abc.pdf")
            .with(CONTENT_DISPOSITION_HEADER, b"attachment; filename=def.pdf");
        let cd = HttpContentDisposition::from_headers(&headers, "utf-8", &Utf8Only);
        assert!(!cd.is_attachment());
        assert_eq!(DispositionType::Inline, cd.disposition_type());
        assert_eq!("abc.pdf", cd.filename());

        // One header with two values separated by a comma is the same as two
        // headers.
        let joined = b"inline; filename=abc.pdf, attachment; filename=def.pdf";
        let headers = Headers::default().with(CONTENT_DISPOSITION_HEADER, joined);
        let normalized = headers
            .get_normalized_header(CONTENT_DISPOSITION_HEADER)
            .unwrap_or_default();
        for cd in [
            HttpContentDisposition::from_headers(&headers, "utf-8", &Utf8Only),
            HttpContentDisposition::from_header_value(&normalized, "utf-8", &Utf8Only),
        ] {
            assert!(!cd.is_attachment());
            assert_eq!(DispositionType::Inline, cd.disposition_type());
            assert_eq!("abc.pdf", cd.filename());
        }
    }
}
