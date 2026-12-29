// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/signal_key.{h,cc}`.

use std::fmt;

use chromium_base::time::{Time, TimeDelta};

use super::signal_key_internal::{
    signal_key_internal_from_binary, signal_key_internal_prefix_to_binary,
    signal_key_internal_to_binary, SignalKeyInternal, SignalKeyInternalPrefix,
};

/// `SignalKey::Kind`. The values are part of the binary key format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Unknown = 0,
    UserAction = 1,
    HistogramValue = 2,
    HistogramEnum = 3,
}

/// `ToInternalSignalKindRepresentation`.
fn to_internal_signal_kind_representation(kind: Kind) -> u8 {
    match kind {
        Kind::UserAction => b'u',
        Kind::HistogramValue => b'h',
        Kind::HistogramEnum => b'e',
        Kind::Unknown => b'0',
    }
}

/// `FromInternalSignalKindRepresentation`.
fn from_internal_signal_kind_representation(kind: u8) -> Kind {
    match kind {
        b'u' => Kind::UserAction,
        b'h' => Kind::HistogramValue,
        b'e' => Kind::HistogramEnum,
        _ => Kind::Unknown,
    }
}

/// `StripResolutionSmallerThanSeconds`: drops the fraction of a second.
fn strip_resolution_smaller_than_seconds(time: Time) -> Time {
    Time::from_origin(TimeDelta::from_secs(time.since_origin().in_secs()))
}

/// Formats `time` in UTC as `base::Time` does in its stream output, for example
/// `1970-01-01 08:00:00.000000 UTC`. `chromium-base` has no text form of
/// `Time`, so the conversion is here.
fn format_time_utc(time: Time) -> String {
    let micros_since_unix = (time - Time::UNIX_EPOCH).in_micros();
    let secs = micros_since_unix.div_euclid(1_000_000);
    let micro = micros_since_unix.rem_euclid(1_000_000);
    let days = secs.div_euclid(86_400);
    let second_of_day = secs.rem_euclid(86_400);

    // Civil date from a day count since 1970-01-01 (proleptic Gregorian).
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

    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}.{micro:06} UTC",
        second_of_day / 3600,
        (second_of_day / 60) % 60,
        second_of_day % 60,
    )
}

/// `SignalKey`: identifies a record in the signal database. Its times have a
/// resolution of one second, so any fraction of a second is dropped when it is
/// made.
#[derive(Clone, Debug)]
pub struct SignalKey {
    kind: Kind,
    name_hash: u64,
    range_start: Time,
    range_end: Time,
}

impl Default for SignalKey {
    /// `SignalKey()`: the unknown key, with null times.
    fn default() -> Self {
        Self {
            kind: Kind::Unknown,
            name_hash: 0,
            range_start: Time::default(),
            range_end: Time::default(),
        }
    }
}

impl SignalKey {
    /// `SignalKey(Kind, uint64_t, base::Time, base::Time)`.
    pub fn new(kind: Kind, name_hash: u64, range_start: Time, range_end: Time) -> Self {
        Self {
            kind,
            name_hash,
            range_start: strip_resolution_smaller_than_seconds(range_start),
            range_end: strip_resolution_smaller_than_seconds(range_end),
        }
    }

    /// Returns true when the key is initialized and holds no unknown data.
    pub fn is_valid(&self) -> bool {
        self.kind != Kind::Unknown
            && self.name_hash != 0
            && !self.range_start.is_null()
            && !self.range_end.is_null()
    }

    /// The type of record.
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The hash of the sample identifier.
    pub fn name_hash(&self) -> u64 {
        self.name_hash
    }

    /// The first record time. Its resolution is one second.
    pub fn range_start(&self) -> Time {
        self.range_start
    }

    /// The latest record time. Its resolution is one second.
    pub fn range_end(&self) -> Time {
        self.range_end
    }

    /// `ToBinary`: the 32 byte binary key.
    pub fn to_binary(&self) -> Vec<u8> {
        signal_key_internal_to_binary(&SignalKeyInternal {
            prefix: SignalKeyInternalPrefix {
                kind: to_internal_signal_kind_representation(self.kind),
                name_hash: self.name_hash,
            },
            time_range_end_sec: self.range_end.since_origin().in_secs(),
            time_range_start_sec: self.range_start.since_origin().in_secs(),
        })
    }

