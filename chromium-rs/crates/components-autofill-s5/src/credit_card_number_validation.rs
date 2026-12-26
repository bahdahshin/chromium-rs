// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/credit_card_number_validation.h`
//! and `.cc`.
//!
//! Text is `&[u16]`, as the C++ `std::u16string_view`. Results that are text
//! are `Vec<u16>`.
//!
//! `GetCardNetwork` matches a regular expression with ICU, and the separator
//! stripping uses the Unicode character properties of ICU. Both are not in the
//! standard library. The caller supplies them through [`CardNumberIcu`], which
//! is a [`RegexEngine`] with three more calls. See the crate documentation.

use chromium_base::strings::string_to_int;
use components_autofill_s1::autofill_regexes::RegexEngine;
use components_autofill_s1::matches_regex_static;
use components_autofill_s4::credit_card_network_identifiers::{
    AMERICAN_EXPRESS_CARD, DINERS_CARD, DISCOVER_CARD, ELO_CARD, GENERIC_CARD, JCB_CARD,
    MASTER_CARD, MIR_CARD, TROY_CARD, UNION_PAY, VERVE_CARD, VISA_CARD,
};

/// The ICU calls of this file: the regular expressions, through
/// [`RegexEngine`], and three character properties.
pub trait CardNumberIcu: RegexEngine {
    /// `u_hasBinaryProperty(c, UCHAR_DASH)`: whether `c` has the Dash property.
    /// `c` is a code point. An unpaired surrogate is passed as its own value.
    fn has_dash_property(&self, c: u32) -> bool;

    /// `u_charType(c) == U_FORMAT_CHAR`: whether `c` is in general category Cf.
    fn is_format_char(&self, c: u32) -> bool;

    /// `u_charDigitValue(c)`: the value of a decimal digit, or `None` when `c`
    /// is not one.
    fn char_digit_value(&self, c: u32) -> Option<u32>;
}

const WHITE_SPACE_SEPARATOR: u16 = b' ' as u16;

const FIFTEEN_DIGIT_AMEX_NUMBER_SEGMENTATIONS: [usize; 3] = [4, 6, 5];
const SIXTEEN_DIGIT_NUMBER_SEGMENTATIONS: [usize; 4] = [4, 4, 4, 4];

/// The pattern of the Elo prefixes. It is matched against the first six digits
/// of a number, written in decimal, so it has no leading zeros.
const ELO_REGEX_PATTERN: &str = concat!(
    "^(",
    "50(",
    "67(",
    "0[78]|",
    "1[5789]|",
    "2[012456789]|",
    "3[01234569]|",
    "4[0-7]|",
    "53|",
    "7[4-8]",
    ")|",
    "9(",
    "0(0[0-9]|1[34]|2[013457]|3[0359]|4[0123568]|5[01456789]|6[012356789]|7[013]|8[123789]|9[1379])|",
    "1(0[34568]|4[6-9]|5[1245678]|8[36789])|",
    "2(2[02]|57|6[0-9]|7[1245689]|8[023456789]|9[1-6])|",
    "3(0[78]|5[78])|",
    "4(0[7-9]|1[012456789]|2[02]|5[7-9]|6[0-5]|8[45])|",
    "55[01]|",
    "636|",
    "7(2[3-8]|32|6[5-9])",
    ")",
    ")|",
    "4(",
    "0117[89]|3(1274|8935)|5(1416|7(393|63[12]))",
    ")|",
    "6(",
    "27780|",
    "36368|",
    "5(",
    "0(",
    "0(3[1258]|4[026]|69|7[0178])|",
    "4(0[67]|1[0-3]|2[2345689]|3[0568]|8[5-9]|9[0-9])|",
    "5(0[01346789]|1[01246789]|2[0-9]|3[0178]|5[2-9]|6[012356789]|7[01789]|8[0134679]|9[0-8])|",
    "72[0-7]|",
    "9(0[1-9]|1[0-9]|2[0128]|3[89]|4[6-9]|5[01578]|6[2-9]|7[01])",
    ")|",
    "16(",
    "5[236789]|",
    "6[025678]|",
    "7[013456789]|",
    "88",
    ")|",
    "50(",
    "0[01356789]|",
    "1[2568]|",
    "26|",
    "3[6-8]|",
    "5[1267]",
    ")",
    ")",
    ")",
    ")$",
);

/// Converts the code points of UTF-16 text in the way that
/// `base::i18n::UTF16CharIterator` does: a surrogate pair is one code point,
/// and an unpaired surrogate is a code point of its own.
fn utf16_code_points(text: &[u16]) -> impl Iterator<Item = u32> + '_ {
    let mut units = text.iter().copied().peekable();
    std::iter::from_fn(move || {
        let unit = u32::from(units.next()?);
        if (0xD800..0xDC00).contains(&unit) {
            if let Some(&low) = units.peek() {
                let low = u32::from(low);
                if (0xDC00..0xE000).contains(&low) {
                    units.next();
                    return Some(0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00));
                }
            }
        }
        Some(unit)
    })
}

