// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Spacing and punctuation of dictated text that is inserted into a field.
//!
//! Port of `chrome/browser/dictation/format_transcription.{h,cc}`.
//!
//! The text is UTF-16, as the C++ `std::u16string`. The character properties
//! that ICU gives in C++ (`uscript_getScript`, `u_charType`, `u_ispunct`,
//! `u_getIntPropertyValue(UCHAR_EAST_ASIAN_WIDTH)`, and
//! `base::IsUnicodeWhitespace`) are the [`CharacterProperties`] trait, which
//! the caller supplies, because no crate of this tree provides them.
//! Code points are `u32`; a lone surrogate is its own code point, as in
//! `base::i18n::UTF16CharIterator`.

/// The script of a character, for the scripts that this code tells apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    /// `USCRIPT_HAN`.
    Han,
    /// `USCRIPT_HIRAGANA`.
    Hiragana,
    /// `USCRIPT_KATAKANA`.
    Katakana,
    /// `USCRIPT_KATAKANA_OR_HIRAGANA`.
    KatakanaOrHiragana,
    /// `USCRIPT_BOPOMOFO`.
    Bopomofo,
    /// `USCRIPT_THAI`.
    Thai,
    /// `USCRIPT_LAO`.
    Lao,
    /// `USCRIPT_KHMER`.
    Khmer,
    /// `USCRIPT_MYANMAR`.
    Myanmar,
    /// Any other script.
    Other,
}

/// The general category of a character, for the categories that this code
/// tells apart. Every other category is `Other`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharType {
    /// `U_START_PUNCTUATION` (Ps).
    StartPunctuation,
    /// `U_INITIAL_PUNCTUATION` (Pi).
    InitialPunctuation,
    /// `U_CURRENCY_SYMBOL` (Sc).
    CurrencySymbol,
    /// `U_END_PUNCTUATION` (Pe).
    EndPunctuation,
    /// `U_FINAL_PUNCTUATION` (Pf).
    FinalPunctuation,
    /// Any other category.
    Other,
}

/// The value of `UCHAR_EAST_ASIAN_WIDTH`, for the two values that this code
/// tells apart. Every other value is `Other`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EastAsianWidth {
    /// `U_EA_FULLWIDTH`.
    Fullwidth,
    /// `U_EA_WIDE`.
    Wide,
    /// Any other value.
    Other,
}

/// The ICU and base calls that the spacing rules need.
pub trait CharacterProperties {
    /// `uscript_getScript`. `None` when ICU reports an error.
    fn script(&self, code_point: u32) -> Option<Script>;

    /// `u_charType`.
    fn char_type(&self, code_point: u32) -> CharType;

    /// `u_ispunct`.
    fn is_punct(&self, code_point: u32) -> bool;

    /// `u_getIntPropertyValue(c, UCHAR_EAST_ASIAN_WIDTH)`.
    fn east_asian_width(&self, code_point: u32) -> EastAsianWidth;

    /// `base::IsUnicodeWhitespace`.
    fn is_unicode_whitespace(&self, code_point: u32) -> bool;
}

/// `base::i18n::UTF16CharIterator::LowerBound(text, text.length() - 1).get()`:
/// the code point that ends `text`. `text` is not empty.
fn last_code_point(text: &[u16]) -> u32 {
    let last = text.len().saturating_sub(1);
    let start = match (
        text.get(last),
        last.checked_sub(1).and_then(|i| text.get(i)),
    ) {
        (Some(unit), Some(before)) if is_trail_surrogate(*unit) && is_lead_surrogate(*before) => {
            last - 1
        }
        _ => last,
    };
    code_point_at(text, start)
}

/// The code point that starts at `index` of `text`: a surrogate pair is one
/// code point, and a lone surrogate is its own code point.
fn code_point_at(text: &[u16], index: usize) -> u32 {
    let unit = text.get(index).copied().unwrap_or(0);
    if is_lead_surrogate(unit) {
        if let Some(&next) = text.get(index + 1) {
            if is_trail_surrogate(next) {
                let high = u32::from(unit) - 0xD800;
                let low = u32::from(next) - 0xDC00;
                return 0x10000 + (high << 10) + low;
            }
        }
    }
    u32::from(unit)
}