    /// `FromBinary`: parses a binary key into `output`. Returns whether it
    /// succeeded. On failure `output` is not changed.
    #[must_use]
    pub fn from_binary(input: &[u8], output: &mut SignalKey) -> bool {
        let mut internal = SignalKeyInternal::default();
        if !signal_key_internal_from_binary(input, &mut internal) {
            return false;
        }
        output.kind = from_internal_signal_kind_representation(internal.prefix.kind);
        output.name_hash = internal.prefix.name_hash;
        output.range_start = Time::from_origin(TimeDelta::from_secs(internal.time_range_start_sec));
        output.range_end = Time::from_origin(TimeDelta::from_secs(internal.time_range_end_sec));
        true
    }

    /// `GetPrefixInBinary`: the 16 byte binary prefix of the key.
    pub fn get_prefix_in_binary(&self) -> Vec<u8> {
        signal_key_internal_prefix_to_binary(&SignalKeyInternalPrefix {
            kind: to_internal_signal_kind_representation(self.kind),
            name_hash: self.name_hash,
        })
    }

    /// `ToDebugString`: the text of the key, as the `Display` form.
    pub fn to_debug_string(&self) -> String {
        self.to_string()
    }

    /// `operator<`: the order of keys. It keeps the C++ logic exactly, including
    /// the ordering of the range ends.
    pub fn is_less_than(&self, other: &SignalKey) -> bool {
        if self.kind != other.kind {
            return (self.kind as i32) < (other.kind as i32);
        }
        if self.name_hash != other.name_hash {
            return self.name_hash < other.name_hash;
        }
        if self.range_end < other.range_end {
            return self.range_end < other.range_end;
        }
        self.range_start < other.range_start
    }
}

impl fmt::Display for SignalKey {
    /// `operator<<`: `{kind=N, name_hash=H, range_start=T, range_end=T}`. The
    /// kind is printed as its number.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{kind={}, name_hash={}, range_start={}, range_end={}}}",
            self.kind as i32,
            self.name_hash,
            format_time_utc(self.range_start),
            format_time_utc(self.range_end),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::signal_key_internal::signal_key_internal_prefix_from_binary;
    use super::*;

