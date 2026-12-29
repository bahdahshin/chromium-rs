// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/data_model_util.h` and
//! `.cc`.
//!
//! The C++ `std::u16string` is a `&str` or `String` here. Positions are byte
//! positions of the UTF-8 text. The C++ also counts UTF-16 units, which are
//! reproduced where the C++ depends on them.
//!
//! ICU and the global feature list are passed in as [`DataModelUtilDeps`]. The
//! Unicode character classes come from `std`, see [`is_icu_whitespace`].

use chromium_base::feature::Feature;
use components_autofill_s1::autofill_clock::AutofillClock;
use components_autofill_s1::autofill_features::{
    AUTOFILL_FIX_PARSE_MONTH_FROM_STRING, AUTOFILL_PARSE_MONTH_FROM_STRING_BY_WORD_BOUNDARY,
};

/// A date consists of a year, month, and day. Zero values represent that the
/// value is absent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub year: i32,
    pub month: i32,
    pub day: i32,
}

/// The locale data that the parsing of month names needs: what ICU gives.
pub trait DataModelUtilDeps {
    /// `base::FeatureList::IsEnabled()`.
    fn is_enabled(&self, feature: &Feature) -> bool;

    /// The month names of `locale`, for `context` and `width`, as
    /// `icu::DateFormatSymbols::getMonths()` gives them. `None` if ICU cannot
    /// open the locale. The result has at most 13 names, and the caller uses
    /// the first 12.
    fn month_names(
        &self,
        locale: &str,
        context: MonthContext,
        width: MonthWidth,
    ) -> Option<Vec<String>>;

    /// `base::i18n::StringSearchIgnoringCaseAndAccents`: the first match of
    /// `pattern` in `text`, as the byte positions of its start and end. An
    /// empty pattern does not match.
    fn find_ignoring_case_and_accents(&self, pattern: &str, text: &str) -> Option<(usize, usize)>;

    /// Whether `c` is a combining mark (Unicode general categories Mn, Mc and
    /// Me). `std` has no table for this, so the default is `false`.
    fn is_combining_mark(&self, _c: char) -> bool {
        false
    }
}

/// The context of month names, `icu::DateFormatSymbols::DtContextType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonthContext {
    Standalone,
    Format,
}

/// The width of month names, `icu::DateFormatSymbols::DtWidthType`. `Short` is
/// not used, as ICU aliases it to `Abbreviated` for months.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonthWidth {
    Wide,
    Abbreviated,
}

/// Returns true if `c` is one of the possible date format characters.
/// See [`is_valid_date_format`] for details on separators.
pub fn is_date_separator_char(c: char) -> bool {
    matches!(c, '-' | '/' | '.' | ' ')
}

/// The whitespace of ICU's `\s` (`[\t\n\f\r\p{Z}]`), approximated with
/// `char::is_whitespace`, which also includes U+000B and U+0085.
fn is_icu_whitespace(c: char) -> bool {
    match c {
        '\t' | '\n' | '\u{000C}' | '\r' => true,
        '\u{000B}' | '\u{0085}' => false,
        _ => c.is_whitespace(),
    }
}

/// `base::IsAsciiDigit`.
fn is_ascii_digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// `u_isdigit()`, approximated by `char::is_numeric()`.
fn is_unicode_digit(c: char) -> bool {
    c.is_numeric()
}

/// `u_isalnum()`.
fn is_alnum(c: char) -> bool {
    c.is_alphanumeric()
}

/// `IsWordChar()`: an alphanumeric character or an underscore.
fn is_word_char(c: char) -> bool {
    is_alnum(c) || c == '_'
}

/// Returns the UTF-16 length of `text`.
fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Advances `input` if it starts with `token`.
fn consume(input: &mut &str, token: &str) -> bool {
    match input.strip_prefix(token) {
        Some(rest) => {
            *input = rest;
            true
        }
        None => false,
    }
}

/// Removes the leading character of `input`, if any.
fn advance_one_char(input: &mut &str) {
    let mut chars = input.chars();
    chars.next();
    *input = chars.as_str();
}

