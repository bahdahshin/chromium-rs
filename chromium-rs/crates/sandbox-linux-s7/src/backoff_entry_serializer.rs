// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/backoff_entry_serializer.h` and
//! `net/base/backoff_entry_serializer.cc`: the serialization of a
//! [`BackoffEntry`] into a list of values, so that it can be stored and read
//! back after a restart.
//!
//! The serialized list has four entries: the format version, the failure
//! count, the remaining backoff duration in microseconds as a string, and the
//! absolute release time in microseconds since the Windows epoch as a string.

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{List, Value};
use net_base_s3::backoff_entry::{BackoffEntry, Policy};

/// `kMaxFailureCount`: how many times `InformOfRequest` is called while a
/// deserialized entry is rebuilt. It is large enough that the computed backoff
/// duration can still saturate, for a multiply factor of at least 1.01.
const MAX_FAILURE_COUNT: i32 = 4389;

/// `net::SerializationFormatVersion`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SerializationFormatVersion {
    /// `kVersion1`: the backoff duration is a double, in seconds.
    Version1 = 1,
    /// `kVersion2`: the backoff duration is a string, in microseconds.
    Version2 = 2,
}

/// `BackoffDurationSafeToSerialize`: the duration is finite, and it can be
/// written as microseconds and read back without becoming infinite.
fn backoff_duration_safe_to_serialize(duration: TimeDelta) -> bool {
    !duration.is_infinite() && !TimeDelta::from_micros(duration.in_micros()).is_infinite()
}

/// Whether a wall-clock time is infinite (`base::Time::is_inf`).
fn time_is_inf(time: Time) -> bool {
    time.since_origin().is_infinite()
}

/// Whether a tick time is infinite (`base::TimeTicks::is_inf`).
fn ticks_is_inf(ticks: TimeTicks) -> bool {
    ticks.since_origin().is_infinite()
}

/// `BackoffEntrySerializer`: converts a [`BackoffEntry`] to and from a list of
/// values.
pub struct BackoffEntrySerializer;

impl BackoffEntrySerializer {
    /// `SerializeToList`: serializes the release time and the failure count of
    /// `entry` into a list that [`Self::deserialize_from_list`] can read back.
    /// It always uses the latest format version. The policy is not serialized,
    /// so the caller must pass the same policy when deserializing. `time_now`
    /// is the wall-clock time at which the entry is serialized.
    ///
    /// The release time is converted into an absolute time, so it keeps counting
    /// down while the device is off, and it depends on changes of the system
    /// clock. A release time that cannot be converted is written as zero.
    pub fn serialize_to_list(entry: &BackoffEntry<'_>, time_now: Time) -> List {
        let mut serialized = List::new();
        serialized.push(Value::Int(SerializationFormatVersion::Version2 as i32));
        serialized.push(Value::Int(entry.failure_count()));

        // The time of the tick clock starts at the origin. Both values are
        // converted to durations, so that the subtraction below saturates.
        let zero_ticks = TimeTicks::default();
        let release_time = entry.get_release_time() - zero_ticks;
        let ticks_now = entry.get_time_ticks_now() - zero_ticks;
        let mut backoff_duration = TimeDelta::default();
        if !release_time.is_infinite() && !ticks_now.is_infinite() {
            backoff_duration = release_time - ticks_now;
        }
        if !backoff_duration_safe_to_serialize(backoff_duration) {
            backoff_duration = TimeDelta::default();
        }

        let mut absolute_release_time = time_now + backoff_duration;
        // If the computed release time is infinite, the value is zero. The
        // deserializer picks that up.
        if time_is_inf(absolute_release_time) {
            absolute_release_time = Time::default();
        }

        // The remaining duration is stored with the absolute time. The duration
        // is used when the wall clock has been changed.
        serialized.push(Value::String(backoff_duration.in_micros().to_string()));
        serialized.push(Value::String(
            absolute_release_time.since_origin().in_micros().to_string(),
        ));
        serialized
    }

