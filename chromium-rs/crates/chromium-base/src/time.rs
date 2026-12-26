// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Time types with microsecond precision and saturating arithmetic.

use std::cell::Cell;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};
use std::rc::Rc;

/// `base::TimeDelta`. `MIN` and `MAX` stand for minus and plus infinity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimeDelta(i64);

impl TimeDelta {
    pub const ZERO: Self = Self(0);
    pub const MIN: Self = Self(i64::MIN);
    pub const MAX: Self = Self(i64::MAX);

    pub const fn from_micros(n: i64) -> Self {
        Self(n)
    }
    pub const fn from_millis(n: i64) -> Self {
        Self(n.saturating_mul(1_000))
    }
    pub const fn from_secs(n: i64) -> Self {
        Self(n.saturating_mul(1_000_000))
    }
    pub const fn from_minutes(n: i64) -> Self {
        Self(n.saturating_mul(60_000_000))
    }
    pub const fn from_hours(n: i64) -> Self {
        Self(n.saturating_mul(3_600_000_000))
    }
    pub const fn from_days(n: i64) -> Self {
        Self(n.saturating_mul(86_400_000_000))
    }
    /// Truncates towards zero, like `base::Seconds(double)`. NaN gives zero.
    pub fn from_secs_f64(n: f64) -> Self {
        Self((n * 1e6) as i64)
    }

    pub const fn is_infinite(self) -> bool {
        self.0 == i64::MIN || self.0 == i64::MAX
    }
    pub const fn in_micros(self) -> i64 {
        self.0
    }
    /// The `in_` functions round towards zero, as in C++.
    pub const fn in_millis(self) -> i64 {
        self.in_units(1_000)
    }
    /// `InSecondsFloored()`.
    pub const fn in_secs_floored(self) -> i64 {
        if self.is_infinite() {
            self.0
        } else {
            self.0.div_euclid(1_000_000)
        }
    }
    pub const fn in_secs(self) -> i64 {
        self.in_units(1_000_000)
    }
    pub const fn in_minutes(self) -> i64 {
        self.in_units(60_000_000)
    }
    pub const fn in_hours(self) -> i64 {
        self.in_units(3_600_000_000)
    }
    pub const fn in_days(self) -> i64 {
        self.in_units(86_400_000_000)
    }
    pub fn in_secs_f64(self) -> f64 {
        match self {
            Self::MIN => f64::NEG_INFINITY,
            Self::MAX => f64::INFINITY,
            _ => self.0 as f64 / 1e6,
        }
    }
    pub const fn mul(self, n: i64) -> Self {
        Self(self.0.saturating_mul(n))
    }

    const fn in_units(self, unit: i64) -> i64 {
        if self.is_infinite() {
            self.0
        } else {
            self.0 / unit
        }
    }
}

impl Add for TimeDelta {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        // Infinity stays infinite.
        if self.is_infinite() {
            self
        } else if other.is_infinite() {
            other
        } else {
            Self(self.0.saturating_add(other.0))
        }
    }
}

impl Neg for TimeDelta {
    type Output = Self;
    fn neg(self) -> Self {
        match self {
            Self::MIN => Self::MAX,
            Self::MAX => Self::MIN,
            Self(n) => Self(-n),
        }
    }
}

impl Sub for TimeDelta {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        self + -other
    }
}

impl AddAssign for TimeDelta {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl SubAssign for TimeDelta {
    fn sub_assign(&mut self, other: Self) {
        *self = *self - other;
    }
}

macro_rules! time_point {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(TimeDelta);

        impl $name {
            pub const MAX: Self = Self(TimeDelta::MAX);

            /// The value is null when default-constructed, as in C++.
            pub const fn is_null(self) -> bool {
                self.0 .0 == 0
            }
            pub const fn from_origin(delta: TimeDelta) -> Self {
                Self(delta)
            }
            /// Time since the type's origin.
            pub const fn since_origin(self) -> TimeDelta {
                self.0
            }
        }

        impl Add<TimeDelta> for $name {
            type Output = Self;
            fn add(self, delta: TimeDelta) -> Self {
                Self(self.0 + delta)
            }
        }

        impl Sub<TimeDelta> for $name {
            type Output = Self;
            fn sub(self, delta: TimeDelta) -> Self {
                Self(self.0 - delta)
            }
        }

        impl Sub for $name {
            type Output = TimeDelta;
            fn sub(self, other: Self) -> TimeDelta {
                self.0 - other.0
            }
        }
    };
}

