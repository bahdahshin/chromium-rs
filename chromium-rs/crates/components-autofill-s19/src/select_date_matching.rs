// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/filling/autofill_ai/select_date_matching.h`
//! and `.cc`: heuristics that find the year, month and day options of a
//! `<select>` element.
//!
//! `DatePartRange` and `Get{Year,Month,Day}Range()` scan options for elements
//! that look like parts of a date. The functions are mutually exclusive.

use chromium_base::strings::string_to_int;
use components_autofill_s8::form_field_data::SelectOption;

/// `DatePartRange`: a sequence of `SelectOption`s that represent years, months
/// or days.
///
/// The C++ `STACK_ALLOCATED()` restriction is not needed in Rust. The range
/// borrows its options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatePartRange<'a> {
    /// A subspan of a field's options that represents a sequence of years,
    /// months, or days.
    pub options: &'a [SelectOption],
    /// A numerical representation of `options.first()`. For day ranges it is
    /// 1. For month ranges it is 1. For year ranges it is in YYYY format.
    pub first_value: u32,
    /// Whether the values in `options` are increasing or decreasing.
    pub is_increasing: bool,
}

impl Default for DatePartRange<'_> {
    /// The empty range: `first_value` is `uint32_t` max, and the values are
    /// increasing.
    fn default() -> Self {
        Self {
            options: &[],
            first_value: u32::MAX,
            is_increasing: true,
        }
    }
}

impl DatePartRange<'_> {
    /// Returns the `SelectOption` that represents a normalized `value`.
    ///
    /// For example, if `options.len() == 50`, `value_offset == 2025` and
    /// `is_increasing`, this range represents the years 2025, 2026, ..., 2075,
    /// and `get_by_value(2026)` returns `options[1]`.
    pub fn get_by_value(&self, value: u32) -> Option<&SelectOption> {
        // This might underflow, but underflow is well-defined for uint32_t. In
        // that case, `index` exceeds the size of `options`.
        let index = if self.is_increasing {
            value.wrapping_sub(self.first_value)
        } else {
            self.first_value.wrapping_sub(value)
        };
        self.options.get(index as usize)
    }
}

/// `Sequence`: a sequence of consecutive integers, given by its indices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sequence {
    offset: usize,
    length: usize,
    /// Whether the sequence is strictly increasing (or empty).
    increasing: bool,
}

impl Default for Sequence {
    fn default() -> Self {
        Self {
            offset: 0,
            length: 0,
            increasing: true,
        }
    }
}

impl Sequence {
    /// `Sequence::subspan`. The range is in bounds by construction, since the
    /// sequence was found in a slice of the same length.
    ///
    /// # Panics
    ///
    /// Panics if the range is outside `s`, as the C++ `subspan` CHECKs.
    fn subspan<'a, T>(&self, s: &'a [T]) -> &'a [T] {
        &s[self.offset..self.offset + self.length]
    }
}

/// Returns a longest sequence of non-negative integers in `nums` where
/// neighbors differ by 1 and that is either increasing or decreasing. For
/// example, returns `{offset: 1, length: 3}` for `{-1, 1, 2, 3, 5, 1, 2, 3}`.
fn get_longest_consecutive_non_negative_sequence(nums: &[i32]) -> Sequence {
    let mut longest = Sequence::default();
    let mut current = Sequence::default();

    // `index` is at least 1. With `check_three`, it is at least 2, since the
    // current sequence then has at least two elements.
    let is_consecutive = |index: usize, check_three: bool| -> bool {
        (nums[index - 1] - nums[index]).abs() == 1
            && (!check_three
                || (nums[index] - nums[index - 1] == nums[index - 1] - nums[index - 2]))
    };

    for i in 0..nums.len() {
        if nums[i] < 0 {
            continue;
        }
        if i == 0 || nums[i - 1] < 0 || !is_consecutive(i, current.length >= 2) {
            if longest.length < current.length {
                longest = current;
            }
            current = Sequence {
                offset: i,
                length: 1,
                increasing: true,
            };
        } else {
            current.length += 1;
        }
    }
    if longest.length < current.length {
        longest = current;
    }

    longest.increasing = longest.length <= 1 || nums[longest.offset] < nums[longest.offset + 1];
    longest
}