/// Consumes the next sequence of at least `min_num_digits` and at most
/// `max_num_digits` digits from `input` and returns this sequence as `i32`.
/// Returns -1 if there is no such sequence. Advances `input` accordingly.
fn consume_number(
    input: &mut &str,
    min_num_digits: usize,
    max_num_digits: usize,
    allow_zero_padding: bool,
) -> i32 {
    let digits: usize = input
        .chars()
        .take(max_num_digits)
        .take_while(|c| is_ascii_digit(*c))
        .count();
    let digits_text = &input[..digits];
    if (!allow_zero_padding && input.starts_with('0') && digits > 1) || digits < min_num_digits {
        return -1;
    }
    match digits_text.parse::<i32>() {
        Ok(num) if !digits_text.is_empty() => {
            *input = &input[digits..];
            num
        }
        _ => -1,
    }
}

/// If `first_separator` is `None`, consumes an arbitrary separator and sets
/// `first_separator` to that value. If it is `Some`, consumes that separator.
fn consume_separator(input: &mut &str, first_separator: &mut Option<&'static str>) -> bool {
    match *first_separator {
        None => {
            for separator in [" / ", " . ", " - ", "/", ".", "-", " ", ""] {
                if consume(input, separator) {
                    *first_separator = Some(separator);
                    return true;
                }
            }
            // `kSeparators` contains "", which always matches.
            false
        }
        Some(separator) => consume(input, separator),
    }
}

/// Returns whether `text` contains only Unicode digits and whitespace (or is
/// empty).
fn contains_only_digits_or_whitespace(text: &str) -> bool {
    text.chars()
        .all(|c| is_unicode_digit(c) || is_icu_whitespace(c))
}

/// Returns whether `c` is part of a word: an alphanumeric character, an
/// underscore, or a combining mark.
fn is_word_code_point<D: DataModelUtilDeps + ?Sized>(deps: &D, c: char) -> bool {
    is_alnum(c) || c == '_' || deps.is_combining_mark(c)
}

/// The digit value of `c` for the zero test of `HasValidDigitLeadingBoundary`.
/// The ASCII digits and the fullwidth digits (U+FF10..U+FF19) have a known
/// value here. Other digits have no value, so they are never zero.
fn char_digit_value(c: char) -> Option<u32> {
    match c {
        '\u{FF10}'..='\u{FF19}' => Some(c as u32 - 0xFF10),
        _ => c.to_digit(10),
    }
}

/// Returns whether a digit-leading `icu_month` has a valid leading boundary
/// given `prev` (the character before the match) and `prev_before` (the
/// character before `prev`, if any).
///
/// A non-digit predecessor is valid. A preceding digit is rejected unless it is
/// a single leading zero before a 1-digit month, so that "01月" matches "1月",
/// whereas "001月", "010月", and "13月" are rejected.
fn has_valid_digit_leading_boundary(
    icu_month: &str,
    prev: char,
    prev_is_first: bool,
    prev_before: Option<char>,
) -> bool {
    if !is_unicode_digit(prev) {
        return true;
    }
    // Two-digit month names must never be preceded by another digit.
    if icu_month.chars().next().is_some_and(is_unicode_digit)
        && icu_month.chars().nth(1).is_some_and(is_unicode_digit)
    {
        return false;
    }
    // Only a zero keeps the month value.
    if char_digit_value(prev) != Some(0) {
        return false;
    }
    // Reject multiple leading digits or zeros.
    prev_is_first || !prev_before.is_some_and(is_unicode_digit)
}