/// `base::WriteUnicodeCharacter` for `std::u16string`. It does not check that
/// the code point is valid, so a surrogate is written as it is.
fn write_unicode_character(code_point: u32, output: &mut Vec<u16>) {
    if code_point < 0x10000 {
        output.push(code_point as u16);
        return;
    }
    let offset = code_point - 0x10000;
    output.push((0xD800 + (offset >> 10)) as u16);
    output.push((0xDC00 + (offset & 0x3FF)) as u16);
}

/// `base::IsAsciiDigit` for one UTF-16 unit.
fn is_ascii_digit(unit: u16) -> bool {
    (u16::from(b'0')..=u16::from(b'9')).contains(&unit)
}

/// `u_isUWhiteSpace`. Rust's `char::is_whitespace` has the same White_Space
/// property. A surrogate is not white space.
fn is_white_space(c: u32) -> bool {
    char::from_u32(c).is_some_and(char::is_whitespace)
}

/// `base::StringToInt` on UTF-16 text. Text that is not valid UTF-16, or that
/// is not an integer, gives `None`.
fn string_to_int_u16(text: &[u16]) -> Option<i32> {
    let text = String::from_utf16(text).ok()?;
    string_to_int::<i32>(&text)
}

fn add_white_space_separator_for_number(number: &[u16], segments: &[usize]) -> Vec<u16> {
    let mut formatted = Vec::new();
    let mut pos = 0;
    for &segment in segments {
        let end = (pos + segment).min(number.len());
        let start = pos.min(end);
        formatted.extend_from_slice(number.get(start..end).unwrap_or_default());
        formatted.push(WHITE_SPACE_SEPARATOR);
        pos += segment;
    }
    // Drop the separator that follows the last segment.
    formatted.pop();
    formatted
}

/// `IsValidCreditCardNumber`: the number has separators stripped, the right
/// length for its network, and passes the Luhn check.
pub fn is_valid_credit_card_number(icu: &dyn CardNumberIcu, text: &[u16]) -> bool {
    let number = strip_separators_and_normalize_digits(icu, text);
    has_correct_credit_card_number_length(icu, &number) && passes_luhn_check(&number)
}

/// `HasCorrectCreditCardNumberLength`: the length of `number` is allowed for
/// its network.
pub fn has_correct_credit_card_number_length(icu: &dyn CardNumberIcu, number: &[u16]) -> bool {
    let network = get_card_network(icu, number);
    let size = number.len();
    if network == AMERICAN_EXPRESS_CARD && size != 15 {
        return false;
    }
    if network == DINERS_CARD && !(14..=19).contains(&size) {
        return false;
    }
    if network == DISCOVER_CARD && !(16..=19).contains(&size) {
        return false;
    }
    if network == ELO_CARD && size != 16 {
        return false;
    }
    if network == JCB_CARD && !(16..=19).contains(&size) {
        return false;
    }
    if network == MASTER_CARD && size != 16 {
        return false;
    }
    if network == MIR_CARD && !(16..=19).contains(&size) {
        return false;
    }
    if network == TROY_CARD && size != 16 {
        return false;
    }
    if network == UNION_PAY && !(16..=19).contains(&size) {
        return false;
    }
    if network == VERVE_CARD && size != 16 && size != 18 && size != 19 {
        return false;
    }
    if network == VISA_CARD && size != 13 && size != 16 && size != 19 {
        return false;
    }
    if network == GENERIC_CARD && !(12..=19).contains(&size) {
        return false;
    }
    true
}

/// `PassesLuhnCheck`: the Luhn checksum of the digits is valid. Any unit that
/// is not an ASCII digit makes the check fail.
pub fn passes_luhn_check(number: &[u16]) -> bool {
    let mut sum: i64 = 0;
    let mut odd = false;
    for &c in number.iter().rev() {
        if !is_ascii_digit(c) {
            return false;
        }
        let mut digit = i64::from(c - u16::from(b'0'));
        if odd {
            digit *= 2;
            sum += digit / 10 + digit % 10;
        } else {
            sum += digit;
        }
        odd = !odd;
    }
    sum % 10 == 0
}

/// `StripSeparatorsAndNormalizeDigits`: removes white space, dashes, format
/// characters and periods, and writes every decimal digit as ASCII. Other code
/// points are kept.
pub fn strip_separators_and_normalize_digits(icu: &dyn CardNumberIcu, value: &[u16]) -> Vec<u16> {
    let mut result = Vec::with_capacity(value.len());
    for character in utf16_code_points(value) {
        if is_white_space(character)
            || icu.has_dash_property(character)
            || icu.is_format_char(character)
            || character == u32::from(b'.')
        {
            continue;
        }
        if let Some(digit) = icu.char_digit_value(character) {
            // Only decimal digits have a value, so `digit` is at most 9.
            result.push(u16::from(b'0') + digit as u16);
        } else {
            write_unicode_character(character, &mut result);
        }
    }
    result
}