/// Returns true if `c` is an ASCII digit, as `base::IsAsciiDigit` on a
/// `char16_t`.
fn is_ascii_digit_u16(c: u16) -> bool {
    (b'0' as u16..=b'9' as u16).contains(&c)
}

/// Removes the non-digit prefix and suffix. For example,
/// `trim_non_digits("foo12x3bar")` returns "12x3". A string without digits
/// gives an empty slice.
fn trim_non_digits(s: &[u16]) -> &[u16] {
    // There's no need to decode the Unicode characters: a surrogate code unit
    // does not overlap with ASCII.
    let Some(start) = s.iter().position(|&c| is_ascii_digit_u16(c)) else {
        return &[];
    };
    let Some(end) = s.iter().rposition(|&c| is_ascii_digit_u16(c)) else {
        return &[];
    };
    &s[start..=end]
}

/// The selector of the `SelectOption` field that the numbers are read from.
#[derive(Clone, Copy)]
enum OptionField {
    /// `SelectOption::text`.
    Text,
    /// `SelectOption::value`.
    Value,
}

/// Returns a vector of the same size as `options` where the `i`th integer is
/// the non-negative integer found in the field of `options[i]`, or -1 if there
/// is none.
fn extract_numbers(options: &[SelectOption], field: OptionField) -> Vec<i32> {
    options
        .iter()
        .map(|option| {
            let text = match field {
                OptionField::Text => &option.text,
                OptionField::Value => &option.value,
            };
            // `base::StringToInt` on the trimmed UTF-16 string. A string that
            // is not valid text gives no number, as the C++ parse fails.
            let trimmed = String::from_utf16_lossy(trim_non_digits(text));
            match string_to_int::<i32>(&trimmed) {
                Some(num) if num >= 0 => num,
                _ => -1,
            }
        })
        .collect()
}

/// Returns the first value of the year range that `seq` describes, or 0 if
/// `seq` is not a year sequence. The rules are the `year_offset` of the C++.
fn year_offset(nums: &[i32], seq: Sequence) -> u32 {
    let is_yyyy = |year: i32| (1800..=2200).contains(&year);
    let is_yy = |year: i32| (0..=99).contains(&year);
    if seq.subspan(nums).iter().all(|&n| is_yyyy(n)) && seq.length > 3 {
        return nums[seq.offset] as u32;
    }
    if seq.subspan(nums).iter().all(|&n| is_yy(n))
        && seq.length > 3
        && seq.length != 12
        && (seq.length < 28 || seq.length > 31)
    {
        return 2000 + nums[seq.offset] as u32;
    }
    0
}

/// Returns a subspan of `options` that represents years. The span is either
/// empty or has at least 3 elements and its `first_value` is a four-digit
/// representation of a year.
pub fn get_year_range(options: &[SelectOption]) -> DatePartRange<'_> {
    // We want Get{Year,Month,Day}Range() to be mutually exclusive. Despite the
    // checks for YY years in `year_offset`, such ambiguities can happen if, for
    // example, the values are [1,...,12] and the years are [2001, ..., 2012]
    // or [00, ..., 24].
    let is_month_or_day = || {
        !get_day_range(options).options.is_empty() || !get_month_range(options).options.is_empty()
    };

    {
        let nums = extract_numbers(options, OptionField::Text);
        let seq = get_longest_consecutive_non_negative_sequence(&nums);
        let first_value = year_offset(&nums, seq);
        if first_value != 0 && !is_month_or_day() {
            return DatePartRange {
                options: seq.subspan(options),
                first_value,
                is_increasing: seq.increasing,
            };
        }
    }
    {
        let nums = extract_numbers(options, OptionField::Value);
        let seq = get_longest_consecutive_non_negative_sequence(&nums);
        let first_value = year_offset(&nums, seq);
        if first_value != 0 && !is_month_or_day() {
            return DatePartRange {
                options: seq.subspan(options),
                first_value,
                is_increasing: seq.increasing,
            };
        }
    }
    DatePartRange::default()
}

