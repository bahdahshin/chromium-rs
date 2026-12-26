// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base/strings/escape.h`: percent-escaping for URLs, and escaping for HTML.
//!
//! Text is bytes, because unescaping can produce bytes that are not UTF-8.
//! `UnescapeAndDecodeUTF8URLComponentWithAdjustments` and the UTF-16 versions
//! are not here.

/// `kUnreservedCharmap`.
const UNRESERVED: [u32; 8] = [
    0xffff_ffff,
    0xfc00_9fff,
    0x7800_0001,
    0xb800_0001,
    0xffff_ffff,
    0xffff_ffff,
    0xffff_ffff,
    0xffff_ffff,
];
/// `kQueryCharmap`.
const QUERY: [u32; 8] = [
    0xffff_ffff,
    0xfc00_987d,
    0x7800_0001,
    0xb800_0001,
    0xffff_ffff,
    0xffff_ffff,
    0xffff_ffff,
    0xffff_ffff,
];
/// `kPathCharmap`.
const PATH: [u32; 8] = [
    0xffff_ffff,
    0xd400_002d,
    0x7800_0000,
    0xb800_0001,
    0xffff_ffff,
    0xffff_ffff,
    0xffff_ffff,
    0xffff_ffff,
];
/// `kUrlEscape`.
const URL_ESCAPE: [u32; 8] = [
    0xffff_ffff,
    0xf800_08fd,
    0x7800_0001,
    0xb800_0001,
    0xffff_ffff,
    0xffff_ffff,
    0xffff_ffff,
    0xffff_ffff,
];
/// `kNonASCIICharmapAndPercent`.
const NON_ASCII_AND_PERCENT: [u32; 8] = [
    0x0000_0000,
    0x0000_0020,
    0x0000_0000,
    0x0000_0000,
    0xffff_ffff,
    0xffff_ffff,
    0xffff_ffff,
    0xffff_ffff,
];
/// `kNonASCIICharmap`.
const NON_ASCII: [u32; 8] = [
    0x0000_0000,
    0x0000_0000,
    0x0000_0000,
    0x0000_0000,
    0xffff_ffff,
    0xffff_ffff,
    0xffff_ffff,
    0xffff_ffff,
];
/// `kExternalHandlerCharmap`.
const EXTERNAL_HANDLER: [u32; 8] = [
    0xffff_ffff,
    0x5000_0025,
    0x5000_0000,
    0xb800_0001,
    0xffff_ffff,
    0xffff_ffff,
    0xffff_ffff,
    0xffff_ffff,
];

fn escape(text: &[u8], map: &[u32; 8], use_plus: bool, keep_escaped: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, &c) in text.iter().enumerate() {
        let kept = || {
            matches!(text.get(i + 1..i + 3), Some([a, b])
                if a.is_ascii_hexdigit() && b.is_ascii_hexdigit())
        };
        let mapped = map
            .get(usize::from(c >> 5))
            .is_some_and(|bits| bits >> (c & 31) & 1 != 0);
        if use_plus && c == b' ' {
            out.push('+');
        } else if mapped && !(keep_escaped && c == b'%' && kept()) {
            out.push('%');
            out.push_str(&crate::strings::hex_encode(&[c]));
        } else {
            // Every map has all bytes from 0x80, so this is ASCII.
            out.push(char::from(c));
        }
    }
    out
}

/// `base::EscapeAllExceptUnreserved`.
pub fn escape_all_except_unreserved(text: &[u8]) -> String {
    escape(text, &UNRESERVED, false, false)
}
/// `base::EscapeQueryParamValue`.
pub fn escape_query_param_value(text: &[u8], use_plus: bool) -> String {
    escape(text, &QUERY, use_plus, false)
}
/// `base::EscapePath`.
pub fn escape_path(path: &[u8]) -> String {
    escape(path, &PATH, false, false)
}
/// `base::EscapeUrlEncodedData`.
pub fn escape_url_encoded_data(path: &[u8], use_plus: bool) -> String {
    escape(path, &URL_ESCAPE, use_plus, false)
}
/// `base::EscapeNonASCIIAndPercent`.
pub fn escape_non_ascii_and_percent(input: &[u8]) -> String {
    escape(input, &NON_ASCII_AND_PERCENT, false, false)
}
/// `base::EscapeNonASCII`.
pub fn escape_non_ascii(input: &[u8]) -> String {
    escape(input, &NON_ASCII, false, false)
}
/// `base::EscapeExternalHandlerValue`.
pub fn escape_external_handler_value(text: &[u8]) -> String {
    escape(text, &EXTERNAL_HANDLER, false, true)
}