time_point! {
    /// `base::Time`: wall-clock time. The origin is 1601-01-01 00:00 UTC.
    Time
}
time_point! {
    /// `base::TimeTicks`: monotonic time.
    TimeTicks
}

impl Time {
    /// 1970-01-01 00:00 UTC.
    pub const UNIX_EPOCH: Self = Self(TimeDelta::from_secs(11_644_473_600));

    /// `Time::FromTimeT`. Zero gives the null time.
    pub fn from_time_t(secs: i64) -> Self {
        if secs == 0 {
            Self::default()
        } else if secs == i64::MAX {
            Self::MAX
        } else {
            Self::UNIX_EPOCH + TimeDelta::from_secs(secs)
        }
    }
    /// `Time::ToTimeT`. The null time gives zero.
    pub fn to_time_t(self) -> i64 {
        if self.is_null() {
            0
        } else {
            (self - Self::UNIX_EPOCH).in_secs_floored()
        }
    }
}

/// `base::Clock` and `base::TickClock` together.
pub trait Clock {
    fn now(&self) -> Time;
    fn now_ticks(&self) -> TimeTicks;
}

/// A clock that only moves when told to. Clones share the same time.
#[derive(Clone, Debug)]
pub struct TestClock(Rc<Cell<(Time, TimeTicks)>>);

impl Default for TestClock {
    /// Starts at the Unix epoch plus one day, so that no time is null.
    fn default() -> Self {
        let day = TimeDelta::from_days(1);
        Self(Rc::new(Cell::new((
            Time::UNIX_EPOCH + day,
            TimeTicks::default() + day,
        ))))
    }
}

impl TestClock {
    pub fn advance(&self, delta: TimeDelta) {
        let (now, ticks) = self.0.get();
        self.0.set((now + delta, ticks + delta));
    }
    pub fn set_now(&self, now: Time) {
        let (_, ticks) = self.0.get();
        self.0.set((now, ticks));
    }
}

impl Clock for TestClock {
    fn now(&self) -> Time {
        self.0.get().0
    }
    fn now_ticks(&self) -> TimeTicks {
        self.0.get().1
    }
}

/// `base::TimeDeltaFromString()`. It takes
/// a sequence of `<number><unit>` pairs such as `1h30m`, where a number may
/// have a fraction. The units are `ns`, `us`, `ms`, `s`, `m`, `h` and `d`.
/// Nanoseconds count as zero, because `TimeDelta` has microsecond precision.
pub fn time_delta_from_string(text: &str) -> Option<TimeDelta> {
    let (sign, mut rest) = match text.strip_prefix('-') {
        Some(rest) => (-1_i64, rest),
        None => (1_i64, text.strip_prefix('+').unwrap_or(text)),
    };
    if rest.is_empty() {
        return None;
    }
    if rest == "0" {
        return Some(TimeDelta::ZERO);
    }
    if rest == "inf" {
        return Some(if sign == 1 {
            TimeDelta::MAX
        } else {
            TimeDelta::MIN
        });
    }
    let mut micros: i64 = 0;
    while !rest.is_empty() {
        let (int_part, frac_part, frac_scale, after_number) = consume_duration_number(rest)?;
        let (unit, after_unit) = consume_duration_unit(after_number)?;
        if int_part != 0 {
            micros = micros.saturating_add(sign.saturating_mul(int_part).saturating_mul(unit));
        }
        if frac_part != 0 {
            let fraction = sign as f64 * frac_part as f64 / frac_scale as f64;
            micros = micros.saturating_add((unit as f64 * fraction) as i64);
        }
        rest = after_unit;
    }
    Some(TimeDelta::from_micros(micros))
}