/// Returns a subspan of `options` that represents months. The span is either
/// empty or 12 elements and its `first_value` is 1.
pub fn get_month_range(options: &[SelectOption]) -> DatePartRange<'_> {
    // There are 12 months. We tolerate two additional options (e.g., "Pick
    // month" and "Unknown").
    if !(12..=14).contains(&options.len()) {
        return DatePartRange::default();
    }

    let mut saw_digits = false;
    {
        // The user-visible text must contain "1" to "12".
        let nums = extract_numbers(options, OptionField::Text);
        let seq = get_longest_consecutive_non_negative_sequence(&nums);
        if seq.length == 12 && nums[seq.offset] == 1 {
            return DatePartRange {
                options: seq.subspan(options),
                first_value: 1,
                is_increasing: true,
            };
        }
        saw_digits |= seq.length > 0;
    }
    {
        // The user-invisible values must be "1" to "12" or "0" to "11".
        let nums = extract_numbers(options, OptionField::Value);
        let seq = get_longest_consecutive_non_negative_sequence(&nums);
        if seq.length == 12 && nums[seq.offset] <= 1 {
            return DatePartRange {
                options: seq.subspan(options),
                first_value: 1,
                is_increasing: true,
            };
        }
        saw_digits |= seq.length > 0;
    }

    // If there are no numbers, perhaps the months are spelled out.
    if !saw_digits && options.len() == 12 {
        return DatePartRange {
            options,
            first_value: 1,
            is_increasing: true,
        };
    }
    DatePartRange::default()
}