    /// The clock of the tests: 1970-01-01 08:00 UTC.
    fn test_now() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_hours(8)
    }

    /// `base::Time::Now()`, which the C++ tests use for two keys.
    fn real_now() -> Time {
        let since_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn compare_binary_keys(a: &SignalKey, b: &SignalKey) -> std::cmp::Ordering {
        a.to_binary().cmp(&b.to_binary())
    }

    fn equal(k1: &SignalKey, k2: &SignalKey) -> bool {
        k1.kind() == k2.kind()
            && k1.name_hash() == k2.name_hash()
            && k1.range_start() == k2.range_start()
            && k1.range_end() == k2.range_end()
            && compare_binary_keys(k1, k2) == std::cmp::Ordering::Equal
    }

    fn verify_conversion(key: &SignalKey) {
        let binary_key = key.to_binary();
        let mut result = SignalKey::default();
        assert!(SignalKey::from_binary(&binary_key, &mut result));
        assert!(equal(key, &result));
    }

    #[test]
    fn test_convert_to_and_from_binary() {
        let now = test_now();
        verify_conversion(&SignalKey::new(
            Kind::UserAction,
            1,
            now,
            now + TimeDelta::from_secs(10),
        ));
        verify_conversion(&SignalKey::new(
            Kind::HistogramValue,
            2,
            real_now(),
            now + TimeDelta::from_secs(20),
        ));
        verify_conversion(&SignalKey::new(
            Kind::HistogramEnum,
            3,
            real_now(),
            now + TimeDelta::from_secs(30),
        ));
    }

    #[test]
    fn test_validity() {
        let now = test_now();
        let valid_key = SignalKey::new(Kind::UserAction, 42, now, now + TimeDelta::from_secs(10));
        assert!(valid_key.is_valid());

        // A default constructed key is not valid.
        assert!(!SignalKey::default().is_valid());

        // Each individual field is tested for validity.
        assert!(!SignalKey::new(Kind::Unknown, 42, now, now).is_valid());
        assert!(!SignalKey::new(Kind::UserAction, 0, now, now).is_valid());
        assert!(!SignalKey::new(Kind::UserAction, 42, Time::default(), now).is_valid());
        assert!(!SignalKey::new(Kind::UserAction, 42, now, Time::default()).is_valid());
    }

    #[test]
    fn test_uses_safe_binary_format() {
        // The binary form is the binary SignalKeyInternal.
        let now = test_now();
        let key = SignalKey::new(Kind::UserAction, 42, now, now + TimeDelta::from_secs(10));
        let mut internal = SignalKeyInternal::default();
        assert!(signal_key_internal_from_binary(
            &key.to_binary(),
            &mut internal
        ));
        assert_eq!(b'u', internal.prefix.kind);
        assert_eq!(42, internal.prefix.name_hash);
        assert_eq!(11_644_502_400, internal.time_range_start_sec);
        assert_eq!(11_644_502_410, internal.time_range_end_sec);
    }

    #[test]
    fn test_get_prefix_in_binary() {
        let now = test_now();
        let key = SignalKey::new(Kind::UserAction, 42, now, now + TimeDelta::from_secs(10));
        let mut prefix = SignalKeyInternalPrefix::default();
        assert!(signal_key_internal_prefix_from_binary(
            &key.get_prefix_in_binary(),
            &mut prefix
        ));
        assert_eq!(b'u', prefix.kind);
        assert_eq!(42, prefix.name_hash);
    }

    #[test]
    fn earliest_end_time_comes_first() {
        let now = test_now();
        let early = SignalKey::new(Kind::UserAction, 42, now, now);
        let late = SignalKey::new(Kind::UserAction, 42, now, now + TimeDelta::from_secs(20));
        assert!(compare_binary_keys(&early, &late).is_lt());
    }

    #[test]
    fn equal_keys_have_equal_binary_keys() {
        let now = test_now();
        let a = SignalKey::new(Kind::UserAction, 42, now, now);
        let b = SignalKey::new(Kind::UserAction, 42, now, now);
        assert!(compare_binary_keys(&a, &b).is_eq());
    }

    #[test]
    fn end_time_more_significant_than_start_time() {
        let now = test_now();
        let early_end = SignalKey::new(
            Kind::UserAction,
            42,
            now + TimeDelta::from_secs(20),
            now + TimeDelta::from_secs(20),
        );
        let early_start = SignalKey::new(
            Kind::UserAction,
            42,
            now + TimeDelta::from_secs(10),
            now + TimeDelta::from_secs(30),
        );
        assert!(compare_binary_keys(&early_end, &early_start).is_lt());
    }

    #[test]
    fn order_by_start_time_if_everything_else_is_equal() {
        let now = test_now();
        let early_start = SignalKey::new(Kind::UserAction, 42, now + TimeDelta::from_secs(10), now);
        let late_start = SignalKey::new(Kind::UserAction, 42, now + TimeDelta::from_secs(20), now);
        assert!(compare_binary_keys(&early_start, &late_start).is_lt());
    }

    #[test]
    fn different_name_hash_gives_different_key() {
        let now = test_now();
        let a = SignalKey::new(Kind::UserAction, 42, now, now);
        let b = SignalKey::new(Kind::UserAction, 84, now, now);
        assert!(!compare_binary_keys(&a, &b).is_eq());
    }

    #[test]
    fn different_kind_gives_different_key() {
        let now = test_now();
        let a = SignalKey::new(Kind::UserAction, 42, now, now);
        let b = SignalKey::new(Kind::HistogramValue, 42, now, now);
        assert!(!compare_binary_keys(&a, &b).is_eq());
    }

    #[test]
    fn test_key_debug_string_representation() {
        let now = test_now();
        let key = SignalKey::new(Kind::UserAction, 42, now, now + TimeDelta::from_secs(10));
        let expected = "{kind=1, name_hash=42, range_start=1970-01-01 08:00:00.000000 UTC, \
                        range_end=1970-01-01 08:00:10.000000 UTC}";
        assert_eq!(expected, key.to_debug_string());
        assert_eq!(expected, key.to_string());
    }
}