/// Returns whether a match of a non-empty `icu_month` at `target[start..end]`
/// sits on valid leading and trailing boundaries. See the C++ comments of
/// `HasValidMonthBoundary()` for the rules.
fn has_valid_month_boundary<D: DataModelUtilDeps + ?Sized>(
    deps: &D,
    icu_month: &str,
    target: &str,
    start: usize,
    end: usize,
) -> bool {
    if start > 0 {
        let prev = target[..start].chars().next_back();
        let prev_is_first = target[..start].chars().count() == 1;
        let prev_before = {
            let before = &target[..start];
            let mut it = before.chars().rev();
            it.next();
            it.next()
        };
        let month_starts_with_digit = icu_month.chars().next().is_some_and(is_unicode_digit);
        if month_starts_with_digit {
            let Some(prev) = prev else {
                return true;
            };
            if !has_valid_digit_leading_boundary(icu_month, prev, prev_is_first, prev_before) {
                return false;
            }
        } else if prev.is_some_and(|p| is_word_code_point(deps, p)) {
            return false;
        }
    }
    if end < target.len() {
        if let Some(next) = target[end..].chars().next() {
            if is_word_code_point(deps, next) {
                return false;
            }
        }
    }
    true
}

/// Returns the length, in UTF-16 units, of the first match of `icu_month` in
/// `target` (after trimming the periods at its ends) that satisfies
/// [`has_valid_month_boundary`]. `None` if there is none. `None` also if
/// `icu_month` consists only of digits and whitespace, or if `target` is empty.
fn match_month_name_length<D: DataModelUtilDeps + ?Sized>(
    deps: &D,
    icu_month: &str,
    target: &str,
) -> Option<usize> {
    let icu_month = icu_month.trim_matches('.');
    if contains_only_digits_or_whitespace(icu_month) || target.is_empty() {
        return None;
    }
    let mut offset = 0;
    while offset < target.len() {
        let rest = &target[offset..];
        let (match_start, match_end) = deps.find_ignoring_case_and_accents(icu_month, rest)?;
        let start = offset + match_start;
        let end = offset + match_end;
        if match_end == match_start || end > target.len() {
            return None;
        }
        if has_valid_month_boundary(deps, icu_month, target, start, end) {
            return Some(utf16_len(&target[start..end]));
        }
        // Continue after the first character of the match.
        let step = target[start..].chars().next().map_or(1, char::len_utf8);
        offset = start + step;
    }
    None
}

/// `MatchesMonth()`: whether `icu_month` matches `input`, ignoring case and
/// accents. With the word boundary feature, the match must not be part of a
/// longer word.
fn matches_month<D: DataModelUtilDeps + ?Sized>(deps: &D, icu_month: &str, input: &str) -> bool {
    if icu_month.is_empty() {
        return false;
    }
    let Some((match_start, match_end)) = deps.find_ignoring_case_and_accents(icu_month, input)
    else {
        return false;
    };
    if !deps.is_enabled(&AUTOFILL_PARSE_MONTH_FROM_STRING_BY_WORD_BOUNDARY) {
        return true;
    }
    // Verify that `icu_month` is not a substring of a longer word.
    let has_leading_boundary = match_start == 0
        || !input[..match_start]
            .chars()
            .next_back()
            .is_some_and(is_word_char);
    let has_trailing_boundary =
        match_end == input.len() || !input[match_end..].chars().next().is_some_and(is_word_char);
    has_leading_boundary && has_trailing_boundary
}

/// `ParseNamedMonthForLocale()`: parses a localized month name from `trimmed`,
/// checking the wide names before the abbreviated ones, in the standalone and
/// the format contexts.
fn parse_named_month_for_locale<D: DataModelUtilDeps + ?Sized>(
    deps: &D,
    trimmed: &str,
    locale: &str,
) -> Option<i32> {
    // The locale cannot be used.
    deps.month_names(locale, MonthContext::Format, MonthWidth::Wide)?;
    for width in [MonthWidth::Wide, MonthWidth::Abbreviated] {
        let mut best_month: Option<i32> = None;
        let mut best_match_length = 0;
        for context in [MonthContext::Standalone, MonthContext::Format] {
            let months = deps.month_names(locale, context, width).unwrap_or_default();
            // Credit card months use the 12-month Gregorian calendar. Some
            // calendars have 13 months, of which only the first 12 are used.
            let num_months = months.len().min(12);
            // Test all 12 months and keep the longest match, rather than
            // assuming that longer names come later.
            for (i, month) in months.iter().take(num_months).enumerate() {
                if let Some(match_length) = match_month_name_length(deps, month, trimmed) {
                    if match_length > best_match_length {
                        best_match_length = match_length;
                        best_month = Some(i as i32 + 1);
                    }
                }
            }
        }
        if best_month.is_some() {
            return best_month;
        }
    }
    None
}