/// `GetCardNetwork`: the network of a card number, from its first digits. The
/// separators are stripped first. The result is one of the network names of
/// `credit_card_network_identifiers`.
pub fn get_card_network(icu: &dyn CardNumberIcu, number: &[u16]) -> &'static str {
    let stripped_number = strip_separators_and_normalize_digits(icu, number);

    if let Some(prefix) = stripped_number.get(..6) {
        let Some(first_six_digits) = string_to_int_u16(prefix) else {
            return GENERIC_CARD;
        };
        let elo_input: Vec<u16> = first_six_digits.to_string().encode_utf16().collect();
        if matches_regex_static!(icu, &elo_input, ELO_REGEX_PATTERN, None) {
            return ELO_CARD;
        }
        if (506099..=506198).contains(&first_six_digits)
            || (507865..=507964).contains(&first_six_digits)
            || (650002..=650027).contains(&first_six_digits)
        {
            return VERVE_CARD;
        }
    }

    if let Some(prefix) = stripped_number.get(..5) {
        let Some(first_five_digits) = string_to_int_u16(prefix) else {
            return GENERIC_CARD;
        };
        if (22050..=22052).contains(&first_five_digits) {
            return TROY_CARD;
        }
    }

    if let Some(prefix) = stripped_number.get(..4) {
        let Some(first_four_digits) = string_to_int_u16(prefix) else {
            return GENERIC_CARD;
        };
        if (2200..=2204).contains(&first_four_digits) {
            return MIR_CARD;
        }
        if first_four_digits == 9792 {
            return TROY_CARD;
        }
        if (2221..=2720).contains(&first_four_digits) {
            return MASTER_CARD;
        }
        if (3528..=3589).contains(&first_four_digits) {
            return JCB_CARD;
        }
        if first_four_digits == 6011 {
            return DISCOVER_CARD;
        }
    }

    if let Some(prefix) = stripped_number.get(..3) {
        let Some(first_three_digits) = string_to_int_u16(prefix) else {
            return GENERIC_CARD;
        };
        if (300..=305).contains(&first_three_digits) || first_three_digits == 309 {
            return DINERS_CARD;
        }
        if (644..=649).contains(&first_three_digits) {
            return DISCOVER_CARD;
        }
    }

    if let Some(prefix) = stripped_number.get(..2) {
        let Some(first_two_digits) = string_to_int_u16(prefix) else {
            return GENERIC_CARD;
        };
        if first_two_digits == 34 || first_two_digits == 37 {
            return AMERICAN_EXPRESS_CARD;
        }
        if first_two_digits == 36 || first_two_digits == 38 || first_two_digits == 39 {
            return DINERS_CARD;
        }
        if (51..=55).contains(&first_two_digits) {
            return MASTER_CARD;
        }
        if first_two_digits == 62 {
            return UNION_PAY;
        }
        if first_two_digits == 65 {
            return DISCOVER_CARD;
        }
    }

    match stripped_number.first() {
        None => GENERIC_CARD,
        Some(&first) if first == u16::from(b'4') => VISA_CARD,
        Some(_) => GENERIC_CARD,
    }
}

