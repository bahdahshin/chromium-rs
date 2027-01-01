// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/wallet/core/browser/data_models/boarding_pass.h` and `.cc`.

use crate::wallet_barcode::WalletBarcode;
use chromium_base::strings::string_to_int;
use chromium_base::time::{Time, TimeDelta};

/// `wallet::BoardingPass`.
///
/// The text fields hold the bytes of the barcode as they were read, so they
/// need not be UTF-8.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardingPass {
    /// The 2-3 character airline designator. e.g. "AC"
    pub airline: Vec<u8>,
    /// The flight number, as a string that can have leading zeros. e.g. "0834"
    pub flight_code: Vec<u8>,
    /// The 3-letter IATA airport code of the origin airport. e.g. "YUL"
    pub origin: Vec<u8>,
    /// The 3-letter IATA airport code of the destination airport. e.g. "FRA"
    pub destination: Vec<u8>,
    /// The date of the flight.
    pub date: Time,
    /// The passenger's name, usually in the format LASTNAME/FIRSTNAME. e.g.
    /// "DESMARAIS/LUC"
    pub passenger_name: Vec<u8>,
    /// The detected barcode.
    pub barcode: Option<WalletBarcode>,
}

impl BoardingPass {
    /// `BoardingPass::FromBarcode`, with the current time from the system
    /// clock.
    pub fn from_barcode(barcode: &WalletBarcode) -> Option<BoardingPass> {
        Self::from_barcode_with_now(barcode, system_now())
    }

    /// `BoardingPass::FromBarcode` with `now` in place of `base::Time::Now()`.
    /// Only the year and the month of `now` are used.
    pub fn from_barcode_with_now(barcode: &WalletBarcode, now: Time) -> Option<BoardingPass> {
        let mut value = StringStream::new(&barcode.raw_value);

        // Field 1: Format Indicator (Length 1)
        if value.get(K_FORMAT_INDICATOR_LENGTH) != b"M" {
            return None;
        }

        // Field 2: Number of Flight Legs (Length 1)
        let legs_count = value.get_int(K_LEGS_COUNT_LENGTH);
        // The IATA spec allows 1-9 legs, but we restrict to 4 to align with
        // legacy ticketing (max 4 coupons/ticket). More legs usually require
        // multiple boarding passes.
        if value.has_error() || !(1..=4).contains(&legs_count) {
            return None;
        }

        // Field 3: Passenger Name (Length 20)
        let passenger_name = value.get_stripped(K_NAME_LENGTH);

        // Field 4: Electronic Ticket Indicator (Length 1) - Skipping.
        value.skip(K_ELECTRONIC_TICKET_INDICATOR_LENGTH);
        let mut pass = BoardingPass::default();
        // First Leg Data:
        // Field 5: PNR Code (Length 7) - Skipping.
        value.skip(K_PNR_CODE_LENGTH);
        pass.passenger_name = passenger_name;
        // The order matters because the fields in BCBP are fixed length and each
        // have specified position.
        pass.origin = value.get_stripped(K_ORIGIN_LENGTH);
        pass.destination = value.get_stripped(K_DESTINATION_LENGTH);
        pass.airline = value.get_stripped(K_AIRLINE_LENGTH);
        pass.flight_code = remove_leading_zeros(&value.get_stripped(K_FLIGHT_CODE_LENGTH));
        // The flight date is a mandatory field. If it's invalid or missing, the
        // boarding pass is malformed and cannot be parsed.
        let date = get_flight_date(&value.get_stripped(K_DATE_LENGTH), now)?;
        pass.date = date;
        pass.barcode = Some(barcode.clone());

        if value.has_error() {
            return None;
        }

        Some(pass)
    }
}

/// `base::Time::Now()`, from the system clock. Before 1970 it gives the Unix
/// epoch, and a time too large for `TimeDelta` gives the largest value.
fn system_now() -> Time {
    let micros = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX)
        });
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