/// `base::EscapeForHTML`.
pub fn escape_for_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// `base::UnescapeForHTML`. The result of one replacement is not looked at again.
pub fn unescape_for_html(text: &str) -> String {
    const CODES: [(&str, char); 5] = [
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&amp;", '&'),
        ("&quot;", '"'),
        ("&#39;", '\''),
    ];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let code = CODES
            .iter()
            .find_map(|(code, to)| Some((rest.strip_prefix(code)?, *to)));
        let (next, to) = code.unwrap_or((rest.get(c.len_utf8()..).unwrap_or(""), c));
        out.push(to);
        rest = next;
    }
    out
}

/// `base::UnescapeRule`. Combine the flags with `|`.
pub mod unescape_rule {
    pub const NONE: u32 = 0;
    pub const NORMAL: u32 = 1 << 0;
    pub const SPACES: u32 = 1 << 1;
    pub const PATH_SEPARATORS: u32 = 1 << 2;
    pub const URL_SPECIAL_CHARS_EXCEPT_PATH_SEPARATORS: u32 = 1 << 3;
    pub const REPLACE_PLUS_WITH_SPACE: u32 = 1 << 4;
}

fn unescape_byte(text: &[u8], index: usize) -> Option<u8> {
    let Some(&[b'%', high, low]) = text.get(index..index.checked_add(3)?) else {
        return None;
    };
    let digit = |c: u8| char::from(c).to_digit(16);
    u8::try_from(digit(high)? * 16 + digit(low)?).ok()
}

/// The escaped UTF-8 character at `index`, or `None` if it is not valid.
fn unescape_char(text: &[u8], index: usize) -> Option<char> {
    let mut bytes = Vec::with_capacity(4);
    while bytes.len() < 4 {
        bytes.push(unescape_byte(text, index + bytes.len() * 3)?);
        if let Ok(valid) = std::str::from_utf8(&bytes) {
            return valid.chars().next();
        }
    }
    None
}

fn should_unescape(rules: u32, c: char) -> bool {
    if c.is_ascii() {
        return UNESCAPABLE.contains(c)
            || c == ' ' && rules & unescape_rule::SPACES != 0
            || matches!(c, '/' | '\\') && rules & unescape_rule::PATH_SEPARATORS != 0
            || c > ' '
                && !matches!(c, '/' | '\\')
                && rules & unescape_rule::URL_SPECIAL_CHARS_EXCEPT_PATH_SEPARATORS != 0;
    }
    // Characters that could imitate another URL or the browser's own interface.
    !matches!(u32::from(c), 0x0085 | 0x00A0 | 0x00AD | 0x034F | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x08E2 | 0x115F | 0x1160 | 0x1680 | 0x17B4 | 0x17B5 | 0x180B | 0x180C | 0x180D | 0x180E | 0x2000 | 0x2001 | 0x2002 | 0x2003 | 0x2004 | 0x2005 | 0x2006 | 0x2007 | 0x2008 | 0x2009 | 0x200A | 0x200B | 0x200C | 0x200D | 0x200E | 0x200F | 0x2028 | 0x2029 | 0x202A | 0x202B | 0x202C | 0x202D | 0x202E | 0x202F | 0x205F | 0x2060 | 0x2061 | 0x2062 | 0x2063 | 0x2064 | 0x2065 | 0x2066 | 0x2067 | 0x2068 | 0x2069 | 0x206A..=0x206F | 0x2800 | 0x3000 | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0 | 0xFFF0..=0xFFF8 | 0xFFF9 | 0xFFFA | 0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x13438 | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0x1F50F | 0x1F510 | 0x1F512 | 0x1F513 | 0xE0000..=0xE0FFF)
}