/// `GetFormattedCardNumberForDisplay`: 16 digits are written in groups of four,
/// and 15 digits of an American Express card in groups of 4, 6 and 5. Each
/// group is followed by a space. Any other number is returned as it is.
pub fn get_formatted_card_number_for_display(icu: &dyn CardNumberIcu, number: &[u16]) -> Vec<u16> {
    let stripped = strip_separators_and_normalize_digits(icu, number);
    if stripped.len() == 16 {
        return add_white_space_separator_for_number(
            &stripped,
            &SIXTEEN_DIGIT_NUMBER_SEGMENTATIONS,
        );
    }
    if stripped.len() == 15 && get_card_network(icu, &stripped) == AMERICAN_EXPRESS_CARD {
        return add_white_space_separator_for_number(
            &stripped,
            &FIFTEEN_DIGIT_AMEX_NUMBER_SEGMENTATIONS,
        );
    }
    number.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s1::autofill_regexes::{IcuError, RegexPattern};
    use std::sync::Arc;

    /// One element of the pattern that the test matcher understands.
    #[derive(Debug)]
    enum Node {
        /// `^`: the start of the text.
        Start,
        /// `$`: the end of the text.
        End,
        /// A literal unit.
        Literal(u16),
        /// `[...]`: a class of ranges, each `(lowest, highest)`.
        Class(Vec<(u16, u16)>),
        /// `(...)`: alternatives, each a sequence.
        Group(Vec<Vec<Node>>),
    }

    /// Parses the alternatives of a pattern up to the end of the text, or up to
    /// the `)` that closes a group. Only the syntax above is supported. Other
    /// syntax, such as quantifiers and escapes, makes the pattern fail to
    /// compile, which is what the ICU engine would report for it.
    fn parse_alternatives(
        units: &[u16],
        pos: &mut usize,
        in_group: bool,
    ) -> Option<Vec<Vec<Node>>> {
        let mut alternatives: Vec<Vec<Node>> = vec![Vec::new()];
        while let Some(&unit) = units.get(*pos) {
            *pos += 1;
            let ch = char::from_u32(u32::from(unit))?;
            match ch {
                '|' => alternatives.push(Vec::new()),
                ')' if in_group => return Some(alternatives),
                ')' => return None,
                '(' => {
                    let inner = parse_alternatives(units, pos, true)?;
                    alternatives.last_mut()?.push(Node::Group(inner));
                }
                '[' => {
                    let ranges = parse_class(units, pos)?;
                    alternatives.last_mut()?.push(Node::Class(ranges));
                }
                '^' => alternatives.last_mut()?.push(Node::Start),
                '$' => alternatives.last_mut()?.push(Node::End),
                c if c.is_ascii_alphanumeric() || c == '-' => {
                    alternatives.last_mut()?.push(Node::Literal(unit));
                }
                _ => return None,
            }
        }
        if in_group {
            return None;
        }
        Some(alternatives)
    }

    /// Parses the body of a `[...]` class, after the `[`.
    fn parse_class(units: &[u16], pos: &mut usize) -> Option<Vec<(u16, u16)>> {
        let mut ranges = Vec::new();
        loop {
            let &low = units.get(*pos)?;
            *pos += 1;
            if low == u16::from(b']') {
                return Some(ranges);
            }
            let is_range = units.get(*pos) == Some(&u16::from(b'-'))
                && units
                    .get(*pos + 1)
                    .is_some_and(|&next| next != u16::from(b']'));
            if is_range {
                let &high = units.get(*pos + 1)?;
                *pos += 2;
                ranges.push((low, high));
            } else {
                ranges.push((low, low));
            }
        }
    }

    /// Matches `nodes` at `pos`, then calls `k` with each end position, until
    /// `k` returns true. This is backtracking, so alternatives are tried in
    /// order, as ICU does.
    fn match_nodes(
        nodes: &[Node],
        text: &[u16],
        pos: usize,
        k: &mut dyn FnMut(usize) -> bool,
    ) -> bool {
        let Some((first, rest)) = nodes.split_first() else {
            return k(pos);
        };
        match first {
            Node::Start => pos == 0 && match_nodes(rest, text, pos, k),
            Node::End => pos == text.len() && match_nodes(rest, text, pos, k),
            Node::Literal(unit) => {
                text.get(pos) == Some(unit) && match_nodes(rest, text, pos + 1, k)
            }
            Node::Class(ranges) => match text.get(pos) {
                Some(&unit) if ranges.iter().any(|&(lo, hi)| (lo..=hi).contains(&unit)) => {
                    match_nodes(rest, text, pos + 1, k)
                }
                _ => false,
            },
            Node::Group(alternatives) => alternatives.iter().any(|alternative| {
                match_nodes(alternative, text, pos, &mut |end| {
                    match_nodes(rest, text, end, k)
                })
            }),
        }
    }

    /// A compiled pattern of the matcher above.
    struct TestPattern {
        root: Vec<Node>,
    }

    impl TestPattern {
        /// The first match that starts at or after `from`, as its span.
        fn find_span(&self, input: &[u16], from: usize) -> Option<(usize, usize)> {
            (from..=input.len()).find_map(|start| {
                let mut end = None;
                let matched = match_nodes(&self.root, input, start, &mut |found| {
                    end = Some(found);
                    true
                });
                if matched {
                    end.map(|end| (start, end))
                } else {
                    None
                }
            })
        }
    }

    impl RegexPattern for TestPattern {
        /// Returns only the text of the match. The capture groups are not
        /// recorded, because the code under test does not use them.
        fn find(&self, input: &[u16]) -> Option<Vec<Vec<u16>>> {
            let (start, end) = self.find_span(input, 0)?;
            let matched = input.get(start..end)?;
            Some(vec![matched.to_vec()])
        }

        fn replace_all(&self, input: &[u16], replacement: &str) -> Vec<u16> {
            let mut output = Vec::new();
            let mut pos = 0;
            while let Some((start, end)) = self.find_span(input, pos) {
                output.extend_from_slice(input.get(pos..start).unwrap_or_default());
                output.extend(replacement.encode_utf16());
                if end == start {
                    // An empty match: copy one unit, so that the search moves on.
                    if let Some(&unit) = input.get(start) {
                        output.push(unit);
                    }
                    pos = start + 1;
                } else {
                    pos = end;
                }
            }
            output.extend_from_slice(input.get(pos..).unwrap_or_default());
            output
        }

        /// Empty matches are not split on, which the patterns of these tests
        /// never produce.
        fn split(&self, input: &[u16], max_parts: usize) -> Result<Vec<Vec<u16>>, IcuError> {
            let mut parts = Vec::new();
            let mut pos = 0;
            while parts.len() + 1 < max_parts {
                match self.find_span(input, pos) {
                    Some((start, end)) if end > start => {
                        parts.push(input.get(pos..start).unwrap_or_default().to_vec());
                        pos = end;
                    }
                    _ => break,
                }
            }
            parts.push(input.get(pos..).unwrap_or_default().to_vec());
            Ok(parts)
        }
    }

    /// The ICU stand-in of the tests. It has the syntax above as its regular
    /// expressions, and the character properties of the code points that the
    /// tests use. The properties of other code points are not known, so they
    /// are `false` and `None`.
    struct TestIcu;

    impl RegexEngine for TestIcu {
        fn compile(&self, pattern: &str, _flags: u32) -> Option<Arc<dyn RegexPattern>> {
            // The flags are not needed: the patterns here have no letters.
            let units: Vec<u16> = pattern.encode_utf16().collect();
            let mut pos = 0;
            let alternatives = parse_alternatives(&units, &mut pos, false)?;
            Some(Arc::new(TestPattern {
                root: vec![Node::Group(alternatives)],
            }))
        }
    }

    impl CardNumberIcu for TestIcu {
        fn has_dash_property(&self, c: u32) -> bool {
            // Hyphen-minus, the dashes U+2010 to U+2015, and the minus sign.
            matches!(c, 0x002D | 0x2010..=0x2015 | 0x2212)
        }

        fn is_format_char(&self, c: u32) -> bool {
            // Soft hyphen, zero width space, left-to-right mark and byte order mark.
            matches!(c, 0x00AD | 0x200B | 0x200E | 0xFEFF)
        }

        fn char_digit_value(&self, c: u32) -> Option<u32> {
            match c {
                0x0030..=0x0039 => Some(c - 0x0030),
                0x0660..=0x0669 => Some(c - 0x0660),
                0xFF10..=0xFF19 => Some(c - 0xFF10),
                _ => None,
            }
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// The inputs and expected values of the C++ test file.
    const VALID_NUMBERS: &[&str] = &[
        "378282246310005",
        "3714 4963 5398 431",
        "3787-3449-3671-000",
        "5610591081018250",
        "3056 9309 0259 04",
        "3852-0000-0232-37",
        "6011111111111117",
        "6011 0009 9013 9424",
        "3530-1113-3330-0000",
        "3566002020360505",
        "5555 5555 5555 4444",
        "5105-1051-0510-5100",
        "4111111111111111",
        "4012 8888 8888 1881",
        "4222-2222-2222-2",
        "5019717010103742",
        "6331101999990016",
        "6247130048162403",
        "4532261615476013542",
        "5067071446391278",
        "5060995764815772",
        "506099576481577267",
        "5060995764815772675",
        "6362970000457013",
        "361111111111116",
        "3611111111111118",
        "36111111111111113",
        "361111111111111115",
        "3611111111111111110",
        "60110000000000001",
        "601100000000000004",
        "6011000000000000001",
        "35280000000000007",
        "352800000000000007",
        "3528000000000000007",
        "22001112345678904",
        "220011123456789016",
        "2200111234567890129",
        "4012.8888.8888.1881",
        "3787.3449.3671.000",
        "4012\u{00A0}8888\u{202F}8888\u{00A0}1881",
        "5555\u{3000}5555\u{2002}5555\u{2003}4444",
    ];
    const INVALID_NUMBERS: &[&str] = &[
        "4111 1111 112",
        "41111111111111111115",
        "4111-1111-1111-1110",
        "3056 9309 0259 04aa",
        "50609957648157726",
    ];
    const BATCH_1: &[(&str, &str, bool)] = &[
        ("378282246310005", AMERICAN_EXPRESS_CARD, true),
        ("371449635398431", AMERICAN_EXPRESS_CARD, true),
        ("378734493671000", AMERICAN_EXPRESS_CARD, true),
        ("30569309025904", DINERS_CARD, true),
        ("38520000023237", DINERS_CARD, true),
        ("6011111111111117", DISCOVER_CARD, true),
        ("6011000990139424", DISCOVER_CARD, true),
        ("3530111333300000", JCB_CARD, true),
        ("3566002020360505", JCB_CARD, true),
        ("5555555555554444", MASTER_CARD, true),
        ("5105105105105100", MASTER_CARD, true),
        ("4111111111111111", VISA_CARD, true),
        ("4012888888881881", VISA_CARD, true),
        ("4222222222222", VISA_CARD, true),
        ("4532261615476013542", VISA_CARD, true),
        ("343434343434343", AMERICAN_EXPRESS_CARD, true),
        ("371144371144376", AMERICAN_EXPRESS_CARD, true),
        ("341134113411347", AMERICAN_EXPRESS_CARD, true),
        ("36438936438936", DINERS_CARD, true),
        ("36110361103612", DINERS_CARD, true),
        ("36111111111111", DINERS_CARD, true),
        ("6011016011016011", DISCOVER_CARD, true),
        ("6011000990139424", DISCOVER_CARD, true),
        ("6011000000000004", DISCOVER_CARD, true),
        ("6011000995500000", DISCOVER_CARD, true),
        ("6500000000000002", DISCOVER_CARD, true),
        ("3566002020360505", JCB_CARD, true),
        ("3528000000000007", JCB_CARD, true),
        ("2222400061240016", MASTER_CARD, true),
        ("2223000048400011", MASTER_CARD, true),
        ("5500005555555559", MASTER_CARD, true),
        ("5555555555555557", MASTER_CARD, true),
        ("5454545454545454", MASTER_CARD, true),
        ("5478050000000007", MASTER_CARD, true),
        ("5112345112345114", MASTER_CARD, true),
        ("5115915115915118", MASTER_CARD, true),
        ("6247130048162403", UNION_PAY, true),
        ("622384452162063648", UNION_PAY, true),
        ("2204883716636153", MIR_CARD, true),
        ("2200111234567898", MIR_CARD, true),
        ("2200481349288130", MIR_CARD, true),
        ("5060995764815772", VERVE_CARD, true),
        ("5061987110470625", VERVE_CARD, true),
        ("5078650770753174", VERVE_CARD, true),
        ("5079644313343253", VERVE_CARD, true),
        ("6500024766120234", VERVE_CARD, true),
        ("6500270130817308", VERVE_CARD, true),
    ];
    const BATCH_2: &[(&str, &str, bool)] = &[
        ("5067071446391278", ELO_CARD, true),
        ("6277800000457016", ELO_CARD, true),
        ("4312741111111112", ELO_CARD, true),
        ("4514161111111119", ELO_CARD, true),
        ("5090141111111110", ELO_CARD, true),
        ("6277801111111112", ELO_CARD, true),
        ("2205111111111112", TROY_CARD, true),
        ("9792111111111116", TROY_CARD, true),
        ("4111 1111 1111 1111", VISA_CARD, true),
        ("4111-1111-1111-1111", VISA_CARD, true),
        ("4312 7411 1111 1112", ELO_CARD, true),
        ("4312-7411-1111-1112", ELO_CARD, true),
        ("2205 1111 1111 1112", TROY_CARD, true),
        ("2205-1111-1111-1112", TROY_CARD, true),
        ("", GENERIC_CARD, false),
        ("garbage", GENERIC_CARD, false),
        ("4garbage", GENERIC_CARD, false),
        ("4111111111111112", VISA_CARD, false),
        ("6247130048162413", UNION_PAY, false),
        ("2204883716636154", MIR_CARD, false),
        ("3434343434343434", AMERICAN_EXPRESS_CARD, false),
        ("411111111111116", VISA_CARD, false),
        ("220011123456783", MIR_CARD, false),
    ];
    const BATCH_3: &[(&str, &str, bool)] = &[
        ("2200", MIR_CARD, false),
        ("2201", MIR_CARD, false),
        ("2202", MIR_CARD, false),
        ("2203", MIR_CARD, false),
        ("2204", MIR_CARD, false),
        ("22050", TROY_CARD, false),
        ("22051", TROY_CARD, false),
        ("22052", TROY_CARD, false),
        ("2221", MASTER_CARD, false),
        ("2720", MASTER_CARD, false),
        ("300", DINERS_CARD, false),
        ("301", DINERS_CARD, false),
        ("302", DINERS_CARD, false),
        ("303", DINERS_CARD, false),
        ("304", DINERS_CARD, false),
        ("305", DINERS_CARD, false),
        ("309", DINERS_CARD, false),
        ("34", AMERICAN_EXPRESS_CARD, false),
        ("3528", JCB_CARD, false),
        ("3531", JCB_CARD, false),
        ("3589", JCB_CARD, false),
        ("36", DINERS_CARD, false),
        ("37", AMERICAN_EXPRESS_CARD, false),
        ("38", DINERS_CARD, false),
        ("39", DINERS_CARD, false),
        ("4", VISA_CARD, false),
        ("431274", ELO_CARD, false),
        ("451416", ELO_CARD, false),
        ("506707", ELO_CARD, false),
        ("509014", ELO_CARD, false),
        ("51", MASTER_CARD, false),
        ("52", MASTER_CARD, false),
        ("53", MASTER_CARD, false),
        ("54", MASTER_CARD, false),
        ("55", MASTER_CARD, false),
        ("6011", DISCOVER_CARD, false),
        ("62", UNION_PAY, false),
        ("627780", ELO_CARD, false),
        ("636368", ELO_CARD, false),
        ("644", DISCOVER_CARD, false),
        ("645", DISCOVER_CARD, false),
        ("646", DISCOVER_CARD, false),
        ("647", DISCOVER_CARD, false),
        ("648", DISCOVER_CARD, false),
        ("649", DISCOVER_CARD, false),
        ("65", DISCOVER_CARD, false),
        ("9792", TROY_CARD, false),
    ];
    const BATCH_4: &[(&str, &str, bool)] = &[
        ("2", GENERIC_CARD, false),
        ("3", GENERIC_CARD, false),
        ("30", GENERIC_CARD, false),
        ("35", GENERIC_CARD, false),
        ("5", GENERIC_CARD, false),
        ("6", GENERIC_CARD, false),
        ("60", GENERIC_CARD, false),
        ("601", GENERIC_CARD, false),
        ("64", GENERIC_CARD, false),
        ("9", GENERIC_CARD, false),
        ("0", GENERIC_CARD, false),
        ("1", GENERIC_CARD, false),
        ("22053", GENERIC_CARD, false),
        ("306", GENERIC_CARD, false),
        ("307", GENERIC_CARD, false),
        ("308", GENERIC_CARD, false),
        ("31", GENERIC_CARD, false),
        ("32", GENERIC_CARD, false),
        ("33", GENERIC_CARD, false),
        ("351", GENERIC_CARD, false),
        ("3527", GENERIC_CARD, false),
        ("359", GENERIC_CARD, false),
        ("50", GENERIC_CARD, false),
        ("56", GENERIC_CARD, false),
        ("57", GENERIC_CARD, false),
        ("58", GENERIC_CARD, false),
        ("59", GENERIC_CARD, false),
        ("600", GENERIC_CARD, false),
        ("602", GENERIC_CARD, false),
        ("603", GENERIC_CARD, false),
        ("604", GENERIC_CARD, false),
        ("605", GENERIC_CARD, false),
        ("606", GENERIC_CARD, false),
        ("607", GENERIC_CARD, false),
        ("608", GENERIC_CARD, false),
        ("609", GENERIC_CARD, false),
        ("61", GENERIC_CARD, false),
        ("63", GENERIC_CARD, false),
        ("640", GENERIC_CARD, false),
        ("641", GENERIC_CARD, false),
        ("642", GENERIC_CARD, false),
        ("643", GENERIC_CARD, false),
        ("66", GENERIC_CARD, false),
        ("67", GENERIC_CARD, false),
        ("68", GENERIC_CARD, false),
        ("69", GENERIC_CARD, false),
        ("7", GENERIC_CARD, false),
        ("8", GENERIC_CARD, false),
        ("90", GENERIC_CARD, false),
        ("91", GENERIC_CARD, false),
        ("92", GENERIC_CARD, false),
        ("93", GENERIC_CARD, false),
        ("94", GENERIC_CARD, false),
        ("95", GENERIC_CARD, false),
        ("97", GENERIC_CARD, false),
        ("979", GENERIC_CARD, false),
        ("98", GENERIC_CARD, false),
        ("99", GENERIC_CARD, false),
        ("7000700070007000", GENERIC_CARD, true),
    ];
    const BATCH_5: &[(&str, &str, bool)] = &[
        ("6500311446391271", ELO_CARD, true),
        ("6500401446391270", ELO_CARD, true),
        ("6500691446391276", ELO_CARD, true),
        ("6500701446391273", ELO_CARD, true),
        ("6504061446391278", ELO_CARD, true),
        ("6504101446391272", ELO_CARD, true),
        ("6504221446391278", ELO_CARD, true),
        ("6504301446391278", ELO_CARD, true),
        ("6505804463912719", ELO_CARD, true),
        ("6504901446391275", ELO_CARD, true),
        ("6505001446391273", ELO_CARD, true),
        ("6505101446391271", ELO_CARD, true),
        ("6505201446391279", ELO_CARD, true),
        ("6505301446391277", ELO_CARD, true),
        ("6505521446391270", ELO_CARD, true),
        ("6505601446391270", ELO_CARD, true),
        ("6505701446391278", ELO_CARD, true),
        ("6505801446391276", ELO_CARD, true),
        ("6505901446391274", ELO_CARD, true),
        ("6516521446391277", ELO_CARD, true),
        ("6516601446391277", ELO_CARD, true),
        ("6516701446391275", ELO_CARD, true),
        ("6516881446391275", ELO_CARD, true),
        ("6550001446391277", ELO_CARD, true),
        ("6550121446391273", ELO_CARD, true),
        ("6550261446391277", ELO_CARD, true),
        ("6550361446391275", ELO_CARD, true),
        ("6550511446391275", ELO_CARD, true),
    ];

    fn check_network_batch(cases: &[(&str, &str, bool)]) {
        let icu = TestIcu;
        for &(number, network, valid) in cases {
            let units = utf16(number);
            assert_eq!(
                get_card_network(&icu, &units),
                network,
                "card number {number}"
            );
            assert_eq!(
                is_valid_credit_card_number(&icu, &units),
                valid,
                "card number {number}"
            );
        }
    }

    #[test]
    fn is_valid_credit_card_number_accepts_valid_and_rejects_invalid() {
        let icu = TestIcu;
        for number in VALID_NUMBERS {
            assert!(
                is_valid_credit_card_number(&icu, &utf16(number)),
                "{number}"
            );
        }
        for number in INVALID_NUMBERS {
            assert!(
                !is_valid_credit_card_number(&icu, &utf16(number)),
                "{number}"
            );
        }
    }

    #[test]
    fn has_correct_length_for_valid_and_too_short_or_long() {
        let icu = TestIcu;
        for number in VALID_NUMBERS {
            let stripped = strip_separators_and_normalize_digits(&icu, &utf16(number));
            assert!(
                has_correct_credit_card_number_length(&icu, &stripped),
                "{number}"
            );
        }
        // The first two invalid numbers are too short and too long.
        for number in &INVALID_NUMBERS[0..2] {
            let stripped = strip_separators_and_normalize_digits(&icu, &utf16(number));
            assert!(
                !has_correct_credit_card_number_length(&icu, &stripped),
                "{number}"
            );
        }
    }

    #[test]
    fn luhn_check_of_valid_and_invalid_numbers() {
        let icu = TestIcu;
        for number in VALID_NUMBERS {
            let stripped = strip_separators_and_normalize_digits(&icu, &utf16(number));
            assert!(passes_luhn_check(&stripped), "{number}");
        }
        // The third invalid number has a wrong checksum.
        assert!(!passes_luhn_check(&utf16(INVALID_NUMBERS[2])));
    }

    #[test]
    fn strip_separators_and_normalize_digits_cases() {
        let icu = TestIcu;
        let cases: &[(&str, &str, &str)] = &[
            ("4111\u{200B}1111\u{200B}1111\u{200B}1111", "4111111111111111", "Zero-width space in credit card"),
            (
                "\u{FF13}\u{FF15}\u{FF13}\u{FF10}\u{FF11}\u{FF11}\u{FF11}\u{FF13}\u{FF13}\u{FF13}\u{FF13}\u{FF10}\u{FF10}\u{FF10}\u{FF10}\u{FF10}",
                "3530111333300000",
                "Zenkaku fullwidth digits",
            ),
            (
                "\u{0664}\u{0661}\u{0661}\u{0661}\u{0661}\u{0661}\u{0661}\u{0661}\u{0661}\u{0661}\u{0661}\u{0661}\u{0661}\u{0661}\u{0661}\u{0661}",
                "4111111111111111",
                "Arabic-Indic digits",
            ),
            ("219\u{2010}09\u{2014}99\u{2212}99", "219099999", "Typographic dashes"),
            (
                "\u{200E}DE89 3704 0044 0532 0130 00",
                "DE89370400440532013000",
                "IBAN with LRM prefix and spaces",
            ),
            ("4012-8888.8888 1881", "4012888888881881", "Standard separators"),
            (
                "4111\u{00AD}1111\u{FEFF}1111-1111",
                "4111111111111111",
                "Format characters (soft hyphen, BOM)",
            ),
            ("", "", "Empty string"),
        ];
        for &(input, expected, description) in cases {
            assert_eq!(
                strip_separators_and_normalize_digits(&icu, &utf16(input)),
                utf16(expected),
                "{description}"
            );
        }
    }

    #[test]
    fn get_card_network_batch_1() {
        check_network_batch(BATCH_1);
    }

    #[test]
    fn get_card_network_batch_2() {
        check_network_batch(BATCH_2);
    }

    #[test]
    fn get_card_network_batch_3() {
        check_network_batch(BATCH_3);
    }

    #[test]
    fn get_card_network_batch_4() {
        check_network_batch(BATCH_4);
    }

    #[test]
    fn get_card_network_batch_5() {
        check_network_batch(BATCH_5);
    }

    #[test]
    fn formatted_card_number_for_display_groups_digits() {
        let icu = TestIcu;
        assert_eq!(
            get_formatted_card_number_for_display(&icu, &utf16("4111111111111111")),
            utf16("4111 1111 1111 1111")
        );
        assert_eq!(
            get_formatted_card_number_for_display(&icu, &utf16("378282246310005")),
            utf16("3782 822463 10005")
        );
        assert_eq!(
            get_formatted_card_number_for_display(&icu, &utf16("41111")),
            utf16("41111")
        );
    }
}
