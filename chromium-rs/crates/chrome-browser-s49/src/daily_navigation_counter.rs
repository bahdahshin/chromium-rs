// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ssl/daily_navigation_counter.{h,cc}`.
//!
//! The counter keeps the number of navigations of each day, as `yyyy-MM-dd`
//! keys, and saves them to a dictionary every `save_interval` navigations.
//!
//! `chromium-base` has no UTC explode and no `Time::FromUTCString`. The UTC
//! midnight, the date string and the parse of the keys are therefore computed
//! here. [`from_utc_string`] reads the two forms that this class writes and
//! reads: `yyyy-MM-dd`, and an ISO 8601 time `yyyy-MM-ddTHH:mm:ss[.fff][Z]`.
//! Other forms that `base::Time::FromUTCString` accepts are not read.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, Value};

/// The number of seconds in a day.
const SECONDS_PER_DAY: i64 = 86_400;

/// `base::Days(n)`.
fn days(n: i64) -> TimeDelta {
    TimeDelta::from_days(n)
}

/// `base::Hours(n)`, for the hours that the tests use.
#[cfg(test)]
fn hours(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n * 3600)
}

/// The number of days from 1970-01-01 to the given civil date (proleptic
/// Gregorian calendar).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The civil date (year, month, day) of the day that is `days` after 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

/// The number of days in `month` of `year`.
fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            if leap {
                29
            } else {
                28
            }
        }
    }
}

/// `Time(seconds since 1970-01-01 UTC)`. Zero is the Unix epoch, not the null time.
fn time_from_unix_seconds(seconds: i64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_secs(seconds)
}

/// `Time::UTCMidnight()`: the start of the UTC day of `time`.
fn utc_midnight(time: Time) -> Time {
    let seconds = time.to_time_t();
    time_from_unix_seconds(seconds.div_euclid(SECONDS_PER_DAY) * SECONDS_PER_DAY)
}

/// `GetDateString(now)`: the UTC date of `now` in `yyyy-MM-dd` format.
fn get_date_string(now: Time) -> String {
    let seconds = utc_midnight(now).to_time_t();
    let (year, month, day) = civil_from_days(seconds.div_euclid(SECONDS_PER_DAY));
    format!("{year:04}-{month:02}-{day:02}")
}

/// Reads `count` ASCII digits of `text`, as `count` characters at the start.
fn digits(text: &[u8], count: usize) -> Option<i64> {
    let part = text.get(..count)?;
    if !part.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let mut value = 0_i64;
    for digit in part {
        value = value * 10 + i64::from(digit - b'0');
    }
    Some(value)
}

/// `Time::FromUTCString(text)` for the forms that this class uses: `yyyy-MM-dd`,
/// or `yyyy-MM-ddTHH:mm:ss`, with fractions of a second and a `Z` suffix that
/// are read and ignored.
fn from_utc_string(text: &str) -> Option<Time> {
    let bytes = text.as_bytes();
    let year = digits(bytes, 4)?;
    if bytes.get(4) != Some(&b'-') {
        return None;
    }
    let month = digits(bytes.get(5..)?, 2)?;
    if bytes.get(7) != Some(&b'-') {
        return None;
    }
    let day = digits(bytes.get(8..)?, 2)?;
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    let mut seconds = days_from_civil(year, month, day) * SECONDS_PER_DAY;

    let rest = bytes.get(10..)?;
    if rest.is_empty() {
        return Some(time_from_unix_seconds(seconds));
    }
    if rest.first() != Some(&b'T') {
        return None;
    }
    let hour = digits(rest.get(1..)?, 2)?;
    if rest.get(3) != Some(&b':') {
        return None;
    }
    let minute = digits(rest.get(4..)?, 2)?;
    if rest.get(6) != Some(&b':') {
        return None;
    }
    let second = digits(rest.get(7..)?, 2)?;
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    seconds += hour * 3600 + minute * 60 + second;

    // Fractions of a second, then the `Z` suffix.
    let mut tail = rest.get(9..)?;
    if let Some(fraction) = tail.strip_prefix(b".") {
        let digit_count = fraction.iter().take_while(|b| b.is_ascii_digit()).count();
        if digit_count == 0 {
            return None;
        }
        tail = fraction.get(digit_count..)?;
    }
    if tail == b"Z" {
        tail = &[];
    }
    if !tail.is_empty() {
        return None;
    }
    Some(time_from_unix_seconds(seconds))
}