fn is_lead_surrogate(unit: u16) -> bool {
    (0xD800..=0xDBFF).contains(&unit)
}

fn is_trail_surrogate(unit: u16) -> bool {
    (0xDC00..=0xDFFF).contains(&unit)
}

/// `IsScriptWithoutSpaces`: scripts that are written without spaces between
/// words.
fn is_script_without_spaces(props: &dyn CharacterProperties, code_point: u32) -> bool {
    matches!(
        props.script(code_point),
        Some(
            Script::Han
                | Script::Hiragana
                | Script::Katakana
                | Script::KatakanaOrHiragana
                | Script::Bopomofo
                | Script::Thai
                | Script::Lao
                | Script::Khmer
                | Script::Myanmar
        )
    )
}

/// `IsFullWidthOrWidePunctuation`.
fn is_full_width_or_wide_punctuation(props: &dyn CharacterProperties, code_point: u32) -> bool {
    if !props.is_punct(code_point) {
        return false;
    }
    matches!(
        props.east_asian_width(code_point),
        EastAsianWidth::Fullwidth | EastAsianWidth::Wide
    )
}

/// `IsPrefixCharacterOrOpenPunctuation`.
fn is_prefix_character_or_open_punctuation(
    props: &dyn CharacterProperties,
    code_point: u32,
) -> bool {
    if matches!(
        code_point,
        0x22 | 0x27 | 0x60 | 0x40 | 0x23 | 0x2D | 0x2F | 0x5C | 0x2014 | 0x2013
    ) {
        // " ' ` @ # - / \ em-dash en-dash
        return true;
    }
    matches!(
        props.char_type(code_point),
        CharType::StartPunctuation | CharType::InitialPunctuation | CharType::CurrencySymbol
    )
}

/// `IsClosingPunctuationOrAttachingPunctuation`.
fn is_closing_punctuation_or_attaching_punctuation(
    props: &dyn CharacterProperties,
    code_point: u32,
) -> bool {
    if matches!(
        code_point,
        0x2E | 0x2C | 0x21 | 0x3F | 0x3A | 0x3B | 0x22 | 0x27 | 0x29 | 0x5D | 0x7D | 0x25
    ) {
        // . , ! ? : ; " ' ) ] } %
        return true;
    }
    matches!(
        props.char_type(code_point),
        CharType::EndPunctuation | CharType::FinalPunctuation
    )
}

/// `IsSentenceEndingPeriod`: the full stop and the ideographic full stop.
fn is_sentence_ending_period(unit: u16) -> bool {
    unit == u16::from(b'.') || unit == 0x3002
}

/// `IsEllipsisAt`: the period at `period_index` follows another period.
fn is_ellipsis_at(text: &[u16], period_index: usize) -> bool {
    period_index > 0
        && text
            .get(period_index - 1)
            .is_some_and(|unit| is_sentence_ending_period(*unit))
}

/// `base::TrimWhitespace(text, TRIM_TRAILING)`: the text without the trailing
/// Unicode whitespace.
fn trim_trailing_whitespace<'a>(props: &dyn CharacterProperties, text: &'a [u16]) -> &'a [u16] {
    let mut end = text.len();
    while end > 0 && props.is_unicode_whitespace(u32::from(text[end - 1])) {
        end -= 1;
    }
    &text[..end]
}

/// `EndsWithSentenceEndingPeriod`.
fn ends_with_sentence_ending_period(props: &dyn CharacterProperties, text: &[u16]) -> bool {
    match trim_trailing_whitespace(props, text).last() {
        Some(unit) => is_sentence_ending_period(*unit),
        None => false,
    }
}