/// Returns a subspan of `options` that represents days. The span is either
/// empty or has 28 to 31 elements and its `first_value` is 1.
pub fn get_day_range(options: &[SelectOption]) -> DatePartRange<'_> {
    // Months have 28 to 31 days. We tolerate two additional options (e.g.,
    // "Pick day" and "Unknown").
    if !(28..=33).contains(&options.len()) {
        return DatePartRange::default();
    }

    {
        // The user-visible text must start at "1".
        let nums = extract_numbers(options, OptionField::Text);
        let seq = get_longest_consecutive_non_negative_sequence(&nums);
        if (28..=31).contains(&seq.length) && nums[seq.offset] == 1 {
            return DatePartRange {
                options: seq.subspan(options),
                first_value: 1,
                is_increasing: true,
            };
        }
    }
    {
        // The user-invisible values must start at "0" or "1".
        let nums = extract_numbers(options, OptionField::Value);
        let seq = get_longest_consecutive_non_negative_sequence(&nums);
        if (28..=31).contains(&seq.length) && nums[seq.offset] <= 1 {
            return DatePartRange {
                options: seq.subspan(options),
                first_value: 1,
                is_increasing: true,
            };
        }
    }
    DatePartRange::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    /// A `SelectOption` with the given value and text, in UTF-8.
    fn option(value: &str, text: &str) -> SelectOption {
        SelectOption {
            value: utf16(value),
            text: utf16(text),
        }
    }

    /// `Range(a, b)`: the numbers from `a` to `b`, both inclusive, increasing
    /// if `a <= b` and decreasing otherwise.
    fn range(a: i32, b: i32) -> Vec<String> {
        let mut v: Vec<i32> = (a.min(b)..=a.max(b)).collect();
        if a > b {
            v.reverse();
        }
        v.into_iter().map(|x| x.to_string()).collect()
    }

    /// `Repeat(s, num)`: `s` repeated `num` times.
    fn repeat(s: &str, num: usize) -> Vec<String> {
        vec![s.to_owned(); num]
    }

    /// `OptionsBuilder`: assembles a `Vec<SelectOption>` from values and texts.
    #[derive(Clone, Default)]
    struct OptionsBuilder {
        values: Vec<String>,
        texts: Vec<String>,
    }

    impl OptionsBuilder {
        fn values(values: Vec<String>) -> Self {
            Self {
                values,
                texts: Vec::new(),
            }
        }

        fn texts(texts: Vec<String>) -> Self {
            Self {
                values: Vec::new(),
                texts,
            }
        }

        fn build(&self) -> Vec<SelectOption> {
            let n = self.values.len().max(self.texts.len());
            (0..n)
                .map(|i| {
                    option(
                        self.values.get(i).map_or("", String::as_str),
                        self.texts.get(i).map_or("", String::as_str),
                    )
                })
                .collect()
        }

        /// Fills the shorter of `values` or `texts` with empty strings.
        fn fill_up(&mut self) {
            let n = self.values.len().max(self.texts.len());
            self.values.resize(n, String::new());
            self.texts.resize(n, String::new());
        }

        /// `operator+`: concatenates the option ranges of `self` and `rhs`.
        fn concat(mut self, mut rhs: Self) -> Self {
            self.fill_up();
            rhs.fill_up();
            self.values.append(&mut rhs.values);
            self.texts.append(&mut rhs.texts);
            self
        }

        /// `operator|`: concatenates the pairwise values and texts.
        fn zip(mut self, mut rhs: Self) -> Self {
            let n = self
                .texts
                .len()
                .max(rhs.texts.len())
                .max(self.values.len())
                .max(rhs.values.len());
            self.values.resize(n, String::new());
            rhs.values.resize(n, String::new());
            self.texts.resize(n, String::new());
            rhs.texts.resize(n, String::new());
            for i in 0..self.texts.len() {
                self.values[i].push_str(&rhs.values[i]);
                self.texts[i].push_str(&rhs.texts[i]);
            }
            self
        }

        /// `WithPadding(width, padding)`: pads the digit-only strings shorter
        /// than `width` at the start.
        fn with_padding(mut self, width: usize, padding: char) -> Self {
            let pad = |s: &mut String| {
                let len = s.len();
                if 0 < len && len < width && s.bytes().all(|b| b.is_ascii_digit()) {
                    *s = format!("{}{}", padding.to_string().repeat(width - len), s);
                }
            };
            self.values.iter_mut().for_each(pad);
            self.texts.iter_mut().for_each(pad);
            self
        }
    }

    impl From<OptionsBuilder> for Vec<SelectOption> {
        fn from(builder: OptionsBuilder) -> Self {
            builder.build()
        }
    }

    /// `subspan(span, offset, length)`.
    fn subspan(options: &[SelectOption], offset: usize, length: usize) -> &[SelectOption] {
        &options[offset..offset + length]
    }

    /// `subspan(span, offset)`.
    fn subspan_from(options: &[SelectOption], offset: usize) -> &[SelectOption] {
        &options[offset..]
    }

    /// `IsDatePartRange(options, first_value, is_increasing)`.
    fn assert_date_part_range(
        range: DatePartRange<'_>,
        options: &[SelectOption],
        first_value: u32,
        is_increasing: bool,
    ) {
        assert_eq!(range.options, options);
        assert_eq!(range.first_value, first_value);
        assert_eq!(range.is_increasing, is_increasing);
    }

    /// `IsEmptyDatePartRange()`.
    fn assert_empty_range(range: DatePartRange<'_>) {
        assert!(range.options.is_empty());
        assert_eq!(range.first_value, u32::MAX);
    }

    fn values(v: Vec<String>) -> OptionsBuilder {
        OptionsBuilder::values(v)
    }

    fn texts(v: Vec<String>) -> OptionsBuilder {
        OptionsBuilder::texts(v)
    }

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    fn build(builder: OptionsBuilder) -> Vec<SelectOption> {
        builder.build()
    }

    // Year tests.

    #[test]
    fn year_value_numbers_yyyy() {
        let options = build(values(range(2000, 2099)));
        assert_date_part_range(get_year_range(&options), &options, 2000, true);
        assert_empty_range(get_month_range(&options));
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn year_value_numbers_yyyy_decreasing() {
        let options = build(values(range(2099, 2000)));
        assert_date_part_range(get_year_range(&options), &options, 2099, false);
        assert_empty_range(get_month_range(&options));
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn year_value_numbers_short_yyyy() {
        let options = build(values(range(2025, 2030)));
        assert_date_part_range(get_year_range(&options), &options, 2025, true);
        assert_empty_range(get_month_range(&options));
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn year_text_numbers_yyyy() {
        let options = build(texts(repeat("Year ", 100)).zip(texts(range(2000, 2099))));
        assert_date_part_range(get_year_range(&options), &options, 2000, true);
        assert_empty_range(get_month_range(&options));
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn year_value_numbers_yy() {
        let options = build(values(range(0, 99)));
        assert_date_part_range(get_year_range(&options), &options, 2000, true);
        assert_empty_range(get_month_range(&options));
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn year_value_numbers_yy_decreasing() {
        let options = build(values(range(99, 0)));
        assert_date_part_range(get_year_range(&options), &options, 2099, false);
        assert_empty_range(get_month_range(&options));
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn year_value_numbers_with_padding_yy() {
        let options = build(values(range(0, 99)).with_padding(0, '0'));
        assert_date_part_range(get_year_range(&options), &options, 2000, true);
        assert_empty_range(get_month_range(&options));
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn year_value_numbers_short_yy() {
        let options = build(values(range(25, 30)));
        assert_date_part_range(get_year_range(&options), &options, 2025, true);
        assert_empty_range(get_month_range(&options));
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn year_text_numbers_yy() {
        let options =
            build(texts(repeat("Year ", 100)).zip(texts(range(0, 99)).with_padding(2, '0')));
        assert_date_part_range(get_year_range(&options), &options, 2000, true);
        assert_empty_range(get_month_range(&options));
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn year_text_and_value_numbers_with_prefix() {
        let options = build(
            texts(repeat("Year ", 100))
                .zip(texts(range(2000, 2099)))
                .zip(values(repeat("year-", 100)))
                .zip(values(range(0, 99)).with_padding(2, '0')),
        );
        assert_date_part_range(get_year_range(&options), &options, 2000, true);
        assert_empty_range(get_month_range(&options));
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn year_text_and_value_numbers_with_prefix_and_suffix_and_header_and_footer() {
        let options = build(
            texts(strs(&["Pick your favourite year"]))
                .concat(
                    texts(repeat("Jahr ", 100))
                        .zip(texts(range(2000, 2099)))
                        .zip(texts(repeat(" n. Chr.", 100)))
                        .zip(
                            values(repeat("year-", 100))
                                .zip(values(range(0, 99)).with_padding(2, '0'))
                                .zip(texts(repeat("-ad", 100))),
                        ),
                )
                .concat(texts(strs(&["Pick one above!"]))),
        );
        assert_date_part_range(
            get_year_range(&options),
            subspan(&options, 1, 100),
            2000,
            true,
        );
        assert_empty_range(get_month_range(&options));
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn year_value_too_few_numbers() {
        let options = build(texts(range(2000, 2002)));
        assert_empty_range(get_year_range(&options));
    }

    // Month tests.

    #[test]
    fn month_value_numbers() {
        let options = build(values(range(1, 12)));
        assert_empty_range(get_year_range(&options));
        assert_date_part_range(get_month_range(&options), &options, 1, true);
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn month_value_numbers_with_padding() {
        let options = build(values(range(1, 12)).with_padding(2, '0'));
        assert_empty_range(get_year_range(&options));
        assert_date_part_range(get_month_range(&options), &options, 1, true);
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn month_value_numbers_zero_offset() {
        let options = build(values(range(0, 11)));
        assert_empty_range(get_year_range(&options));
        assert_date_part_range(get_month_range(&options), &options, 1, true);
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn month_value_too_few_numbers() {
        let options = build(texts(range(1, 11)));
        assert_empty_range(get_month_range(&options));
    }

    #[test]
    fn month_value_too_many_numbers() {
        let options = build(texts(range(1, 13)));
        assert_empty_range(get_month_range(&options));
    }

    #[test]
    fn month_value_too_many_numbers_zero_offset() {
        let options = build(texts(range(0, 12)));
        assert_empty_range(get_month_range(&options));
    }

    #[test]
    fn month_value_shifted_numbers() {
        let options = build(texts(range(3, 15)));
        assert_empty_range(get_month_range(&options));
    }

    #[test]
    fn month_text_numbers() {
        let options = build(texts(range(1, 12)));
        assert_empty_range(get_year_range(&options));
        assert_date_part_range(get_month_range(&options), &options, 1, true);
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn month_text_numbers_with_prefix() {
        let options = build(texts(repeat("Month ", 12)).zip(texts(range(1, 12))));
        assert_empty_range(get_year_range(&options));
        assert_date_part_range(get_month_range(&options), &options, 1, true);
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn month_text_numbers_with_header() {
        let options = build(texts(strs(&["Pick your month"])).concat(texts(range(1, 12))));
        assert_empty_range(get_year_range(&options));
        assert_date_part_range(
            get_month_range(&options),
            subspan_from(&options, 1),
            1,
            true,
        );
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn month_text_numbers_with_footer() {
        let options = build(texts(range(1, 12)).concat(texts(strs(&["No month picked"]))));
        assert_empty_range(get_year_range(&options));
        assert_date_part_range(get_month_range(&options), subspan(&options, 0, 12), 1, true);
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn month_text_numbers_with_header_and_footer() {
        let options = build(
            texts(strs(&["Pick your month"]))
                .concat(texts(range(1, 12)))
                .concat(texts(strs(&["No month picked"]))),
        );
        assert_empty_range(get_year_range(&options));
        assert_date_part_range(get_month_range(&options), subspan(&options, 1, 12), 1, true);
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn month_wins_against_year_yy() {
        let options = build(texts(range(1, 12)).zip(values(range(12, 24))));
        assert_empty_range(get_year_range(&options));
        assert_date_part_range(get_month_range(&options), subspan(&options, 0, 12), 1, true);
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn month_wins_against_year_yyyy() {
        let options = build(texts(range(1, 12)).zip(values(range(2001, 2012))));
        assert_empty_range(get_year_range(&options));
        assert_date_part_range(get_month_range(&options), &options, 1, true);
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn month_text_string() {
        let options = build(texts(strs(&[
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ])));
        assert_empty_range(get_year_range(&options));
        assert_date_part_range(get_month_range(&options), &options, 1, true);
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn month_text_string_abbreviations() {
        let options = build(texts(strs(&[
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ])));
        assert_empty_range(get_year_range(&options));
        assert_date_part_range(get_month_range(&options), &options, 1, true);
        assert_empty_range(get_day_range(&options));
    }

    // Day tests.

    #[test]
    fn day_value_numbers_28() {
        let options = build(values(range(1, 28)));
        assert_empty_range(get_year_range(&options));
        assert_empty_range(get_month_range(&options));
        assert_date_part_range(get_day_range(&options), &options, 1, true);
    }

    #[test]
    fn day_value_numbers_29() {
        let options = build(values(range(1, 29)));
        assert_empty_range(get_year_range(&options));
        assert_empty_range(get_month_range(&options));
        assert_date_part_range(get_day_range(&options), &options, 1, true);
    }

    #[test]
    fn day_value_numbers_30() {
        let options = build(values(range(1, 30)));
        assert_empty_range(get_year_range(&options));
        assert_empty_range(get_month_range(&options));
        assert_date_part_range(get_day_range(&options), &options, 1, true);
    }

    #[test]
    fn day_value_numbers_31() {
        let options = build(values(range(1, 31)));
        assert_empty_range(get_year_range(&options));
        assert_empty_range(get_month_range(&options));
        assert_date_part_range(get_day_range(&options), &options, 1, true);
    }

    #[test]
    fn day_value_numbers_zero_offset() {
        let options = build(values(range(0, 30)));
        assert_empty_range(get_year_range(&options));
        assert_empty_range(get_month_range(&options));
        assert_date_part_range(get_day_range(&options), &options, 1, true);
    }

    #[test]
    fn day_value_shifted_numbers() {
        let options = build(texts(range(10, 41)));
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn day_value_too_few_numbers() {
        let options = build(
            values(strs(&["Foo"]))
                .concat(values(range(1, 27)))
                .concat(values(strs(&["Bar"]))),
        );
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn day_value_too_many_numbers() {
        let options = build(values(range(1, 32)));
        assert_empty_range(get_day_range(&options));
    }

    #[test]
    fn day_text_numbers() {
        let options = build(texts(range(1, 31)));
        assert_empty_range(get_year_range(&options));
        assert_empty_range(get_month_range(&options));
        assert_date_part_range(get_day_range(&options), &options, 1, true);
    }

    #[test]
    fn day_text_numbers_with_prefix() {
        let options = build(texts(repeat("Day ", 31)).zip(texts(range(1, 31))));
        assert_empty_range(get_year_range(&options));
        assert_empty_range(get_month_range(&options));
        assert_date_part_range(get_day_range(&options), &options, 1, true);
    }

    #[test]
    fn day_text_numbers_with_header() {
        let options = build(texts(strs(&["Pick your day"])).concat(texts(range(1, 31))));
        assert_empty_range(get_year_range(&options));
        assert_empty_range(get_month_range(&options));
        assert_date_part_range(get_day_range(&options), subspan_from(&options, 1), 1, true);
    }

    #[test]
    fn day_text_numbers_with_footer() {
        let options = build(texts(range(1, 31)).concat(texts(strs(&["No day picked"]))));
        assert_empty_range(get_year_range(&options));
        assert_empty_range(get_month_range(&options));
        assert_date_part_range(get_day_range(&options), subspan(&options, 0, 31), 1, true);
    }

    #[test]
    fn day_text_numbers_with_header_and_footer() {
        let options = build(
            texts(strs(&["Pick your day of February"]))
                .concat(texts(range(1, 28)))
                .concat(texts(strs(&["No day picked"]))),
        );
        assert_empty_range(get_year_range(&options));
        assert_empty_range(get_month_range(&options));
        assert_date_part_range(get_day_range(&options), subspan(&options, 1, 28), 1, true);
    }

    #[test]
    fn day_value_multiple_sequences() {
        let options = build(
            values(range(1, 3))
                .concat(values(range(1, 28)))
                .concat(values(range(1, 2))),
        );
        assert_empty_range(get_year_range(&options));
        assert_empty_range(get_month_range(&options));
        assert_date_part_range(get_day_range(&options), subspan(&options, 3, 28), 1, true);
    }

    #[test]
    fn day_wins_against_year_yy() {
        let options = build(texts(range(1, 31)).zip(values(range(11, 41))));
        assert_empty_range(get_year_range(&options));
        assert_date_part_range(get_day_range(&options), &options, 1, true);
    }

    #[test]
    fn day_wins_against_year_yyyy() {
        let options = build(texts(range(1, 31)).zip(values(range(2001, 2031))));
        assert_empty_range(get_year_range(&options));
        assert_empty_range(get_month_range(&options));
        assert_date_part_range(get_day_range(&options), &options, 1, true);
    }

    #[test]
    fn get_by_value() {
        let years_yyyy = build(texts(range(2001, 2031)));
        assert_eq!(
            get_year_range(&years_yyyy).get_by_value(2025),
            Some(&option("", "2025"))
        );

        let years_yy = build(values(range(1, 99)).with_padding(2, '0'));
        assert_eq!(
            get_year_range(&years_yy).get_by_value(2025),
            Some(&option("25", ""))
        );

        let months = build(
            texts(strs(&["Pick your month"])).concat(texts(range(1, 12)).with_padding(2, '0')),
        );
        assert_eq!(
            get_month_range(&months).get_by_value(3),
            Some(&option("", "03"))
        );

        let days = build(values(range(1, 31)));
        assert_eq!(
            get_day_range(&days).get_by_value(28),
            Some(&option("28", ""))
        );
    }
}