/// `kUrlUnescape`: ASCII that is always safe to unescape in a URL.
const UNESCAPABLE: &str = "\"-0123456789<>ABCDEFGHIJKLMNOPQRSTUVWXYZ_abcdefghijklmnopqrstuvwxyz~";

/// `base::UnescapeURLComponent`.
pub fn unescape_url_component(text: &[u8], rules: u32) -> Vec<u8> {
    if rules == unescape_rule::NONE {
        return text.to_vec();
    }
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while let Some(&byte) = text.get(i) {
        if let Some(c) = unescape_char(text, i) {
            let escaped = c.len_utf8() * 3;
            if should_unescape(rules, c) {
                out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
            } else {
                out.extend_from_slice(text.get(i..i + escaped).unwrap_or_default());
            }
            i += escaped;
        } else if let Some(raw) = unescape_byte(text, i) {
            out.push(raw);
            i += 3;
        } else {
            let plus = byte == b'+' && rules & unescape_rule::REPLACE_PLUS_WITH_SPACE != 0;
            out.push(if plus { b' ' } else { byte });
            i += 1;
        }
    }
    out
}

/// `base::UnescapeBinaryURLComponent`: unescapes every byte. `rules` may be
/// `NORMAL`, with or without `REPLACE_PLUS_WITH_SPACE`.
pub fn unescape_binary_url_component(text: &[u8], rules: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while let Some(&byte) = text.get(i) {
        if let Some(raw) = unescape_byte(text, i) {
            out.push(raw);
            i += 3;
        } else {
            let plus = byte == b'+' && rules & unescape_rule::REPLACE_PLUS_WITH_SPACE != 0;
            out.push(if plus { b' ' } else { byte });
            i += 1;
        }
    }
    out
}

/// `base::UnescapeBinaryURLComponentSafe`: `None` if a control character is
/// escaped, or a path separator when `fail_on_path_separators` is set.
pub fn unescape_binary_url_component_safe(
    text: &[u8],
    fail_on_path_separators: bool,
) -> Option<Vec<u8>> {
    let mut i = 0;
    while i < text.len() {
        match unescape_byte(text, i) {
            Some(0..=0x1F) => return None,
            Some(b'/' | b'\\') if fail_on_path_separators => return None,
            Some(_) => i += 3,
            None => i += 1,
        }
    }
    Some(unescape_binary_url_component(text, unescape_rule::NORMAL))
}