/// `HasAtMostOneSentence`: no sentence end, newline or other period before
/// `last_period_index`, except the periods of decimal numbers.
fn has_at_most_one_sentence(text: &[u16], last_period_index: usize) -> bool {
    for i in 0..last_period_index {
        let Some(&c) = text.get(i) else {
            break;
        };
        if c == u16::from(b'!')
            || c == u16::from(b'?')
            || c == 0x3002
            || c == u16::from(b'\n')
            || c == u16::from(b'\r')
        {
            return false;
        }
        if c == u16::from(b'.') {
            // Ignore decimal numbers (e.g. "3.14").
            let digit_before = i > 0
                && text
                    .get(i - 1)
                    .is_some_and(|unit| is_ascii_digit_unit(*unit));
            let digit_after = i + 1 < last_period_index
                && text
                    .get(i + 1)
                    .is_some_and(|unit| is_ascii_digit_unit(*unit));
            if digit_before && digit_after {
                continue;
            }
            return false;
        }
    }
    true
}

fn is_ascii_digit_unit(unit: u16) -> bool {
    (u16::from(b'0')..=u16::from(b'9')).contains(&unit)
}

/// `WhitespaceNeeded`: true if a space must go between `preceding_text` and
/// `new_text`.
pub fn whitespace_needed(
    props: &dyn CharacterProperties,
    preceding_text: &[u16],
    new_text: &[u16],
) -> bool {
    if preceding_text.is_empty() || new_text.is_empty() {
        return false;
    }
    let last_char = last_code_point(preceding_text);
    if props.is_unicode_whitespace(last_char) {
        return false;
    }
    if is_full_width_or_wide_punctuation(props, last_char) {
        return false;
    }
    if is_script_without_spaces(props, last_char) {
        return false;
    }
    if is_prefix_character_or_open_punctuation(props, last_char) {
        return false;
    }
    let first_char = code_point_at(new_text, 0);
    if props.is_unicode_whitespace(first_char) {
        return false;
    }
    if is_closing_punctuation_or_attaching_punctuation(props, first_char)
        || is_full_width_or_wide_punctuation(props, first_char)
    {
        return false;
    }
    true
}

/// `TrimTrailingPeriodIfSingleSentence`: removes the final period of a text
/// that is one sentence, unless it is an ellipsis.
pub fn trim_trailing_period_if_single_sentence(
    props: &dyn CharacterProperties,
    text: &[u16],
) -> Vec<u16> {
    let trimmed = trim_trailing_whitespace(props, text);
    if trimmed.is_empty() {
        return text.to_vec();
    }
    let last_non_whitespace_index = trimmed.len() - 1;
    let last_char = trimmed[last_non_whitespace_index];
    if !is_sentence_ending_period(last_char) || is_ellipsis_at(text, last_non_whitespace_index) {
        return text.to_vec();
    }
    if has_at_most_one_sentence(text, last_non_whitespace_index) {
        let mut result = text[..last_non_whitespace_index].to_vec();
        result.extend_from_slice(&text[last_non_whitespace_index + 1..]);
        return result;
    }
    text.to_vec()
}