/// Reads the `yyyy-MM-dd` key of the dictionary. As the C++ `key.c_str()` does,
/// the key ends at its first NUL byte.
fn parse_key(key: &str) -> Option<Time> {
    let truncated = key.split('\0').next().unwrap_or_default();
    from_utc_string(truncated)
}

/// `DailyNavigationCounter`: counts the navigations of the last days.
pub struct DailyNavigationCounter {
    /// `dict_`: the dictionary that the counts are read from and saved to. It
    /// is shared with the caller.
    dict: Rc<RefCell<Dict>>,
    /// `clock_`: the clock that gives the day of each navigation.
    clock: Rc<dyn Clock>,
    /// `unsaved_count_`: navigations that are not yet saved to the dictionary.
    unsaved_count: i32,
    /// `rolling_window_duration_in_days_`.
    rolling_window_duration_in_days: usize,
    /// `save_interval_`.
    save_interval: i32,
    /// `counts_map_`: the number of navigations of each day, by date key.
    counts_map: BTreeMap<String, i32>,
}

impl DailyNavigationCounter {
    /// `DailyNavigationCounter(dict, clock, rolling_window_duration_in_days,
    /// save_interval)`. The counts of the dictionary that are inside the rolling
    /// window are loaded.
    ///
    /// # Panics
    ///
    /// Panics if `save_interval` is not positive after conversion to `int`, as
    /// the C++ `CHECK` does.
    pub fn new(
        dict: Rc<RefCell<Dict>>,
        clock: Rc<dyn Clock>,
        rolling_window_duration_in_days: usize,
        save_interval: usize,
    ) -> Self {
        // The C++ member is an `int`, so the value is converted as `int` is.
        let save_interval = save_interval as i32;
        assert!(save_interval > 0, "the save interval is positive");

        // Load from the saved dict into the current map, discarding old entries.
        let now = clock.now();
        let cutoff = utc_midnight(now) - days(window_days(rolling_window_duration_in_days));
        let mut counts_map = BTreeMap::new();
        {
            let dict = dict.borrow();
            for (key, value) in dict.iter() {
                let Some(timestamp) = parse_key(key) else {
                    // Not a valid bucket.
                    continue;
                };
                if timestamp < cutoff {
                    // Old bucket.
                    continue;
                }
                let Value::Int(count) = value else {
                    continue;
                };
                counts_map.insert(key.clone(), *count);
            }
        }

        Self {
            dict,
            clock,
            unsaved_count: 0,
            rolling_window_duration_in_days,
            save_interval,
            counts_map,
        }
    }

    /// `GetTotal()`: the total number of navigations in the window.
    pub fn get_total(&self) -> usize {
        self.counts_map
            .values()
            .fold(0_usize, |total, value| total.wrapping_add(*value as usize))
    }

    /// `Increment()`: counts a navigation for today. Returns true if the counts
    /// were written to the dictionary.
    pub fn increment(&mut self) -> bool {
        let now = self.clock.now();
        let today = get_date_string(now);
        let count = self.counts_map.entry(today).or_insert(0);
        *count = count.wrapping_add(1);
        self.unsaved_count = self.unsaved_count.wrapping_add(1);
        if self.unsaved_count < self.save_interval {
            // Not stale.
            return false;
        }

        // Otherwise, discard old buckets and save the current map to the backing
        // dict.
        let cutoff = utc_midnight(now) - days(window_days(self.rolling_window_duration_in_days));
        let mut new_map = BTreeMap::new();
        {
            let mut dict = self.dict.borrow_mut();
            dict.clear();
            for (key, value) in &self.counts_map {
                let Some(timestamp) = parse_key(key) else {
                    // Not a valid bucket.
                    continue;
                };
                if timestamp < cutoff {
                    // Old bucket.
                    continue;
                }
                new_map.insert(key.clone(), *value);
                dict.insert(key.clone(), Value::Int(*value));
            }
        }
        self.counts_map = new_map;
        self.unsaved_count = 0;
        true
    }