/// `base::ContainsEncodedBytes`.
pub fn contains_encoded_bytes(text: &[u8], bytes: &[u8]) -> bool {
    let mut i = 0;
    while i < text.len() {
        match unescape_byte(text, i) {
            Some(byte) if bytes.contains(&byte) => return true,
            Some(_) => i += 3,
            None => i += 1,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::unescape_rule::*;
    use super::*;

    const MOST: &[u8] = b"\x02\n\x1d !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~\x7f\x80\xff";

    #[test]
    fn escape_text_for_form_submission() {
        for (text, plus, no_plus) in [
            ("foo", "foo", "foo"),
            ("foo bar", "foo+bar", "foo%20bar"),
            ("foo++", "foo%2B%2B", "foo%2B%2B"),
        ] {
            assert_eq!(plus, escape_query_param_value(text.as_bytes(), true));
            assert_eq!(no_plus, escape_query_param_value(text.as_bytes(), false));
        }
        for i in 0..=255u8 {
            let c = char::from(i);
            let kept = c.is_ascii_alphanumeric() || "!'()*-._~".contains(c);
            let expected = match i {
                b' ' => "+".to_owned(),
                _ if kept => c.to_string(),
                _ => format!("%{i:02X}"),
            };
            assert_eq!(expected, escape_query_param_value(&[i], true));
        }
    }

    #[test]
    fn escape_most_of_ascii() {
        assert_eq!(
            "%02%0A%1D%20!%22%23$%25&'()*+,-./0123456789%3A;%3C=%3E%3F@ABCDEFGHIJKLMNOPQRSTUVWXYZ%5B%5C%5D%5E_%60abcdefghijklmnopqrstuvwxyz%7B%7C%7D~%7F%80%FF",
            escape_path(MOST)
        );
        assert_eq!(
            "%02%0A%1D+!%22%23%24%25%26%27()*%2B,-./0123456789:%3B%3C%3D%3E%3F%40ABCDEFGHIJKLMNOPQRSTUVWXYZ%5B%5C%5D%5E_%60abcdefghijklmnopqrstuvwxyz%7B%7C%7D~%7F%80%FF",
            escape_url_encoded_data(MOST, true)
        );
        assert_eq!(
            "%02%0A%1D%20!%22#$%25&'()*+,-./0123456789:;%3C=%3E?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[%5C]%5E_%60abcdefghijklmnopqrstuvwxyz%7B%7C%7D~%7F%80%FF",
            escape_external_handler_value(MOST)
        );
    }

    #[test]
    fn external_handler_keeps_escapes() {
        for (text, expected) in [
            ("%8k", "%258k"),
            ("a%", "a%25"),
            ("%a", "%25a"),
            ("a%8", "a%258"),
            ("%ab", "%ab"),
            ("%AB", "%AB"),
            ("http://[2001:db8:0:1]:80", "http://[2001:db8:0:1]:80"),
        ] {
            assert_eq!(expected, escape_external_handler_value(text.as_bytes()));
        }
    }

    #[test]
    fn non_ascii() {
        assert_eq!(
            "abc\n%2580%80",
            escape_non_ascii_and_percent(b"abc\n%80\x80")
        );
        assert_eq!("abc\n%80%80", escape_non_ascii(b"abc\n%80\x80"));
    }

    #[test]
    fn html() {
        assert_eq!("&lt;hello&gt;", escape_for_html("<hello>"));
        assert_eq!(
            "don&#39;t mess with me",
            escape_for_html("don't mess with me")
        );
        for (text, expected) in [
            ("", ""),
            ("&lt;&gt;&amp;&quot;&#39;", "<>&\"'"),
            ("& lt; &amp ; &; '", "& lt; &amp ; &; '"),
            ("&amp; &", "& &"),
            ("&amp;lt;", "&lt;"),
        ] {
            assert_eq!(expected, unescape_for_html(text));
        }
    }

    /// The cases of `EscapeTest.UnescapeURLComponent`.
    #[test]
    fn unescape_url_component_cases() {
        for (text, rules, expected) in [
            (&b""[..], NORMAL, &b""[..]),
            (&b"%2"[..], NORMAL, &b"%2"[..]),
            (&b"%%%%%%"[..], NORMAL, &b"%%%%%%"[..]),
            (
                &b"Don't escape anything"[..],
                NORMAL,
                &b"Don't escape anything"[..],
            ),
            (
                &b"Invalid %escape %2"[..],
                NORMAL,
                &b"Invalid %escape %2"[..],
            ),
            (
                &b"Some%20random text %25%2dOK"[..],
                NONE,
                &b"Some%20random text %25%2dOK"[..],
            ),
            (
                &b"Some%20random text %25%2dOK"[..],
                NORMAL,
                &b"Some%20random text %25-OK"[..],
            ),
            (
                &b"Some%20random text %25%E1%A6"[..],
                NORMAL,
                &b"Some%20random text %25\xe1\xa6"[..],
            ),
            (
                &b"Some%20random text %25%E1%A6OK"[..],
                NORMAL,
                &b"Some%20random text %25\xe1\xa6OK"[..],
            ),
            (
                &b"Some%20random text %25%E1%A6%99OK"[..],
                NORMAL,
                &b"Some%20random text %25\xe1\xa6\x99OK"[..],
            ),
            (
                &b"Some%20random text %25%D8%9COK"[..],
                NORMAL,
                &b"Some%20random text %25%D8%9COK"[..],
            ),
            (
                &b"Some%20random text %25%E2%80%8EOK"[..],
                NORMAL,
                &b"Some%20random text %25%E2%80%8EOK"[..],
            ),
            (
                &b"Some%20random text %25%E2%80%8FOK"[..],
                NORMAL,
                &b"Some%20random text %25%E2%80%8FOK"[..],
            ),
            (
                &b"Some%20random text %25%E2%80%AAOK"[..],
                NORMAL,
                &b"Some%20random text %25%E2%80%AAOK"[..],
            ),
            (
                &b"Some%20random text %25%E2%80%ABOK"[..],
                NORMAL,
                &b"Some%20random text %25%E2%80%ABOK"[..],
            ),
            (
                &b"Some%20random text %25%E2%80%AEOK"[..],
                NORMAL,
                &b"Some%20random text %25%E2%80%AEOK"[..],
            ),
            (
                &b"Some%20random text %25%E2%81%A6OK"[..],
                NORMAL,
                &b"Some%20random text %25%E2%81%A6OK"[..],
            ),
            (
                &b"Some%20random text %25%E2%81%A9OK"[..],
                NORMAL,
                &b"Some%20random text %25%E2%81%A9OK"[..],
            ),
            (
                &b"Some%20random text %25%F0%9F%94%8FOK"[..],
                NORMAL,
                &b"Some%20random text %25%F0%9F%94%8FOK"[..],
            ),
            (
                &b"Some%20random text %25%F0%9F%94%90OK"[..],
                NORMAL,
                &b"Some%20random text %25%F0%9F%94%90OK"[..],
            ),
            (
                &b"Some%20random text %25%F0%9F%94%92OK"[..],
                NORMAL,
                &b"Some%20random text %25%F0%9F%94%92OK"[..],
            ),
            (
                &b"Some%20random text %25%F0%9F%94%93OK"[..],
                NORMAL,
                &b"Some%20random text %25%F0%9F%94%93OK"[..],
            ),
            (
                &b"(%C2%85)(%C2%A0)(%E1%9A%80)(%E2%80%80)"[..],
                NORMAL,
                &b"(%C2%85)(%C2%A0)(%E1%9A%80)(%E2%80%80)"[..],
            ),
            (
                &b"(%E2%80%81)(%E2%80%82)(%E2%80%83)(%E2%80%84)"[..],
                NORMAL,
                &b"(%E2%80%81)(%E2%80%82)(%E2%80%83)(%E2%80%84)"[..],
            ),
            (
                &b"(%E2%80%85)(%E2%80%86)(%E2%80%87)(%E2%80%88)"[..],
                NORMAL,
                &b"(%E2%80%85)(%E2%80%86)(%E2%80%87)(%E2%80%88)"[..],
            ),
            (
                &b"(%E2%80%89)(%E2%80%8A)(%E2%80%A8)(%E2%80%A9)"[..],
                NORMAL,
                &b"(%E2%80%89)(%E2%80%8A)(%E2%80%A8)(%E2%80%A9)"[..],
            ),
            (
                &b"(%E2%80%AF)(%E2%81%9F)(%E3%80%80)"[..],
                NORMAL,
                &b"(%E2%80%AF)(%E2%81%9F)(%E3%80%80)"[..],
            ),
            (&b"(%E2%A0%80)"[..], NORMAL, &b"(%E2%A0%80)"[..]),
            (
                &b"(%E2%81%A5)(%EF%BF%B0)(%EF%BF%B8)"[..],
                NORMAL,
                &b"(%E2%81%A5)(%EF%BF%B0)(%EF%BF%B8)"[..],
            ),
            (
                &b"(%F3%A0%82%80)(%F3%A0%83%BF)(%F3%A0%87%B0)"[..],
                NORMAL,
                &b"(%F3%A0%82%80)(%F3%A0%83%BF)(%F3%A0%87%B0)"[..],
            ),
            (
                &b"(%F3%A0%BF%BF)(%C2%AD)(%CD%8F)"[..],
                NORMAL,
                &b"(%F3%A0%BF%BF)(%C2%AD)(%CD%8F)"[..],
            ),
            (
                &b"(%D8%80%20)(%D8%85)(%DB%9D)(%DC%8F)(%E0%A3%A2)"[..],
                NORMAL,
                &b"(%D8%80%20)(%D8%85)(%DB%9D)(%DC%8F)(%E0%A3%A2)"[..],
            ),
            (
                &b"(%E1%85%9F)(%E1%85%A0)(%E1%9E%B4)(%E1%9E%B5)"[..],
                NORMAL,
                &b"(%E1%85%9F)(%E1%85%A0)(%E1%9E%B4)(%E1%9E%B5)"[..],
            ),
            (
                &b"(%E1%A0%8B)(%E1%A0%8C)(%E1%A0%8D)(%E1%A0%8E)"[..],
                NORMAL,
                &b"(%E1%A0%8B)(%E1%A0%8C)(%E1%A0%8D)(%E1%A0%8E)"[..],
            ),
            (
                &b"(%E2%80%8B)(%E2%80%8C)(%E2%80%8D)(%E2%81%A0)"[..],
                NORMAL,
                &b"(%E2%80%8B)(%E2%80%8C)(%E2%80%8D)(%E2%81%A0)"[..],
            ),
            (
                &b"(%E2%81%A1)(%E2%81%A2)(%E2%81%A3)(%E2%81%A4)"[..],
                NORMAL,
                &b"(%E2%81%A1)(%E2%81%A2)(%E2%81%A3)(%E2%81%A4)"[..],
            ),
            (
                &b"(%E3%85%A4)(%EF%BB%BF)(%EF%BE%A0)(%EF%BF%B9)"[..],
                NORMAL,
                &b"(%E3%85%A4)(%EF%BB%BF)(%EF%BE%A0)(%EF%BF%B9)"[..],
            ),
            (
                &b"(%EF%BF%BB)(%F0%91%82%BD)(%F0%91%83%8D)"[..],
                NORMAL,
                &b"(%EF%BF%BB)(%F0%91%82%BD)(%F0%91%83%8D)"[..],
            ),
            (
                &b"(%F0%93%90%B0)(%F0%93%90%B8)"[..],
                NORMAL,
                &b"(%F0%93%90%B0)(%F0%93%90%B8)"[..],
            ),
            (
                &b"(%E2%81%AA)(%E2%81%AD)(%E2%81%AF)"[..],
                NORMAL,
                &b"(%E2%81%AA)(%E2%81%AD)(%E2%81%AF)"[..],
            ),
            (
                &b"(%EF%B8%80)(%EF%B8%8C)(%EF%B8%8D)"[..],
                NORMAL,
                &b"(%EF%B8%80)(%EF%B8%8C)(%EF%B8%8D)"[..],
            ),
            (
                &b"(%F0%9B%B2%A0)(%F0%9B%B2%A1)(%F0%9B%B2%A3)"[..],
                NORMAL,
                &b"(%F0%9B%B2%A0)(%F0%9B%B2%A1)(%F0%9B%B2%A3)"[..],
            ),
            (
                &b"(%F0%9D%85%B3)(%F0%9D%85%B9)(%F0%9D%85%BA)"[..],
                NORMAL,
                &b"(%F0%9D%85%B3)(%F0%9D%85%B9)(%F0%9D%85%BA)"[..],
            ),
            (
                &b"(%F3%A0%80%80)(%F3%A0%80%81)(%F3%A0%81%8F)"[..],
                NORMAL,
                &b"(%F3%A0%80%80)(%F3%A0%80%81)(%F3%A0%81%8F)"[..],
            ),
            (
                &b"(%F3%A0%84%80)(%F3%A0%84%90)(%F3%A0%87%AF)"[..],
                NORMAL,
                &b"(%F3%A0%84%80)(%F3%A0%84%90)(%F3%A0%87%AF)"[..],
            ),
            (&b"%D8%9C%D8%9C"[..], NORMAL, &b"%D8%9C%D8%9C"[..]),
            (
                &b"%D8%9C%C2%A1%D8%9C%C2%A1"[..],
                NORMAL,
                &b"%D8%9C\xc2\xa1%D8%9C\xc2\xa1"[..],
            ),
            (
                &b"%D8%9C%85%D8%9C%85"[..],
                NORMAL,
                &b"%D8%9C\x85%D8%9C\x85"[..],
            ),
            (
                &b"%D8%9C%9C%9C%9C%9C%9C%9C%9C%9C%9C"[..],
                NORMAL,
                &b"%D8%9C\x9c\x9c\x9c\x9c\x9c\x9c\x9c\x9c\x9c"[..],
            ),
            (
                &b"Some%20random text %25%2dOK"[..],
                SPACES,
                &b"Some random text %25-OK"[..],
            ),
            (
                &b"Some%20random text %25%2dOK"[..],
                PATH_SEPARATORS,
                &b"Some%20random text %25-OK"[..],
            ),
            (
                &b"Some%20random text %25%2dOK"[..],
                URL_SPECIAL_CHARS_EXCEPT_PATH_SEPARATORS,
                &b"Some%20random text %-OK"[..],
            ),
            (
                &b"Some%20random text %25%2dOK"[..],
                SPACES | URL_SPECIAL_CHARS_EXCEPT_PATH_SEPARATORS,
                &b"Some random text %-OK"[..],
            ),
            (
                &b"%A0%B1%C2%D3%E4%F5"[..],
                NORMAL,
                &b"\xa0\xb1\xc2\xd3\xe4\xf5"[..],
            ),
            (
                &b"%Aa%Bb%Cc%Dd%Ee%Ff"[..],
                NORMAL,
                &b"\xaa\xbb\xcc\xdd\xee\xff"[..],
            ),
            (
                &b"Hello%20%13%10world %23# %3F? %3D= %26& %25% %2B+"[..],
                SPACES,
                &b"Hello %13%10world %23# %3F? %3D= %26& %25% %2B+"[..],
            ),
            (
                &b"Hello%20%13%10world %23# %3F? %3D= %26& %25% %2B+"[..],
                URL_SPECIAL_CHARS_EXCEPT_PATH_SEPARATORS,
                &b"Hello%20%13%10world ## ?? == && %% ++"[..],
            ),
            (&b"me@my%40example"[..], NORMAL, &b"me@my%40example"[..]),
            (
                &b"%01%02%03%04%05%06%07%08%09 %25"[..],
                URL_SPECIAL_CHARS_EXCEPT_PATH_SEPARATORS,
                &b"%01%02%03%04%05%06%07%08%09 %"[..],
            ),
            (&b"Hello%20%13%10%02"[..], SPACES, &b"Hello %13%10%02"[..]),
            (&b"%2F%5C"[..], PATH_SEPARATORS, &b"/\\"[..]),
        ] {
            let name = String::from_utf8_lossy(text).into_owned();
            assert_eq!(expected, unescape_url_component(text, rules), "{name}");
        }
    }

    #[test]
    fn binary_safe() {
        assert_eq!(
            Some(b"a/b".to_vec()),
            unescape_binary_url_component_safe(b"a%2Fb", false)
        );
        assert_eq!(None, unescape_binary_url_component_safe(b"a%2Fb", true));
        assert_eq!(None, unescape_binary_url_component_safe(b"%1f", false));
        assert_eq!(
            Some(b"\xff%2".to_vec()),
            unescape_binary_url_component_safe(b"%FF%2", true)
        );
        assert!(contains_encoded_bytes(b"a%41", b"A"));
        assert!(!contains_encoded_bytes(b"A%4", b"A"));
    }
}