/// `ParseNamedMonth()`: a month name in `app_locale`, or in English if that
/// fails.
fn parse_named_month<D: DataModelUtilDeps + ?Sized>(
    deps: &D,
    trimmed: &str,
    app_locale: Option<&str>,
) -> Option<i32> {
    let Some(tag) = app_locale else {
        return parse_named_month_for_locale(deps, trimmed, "en");
    };
    // An empty tag is a bogus locale.
    if tag.is_empty() {
        return parse_named_month_for_locale(deps, trimmed, "en");
    }
    parse_named_month_for_locale(deps, trimmed, tag).or_else(|| {
        let language = tag.split(['-', '_']).next().unwrap_or("");
        if language == "en" {
            return None;
        }
        parse_named_month_for_locale(deps, trimmed, "en")
    })
}

/// Returns true if `format` is a date format string and nothing else.
///
/// A format string satisfies the following conditions:
/// - It contains at least one placeholder for the year, the month, or the day.
/// - It contains at most one placeholder for the year.
/// - It contains at most one placeholder for the month.
/// - It contains at most one placeholder for the day.
/// - It contains a (possibly empty) separator between adjacent placeholders.
/// - It must not contain two distinct separators.
/// - If it contains month and day placeholders, they must be of equal length.
/// - If it contains short month or day placeholders, any separator(s) must be
///   non-empty.
/// - It must not contain anything else.
///
/// The existing placeholders are YYYY (long) and YY (short) for year, MM (long)
/// and M (short) for month, and DD (long) and D (short) for day. The existing
/// separators are /, ., -, optionally surrounded by one space on each side, or
/// space itself or the empty string.
pub fn is_valid_date_format(format: &str) -> bool {
    let mut format = format;
    let mut year_width = 0;
    let mut month_width = 0;
    let mut day_width = 0;
    let mut first_separator: Option<&'static str> = None;

    // Consumes a year, month, or day in the format `subformat`, if no year,
    // month, or day, respectively, has been consumed in an earlier call.
    fn consume_part(format: &mut &str, subformat: &str, width: &mut usize) -> bool {
        if consume(format, subformat) && *width == 0 {
            *width = subformat.len();
            return true;
        }
        false
    }

    let mut consume_any_part = |format: &mut &str| {
        consume_part(format, "YYYY", &mut year_width)
            || consume_part(format, "YY", &mut year_width)
            || consume_part(format, "MM", &mut month_width)
            || consume_part(format, "M", &mut month_width)
            || consume_part(format, "DD", &mut day_width)
            || consume_part(format, "D", &mut day_width)
    };

    // At least one and at most three parts of distinct categories must be
    // present (e.g., YYYY-MM-MM and YYYY-MM/DD are not valid).
    let first_part = consume_any_part(&mut format);
    let mut ok = first_part;
    for _ in 0..2 {
        if !ok {
            break;
        }
        if format.is_empty() {
            break;
        }
        ok = consume_separator(&mut format, &mut first_separator) && consume_any_part(&mut format);
    }
    ok && format.is_empty()
        // If both are present, month and day must agree on the width (e.g.,
        // YYYY-MM-D and YYYY-M-DD are not valid).
        && (month_width == 0 || day_width == 0 || month_width == day_width)
        // If month or day are not alone and they are not long, there must be a
        // non-empty separator (e.g., DM and YYYYM are not valid).
        && (month_width == 2
            || day_width == 2
            || first_separator.is_none()
            || first_separator.is_some_and(|s| !s.is_empty()))
}

