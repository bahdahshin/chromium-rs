// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/schema_org/common/time.cc`: `ParseISO8601Duration`.

use chromium_base::time::TimeDelta;

/// Whitespace for `std::istream::operator>>`, which skips the C locale's
/// `isspace` characters.
fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
}

/// Reads an `int` as `std::istream` does: it skips leading whitespace, takes an
/// optional sign and then digits. The value must fit in `i32`. Returns `None`
/// when the stream would fail, and then the position is left where it was.
fn read_int(text: &[u8], pos: &mut usize) -> Option<i32> {
    let mut i = *pos;
    while i < text.len() && is_space(text[i]) {
        i += 1;
    }
    let mut negative = false;
    if i < text.len() && (text[i] == b'+' || text[i] == b'-') {
        negative = text[i] == b'-';
        i += 1;
    }
    let digits_start = i;
    let mut value: i64 = 0;
    while i < text.len() && text[i].is_ascii_digit() {
        value = value * 10 + i64::from(text[i] - b'0');
        // Any value past this bound overflows `i32`, and the stream fails.
        if value > i64::from(i32::MAX) + 1 {
            return None;
        }
        i += 1;
    }
    if i == digits_start {
        return None;
    }
    let value = if negative { -value } else { value };
    let value = i32::try_from(value).ok()?;
    *pos = i;
    Some(value)
}

/// Reads one `char` as `std::istream::operator>>` does, after skipping
/// whitespace. Returns `None` at the end of the text.
fn read_char(text: &[u8], pos: &mut usize) -> Option<u8> {
    let mut i = *pos;
    while i < text.len() && is_space(text[i]) {
        i += 1;
    }
    let byte = *text.get(i)?;
    *pos = i + 1;
    Some(byte)
}

/// `schema_org::ParseISO8601Duration`. Only the hours, minutes and seconds of
/// the time part are read. The text must start with `P` and contain a `T`.
///
/// A number that is not followed by a unit gives `None`, as an unknown unit
/// does.
pub fn parse_iso8601_duration(text: &[u8]) -> Option<TimeDelta> {
    if text.first() != Some(&b'P') {
        return None;
    }
    let time_index = text.iter().position(|&b| b == b'T')?;
    let time = &text[time_index + 1..];
    let mut duration = TimeDelta::ZERO;
    let mut pos = 0;
    // `while (t >> amount)`: a failed read ends the loop, and the duration so
    // far is the result.
    while let Some(amount) = read_int(time, &mut pos) {
        let unit = read_char(time, &mut pos)?;
        let amount = i64::from(amount);
        let delta = match unit {
            b'H' => TimeDelta::from_hours(amount),
            b'M' => TimeDelta::from_minutes(amount),
            b'S' => TimeDelta::from_secs(amount),
            _ => return None,
        };
        duration += delta;
    }
    Some(duration)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Option<TimeDelta> {
        parse_iso8601_duration(text.as_bytes())
    }

    #[test]
    fn parses_hours_minutes_and_seconds() {
        assert_eq!(parse("PT1H"), Some(TimeDelta::from_hours(1)));
        assert_eq!(parse("PT2M"), Some(TimeDelta::from_minutes(2)));
        assert_eq!(parse("PT3S"), Some(TimeDelta::from_secs(3)));
        assert_eq!(
            parse("PT1H30M15S"),
            Some(TimeDelta::from_secs(3600 + 30 * 60 + 15))
        );
        assert_eq!(parse("PT0S"), Some(TimeDelta::ZERO));
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("1H"), None);
        assert_eq!(parse("P1H"), None);
        assert_eq!(parse("PT1D"), None);
        assert_eq!(parse("PT1"), None);
    }

    #[test]
    fn ignores_the_date_part() {
        assert_eq!(parse("P1DT2H"), Some(TimeDelta::from_hours(2)));
        // Only the first 'T' starts the time part. The second 'T' ends the
        // numbers, and the loop stops there.
        assert_eq!(parse("PT1HT2M"), Some(TimeDelta::from_hours(1)));
        assert_eq!(parse("PT"), Some(TimeDelta::ZERO));
    }

    #[test]
    fn stops_at_a_number_that_does_not_parse() {
        // A number that cannot be read ends the loop, so the sum so far counts.
        assert_eq!(parse("PT1HX"), Some(TimeDelta::from_hours(1)));
        assert_eq!(parse("PT1H   "), Some(TimeDelta::from_hours(1)));
    }

    #[test]
    fn skips_whitespace_and_accepts_signs() {
        assert_eq!(parse("PT 1 H"), Some(TimeDelta::from_hours(1)));
        assert_eq!(parse("PT+2M"), Some(TimeDelta::from_minutes(2)));
        assert_eq!(parse("PT-1H"), Some(TimeDelta::from_hours(-1)));
    }

    #[test]
    fn overflowing_number_ends_the_loop() {
        assert_eq!(
            parse("PT1H99999999999999999999S"),
            Some(TimeDelta::from_hours(1))
        );
    }

    #[test]
    fn sums_saturate() {
        let text = format!("PT{}H{}H", i32::MAX, i32::MAX);
        let delta = parse(&text).expect("valid duration");
        assert_eq!(
            delta,
            TimeDelta::from_hours(i64::from(i32::MAX)) + TimeDelta::from_hours(i64::from(i32::MAX))
        );
    }
}