    /// `unsaved_count_for_testing()`: the navigations that are in memory and not
    /// yet saved to the dictionary.
    pub fn unsaved_count_for_testing(&self) -> usize {
        usize::try_from(self.unsaved_count).unwrap_or(0)
    }
}

/// The window in days, as `base::Days` takes it.
fn window_days(rolling_window_duration_in_days: usize) -> i64 {
    i64::try_from(rolling_window_duration_in_days).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    use chromium_base::time::TestClock;

    const START_TIME: &str = "2023-10-15T06:00:00Z";

    /// The time of `START_TIME`.
    fn start_time() -> Time {
        match from_utc_string(START_TIME) {
            Some(time) => time,
            None => panic!("the start time parses"),
        }
    }

    /// A clock at `now`, and a second handle to it that moves with the first.
    fn clock_at(now: Time) -> (TestClock, Rc<dyn Clock>) {
        let clock = TestClock::default();
        clock.set_now(now);
        let shared: Rc<dyn Clock> = Rc::new(clock.clone());
        (clock, shared)
    }

    fn new_dict() -> Rc<RefCell<Dict>> {
        Rc::new(RefCell::new(Dict::new()))
    }

    #[test]
    fn date_keys_round_trip() {
        assert_eq!("2023-10-15", get_date_string(start_time()));
        assert_eq!(
            Some(utc_midnight(start_time())),
            from_utc_string("2023-10-15")
        );
        assert_eq!(Some(start_time()), from_utc_string("2023-10-15T06:00:00Z"));
        assert_eq!(
            Some(start_time()),
            from_utc_string("2023-10-15T06:00:00.250Z")
        );
        assert_eq!(Some(Time::UNIX_EPOCH), from_utc_string("1970-01-01"));
        assert_eq!("1970-01-01", get_date_string(Time::UNIX_EPOCH));
        assert_eq!(None, from_utc_string("2023-02-29"));
        assert_eq!(None, from_utc_string("2023-13-01"));
        assert_eq!(None, from_utc_string("not a date"));
        assert_eq!(None, from_utc_string("2023-10-15T06:00"));
    }

    // Navigation counter should be able to load the counts from a dict.
    #[test]
    fn should_load_from_dict() {
        let now = start_time();
        let (clock, shared_clock) = clock_at(now);

        let dict = new_dict();
        let mut counter1 = DailyNavigationCounter::new(
            Rc::clone(&dict),
            Rc::clone(&shared_clock),
            // rolling_window_duration_in_days
            1,
            // save_interval
            1,
        );

        assert_eq!(0, counter1.get_total());
        assert_eq!(0, counter1.unsaved_count_for_testing());

        assert!(counter1.increment());
        assert_eq!(1, counter1.get_total());
        assert_eq!(0, counter1.unsaved_count_for_testing());

        assert!(counter1.increment());
        assert_eq!(2, counter1.get_total());
        assert_eq!(0, counter1.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + hours(13));
        assert!(counter1.increment());
        assert_eq!(3, counter1.get_total());
        assert_eq!(0, counter1.unsaved_count_for_testing());

        let mut counter2 = DailyNavigationCounter::new(
            Rc::clone(&dict),
            Rc::clone(&shared_clock),
            // rolling_window_duration_in_days
            1,
            // save_interval
            1,
        );
        assert_eq!(3, counter1.get_total());
        assert_eq!(0, counter1.unsaved_count_for_testing());

        assert!(counter2.increment());
        assert_eq!(4, counter2.get_total());
        assert_eq!(0, counter2.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + hours(14));
        assert!(counter2.increment());
        assert_eq!(5, counter2.get_total());
        assert_eq!(0, counter2.unsaved_count_for_testing());

        // Advance the clock a day and record again. This will keep all entries
        // because entries added yesterday are within the rolling window.
        clock.set_now(now + hours(25));
        assert!(counter2.increment());
        assert_eq!(6, counter2.get_total());
        assert_eq!(0, counter2.unsaved_count_for_testing());

        // Advance the clock further and record again. This will drop 5 old entries
        // from the first day.
        clock.set_now(now + hours(49));
        assert!(counter2.increment());
        assert_eq!(2, counter2.get_total());
        assert_eq!(0, counter2.unsaved_count_for_testing());
    }

    // Navigation counter should properly handle counts using a small rolling
    // window and small saving interval.
    #[test]
    fn small_rolling_window_small_interval() {
        let now = start_time();
        let (clock, shared_clock) = clock_at(now);

        let dict = new_dict();
        let mut counter = DailyNavigationCounter::new(
            Rc::clone(&dict),
            Rc::clone(&shared_clock),
            // rolling_window_duration_in_days
            1,
            // save_interval
            1,
        );

        assert_eq!(0, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        assert!(counter.increment());
        assert_eq!(1, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        assert!(counter.increment());
        assert_eq!(2, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + hours(13));
        assert!(counter.increment());
        assert_eq!(3, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will drop old entries and only
        // keep the last entry.
        clock.set_now(now + hours(26));
        assert!(counter.increment());
        assert_eq!(4, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will drop 3 old entries from the
        // first day.
        clock.set_now(now + hours(49));
        assert!(counter.increment());
        assert_eq!(2, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());
    }

    // Navigation counter should properly handle counts using a large rolling
    // window and small saving interval.
    #[test]
    fn large_rolling_window_small_interval() {
        let now = start_time();
        let (clock, shared_clock) = clock_at(now);

        let dict = new_dict();
        let mut counter = DailyNavigationCounter::new(
            Rc::clone(&dict),
            Rc::clone(&shared_clock),
            // rolling_window_duration_in_days
            7,
            // save_interval
            1,
        );

        assert_eq!(0, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        assert!(counter.increment());
        clock.set_now(now + hours(6));
        assert!(counter.increment());
        clock.set_now(now + hours(12));
        assert!(counter.increment());
        assert_eq!(3, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        clock.set_now(now + days(1));
        assert!(counter.increment());
        assert!(counter.increment());
        assert_eq!(5, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + days(2));
        assert!(counter.increment());
        assert_eq!(6, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + days(3));
        assert!(counter.increment());
        assert_eq!(7, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + days(4));
        assert!(counter.increment());
        assert_eq!(8, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + days(5));
        assert!(counter.increment());
        assert_eq!(9, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + days(6));
        assert!(counter.increment());
        assert_eq!(10, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries because they
        // are still inside the rolling window.
        clock.set_now(now + days(7));
        assert!(counter.increment());
        assert_eq!(11, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will drop the 3 entries from the
        // second day.
        clock.set_now(now + days(8));
        assert!(counter.increment());
        assert_eq!(9, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock very far and record again. This will drop all entries but
        // the last one.
        clock.set_now(now + days(30));
        assert!(counter.increment());
        assert_eq!(1, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());
    }

    // Navigation counter should properly handle counts using a small rolling
    // window and large saving interval.
    #[test]
    fn small_rolling_window_large_interval() {
        let now = start_time();
        let (clock, shared_clock) = clock_at(now);

        let dict = new_dict();
        let mut counter = DailyNavigationCounter::new(
            Rc::clone(&dict),
            Rc::clone(&shared_clock),
            // rolling_window_duration_in_days
            1,
            // save_interval
            10,
        );

        assert_eq!(0, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());
        // Recording 9 times won't save the count in the pref.
        for i in 0..9 {
            assert!(!counter.increment());
            assert_eq!(i + 1, counter.get_total());
            assert_eq!(i + 1, counter.unsaved_count_for_testing());
        }
        // ... but the 10th time will.
        assert!(counter.increment());
        assert_eq!(10, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Record another 9 times, this also won't save the count in the pref.
        for i in 0..9 {
            assert!(!counter.increment());
            assert_eq!(11 + i, counter.get_total());
            assert_eq!(i + 1, counter.unsaved_count_for_testing());
        }
        // ... but the 20th time will.
        assert!(counter.increment());
        assert_eq!(20, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + hours(13));
        assert!(!counter.increment());
        assert!(!counter.increment());
        assert_eq!(22, counter.get_total());
        assert_eq!(2, counter.unsaved_count_for_testing());

        // Advance the clock to next day and record 8 times. This will keep all
        // entries as they are still inside the rolling window.
        clock.set_now(now + hours(26));
        for _ in 0..7 {
            assert!(!counter.increment());
        }
        assert!(counter.increment());
        assert_eq!(30, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock to another day and record 10 times. The first nine
        // increments won't discard anything, but the last increment will discard 22
        // old entries from the first day and only keep the entries from today and
        // yesterday.
        clock.set_now(now + hours(49));
        for _ in 0..9 {
            assert!(!counter.increment());
        }
        assert_eq!(39, counter.get_total());
        assert_eq!(9, counter.unsaved_count_for_testing());
        assert!(counter.increment());
        assert_eq!(18, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());
    }

    // Navigation counter should properly handle counts using a large rolling
    // window and large saving interval.
    #[test]
    fn large_rolling_window_large_interval() {
        let now = start_time();
        let (clock, shared_clock) = clock_at(now);

        let dict = new_dict();
        let mut counter = DailyNavigationCounter::new(
            Rc::clone(&dict),
            Rc::clone(&shared_clock),
            // rolling_window_duration_in_days
            7,
            // save_interval
            10,
        );

        assert_eq!(0, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());
        // Recording 9 times won't save the count in the pref.
        for i in 0..9 {
            assert!(!counter.increment());
            assert_eq!(i + 1, counter.get_total());
            assert_eq!(i + 1, counter.unsaved_count_for_testing());
        }
        // ... but the 10th time will.
        assert!(counter.increment());
        assert_eq!(10, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Record another 9 times, this also won't save the count in the pref.
        for i in 0..9 {
            assert!(!counter.increment());
            assert_eq!(11 + i, counter.get_total());
            assert_eq!(i + 1, counter.unsaved_count_for_testing());
        }
        // ... but the 20th time will.
        assert!(counter.increment());
        assert_eq!(20, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + hours(13));
        assert!(!counter.increment());
        assert_eq!(21, counter.get_total());
        assert_eq!(1, counter.unsaved_count_for_testing());

        // Advance the clock and record twice. This will keep all entries.
        clock.set_now(now + hours(25));
        assert!(!counter.increment());
        assert!(!counter.increment());
        assert_eq!(23, counter.get_total());
        assert_eq!(3, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + days(2));
        assert!(!counter.increment());
        assert_eq!(24, counter.get_total());
        assert_eq!(4, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + days(3));
        assert!(!counter.increment());
        assert_eq!(25, counter.get_total());
        assert_eq!(5, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + days(4));
        assert!(!counter.increment());
        assert_eq!(26, counter.get_total());
        assert_eq!(6, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + days(5));
        assert!(!counter.increment());
        assert_eq!(27, counter.get_total());
        assert_eq!(7, counter.unsaved_count_for_testing());

        // Advance the clock and record again. This will keep all entries.
        clock.set_now(now + days(6));
        assert!(!counter.increment());
        assert_eq!(28, counter.get_total());
        assert_eq!(8, counter.unsaved_count_for_testing());

        // Advance the clock and record twice. This will keep all entries as they are
        // still inside the rolling window.
        clock.set_now(now + days(7));
        assert!(!counter.increment());
        assert!(counter.increment());
        assert_eq!(30, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock and record ten times. This will drop the 21 entries from
        // the first day.
        clock.set_now(now + days(8));
        for _ in 0..9 {
            assert!(!counter.increment());
        }
        assert!(counter.increment());
        assert_eq!(19, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock and record ten times. This will drop the 2 entries from
        // the second day.
        clock.set_now(now + days(9));
        for _ in 0..9 {
            assert!(!counter.increment());
        }
        assert!(counter.increment());
        assert_eq!(27, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());

        // Advance the clock very far and record ten times. This will all entries but
        // the last ten.
        clock.set_now(now + days(30));
        for _ in 0..9 {
            assert!(!counter.increment());
        }
        assert_eq!(36, counter.get_total());
        assert_eq!(9, counter.unsaved_count_for_testing());
        assert!(counter.increment());
        assert_eq!(10, counter.get_total());
        assert_eq!(0, counter.unsaved_count_for_testing());
    }
}