/// Parses `date` according to `format` and populates the values in `result`
/// accordingly. Returns true iff `date` fully matches the `format`.
///
/// Wildcards: typically, `format` satisfies [`is_valid_date_format`]. As an
/// extension, `format` may also contain wildcards for separators: "*" matches
/// any separator, "+" matches only non-empty separators. The first occurrence of
/// a wildcard binds the wildcard, so that subsequent occurrences only match the
/// identical separator. `wildcard_instance` is set to the separator if a
/// wildcard matched any (including the empty separator), and to `None`
/// otherwise.
///
/// For partial matches, the first matches are populated in `result`.
pub fn parse_date(
    date: &str,
    format: &str,
    result: &mut Date,
    wildcard_instance: &mut Option<&'static str>,
) -> bool {
    let mut date = date;
    let mut format = format;
    *wildcard_instance = None;

    // Consumes `part` (YYYY, YY, MM, M, DD, or D) from `format` and the
    // corresponding numeric value from `date`. Returns that numeric value if
    // successful, and -1 otherwise.
    fn consume_part(date: &mut &str, format: &mut &str, part: &str) -> i32 {
        if consume(format, part) {
            let min_num_digits = part.len();
            let max_num_digits = if part.len() == 1 { 2 } else { min_num_digits };
            let allow_zero_padding = min_num_digits != 1;
            return consume_number(date, min_num_digits, max_num_digits, allow_zero_padding);
        }
        -1
    }

    while !date.is_empty() && !format.is_empty() {
        let mut num;
        num = consume_part(&mut date, &mut format, "YYYY");
        if num >= 0 {
            result.year = num;
            continue;
        }
        num = consume_part(&mut date, &mut format, "YY");
        if num >= 0 {
            result.year = 2000 + num;
            continue;
        }
        num = consume_part(&mut date, &mut format, "MM");
        if num >= 0 {
            result.month = num;
            continue;
        }
        num = consume_part(&mut date, &mut format, "M");
        if num >= 0 {
            result.month = num;
            continue;
        }
        num = consume_part(&mut date, &mut format, "DD");
        if num >= 0 {
            result.day = num;
            continue;
        }
        num = consume_part(&mut date, &mut format, "D");
        if num >= 0 {
            result.day = num;
            continue;
        }
        if consume(&mut format, "*") {
            if !consume_separator(&mut date, wildcard_instance) {
                return false;
            }
        } else if consume(&mut format, "+") {
            if !consume_separator(&mut date, wildcard_instance) {
                return false;
            }
            if wildcard_instance.is_none_or(str::is_empty) {
                return false;
            }
        } else if let (Some(d), Some(f)) = (date.chars().next(), format.chars().next()) {
            if d != f {
                return false;
            }
            advance_one_char(&mut date);
            advance_one_char(&mut format);
        } else {
            return false;
        }
    }
    date.is_empty() && format.is_empty()
}

