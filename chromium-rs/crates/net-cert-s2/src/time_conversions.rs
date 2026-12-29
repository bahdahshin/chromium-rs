// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/time_conversions.h` and `net/cert/time_conversions.cc`.
//!
//! The calendar rules of GeneralizedTime are in BoringSSL's `pki` library,
//! which this crate does not depend on. So the two calls to it are the trait
//! [`DerTimeCodec`], which the caller supplies. The logic around them is here.
//! The calendar cases of the C++ unit tests check that codec, so they are not
//! ported (see the crate documentation). The tests here check only the glue.

use chromium_base::time::{Time, TimeDelta};

/// A GeneralizedTime value, `bssl::der::GeneralizedTime`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GeneralizedTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hours: u8,
    pub minutes: u8,
    pub seconds: u8,
}

/// The two calls to BoringSSL's `pki` library that this file makes.
pub trait DerTimeCodec {
    /// `bssl::der::EncodePosixTimeAsGeneralizedTime`. `None` if the time cannot
    /// be encoded.
    fn encode_posix_time_as_generalized_time(&self, posix_seconds: i64) -> Option<GeneralizedTime>;

    /// `bssl::der::GeneralizedTimeToPosixTime`. `None` if the value is not a
    /// valid time.
    fn generalized_time_to_posix_time(&self, generalized: &GeneralizedTime) -> Option<i64>;
}

/// Encodes `time` as GeneralizedTime, `EncodeTimeAsGeneralizedTime`. The time
/// is rounded down to whole seconds since the Unix epoch.
pub fn encode_time_as_generalized_time(
    codec: &dyn DerTimeCodec,
    time: Time,
) -> Option<GeneralizedTime> {
    let posix_seconds = (time - Time::UNIX_EPOCH).in_secs_floored();
    codec.encode_posix_time_as_generalized_time(posix_seconds)
}

/// Reads a GeneralizedTime as a `Time`, `GeneralizedTimeToTime`.
pub fn generalized_time_to_time(
    codec: &dyn DerTimeCodec,
    generalized: &GeneralizedTime,
) -> Option<Time> {
    let posix_time = codec.generalized_time_to_posix_time(generalized)?;
    // base::Seconds clamps a value that is too large, and the addition to the
    // epoch saturates, so the result is an infinite time and not a failure.
    Some(Time::UNIX_EPOCH + TimeDelta::from_secs(posix_time))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A codec that only knows the epoch and the seconds after it, so that the
    /// logic of this file can be checked. It is not a calendar.
    struct SecondsOnly;

    impl DerTimeCodec for SecondsOnly {
        fn encode_posix_time_as_generalized_time(
            &self,
            posix_seconds: i64,
        ) -> Option<GeneralizedTime> {
            if posix_seconds == 0 {
                Some(GeneralizedTime {
                    year: 1970,
                    month: 1,
                    day: 1,
                    ..GeneralizedTime::default()
                })
            } else {
                None
            }
        }

        fn generalized_time_to_posix_time(&self, generalized: &GeneralizedTime) -> Option<i64> {
            if generalized.year == 1970 && generalized.month == 1 && generalized.day == 1 {
                Some(0)
            } else {
                None
            }
        }
    }

    #[test]
    fn epoch_round_trip() {
        let time = Time::UNIX_EPOCH;
        let encoded = encode_time_as_generalized_time(&SecondsOnly, time);
        assert_eq!(encoded.map(|g| g.year), Some(1970));
        let back = generalized_time_to_time(&SecondsOnly, &encoded.unwrap_or_default());
        assert_eq!(back, Some(Time::UNIX_EPOCH));
    }

    /// Records the seconds that it is asked to encode, and encodes nothing.
    struct Record<'a>(&'a std::cell::Cell<Option<i64>>);

    impl DerTimeCodec for Record<'_> {
        fn encode_posix_time_as_generalized_time(&self, s: i64) -> Option<GeneralizedTime> {
            self.0.set(Some(s));
            None
        }

        fn generalized_time_to_posix_time(&self, _: &GeneralizedTime) -> Option<i64> {
            None
        }
    }

    #[test]
    fn fraction_of_a_second_is_dropped() {
        // 0.9 seconds before the epoch rounds down to -1 second.
        let time = Time::UNIX_EPOCH - TimeDelta::from_millis(900);
        let cell = std::cell::Cell::new(None);
        assert_eq!(encode_time_as_generalized_time(&Record(&cell), time), None);
        assert_eq!(cell.get(), Some(-1));
    }

    #[test]
    fn failed_parse_is_none() {
        let bad = GeneralizedTime {
            year: 2000,
            ..GeneralizedTime::default()
        };
        assert_eq!(generalized_time_to_time(&SecondsOnly, &bad), None);
    }

    #[test]
    fn huge_posix_time_saturates() {
        struct Huge;
        impl DerTimeCodec for Huge {
            fn encode_posix_time_as_generalized_time(&self, _: i64) -> Option<GeneralizedTime> {
                None
            }
            fn generalized_time_to_posix_time(&self, _: &GeneralizedTime) -> Option<i64> {
                Some(i64::MAX)
            }
        }
        // The C++ base::Seconds clamps, so the result is the largest time and
        // the call still succeeds.
        assert_eq!(
            generalized_time_to_time(&Huge, &GeneralizedTime::default()),
            Some(Time::UNIX_EPOCH + TimeDelta::MAX)
        );
    }

    #[test]
    fn extreme_times_pass_infinite_seconds_to_the_codec() {
        // Time::Max and Time::Min are infinite, and InSecondsFloored keeps
        // them at the limits of int64, so the codec gets those values.
        let cell = std::cell::Cell::new(None);
        assert_eq!(
            encode_time_as_generalized_time(&Record(&cell), Time::MAX),
            None
        );
        assert_eq!(cell.get(), Some(i64::MAX));
        assert_eq!(
            encode_time_as_generalized_time(&Record(&cell), Time::from_origin(TimeDelta::MIN)),
            None
        );
        assert_eq!(cell.get(), Some(i64::MIN));
    }
}
