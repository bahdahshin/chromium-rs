// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_timestamp_helper_unittest.cc`.

use super::*;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;

const K48KHZ: f64 = 48000.0;
const DEFAULT_SAMPLE_RATE: i32 = 44100;

/// The C++ `AudioTimestampHelperTest` fixture.
struct Fixture {
    helper: AudioTimestampHelper,
}

impl Fixture {
    fn new() -> Self {
        let mut helper = AudioTimestampHelper::new(DEFAULT_SAMPLE_RATE);
        assert!(helper.base_timestamp().is_none());
        helper.set_base_timestamp(TimeDelta::default());
        Self { helper }
    }

    // Adds frames to the helper and returns the current timestamp in
    // microseconds.
    fn add_frames(&mut self, frames: i32) -> i64 {
        self.helper.add_frames(frames);
        self.helper.get_timestamp().in_micros()
    }

    fn frames_to_target(&self, target_in_microseconds: i64) -> i64 {
        self.helper
            .get_frames_to_target(TimeDelta::from_micros(target_in_microseconds))
    }

    fn test_get_frames_to_target_range(&self, frame_count: i64, start: i64, end: i64) {
        for i in start..=end {
            assert_eq!(
                frame_count,
                self.frames_to_target(i),
                " Failure for timestamp {i} us."
            );
        }
    }
}

#[test]
fn frames_to_time() {
    // Negative value.
    assert_eq!(
        TimeDelta::from_secs(-1),
        AudioTimestampHelper::frames_to_time(-48000, K48KHZ)
    );
    // Zero.
    assert_eq!(
        TimeDelta::from_micros(0),
        AudioTimestampHelper::frames_to_time(0, K48KHZ)
    );
    // One frame.
    assert_eq!(
        TimeDelta::from_micros(20),
        AudioTimestampHelper::frames_to_time(1, K48KHZ)
    );
    // Exact value with maximum precision of TimeDelta.
    assert_eq!(
        TimeDelta::from_micros(15625),
        AudioTimestampHelper::frames_to_time(750, K48KHZ)
    );
    // One second.
    assert_eq!(
        TimeDelta::from_secs(1),
        AudioTimestampHelper::frames_to_time(48000, K48KHZ)
    );
    // Argument and return value exceeding 32 bits.
    assert_eq!(
        TimeDelta::from_secs(1000000),
        AudioTimestampHelper::frames_to_time(48000000000, K48KHZ)
    );
    // Floating point sample rate (double / float).
    assert_eq!(
        TimeDelta::from_secs(1),
        AudioTimestampHelper::frames_to_time(44100, 44100.0)
    );
    assert_eq!(
        TimeDelta::from_secs(1),
        AudioTimestampHelper::frames_to_time(44100, f64::from(44100.0f32))
    );
}

#[test]
fn time_to_frames() {
    // Negative value.
    assert_eq!(
        -48000,
        AudioTimestampHelper::time_to_frames(TimeDelta::from_secs(-1), K48KHZ)
    );
    // Zero.
    assert_eq!(
        0,
        AudioTimestampHelper::time_to_frames(TimeDelta::from_micros(0), K48KHZ)
    );
    // Duration of each frame is 20.833 microseconds. The result is rounded to
    // integral.
    assert_eq!(
        0,
        AudioTimestampHelper::time_to_frames(TimeDelta::from_micros(10), K48KHZ)
    );
    assert_eq!(
        1,
        AudioTimestampHelper::time_to_frames(TimeDelta::from_micros(20), K48KHZ)
    );
    assert_eq!(
        1,
        AudioTimestampHelper::time_to_frames(TimeDelta::from_micros(21), K48KHZ)
    );
    // Exact value with maximum precision of TimeDelta.
    assert_eq!(
        750,
        AudioTimestampHelper::time_to_frames(TimeDelta::from_micros(15625), K48KHZ)
    );
    // One second.
    assert_eq!(
        48000,
        AudioTimestampHelper::time_to_frames(TimeDelta::from_secs(1), K48KHZ)
    );
    // Argument and return value exceeding 32 bits.
    assert_eq!(
        48000000000,
        AudioTimestampHelper::time_to_frames(TimeDelta::from_secs(1000000), K48KHZ)
    );
    // Floating point sample rate (double / float).
    assert_eq!(
        44100,
        AudioTimestampHelper::time_to_frames(TimeDelta::from_secs(1), 44100.0)
    );
    assert_eq!(
        44100,
        AudioTimestampHelper::time_to_frames(TimeDelta::from_secs(1), f64::from(44100.0f32))
    );
}