    /// `DeserializeFromList`: rebuilds an entry from a list written by
    /// [`Self::serialize_to_list`], of any format version. `policy` must be the
    /// policy of the serialized entry. `clock` may be `None` for the system
    /// clock. `time_now` is the wall-clock time at which the entry is read.
    ///
    /// Returns `None` if the list is not valid, or if the entry would have an
    /// infinite release time.
    pub fn deserialize_from_list<'a>(
        serialized: &List,
        policy: &'a Policy,
        clock: Option<&'a dyn Clock>,
        time_now: Time,
    ) -> Option<BackoffEntry<'a>> {
        let [version_value, failure_value, duration_value, release_value] = serialized.as_slice()
        else {
            return None;
        };

        let Value::Int(version_number) = *version_value else {
            return None;
        };
        let version = match version_number {
            1 => SerializationFormatVersion::Version1,
            2 => SerializationFormatVersion::Version2,
            _ => return None,
        };

        let Value::Int(failure_count) = *failure_value else {
            return None;
        };
        if failure_count < 0 {
            return None;
        }
        let failure_count = failure_count.min(MAX_FAILURE_COUNT);

        let original_backoff_duration = match version {
            SerializationFormatVersion::Version1 => {
                // Only a double is accepted here, not an int.
                let Value::Double(seconds) = *duration_value else {
                    return None;
                };
                TimeDelta::from_secs_f64(seconds)
            }
            SerializationFormatVersion::Version2 => {
                let Value::String(text) = duration_value else {
                    return None;
                };
                TimeDelta::from_micros(chromium_base::strings::string_to_int::<i64>(text)?)
            }
        };

        let Value::String(release_text) = release_value else {
            return None;
        };
        let absolute_release_time_us: i64 = chromium_base::strings::string_to_int(release_text)?;

        let mut entry = BackoffEntry::with_clock(policy, clock);
        for _ in 0..failure_count {
            entry.inform_of_request(false);
        }

        let absolute_release_time =
            Time::from_origin(TimeDelta::from_micros(absolute_release_time_us));

        let backoff_duration = if absolute_release_time == Time::default() {
            // The serializer uses zero when it cannot compute a finite release
            // time. The redundant original duration is used then.
            original_backoff_duration
        } else {
            // An infinite operand is refused, so that the subtraction below
            // saturates only for finite values.
            if time_is_inf(absolute_release_time) || time_is_inf(time_now) {
                return None;
            }

            let elapsed_backoff = absolute_release_time.since_origin() - time_now.since_origin();

            // If the wall clock was set back, the redundant original duration
            // keeps the duration from growing beyond what it was before.
            if elapsed_backoff > original_backoff_duration {
                original_backoff_duration
            } else {
                elapsed_backoff
            }
        };
        if !backoff_duration_safe_to_serialize(backoff_duration) {
            return None;
        }

        let release_time = entry.backoff_duration_to_release_time(backoff_duration);
        if ticks_is_inf(release_time) {
            return None;
        }
        entry.set_custom_release_time(release_time);

        Some(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// `TestTickClock`: a tick clock that moves only when it is set. The backoff
    /// entry reads only the ticks.
    struct TestTickClock {
        now_ticks: Cell<TimeTicks>,
    }

    impl TestTickClock {
        fn new() -> Self {
            Self {
                now_ticks: Cell::new(TimeTicks::default()),
            }
        }

        fn set_now(&self, now: TimeTicks) {
            self.now_ticks.set(now);
        }
    }

    impl Clock for TestTickClock {
        fn now(&self) -> Time {
            // The backoff entry does not read the wall clock.
            Time::default()
        }

        fn now_ticks(&self) -> TimeTicks {
            self.now_ticks.get()
        }
    }

    /// `kParseTime`: May 2015, a wall-clock time for the tests.
    fn parse_time() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_millis(1_430_907_555_111)
    }

    /// `base_policy`.
    fn base_policy() -> Policy {
        Policy {
            num_errors_to_ignore: 0,
            initial_delay_ms: 1000,
            multiply_factor: 2.0,
            jitter_factor: 0.0,
            maximum_backoff_ms: 20000,
            entry_lifetime_ms: 2000,
            always_use_initial_delay: false,
        }
    }

    /// The string of entry `index` of a serialized list.
    fn string_at(serialized: &List, index: usize) -> String {
        match &serialized[index] {
            Value::String(text) => text.clone(),
            _ => panic!("entry {index} is not a string"),
        }
    }

    const ZERO_TICKS: TimeTicks = TimeTicks::from_origin(TimeDelta::ZERO);

    fn ticks(micros: i64) -> TimeTicks {
        ZERO_TICKS + TimeDelta::from_micros(micros)
    }

    #[test]
    fn special_cases_of_backoff_duration() {
        let policy = base_policy();
        let min = TimeTicks::from_origin(TimeDelta::MIN);
        let max = TimeTicks::MAX;

        struct TestCase {
            release_time: TimeTicks,
            timeticks_now: TimeTicks,
            expected_backoff_duration: TimeDelta,
        }
        let zero = TimeDelta::ZERO;
        let test_cases = [
            // Non-overflowing subtraction works as expected.
            TestCase {
                release_time: ticks(100),
                timeticks_now: ticks(75),
                expected_backoff_duration: TimeDelta::from_micros(25),
            },
            TestCase {
                release_time: ticks(25),
                timeticks_now: ticks(100),
                expected_backoff_duration: TimeDelta::from_micros(-75),
            },
            // Defaults to zero when one of the operands is +/- infinity.
            TestCase {
                release_time: min,
                timeticks_now: ZERO_TICKS,
                expected_backoff_duration: zero,
            },
            TestCase {
                release_time: max,
                timeticks_now: ZERO_TICKS,
                expected_backoff_duration: zero,
            },
            TestCase {
                release_time: ZERO_TICKS,
                timeticks_now: min,
                expected_backoff_duration: zero,
            },
            TestCase {
                release_time: ZERO_TICKS,
                timeticks_now: max,
                expected_backoff_duration: zero,
            },
            // Defaults to zero when both of the operands are +/- infinity.
            TestCase {
                release_time: min,
                timeticks_now: min,
                expected_backoff_duration: zero,
            },
            TestCase {
                release_time: min,
                timeticks_now: max,
                expected_backoff_duration: zero,
            },
            TestCase {
                release_time: max,
                timeticks_now: min,
                expected_backoff_duration: zero,
            },
            TestCase {
                release_time: max,
                timeticks_now: max,
                expected_backoff_duration: zero,
            },
            // Defaults to zero when the subtraction overflows, even when neither
            // operand is infinity.
            TestCase {
                release_time: max - TimeDelta::from_micros(1),
                timeticks_now: ticks(-1),
                expected_backoff_duration: zero,
            },
        ];

        for (test_index, test_case) in test_cases.iter().enumerate() {
            let original_time = parse_time();
            let original_ticks = TestTickClock::new();
            original_ticks.set_now(test_case.timeticks_now);
            let mut original = BackoffEntry::with_clock(&policy, Some(&original_ticks));
            // Set the custom release time.
            original.set_custom_release_time(test_case.release_time);
            let serialized = BackoffEntrySerializer::serialize_to_list(&original, original_time);

            // Check that the serialized backoff duration matches the expectation.
            let serialized_backoff_duration_string = string_at(&serialized, 2);
            let serialized_backoff_duration_us: i64 =
                chromium_base::strings::string_to_int(&serialized_backoff_duration_string)
                    .unwrap_or_else(|| panic!("case {test_index}: not an integer"));

            let serialized_backoff_duration =
                TimeDelta::from_micros(serialized_backoff_duration_us);
            assert_eq!(
                serialized_backoff_duration, test_case.expected_backoff_duration,
                "Running test case #{test_index}"
            );
        }
    }

    // This test verifies that BackoffEntrySerializer::SerializeToList will not
    // serialize an infinite release time.
    //
    // In pseudocode, this is how absolute_release_time is computed:
    //   backoff_duration = release_time - now;
    //   absolute_release_time = backoff_duration + original_time;
    //
    // This test induces backoff_duration to be a nonzero duration and directly sets
    // original_time as a large value, such that their addition will overflow.
    #[test]
    fn serialize_finite_release_time() {
        let policy = base_policy();
        let release_time = ticks(5);
        let original_time = Time::MAX - TimeDelta::from_micros(4);

        let original_ticks = TestTickClock::new();
        original_ticks.set_now(TimeTicks::default());
        let mut original = BackoffEntry::with_clock(&policy, Some(&original_ticks));
        original.set_custom_release_time(release_time);
        let serialized = BackoffEntrySerializer::serialize_to_list(&original, original_time);

        // Check the string-formatted release time.
        assert_eq!(string_at(&serialized, 3), "0");

        // `DeserializeFromList` notices this zero-valued release time and does
        // not take it at face value.
        let deserialized = BackoffEntrySerializer::deserialize_from_list(
            &serialized,
            &policy,
            Some(&original_ticks),
            parse_time(),
        );
        let deserialized = deserialized.expect("deserialized");
        assert_eq!(original.get_release_time(), deserialized.get_release_time());
    }

    #[test]
    fn serialize_no_failures() {
        let policy = base_policy();
        let original_time = parse_time();
        let original_ticks = TestTickClock::new();
        original_ticks.set_now(ticks(1_000_000_000));
        let original = BackoffEntry::with_clock(&policy, Some(&original_ticks));
        let serialized = BackoffEntrySerializer::serialize_to_list(&original, original_time);

        let deserialized = BackoffEntrySerializer::deserialize_from_list(
            &serialized,
            &policy,
            Some(&original_ticks),
            original_time,
        );
        let deserialized = deserialized.expect("deserialized");
        assert_eq!(original.failure_count(), deserialized.failure_count());
        assert_eq!(original.get_release_time(), deserialized.get_release_time());
    }

    // Test that deserialization fails instead of producing an entry with an
    // infinite release time. (Regression test for https://crbug.com/1293904)
    #[test]
    fn deserialize_never_infinite_release_time() {
        let policy = base_policy();
        let serialized = vec![
            Value::Int(2),
            Value::Int(2),
            Value::String("-9223372036854775807".to_string()),
            Value::String("2".to_string()),
        ];

        let original_ticks = TestTickClock::new();
        original_ticks.set_now(ticks(-1));

        let time_now = Time::from_origin(TimeDelta::from_micros(-1));

        let entry = BackoffEntrySerializer::deserialize_from_list(
            &serialized,
            &policy,
            Some(&original_ticks),
            time_now,
        );
        assert!(entry.is_none());
    }

    #[test]
    fn serialize_time_offsets() {
        let policy = base_policy();
        let original_time = parse_time();
        let original_ticks = TestTickClock::new();
        let mut original = BackoffEntry::with_clock(&policy, Some(&original_ticks));
        // 2 errors.
        original.inform_of_request(false);
        original.inform_of_request(false);
        let serialized = BackoffEntrySerializer::serialize_to_list(&original, original_time);

        {
            // Immediate deserialization round-trips.
            let deserialized = BackoffEntrySerializer::deserialize_from_list(
                &serialized,
                &policy,
                Some(&original_ticks),
                original_time,
            );
            let deserialized = deserialized.expect("deserialized");
            assert_eq!(original.failure_count(), deserialized.failure_count());
            assert_eq!(original.get_release_time(), deserialized.get_release_time());
        }

        {
            // Deserialization when the wall clock has advanced but the ticks have
            // not (for example, the device was rebooted).
            let later_time = original_time + TimeDelta::from_days(1);
            let deserialized = BackoffEntrySerializer::deserialize_from_list(
                &serialized,
                &policy,
                Some(&original_ticks),
                later_time,
            );
            let deserialized = deserialized.expect("deserialized");
            assert_eq!(original.failure_count(), deserialized.failure_count());
            // Remaining backoff duration continues decreasing while device is off.
            // Since the ticks have not advanced, the absolute release time ticks
            // decrease accordingly.
            assert!(original.get_time_until_release() > deserialized.get_time_until_release());
            assert_eq!(
                original.get_release_time() - TimeDelta::from_days(1),
                deserialized.get_release_time()
            );
        }

        {
            // Deserialization when the ticks have advanced but the wall clock has
            // not (for example, it is an hour later, but a DST change cancelled that
            // out).
            let later_ticks = TestTickClock::new();
            later_ticks.set_now(TimeTicks::default() + TimeDelta::from_days(1));
            let deserialized = BackoffEntrySerializer::deserialize_from_list(
                &serialized,
                &policy,
                Some(&later_ticks),
                original_time,
            );
            let deserialized = deserialized.expect("deserialized");
            assert_eq!(original.failure_count(), deserialized.failure_count());
            // According to the wall clock, no time has passed. So remaining backoff
            // duration is preserved, hence the absolute release time ticks increases.
            assert_eq!(
                original.get_time_until_release(),
                deserialized.get_time_until_release()
            );
            assert_eq!(
                original.get_release_time() + TimeDelta::from_days(1),
                deserialized.get_release_time()
            );
        }

        {
            // Deserialization when both the wall clock and the ticks have advanced.
            let later_ticks = TestTickClock::new();
            later_ticks.set_now(TimeTicks::default() + TimeDelta::from_days(1));
            let later_time = original_time + TimeDelta::from_days(1);
            let deserialized = BackoffEntrySerializer::deserialize_from_list(
                &serialized,
                &policy,
                Some(&later_ticks),
                later_time,
            );
            let deserialized = deserialized.expect("deserialized");
            assert_eq!(original.failure_count(), deserialized.failure_count());
            // Both have advanced by the same amount, so the absolute release time
            // ticks are preserved. The remaining duration has decreased.
            assert!(original.get_time_until_release() > deserialized.get_time_until_release());
            assert_eq!(original.get_release_time(), deserialized.get_release_time());
        }

        {
            // Deserialization when the wall clock has gone backwards but the ticks
            // have not (for example, the system clock was fast, and it was fixed).
            assert!(TimeDelta::from_secs(1) < original.get_time_until_release());
            let earlier_time = original_time - TimeDelta::from_secs(1);
            let deserialized = BackoffEntrySerializer::deserialize_from_list(
                &serialized,
                &policy,
                Some(&original_ticks),
                earlier_time,
            );
            let deserialized = deserialized.expect("deserialized");
            assert_eq!(original.failure_count(), deserialized.failure_count());
            // The remaining backoff duration is preserved, because the serialized
            // duration bounds it.
            assert_eq!(
                original.get_time_until_release(),
                deserialized.get_time_until_release()
            );
            // The ticks have not changed, so the release times are equal too.
            assert_eq!(original.get_release_time(), deserialized.get_release_time());
        }
    }

    #[test]
    fn deserialize_unknown_version() {
        let policy = base_policy();
        let serialized = vec![
            Value::Int(0),                     // Format version that never existed.
            Value::Int(0),                     // Failure count.
            Value::Double(2.0),                // Backoff duration.
            Value::String("1234".to_string()), // Absolute release time.
        ];

        let deserialized =
            BackoffEntrySerializer::deserialize_from_list(&serialized, &policy, None, parse_time());
        assert!(deserialized.is_none());
    }

    #[test]
    fn deserialize_version1() {
        let policy = base_policy();
        let serialized = vec![
            Value::Int(SerializationFormatVersion::Version1 as i32),
            Value::Int(0),                     // Failure count.
            Value::Double(2.0),                // Backoff duration in seconds as double.
            Value::String("1234".to_string()), // Absolute release time.
        ];

        let deserialized =
            BackoffEntrySerializer::deserialize_from_list(&serialized, &policy, None, parse_time());
        assert!(deserialized.is_some());
    }

    #[test]
    fn deserialize_version2() {
        let policy = base_policy();
        let serialized = vec![
            Value::Int(SerializationFormatVersion::Version2 as i32),
            Value::Int(0),                     // Failure count.
            Value::String("2000".to_string()), // Backoff duration.
            Value::String("1234".to_string()), // Absolute release time.
        ];

        let deserialized =
            BackoffEntrySerializer::deserialize_from_list(&serialized, &policy, None, parse_time());
        assert!(deserialized.is_some());
    }

    #[test]
    fn deserialize_version2_negative_duration() {
        let policy = base_policy();
        let serialized = vec![
            Value::Int(SerializationFormatVersion::Version2 as i32),
            Value::Int(0),                      // Failure count.
            Value::String("-2000".to_string()), // Backoff duration.
            Value::String("1234".to_string()),  // Absolute release time.
        ];

        let deserialized =
            BackoffEntrySerializer::deserialize_from_list(&serialized, &policy, None, parse_time());
        assert!(deserialized.is_some());
    }

    #[test]
    fn deserialize_version1_wrong_duration_type() {
        let policy = base_policy();
        let serialized = vec![
            Value::Int(SerializationFormatVersion::Version1 as i32),
            Value::Int(0),                     // Failure count.
            Value::String("2000".to_string()), // Backoff duration in seconds as double.
            Value::String("1234".to_string()), // Absolute release time.
        ];

        let deserialized =
            BackoffEntrySerializer::deserialize_from_list(&serialized, &policy, None, parse_time());
        assert!(deserialized.is_none());
    }

    #[test]
    fn deserialize_version2_wrong_duration_type() {
        let policy = base_policy();
        let serialized = vec![
            Value::Int(SerializationFormatVersion::Version2 as i32),
            Value::Int(0),                     // Failure count.
            Value::Double(2.0),                // Backoff duration.
            Value::String("1234".to_string()), // Absolute release time.
        ];

        let deserialized =
            BackoffEntrySerializer::deserialize_from_list(&serialized, &policy, None, parse_time());
        assert!(deserialized.is_none());
    }
}