/// Gives the proleptic Gregorian (year, month, day) of a day number counted
/// from 1970-01-01. This is the calendar of `base::Time::UTCExplode`.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The number of days from 1970-01-01 to the given date. This is the calendar
/// of `base::Time::FromUTCExploded`.
pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let shifted_month = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// `GetFlightDate`: the date of a Julian day, with the year that is nearest to
/// `now`.
fn get_flight_date(date_of_flight_julian: &[u8], now: Time) -> Option<Time> {
    let julian_day: i64 = string_to_int(std::str::from_utf8(date_of_flight_julian).ok()?)?;

    // Julian day must be within 1-366 (inclusive of leap year extra day).
    if !(1..=366).contains(&julian_day) {
        return None;
    }

    let (mut year, current_month, _) = civil_from_days(now.to_time_t().div_euclid(86_400));

    // The flight date is in January, but the current month is December. This
    // suggests that the flight will happen next year. The converse is used to
    // assume the previous year, for a boarding pass which recently expired.
    // We assume a +/- 1 month window for year inference, which is common
    // practice for Wallet integrated flight dates.
    const K_JANUARY_THRESHOLD: i64 = 31;
    const K_DECEMBER_THRESHOLD: i64 = 334; // Roughly Dec 1st.
    if julian_day <= K_JANUARY_THRESHOLD && current_month == 12 {
        year += 1;
    } else if julian_day > K_DECEMBER_THRESHOLD && current_month == 1 {
        year -= 1;
    }

    if julian_day == 366 && !is_leap_year(year) {
        return None;
    }

    // Perform date calculation in UTC to avoid DST discontinuities.
    let start_of_year =
        Time::UNIX_EPOCH + TimeDelta::from_secs(days_from_civil(year, 1, 1) * 86_400);
    Some(start_of_year + TimeDelta::from_days(julian_day - 1))
}

/// `StringStream`: reads a barcode field by field.
struct StringStream<'a> {
    value: &'a [u8],
    position: usize,
    error: bool,
}

impl<'a> StringStream<'a> {
    fn new(value: &'a [u8]) -> Self {
        Self {
            value,
            position: 0,
            error: false,
        }
    }

    /// Returns `count` bytes from the stream.
    fn get(&mut self, count: i32) -> &'a [u8] {
        let Ok(count) = usize::try_from(count) else {
            self.error = true;
            return &[];
        };
        let end = self.position.saturating_add(count);
        if end > self.value.len() {
            self.error = true;
            return &[];
        }
        let start = self.position;
        self.position = end;
        self.value.get(start..end).unwrap_or(&[])
    }

    /// Returns `count` bytes from the stream, trimming whitespace.
    fn get_stripped(&mut self, count: i32) -> Vec<u8> {
        trim_ascii_whitespace_bytes(self.get(count)).to_vec()
    }

    /// Returns `count` bytes from the stream, converted to int. Returns -1 on
    /// error.
    fn get_int(&mut self, count: i32) -> i32 {
        let input = self.get_stripped(count);
        if self.error {
            return -1;
        }
        let Some(result) = std::str::from_utf8(&input)
            .ok()
            .and_then(string_to_int::<i32>)
        else {
            self.error = true;
            return -1;
        };
        result
    }

    /// Skips `count` bytes. Skipping past the value size is not an error on its
    /// own, but the subsequent `get()` will fail.
    fn skip(&mut self, count: i32) {
        let Ok(count) = usize::try_from(count) else {
            self.error = true;
            return;
        };
        self.position = self.position.saturating_add(count);
    }

    fn has_error(&self) -> bool {
        self.error
    }
}

/// `base::TrimWhitespaceASCII` with `TRIM_ALL`. The six ASCII whitespace
/// characters are trimmed, including the vertical tab.
fn trim_ascii_whitespace_bytes(bytes: &[u8]) -> &[u8] {
    let is_space = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r');
    let start = bytes
        .iter()
        .position(|b| !is_space(b))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !is_space(b))
        .map_or(start, |last| last + 1);
    bytes.get(start..end).unwrap_or(&[])
}

const K_FORMAT_INDICATOR_LENGTH: i32 = 1;
const K_LEGS_COUNT_LENGTH: i32 = 1;
const K_NAME_LENGTH: i32 = 20;
const K_ELECTRONIC_TICKET_INDICATOR_LENGTH: i32 = 1;
const K_PNR_CODE_LENGTH: i32 = 7;
const K_ORIGIN_LENGTH: i32 = 3;
const K_DESTINATION_LENGTH: i32 = 3;
const K_AIRLINE_LENGTH: i32 = 3;
const K_FLIGHT_CODE_LENGTH: i32 = 5;
const K_DATE_LENGTH: i32 = 3;