/// Parses a leading decimal number. Returns the integer part, the fraction
/// as `frac_part / frac_scale`, and the rest of the input.
fn consume_duration_number(text: &str) -> Option<(i64, i64, i64, &str)> {
    let digits_len = text.bytes().take_while(u8::is_ascii_digit).count();
    let int_text = text.get(..digits_len)?;
    let mut rest = text.get(digits_len..)?;
    let int_empty = int_text.is_empty();
    let int_part: i64 = if int_empty { 0 } else { int_text.parse().ok()? };
    let Some(after_dot) = rest.strip_prefix('.') else {
        return if int_empty {
            None
        } else {
            Some((int_part, 0, 1, rest))
        };
    };
    rest = after_dot;
    let mut frac_part: i64 = 0;
    let mut frac_scale: i64 = 1;
    let frac_len = rest.bytes().take_while(u8::is_ascii_digit).count();
    for byte in rest.bytes().take(frac_len) {
        let digit = i64::from(byte - b'0');
        if frac_scale <= i64::MAX / 10 {
            frac_part = frac_part * 10 + digit;
            frac_scale *= 10;
        }
    }
    rest = rest.get(frac_len..)?;
    if int_empty && frac_scale == 1 {
        return None;
    }
    Some((int_part, frac_part, frac_scale, rest))
}

/// Parses a leading unit. Returns the unit in microseconds and the rest.
fn consume_duration_unit(text: &str) -> Option<(i64, &str)> {
    // "ms" must come before "m" so that milliseconds are not minutes.
    const UNITS: [(&str, i64); 7] = [
        ("ns", 0),
        ("us", 1),
        ("ms", 1_000),
        ("s", 1_000_000),
        ("m", 60_000_000),
        ("h", 3_600_000_000),
        ("d", 86_400_000_000),
    ];
    UNITS
        .iter()
        .find_map(|(name, micros)| text.strip_prefix(name).map(|rest| (*micros, rest)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From `TimeDelta.FromString` in `time_unittest.cc`.
    #[test]
    fn from_string() {
        for (text, micros) in [
            ("0", 0),
            ("0s", 0),
            ("1ms", 1_000),
            ("-1ms", -1_000),
            ("+2us", 2),
            ("1.5m", 90_000_000),
            ("1h30m", 5_400_000_000),
            (".5s", 500_000),
            ("1.s", 1_000_000),
            ("2d", 172_800_000_000),
            ("inf", i64::MAX),
            ("-inf", i64::MIN),
        ] {
            let expected = Some(TimeDelta::from_micros(micros));
            assert_eq!(expected, time_delta_from_string(text), "{text}");
        }
        for bad in [
            "", "1", "1.1", ".s", ".", "s", "1 s", " 1s", "1s ", "--1s", "1x", "1mins", "-",
        ] {
            assert_eq!(None, time_delta_from_string(bad), "{bad}");
        }
    }

    #[test]
    fn units_and_infinity() {
        assert_eq!(1_500, TimeDelta::from_micros(1_500_000).in_millis());
        assert_eq!(0, TimeDelta::from_micros(-1).in_millis());
        assert_eq!(0, TimeDelta::from_micros(-1).in_secs());
        assert_eq!(-1, TimeDelta::from_micros(-1).in_secs_floored());
        assert_eq!(TimeDelta::MAX, TimeDelta::MAX - TimeDelta::from_secs(1));
        assert_eq!(TimeDelta::MAX, TimeDelta::from_days(i64::MAX));
        assert_eq!(1_500_000, TimeDelta::from_secs_f64(1.5).in_micros());
    }

    #[test]
    fn time_t_round_trip() {
        assert!(Time::from_time_t(0).is_null());
        assert_eq!(1_700_000_000, Time::from_time_t(1_700_000_000).to_time_t());
    }

    #[test]
    fn test_clock_is_shared() {
        let clock = TestClock::default();
        let before = clock.clone().now_ticks();
        clock.clone().advance(TimeDelta::from_secs(3));
        assert_eq!(TimeDelta::from_secs(3), clock.now_ticks() - before);
    }
}