/// `FormatTranscription`: the text to insert after `preceding_text`, with a
/// leading space when one is needed. `selected_text` is the selection that is
/// replaced: if it ends with a period, the period of `text` is kept.
pub fn format_transcription(
    props: &dyn CharacterProperties,
    text: &[u16],
    preceding_text: &[u16],
    selected_text: &[u16],
) -> Vec<u16> {
    if text.is_empty() {
        return text.to_vec();
    }
    let formatted_text = if ends_with_sentence_ending_period(props, selected_text) {
        text.to_vec()
    } else {
        trim_trailing_period_if_single_sentence(props, text)
    };
    if whitespace_needed(props, preceding_text, &formatted_text) {
        let mut result = vec![u16::from(b' ')];
        result.extend_from_slice(&formatted_text);
        result
    } else {
        formatted_text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reference for the characters that the tests use, with the values
    /// that ICU gives for them. The tests of the C++ use ICU's full data; this
    /// table has only the characters below, and every other character is
    /// `Other`.
    struct ReferenceProperties;

    impl CharacterProperties for ReferenceProperties {
        fn script(&self, code_point: u32) -> Option<Script> {
            match code_point {
                // 你 好 世 界 今 天 气 很
                0x4F60 | 0x597D | 0x4E16 | 0x754C | 0x4ECA | 0x5929 | 0x6C14 | 0x5F88 => {
                    Some(Script::Han)
                }
                _ => Some(Script::Other),
            }
        }

        fn char_type(&self, code_point: u32) -> CharType {
            match code_point {
                0x28 | 0x5B | 0x7B => CharType::StartPunctuation,
                0x29 | 0x5D | 0x7D => CharType::EndPunctuation,
                0x201C | 0x2018 | 0xAB => CharType::InitialPunctuation,
                0x201D | 0x2019 | 0xBB => CharType::FinalPunctuation,
                0x24 => CharType::CurrencySymbol,
                _ => CharType::Other,
            }
        }

        fn is_punct(&self, code_point: u32) -> bool {
            matches!(
                code_point,
                0x21 | 0x22
                    | 0x23
                    | 0x25
                    | 0x26
                    | 0x27
                    | 0x28
                    | 0x29
                    | 0x2A
                    | 0x2C
                    | 0x2D
                    | 0x2E
                    | 0x2F
                    | 0x3A
                    | 0x3B
                    | 0x3F
                    | 0x40
                    | 0x5B
                    | 0x5C
                    | 0x5D
                    | 0x5F
                    | 0x7B
                    | 0x7D
                    | 0x2013
                    | 0x2014
                    | 0x2018
                    | 0x2019
                    | 0x201C
                    | 0x201D
                    | 0xAB
                    | 0xBB
                    | 0x3002
                    | 0xFF01
                    | 0xFF0C
            )
        }

        fn east_asian_width(&self, code_point: u32) -> EastAsianWidth {
            match code_point {
                0xFF01 | 0xFF0C => EastAsianWidth::Fullwidth,
                0x3002 | 0x4F60 | 0x597D | 0x4E16 | 0x754C | 0x4ECA | 0x5929 | 0x6C14 | 0x5F88 => {
                    EastAsianWidth::Wide
                }
                _ => EastAsianWidth::Other,
            }
        }

        fn is_unicode_whitespace(&self, code_point: u32) -> bool {
            matches!(code_point, 0x20 | 0x09 | 0x0A | 0x0D)
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn wn(preceding: &str, new: &str) -> bool {
        whitespace_needed(&ReferenceProperties, &utf16(preceding), &utf16(new))
    }

    fn trim(text: &str) -> Vec<u16> {
        trim_trailing_period_if_single_sentence(&ReferenceProperties, &utf16(text))
    }

    fn fmt(text: &str, preceding: &str, selected: &str) -> Vec<u16> {
        format_transcription(
            &ReferenceProperties,
            &utf16(text),
            &utf16(preceding),
            &utf16(selected),
        )
    }

    #[test]
    fn whitespace_needed_for_empty_inputs() {
        assert!(!wn("", "Hello"));
        assert!(!wn("Hello", ""));
        assert!(!wn("", ""));
    }

    #[test]
    fn whitespace_needed_when_preceding_text_ends_with_whitespace() {
        assert!(!wn("Hello ", "world"));
        assert!(!wn("Hello\n", "world"));
        assert!(!wn("Hello\t", "world"));
    }

    #[test]
    fn whitespace_needed_when_new_text_starts_with_whitespace() {
        assert!(!wn("Hello", " world"));
        assert!(!wn("Hello", "\nworld"));
    }

    #[test]
    fn whitespace_needed_for_latin_text() {
        assert!(wn("Hello", "world"));
        assert!(wn("One,", "two"));
        assert!(wn("Why?", "Because"));
        assert!(wn("Wow!", "Amazing"));
        assert!(wn("This is a test.", "This is another test."));
    }

    #[test]
    fn whitespace_not_needed_after_prefix_symbols_and_hyphens() {
        assert!(!wn("$", "100"));
        assert!(!wn("@", "john"));
        assert!(!wn("#", "trending"));
        assert!(!wn("multi-", "threaded"));
        assert!(!wn("\u{2014}", "text"));
        assert!(!wn("\u{2013}", "text"));
        assert!(!wn("https://", "google.com"));
        assert!(!wn("C:\\", "Users"));
    }

    #[test]
    fn whitespace_not_needed_after_opening_brackets_and_quotes() {
        assert!(!wn("(", "hello"));
        assert!(!wn("[", "hello"));
        assert!(!wn("{", "hello"));
        assert!(!wn("\"", "hello"));
        assert!(!wn("'", "hello"));
        assert!(!wn("`", "hello"));
        assert!(!wn("\u{201C}", "hello"));
        assert!(!wn("\u{2018}", "hello"));
        assert!(!wn("\u{AB}", "hello"));
    }

    #[test]
    fn whitespace_not_needed_before_closing_punctuation() {
        for closing in [
            ".", ",", "!", "?", ":", ";", ")", "]", "}", "\"", "'", "\u{201D}", "\u{2019}", "%",
        ] {
            assert!(!wn("Hello", closing), "{closing}");
        }
        assert!(!wn("100", "%"));
    }

    #[test]
    fn whitespace_not_needed_for_cjk_and_full_width_punctuation() {
        assert!(!wn("\u{4F60}\u{597D}", "\u{4E16}\u{754C}"));
        assert!(!wn(
            "\u{4F60}\u{597D}\u{FF01}",
            "\u{4ECA}\u{5929}\u{5929}\u{6C14}\u{5F88}\u{597D}"
        ));
        assert!(!wn("Hello\u{FF0C}", "world"));
    }

    #[test]
    fn trim_keeps_empty_and_whitespace_only_text() {
        assert_eq!(trim(""), utf16(""));
        assert_eq!(trim("   "), utf16("   "));
    }

    #[test]
    fn trim_removes_the_period_of_a_single_sentence() {
        assert_eq!(trim("Jane Doe"), utf16("Jane Doe"));
        assert_eq!(trim("How are you?"), utf16("How are you?"));
        assert_eq!(trim("Great!"), utf16("Great!"));
        assert_eq!(trim("Jane Doe."), utf16("Jane Doe"));
        assert_eq!(trim("Jane Doe. "), utf16("Jane Doe "));
        assert_eq!(trim("Pi is 3.14"), utf16("Pi is 3.14"));
        assert_eq!(trim("3.14."), utf16("3.14"));
        assert_eq!(trim("Thinking..."), utf16("Thinking..."));
    }

    #[test]
    fn trim_keeps_the_periods_of_several_sentences() {
        assert_eq!(
            trim("First sentence. Second sentence."),
            utf16("First sentence. Second sentence.")
        );
        assert_eq!(
            trim("Hello! How are you? All good."),
            utf16("Hello! How are you? All good.")
        );
    }

    #[test]
    fn format_handles_empty_inputs() {
        assert_eq!(fmt("", "", ""), utf16(""));
        assert_eq!(fmt("", "Hello", ""), utf16(""));
        assert_eq!(fmt("Hello", "", ""), utf16("Hello"));
    }

    #[test]
    fn format_prepends_whitespace_and_trims_the_period() {
        assert_eq!(fmt("Jane Doe.", "Hello", ""), utf16(" Jane Doe"));
        assert_eq!(fmt("Jane Doe.", "Hello ", ""), utf16("Jane Doe"));
        assert_eq!(fmt("world", "Hello", ""), utf16(" world"));
        assert_eq!(fmt("world", "Hello ", ""), utf16("world"));
        assert_eq!(
            fmt("First sentence. Second sentence.", "Hello", ""),
            utf16(" First sentence. Second sentence.")
        );
        assert_eq!(fmt("...", "Hello", ""), utf16("..."));
    }

    #[test]
    fn format_keeps_the_period_when_the_selection_ends_with_one() {
        assert_eq!(
            fmt("THIS IS A TEST.", "", "This is a test."),
            utf16("THIS IS A TEST.")
        );
        assert_eq!(fmt("Hi.", "", "Hello. "), utf16("Hi."));
        assert_eq!(
            fmt("THIS IS A TEST.", "", "This is a test"),
            utf16("THIS IS A TEST")
        );
        assert_eq!(fmt("Dr Smith.", "", "Dr. Smith"), utf16("Dr Smith"));
    }

    #[test]
    fn a_lone_surrogate_is_its_own_code_point() {
        let text = [0x61, 0xD800];
        assert_eq!(last_code_point(&text), 0xD800);
        let pair = [0xD83D, 0xDE00];
        assert_eq!(last_code_point(&pair), 0x1F600);
        assert_eq!(code_point_at(&pair, 0), 0x1F600);
    }
}