/// Returns true iff all values requested by `format` are valid in `date`:
/// - If `format` contains a year, the date's year must be in the range 1 to
///   9999 (inclusive).
/// - If `format` contains a month, the date's month must be in the range 1 to
///   12 (inclusive).
/// - If `format` contains a day, the date's day must be in the range 1 to 28,
///   29, 30, or 31 (inclusive) depending on the month and year in the date. If
///   the date's month and/or year are zero, the function leans towards the
///   maximum (it assumes the year is a leap year and/or the month has 31 days).
pub fn is_valid_date_for_format(date: &Date, format: &str) -> bool {
    let max_days = |year: i32, month: i32| -> i32 {
        if !(1..=12).contains(&month) {
            return 31;
        }
        const DAYS_OF_MONTH: [i32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let has_leap_day = month == 2 && year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        DAYS_OF_MONTH[(month - 1) as usize] + i32::from(has_leap_day)
    };

    let mut format = format;
    let mut valid = true;
    while !format.is_empty() && valid {
        if consume(&mut format, "YYYY") || consume(&mut format, "YY") {
            valid = 0 < date.year && date.year <= 9999;
        } else if consume(&mut format, "MM") || consume(&mut format, "M") {
            valid = 0 < date.month && date.month <= 12;
        } else if consume(&mut format, "DD") || consume(&mut format, "D") {
            valid = 0 < date.day && date.day <= max_days(date.year, date.month);
        } else {
            advance_one_char(&mut format);
        }
    }
    valid
}

/// Replaces the occurrences of YYYY, YY, MM, M, DD, D in `format` with the
/// values from `date`.
pub fn format_date(date: Date, format: &str) -> String {
    let mut result = String::with_capacity(format.len());
    // Appends `number`, padded with zeros to `min_width` characters.
    let append = |result: &mut String, number: String, min_width: usize| {
        let mut width = number.len();
        while width < min_width {
            result.push('0');
            width += 1;
        }
        result.push_str(&number);
    };

    let mut format = format;
    while !format.is_empty() {
        if consume(&mut format, "YYYY") {
            append(&mut result, date.year.to_string(), 4);
        } else if consume(&mut format, "YY") {
            append(&mut result, (date.year % 100).to_string(), 2);
        } else if consume(&mut format, "MM") {
            append(&mut result, date.month.to_string(), 2);
        } else if consume(&mut format, "M") {
            append(&mut result, date.month.to_string(), 0);
        } else if consume(&mut format, "DD") {
            append(&mut result, date.day.to_string(), 2);
        } else if consume(&mut format, "D") {
            append(&mut result, date.day.to_string(), 0);
        } else {
            let mut chars = format.chars();
            if let Some(c) = chars.next() {
                result.push(c);
            }
            format = chars.as_str();
        }
    }
    result
}

/// The shortest length of a prefix or suffix format string.
pub const MIN_AFFIX_LENGTH_FOR_FORMAT_STRING: usize = 3;
/// The longest length of a prefix or suffix format string.
pub const MAX_AFFIX_LENGTH_FOR_FORMAT_STRING: usize = 8;

/// Returns true if `format` presents the length of a prefix or suffix:
/// "N" means the value is a prefix of length N, "-N" means it is a suffix of
/// length N, and "0" means the value is a full value, where 3 <= N <= 8. The
/// clause for "0" is excluded if `exclude_full_value` is true.
pub fn is_valid_affix_format(format: &str, exclude_full_value: bool) -> bool {
    let Some(i) = chromium_base::strings::string_to_int::<i32>(format) else {
        return false;
    };
    (i == 0 && !exclude_full_value)
        || (i.unsigned_abs() as usize >= MIN_AFFIX_LENGTH_FOR_FORMAT_STRING
            && i.unsigned_abs() as usize <= MAX_AFFIX_LENGTH_FOR_FORMAT_STRING)
}

/// Returns true if `format` designates a sub-component of an IATA flight number
/// (e.g., "LH89"): "A" for the airline designator, "N" for the numerical part,
/// and "F" for the full flight number. "F" is excluded if `exclude_full_value`
/// is true.
pub fn is_valid_flight_number_format(format: &str, exclude_full_value: bool) -> bool {
    format == "A" || format == "N" || (format == "F" && !exclude_full_value)
}

/// Converts `expiration_month` to a two digit string in ["01"-"12"]. Returns
/// the empty string for a month outside 1 to 12.
pub fn expiration_2digit_month_as_string(expiration_month: i32) -> String {
    if !(1..=12).contains(&expiration_month) {
        return String::new();
    }
    format_date(
        Date {
            month: expiration_month,
            ..Default::default()
        },
        "MM",
    )
}

/// Converts `expiration_year` to a two digit string in ["00"-"99"]. Returns the
/// empty string for year 0.
pub fn expiration_2digit_year_as_string(expiration_year: i32) -> String {
    if expiration_year == 0 {
        return String::new();
    }
    format_date(
        Date {
            year: expiration_year,
            ..Default::default()
        },
        "YY",
    )
}

/// Converts `expiration_year` to a string.
pub fn expiration_4digit_year_as_string(expiration_year: i32) -> String {
    if expiration_year == 0 {
        return String::new();
    }
    format_date(
        Date {
            year: expiration_year,
            ..Default::default()
        },
        "YYYY",
    )
}

/// Converts a string representation of a month (such as "February" or "feb." or
/// "2") into a numeric value in [1, 12]. Returns the value if parsing was
/// successful, and `None` if a month was not recognized.
///
/// `app_locale` is a language tag, such as "en-US". `None` means no locale.
pub fn parse_month_from_string<D: DataModelUtilDeps + ?Sized>(
    deps: &D,
    text: &str,
    app_locale: Option<&str>,
) -> Option<i32> {
    let trimmed = text.trim_matches(char::is_whitespace);
    if trimmed.is_empty() {
        return None;
    }

    // Try parsing `trimmed` as a number. This does not need `app_locale`.
    if let Ok(month) = trimmed.parse::<i32>() {
        return get_expiration_month(month);
    }

    if deps.is_enabled(&AUTOFILL_FIX_PARSE_MONTH_FROM_STRING) {
        return parse_named_month(deps, trimmed, app_locale);
    }

    let app_locale = app_locale?;

    // Otherwise, try parsing `trimmed` as a named month, e.g. "January" or
    // "Jan" in the user's locale. Full months come first.
    let months = deps
        .month_names(app_locale, MonthContext::Format, MonthWidth::Wide)
        .unwrap_or_default();
    for (i, month) in months.iter().enumerate() {
        if matches_month(deps, month, trimmed) {
            return get_expiration_month(i as i32 + 1);
        }
    }

    // Abbreviated months (jan., janv., fév.). Some abbreviations have a period
    // at the end, as in "janv.", and the period is removed.
    let short_months = deps
        .month_names(app_locale, MonthContext::Format, MonthWidth::Abbreviated)
        .unwrap_or_default();
    let trimmed = trimmed.trim_matches('.');
    for (i, month) in short_months.iter().enumerate() {
        let icu_month = month.trim_matches('.');
        if matches_month(deps, icu_month, trimmed) {
            return get_expiration_month(i as i32 + 1);
        }
    }

    None
}

/// Parses `text` as a year. Accepts two digit years, and four digit years
/// between 2000 and 2999. Returns `None` on failure.
pub fn parse_year_from_string(text: &str) -> Option<i32> {
    let trimmed = text.trim_matches(char::is_whitespace);
    let mut year = 0;
    if !trimmed.is_empty() {
        year = trimmed.parse::<i32>().ok()?;
    }
    get_expiration_year(year)
}

/// Returns true if `text` matches `^\s*[0-9]{1,2}\s*[-/|]?\s*[0-9]{2,4}\s*$`.
fn matches_expiration_date_regex(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let skip_whitespace = |mut i: usize| {
        while i < chars.len() && is_icu_whitespace(chars[i]) {
            i += 1;
        }
        i
    };
    let is_separator = |c: char| matches!(c, '-' | '/' | '|');

    let start = skip_whitespace(0);
    for month_digits in 1..=2 {
        let mut i = start;
        let mut ok = true;
        for _ in 0..month_digits {
            if chars.get(i).is_some_and(|c| is_ascii_digit(*c)) {
                i += 1;
            } else {
                ok = false;
                break;
            }
        }
        if !ok {
            continue;
        }
        i = skip_whitespace(i);
        if chars.get(i).is_some_and(|c| is_separator(*c)) {
            i = skip_whitespace(i + 1);
        }
        // The year is 2 to 4 digits, followed only by whitespace.
        let year_start = i;
        while i < chars.len() && is_ascii_digit(chars[i]) {
            i += 1;
        }
        let year_digits = i - year_start;
        if (2..=4).contains(&year_digits) && skip_whitespace(i) == chars.len() {
            return true;
        }
    }
    false
}

/// Parses `text` as an expiration date and extracts the month and year as
/// strings. Returns true if parsing is successful. Supported formats include
/// MMYY, MMYYYY, and patterns with separators like MM/YY, MM-YYYY, etc.
/// `month` and `year` are optional outputs.
pub fn parse_expiration_date(
    text: &str,
    month: Option<&mut String>,
    year: Option<&mut String>,
) -> bool {
    if !matches_expiration_date_regex(text) {
        return false;
    }

    let (month_result, year_result) = match text.find(['-', '/', '|']) {
        Some(separator_pos) => {
            let month_result = text[..separator_pos].trim_matches(char::is_whitespace);
            let year_result = text[separator_pos + 1..].trim_matches(char::is_whitespace);
            (month_result.to_string(), year_result.to_string())
        }
        None => {
            let units: Vec<u16> = text.encode_utf16().collect();
            if !units.len().is_multiple_of(2) {
                return false;
            }
            // The first two and the rest of the UTF-16 units.
            let month_units = units.get(..2).unwrap_or(&units);
            let year_units = units.get(2..).unwrap_or(&[]);
            (
                String::from_utf16_lossy(month_units),
                String::from_utf16_lossy(year_units),
            )
        }
    };

    if let Some(month) = month {
        *month = month_result;
    }
    if let Some(year) = year {
        *year = year_result;
    }
    true
}

/// Returns the value if it is a valid month (0 to 12, as C++ accepts it), and
/// `None` otherwise.
pub fn get_expiration_month(value: i32) -> Option<i32> {
    if !(0..=12).contains(&value) {
        return None;
    }
    Some(value)
}

/// The year of `AutofillClock::now()`, in UTC. The C++ uses the local time zone,
/// which `chromium_base` does not provide.
fn current_year() -> i32 {
    let seconds = AutofillClock::now().to_time_t();
    let days = seconds.div_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    i32::try_from(year).unwrap_or(i32::MAX)
}

/// Returns the year, with a two digit year completed with the century of the
/// current year. `None` if the value is not a valid year.
pub fn get_expiration_year(value: i32) -> Option<i32> {
    // If `value` is beyond this millennium, or more than 2 digits but before the
    // current millennium (e.g. "545", "1995"), it is not a year.
    if value > 2999 || (value > 99 && value < 2000) {
        return None;
    }
    let mut value = value;
    // Normalize 2-digit years to the 4-digit version.
    if value > 0 && value < 100 {
        value += (current_year() / 100) * 100;
    }
    Some(value)
}

/// Finds a possible country code in `text`, such as "+49" or "0049", and
/// returns the digits without the marker, such as "49". Text before and after
/// the code is allowed, unless that text contains digits. Returns the empty
/// string if there is no code.
///
/// This is the match of `^[^0-9+]*(?:\+|00)\s*([1-9]\d{0,3})\D*$`.
pub fn find_possible_phone_country_code(text: &str) -> String {
    if !(text.contains("00") || text.contains('+')) {
        return String::new();
    }
    extract_phone_country_code(text).unwrap_or_default()
}

/// The first group of `^[^0-9+]*(?:\+|00)\s*([1-9]\d{0,3})\D*$`, if it matches.
fn extract_phone_country_code(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    // `[^0-9+]*` stops before the first digit or plus sign, and the marker must
    // start there.
    let marker_start = chars.iter().position(|c| is_ascii_digit(*c) || *c == '+')?;
    let mut i = match chars.get(marker_start) {
        Some('+') => marker_start + 1,
        Some('0') if chars.get(marker_start + 1) == Some(&'0') => marker_start + 2,
        _ => return None,
    };
    while i < chars.len() && is_icu_whitespace(chars[i]) {
        i += 1;
    }
    // The country code starts with 1 to 9, and has up to three more digits.
    let code_start = i;
    if !chars.get(i).is_some_and(|c| ('1'..='9').contains(c)) {
        return None;
    }
    i += 1;
    let mut more = 0;
    while more < 3 && i < chars.len() && is_ascii_digit(chars[i]) {
        i += 1;
        more += 1;
    }
    // Only non-digits may follow.
    if chars[i..].iter().any(|c| is_ascii_digit(*c)) {
        return None;
    }
    Some(chars[code_start..i].iter().collect())
}

#[cfg(test)]
mod tests;