#[test]
fn basic() {
    let mut f = Fixture::new();
    assert_eq!(0, f.helper.frame_count());
    assert_eq!(0, f.helper.get_timestamp().in_micros());

    // Verify that the output timestamp is always rounded down to the nearest
    // microsecond. 1 frame @ 44100 is ~22.67573 microseconds, which is why the
    // timestamp sometimes increments by 23 microseconds and other times it
    // increments by 22 microseconds.
    assert_eq!(0, f.add_frames(0));
    assert_eq!(22, f.add_frames(1));
    assert_eq!(45, f.add_frames(1));
    assert_eq!(68, f.add_frames(1));
    assert_eq!(90, f.add_frames(1));
    assert_eq!(113, f.add_frames(1));

    // Verify that adding frames one frame at a time matches the timestamp
    // returned if the same number of frames are added all at once.
    let timestamp_1 = f.helper.get_timestamp();
    f.helper.set_base_timestamp(NO_TIMESTAMP);
    assert!(f.helper.base_timestamp().is_some());
    assert_eq!(Some(NO_TIMESTAMP), f.helper.base_timestamp());
    f.helper.set_base_timestamp(TimeDelta::default());
    assert!(f.helper.base_timestamp().is_some());
    assert_eq!(0, f.helper.get_timestamp().in_micros());

    f.helper.add_frames(5);
    assert_eq!(113, f.helper.get_timestamp().in_micros());
    assert_eq!(timestamp_1, f.helper.get_timestamp());

    f.helper.reset();
    assert!(f.helper.base_timestamp().is_none());
    assert_eq!(0, f.helper.frame_count());
}

#[test]
fn get_duration() {
    let mut f = Fixture::new();
    f.helper.set_base_timestamp(TimeDelta::from_micros(100));

    let frame_count = 5;
    let expected_durations: [i64; 6] = [113, 113, 114, 113, 113, 114];
    for expected in expected_durations {
        let duration = f.helper.get_frame_duration(frame_count);
        assert_eq!(expected, duration.in_micros());

        let timestamp_1 = f.helper.get_timestamp() + duration;
        f.helper.add_frames(frame_count);
        let timestamp_2 = f.helper.get_timestamp();
        assert!(timestamp_1 == timestamp_2);
    }
}

#[test]
fn get_frames_to_target() {
    let mut f = Fixture::new();
    // Verify GetFramesToTarget() rounding behavior.
    // 1 frame @ 44100 is ~22.67573 microseconds,

    // Test values less than half of the frame duration.
    f.test_get_frames_to_target_range(0, 0, 11);

    // Test values between half the frame duration & the full frame duration.
    f.test_get_frames_to_target_range(1, 12, 22);

    // Verify that the same number of frames is returned up to the next half a
    // frame.
    f.test_get_frames_to_target_range(1, 23, 34);

    // Verify the next 3 ranges.
    f.test_get_frames_to_target_range(2, 35, 56);
    f.test_get_frames_to_target_range(3, 57, 79);
    f.test_get_frames_to_target_range(4, 80, 102);
    f.test_get_frames_to_target_range(5, 103, 124);

    // Add frames to the helper so negative frame counts can be tested.
    f.helper.add_frames(5);

    // Note: The timestamp ranges must match the positive values tested above to
    // verify that the code is rounding properly.
    f.test_get_frames_to_target_range(0, 103, 124);
    f.test_get_frames_to_target_range(-1, 80, 102);
    f.test_get_frames_to_target_range(-2, 57, 79);
    f.test_get_frames_to_target_range(-3, 35, 56);
    f.test_get_frames_to_target_range(-4, 12, 34);
    f.test_get_frames_to_target_range(-5, 0, 11);
}