/// `RemoveLeadingZeros`: the text without its leading `'0'` bytes. All zeros
/// give `"0"`.
fn remove_leading_zeros(text: &[u8]) -> Vec<u8> {
    let trimmed_start = text.iter().position(|b| *b != b'0').unwrap_or(text.len());
    let trimmed = text.get(trimmed_start..).unwrap_or(&[]);
    if trimmed.is_empty() && !text.is_empty() {
        b"0".to_vec()
    } else {
        trimmed.to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wallet_barcode::WalletBarcodeFormat;

    /// Parses "YYYY-MM-DD HH:MM:SS" in UTC, as `base::Time::FromUTCString`.
    fn utc(text: &str) -> Time {
        let (date, clock) = text.split_once(' ').expect("date and time");
        let mut date_parts = date.split('-').map(|p| p.parse::<i64>().expect("number"));
        let year = date_parts.next().expect("year");
        let month = date_parts.next().expect("month");
        let day = date_parts.next().expect("day");
        let mut clock_parts = clock.split(':').map(|p| p.parse::<i64>().expect("number"));
        let hour = clock_parts.next().expect("hour");
        let minute = clock_parts.next().expect("minute");
        let second = clock_parts.next().expect("second");
        let days = days_from_civil(year, month, day);
        Time::UNIX_EPOCH + TimeDelta::from_secs(days * 86_400 + hour * 3600 + minute * 60 + second)
    }

    fn parse_at(raw: &str, now: &str) -> Option<BoardingPass> {
        let barcode = WalletBarcode {
            raw_value: raw.as_bytes().to_vec(),
            format: WalletBarcodeFormat::Pdf417,
            ..Default::default()
        };
        BoardingPass::from_barcode_with_now(&barcode, utc(now))
    }

    fn create_boarding_pass(
        raw: &str,
        origin: &str,
        destination: &str,
        airline: &str,
        flight_code: &str,
        date: &str,
        passenger_name: &str,
    ) -> BoardingPass {
        BoardingPass {
            origin: origin.as_bytes().to_vec(),
            destination: destination.as_bytes().to_vec(),
            airline: airline.as_bytes().to_vec(),
            flight_code: flight_code.as_bytes().to_vec(),
            date: utc(&format!("{date} 00:00:00")),
            passenger_name: passenger_name.as_bytes().to_vec(),
            barcode: Some(WalletBarcode {
                raw_value: raw.as_bytes().to_vec(),
                format: WalletBarcodeFormat::Pdf417,
                ..Default::default()
            }),
        }
    }

    #[test]
    fn parse_boarding_pass_valid_bcbp() {
        let raw = "M1PASSENGER NAME      EABCDEFGSFOJFKUA 1234 123Y12A 00001100";
        assert_eq!(
            parse_at(raw, "2023-06-15 12:00:00"),
            Some(create_boarding_pass(
                raw,
                "SFO",
                "JFK",
                "UA",
                "1234",
                "2023-05-03",
                "PASSENGER NAME"
            ))
        );
    }

    #[test]
    fn parse_boarding_pass_year_rollover() {
        // Case 1: Current Dec 2023, Flight Jan (Day 10). Should be 2024.
        {
            // Julian 010 -> Jan 10.
            let raw = "M1NameNameNameNameNameE1234567ORGDSTAIRFLIGT010";
            assert_eq!(
                parse_at(raw, "2023-12-15 12:00:00"),
                Some(create_boarding_pass(
                    raw,
                    "ORG",
                    "DST",
                    "AIR",
                    "FLIGT",
                    "2024-01-10",
                    "NameNameNameNameName"
                ))
            );
        }

        // Case 2: Current Jan 2024, Flight Dec (Day 360). Should be 2023.
        {
            // Julian 360 -> Dec 26 (in non-leap 2023).
            let raw = "M1NameNameNameNameNameE1234567ORGDSTAIRFLIGT360";
            assert_eq!(
                parse_at(raw, "2024-01-15 12:00:00"),
                Some(create_boarding_pass(
                    raw,
                    "ORG",
                    "DST",
                    "AIR",
                    "FLIGT",
                    "2023-12-26",
                    "NameNameNameNameName"
                ))
            );
        }
    }

    #[test]
    fn parse_boarding_pass_leap_year() {
        // Case 1: Leap year 2024. Julian 366 is valid (Dec 31).
        {
            let raw = "M1NameNameNameNameNameE1234567ORGDSTAIRFLIGT366";
            assert_eq!(
                parse_at(raw, "2024-02-15 12:00:00"),
                Some(create_boarding_pass(
                    raw,
                    "ORG",
                    "DST",
                    "AIR",
                    "FLIGT",
                    "2024-12-31",
                    "NameNameNameNameName"
                ))
            );
        }

        // Case 2: Non-leap year 2023. Julian 366 is invalid.
        {
            let raw = "M1NameNameNameNameNameE1234567ORGDSTAIRFLIGT366";
            assert_eq!(parse_at(raw, "2023-02-15 12:00:00"), None);
        }
    }

    #[test]
    fn parse_boarding_pass_invalid_bcbp() {
        assert_eq!(parse_at("InvalidBarcode", "2023-06-15 12:00:00"), None);
    }

    #[test]
    fn parse_empty() {
        assert_eq!(parse_at("", "2023-06-15 12:00:00"), None);
    }

    #[test]
    fn parse_bad_magic_initial() {
        assert_eq!(
            parse_at(
                "X1SCHUMANN/CLARA      EX37469 NUEAYTXQ 0167 118Y006D0010 33a",
                "2023-06-15 12:00:00"
            ),
            None
        );
    }

    #[test]
    fn parse_bad_leg_count() {
        // BCBP requires at least 1 leg.
        assert_eq!(
            parse_at(
                "M0SCHUMANN/CLARA      EX37469 NUEAYTXQ 0167 118Y006D0010 33a",
                "2023-06-15 12:00:00"
            ),
            None
        );
    }

    #[test]
    fn parse_invalid_leg_count_format() {
        // Legs count must be numeric.
        assert_eq!(
            parse_at(
                "MASCHUMANN/CLARA      EX37469 NUEAYTXQ 0167 118Y006D0010 33a",
                "2023-06-15 12:00:00"
            ),
            None
        );
    }

    #[test]
    fn parse_too_short() {
        assert_eq!(
            parse_at("M1SOME MORE STUFF BUT NOT ENOUGH", "2023-06-15 12:00:00"),
            None
        );
    }

    #[test]
    fn parse_invalid_date() {
        // Invalid Julian date: 000
        assert_eq!(
            parse_at(
                "M1PASSENGER NAME      EABCDEFGSFOJFKUA 1234 000Y12A 00001100",
                "2023-06-15 12:00:00"
            ),
            None
        );
        // Invalid Julian date: 367
        assert_eq!(
            parse_at(
                "M1PASSENGER NAME      EABCDEFGSFOJFKUA 1234 367Y12A 00001100",
                "2023-06-15 12:00:00"
            ),
            None
        );
        // Invalid Julian date: non-numeric
        assert_eq!(
            parse_at(
                "M1PASSENGER NAME      EABCDEFGSFOJFKUA 1234 ABCY12A 00001100",
                "2023-06-15 12:00:00"
            ),
            None
        );
    }

    #[test]
    fn test_generic_two_legs() {
        // Only the first leg is parsed.
        let raw = "M2MOZART/WOLFGANG AMADE4CWX3W PPTCDGAF 0077 137Y022J0048 3004CWX3W \
                   CDGTLSAF 7788 138Y001A0001 300";
        assert_eq!(
            parse_at(raw, "2023-06-15 12:00:00"),
            Some(create_boarding_pass(
                raw,
                "PPT",
                "CDG",
                "AF",
                "77",
                "2023-05-17",
                "MOZART/WOLFGANG AMAD"
            ))
        );
    }

    #[test]
    fn parse_boarding_pass_flight_code_leading_zeros() {
        // Flight codes with leading zeros should have them removed.
        {
            let raw = "M1PASSENGER NAME      EABCDEFGSFOJFKUA 0007 123Y12A 00001100";
            assert_eq!(
                parse_at(raw, "2023-06-15 12:00:00"),
                Some(create_boarding_pass(
                    raw,
                    "SFO",
                    "JFK",
                    "UA",
                    "7",
                    "2023-05-03",
                    "PASSENGER NAME"
                ))
            );
        }
        {
            let raw = "M1PASSENGER NAME      EABCDEFGSFOJFKUA 0707 123Y12A 00001100";
            assert_eq!(
                parse_at(raw, "2023-06-15 12:00:00"),
                Some(create_boarding_pass(
                    raw,
                    "SFO",
                    "JFK",
                    "UA",
                    "707",
                    "2023-05-03",
                    "PASSENGER NAME"
                ))
            );
        }
        {
            let raw = "M1PASSENGER NAME      EABCDEFGSFOJFKUA 0000 123Y12A 00001100";
            assert_eq!(
                parse_at(raw, "2023-06-15 12:00:00"),
                Some(create_boarding_pass(
                    raw,
                    "SFO",
                    "JFK",
                    "UA",
                    "0",
                    "2023-05-03",
                    "PASSENGER NAME"
                ))
            );
        }
    }

    #[test]
    fn remove_leading_zeros_cases() {
        assert_eq!(remove_leading_zeros(b"0007"), b"7".to_vec());
        assert_eq!(remove_leading_zeros(b"0000"), b"0".to_vec());
        assert_eq!(remove_leading_zeros(b""), Vec::<u8>::new());
        assert_eq!(remove_leading_zeros(b"12"), b"12".to_vec());
    }

    #[test]
    fn non_utf8_passenger_name_is_kept_as_bytes() {
        let mut raw = b"M1".to_vec();
        // A 20-byte name field that starts with a byte that is not UTF-8.
        raw.extend_from_slice(&[0xFF, b'A']);
        raw.extend_from_slice(&[b' '; 18]);
        raw.extend_from_slice(b"EABCDEFGSFOJFKUA 1234 123Y12A 00001100");
        let barcode = WalletBarcode {
            raw_value: raw,
            format: WalletBarcodeFormat::Pdf417,
            ..Default::default()
        };
        let pass = BoardingPass::from_barcode_with_now(&barcode, utc("2023-06-15 12:00:00"))
            .expect("parsed");
        assert_eq!(pass.passenger_name, vec![0xFF, b'A']);
    }
}
