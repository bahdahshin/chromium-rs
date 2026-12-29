// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use chromium_base::time::TimeDelta;
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::timestamp_constants::{INFINITE_DURATION, NO_TIMESTAMP};
use media_base_s3::audio_buffer::AudioBuffer;
use media_base_s5::audio_timestamp_helper::AudioTimestampHelper;

use super::{AudioDiscardHelper, TimeInfo, TimeInfoQueue};
use crate::test_helpers::make_mono_float_audio_buffer;
use crate::time_util::{clamp_round_to_usize, microseconds, milliseconds, seconds, FINITE_MAX};

const DATA_STEP: f32 = 0.01;
const SAMPLE_RATE: i32 = 48000;

/// `gtest` `ASSERT_FLOAT_EQ`: equal within four units in the last place.
fn assert_float_eq(expected: f32, actual: f32) {
    let scale = expected.abs().max(actual.abs()).max(f32::MIN_POSITIVE);
    assert!(
        (expected - actual).abs() <= 4.0 * f32::EPSILON * scale,
        "expected {expected}, got {actual}"
    );
}

/// `gtest` `ASSERT_NEAR`.
fn assert_near(expected: f32, actual: f32, tolerance: f32) {
    assert!(
        (expected - actual).abs() <= tolerance,
        "expected {expected} within {tolerance} of {actual}"
    );
}

/// `base::TimeDelta` times a rational `num / den`, truncated in microseconds
/// the way the C++ integer arithmetic on `TimeDelta` does.
fn scale(delta: TimeDelta, num: i64, den: i64) -> TimeDelta {
    microseconds(delta.in_micros() * num / den)
}

fn create_time_info(timestamp: TimeDelta, duration: TimeDelta) -> TimeInfo {
    TimeInfo {
        timestamp,
        duration,
        discard_padding: None,
    }
}

fn create_decoded_buffer(frames: i32) -> AudioBuffer {
    make_mono_float_audio_buffer(SAMPLE_RATE, 0.0, DATA_STEP, frames, NO_TIMESTAMP)
}

fn extract_decoded_data(buffer: &AudioBuffer, index: i32) -> f32 {
    // This is really inefficient, but we can't access the raw AudioBuffer if
    // any start trimming has been applied.
    let mut temp_bus = AudioBus::create(buffer.channel_count(), 1);
    buffer.read_frames(1, index, 0, &mut temp_bus);
    temp_bus.channel(0)[0] * f32::from(u16::MAX)
}

fn frames_to_time(frames: i32) -> TimeDelta {
    AudioTimestampHelper::frames_to_time(i64::from(frames), f64::from(SAMPLE_RATE))
}

/// The C++ `FramesToTime` helper of the test.
fn frames_time(frames: i32) -> TimeDelta {
    frames_to_time(frames)
}

/// The C++ `Process()` helper: returns the decoded buffer if it survives.
fn process(
    discard_helper: &mut AudioDiscardHelper,
    timestamp: TimeDelta,
    frames: i32,
    front_discard: i32,
    end_discard: i32,
) -> Option<AudioBuffer> {
    let mut time_info = create_time_info(timestamp, frames_time(frames));
    time_info.discard_padding = Some((frames_time(front_discard), frames_time(end_discard)));
    let mut decoded_buffer = create_decoded_buffer(frames);
    if discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)) {
        Some(decoded_buffer)
    } else {
        None
    }
}

/// The C++ `PrimeDecoderDelay()` helper.
fn prime_decoder_delay(
    discard_helper: &mut AudioDiscardHelper,
    decoder_delay: i32,
    frames: i32,
) -> TimeDelta {
    discard_helper.reset(decoder_delay as usize);
    let decoded_buffer = process(discard_helper, TimeDelta::ZERO, frames, 0, 0);
    let Some(decoded_buffer) = decoded_buffer else {
        panic!("priming buffer was discarded");
    };
    assert_eq!(frames - decoder_delay, decoded_buffer.frame_count());
    frames_time(frames)
}

#[test]
fn time_delta_to_frames() {
    let discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, false);

    assert_eq!(0, discard_helper.time_delta_to_frames(TimeDelta::ZERO));
    assert_eq!(
        (SAMPLE_RATE / 100) as usize,
        discard_helper.time_delta_to_frames(milliseconds(10))
    );

    // Ensure partial frames are rounded down correctly. The equation below
    // calculates a frame count with a fractional part < 0.5.
    let small_remainder =
        (1_000_000.0_f64 * (f64::from(SAMPLE_RATE) - 0.9) / f64::from(SAMPLE_RATE)) as i64;
    assert_eq!(
        (SAMPLE_RATE - 1) as usize,
        discard_helper.time_delta_to_frames(microseconds(small_remainder))
    );

    // Ditto, but rounded up using a fractional part > 0.5.
    let large_remainder =
        (1_000_000.0_f64 * (f64::from(SAMPLE_RATE) - 0.4) / f64::from(SAMPLE_RATE)) as i64;
    assert_eq!(
        SAMPLE_RATE as usize,
        discard_helper.time_delta_to_frames(microseconds(large_remainder))
    );

    // Values overflowing `size_t` clamp cleanly rather than triggering UB.
    assert_eq!(
        usize::MAX,
        discard_helper.time_delta_to_frames(INFINITE_DURATION)
    );
    assert_eq!(
        clamp_round_to_usize(FINITE_MAX.in_secs_f64() * f64::from(SAMPLE_RATE)),
        discard_helper.time_delta_to_frames(FINITE_MAX)
    );
}

#[test]
fn basic_process_buffers() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, false);
    assert!(!discard_helper.initialized());

    let timestamp = TimeDelta::ZERO;

    // Use an estimated duration which doesn't match the number of decoded
    // frames to ensure the helper is correctly setting durations based on
    // output frames.
    let estimated_duration = milliseconds(9);
    let actual_duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(actual_duration) as i32;

    let time_info = create_time_info(timestamp, estimated_duration);
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    // Verify the basic case where nothing is discarded.
    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());
    assert_eq!(timestamp, decoded_buffer.timestamp());
    assert_eq!(actual_duration, decoded_buffer.duration());
    assert_eq!(test_frames, decoded_buffer.frame_count());

    // Verify a Reset() takes us back to an uninitialized state.
    discard_helper.reset(0);
    assert!(!discard_helper.initialized());

    // Verify a NULL output buffer returns false.
    assert!(!discard_helper.process_buffers(&time_info, None));
}

#[test]
fn negative_timestamp_preserved() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, false);
    assert!(!discard_helper.initialized());

    let timestamp = -seconds(1);
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;

    let time_info = create_time_info(timestamp, duration);
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    // Verify the basic case where nothing is discarded.
    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());
    assert_eq!(timestamp, decoded_buffer.timestamp());
    assert_eq!(duration, decoded_buffer.duration());
    assert_eq!(test_frames, decoded_buffer.frame_count());
}

#[test]
fn process_buffers_with_initial_discard() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, false);
    assert!(!discard_helper.initialized());

    let timestamp = TimeDelta::ZERO;
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;

    // Tell the helper we want to discard half of the initial frames.
    let discard_frames = test_frames / 2;
    discard_helper.reset(discard_frames as usize);

    let time_info = create_time_info(timestamp, duration);
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    // Verify half the frames end up discarded.
    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());
    assert_eq!(timestamp, decoded_buffer.timestamp());
    assert_eq!(scale(duration, 1, 2), decoded_buffer.duration());
    assert_eq!(discard_frames, decoded_buffer.frame_count());
    assert_float_eq(
        discard_frames as f32 * DATA_STEP,
        extract_decoded_data(&decoded_buffer, 0),
    );
}

#[test]
fn process_buffers_with_large_initial_discard() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, false);
    assert!(!discard_helper.initialized());

    let timestamp = TimeDelta::ZERO;
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;

    // Tell the helper we want to discard 1.5 buffers worth of frames.
    discard_helper.reset((f64::from(test_frames) * 1.5) as usize);

    let mut time_info = create_time_info(timestamp, duration);
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    // The first call should fail since no output buffer remains.
    assert!(!discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());

    // Generate another set of buffers and expect half the output frames.
    time_info = create_time_info(timestamp + duration, duration);
    decoded_buffer = create_decoded_buffer(test_frames);
    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));

    // The timestamp should match that of the initial buffer.
    let discard_frames = test_frames / 2;
    assert_eq!(timestamp, decoded_buffer.timestamp());
    assert_eq!(scale(duration, 1, 2), decoded_buffer.duration());
    assert_eq!(discard_frames, decoded_buffer.frame_count());
    assert_float_eq(
        discard_frames as f32 * DATA_STEP,
        extract_decoded_data(&decoded_buffer, 0),
    );
}

#[test]
fn allow_non_monotonic_timestamps() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, false);
    assert!(!discard_helper.initialized());

    let timestamp = TimeDelta::ZERO;
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;

    let time_info = create_time_info(timestamp, duration);
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());
    assert_eq!(timestamp, decoded_buffer.timestamp());
    assert_eq!(duration, decoded_buffer.duration());
    assert_eq!(test_frames, decoded_buffer.frame_count());

    // Process the same input buffer again to ensure input timestamps which go
    // backwards in time are not errors.
    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert_eq!(timestamp + duration, decoded_buffer.timestamp());
    assert_eq!(duration, decoded_buffer.duration());
    assert_eq!(test_frames, decoded_buffer.frame_count());
}

#[test]
fn discard_end_padding() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, false);
    assert!(!discard_helper.initialized());

    let timestamp = TimeDelta::ZERO;
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;

    let mut time_info = create_time_info(timestamp, duration);
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    // Set a discard padding equivalent to half the buffer.
    time_info.discard_padding = Some((TimeDelta::ZERO, scale(duration, 1, 2)));

    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());
    assert_eq!(timestamp, decoded_buffer.timestamp());
    assert_eq!(scale(duration, 1, 2), decoded_buffer.duration());
    assert_eq!(test_frames / 2, decoded_buffer.frame_count());
}

#[test]
fn bad_discard_end_padding() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, false);
    assert!(!discard_helper.initialized());

    let timestamp = TimeDelta::ZERO;
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;

    let mut time_info = create_time_info(timestamp, duration);
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    // Set a discard padding equivalent to double the buffer size.
    time_info.discard_padding = Some((TimeDelta::ZERO, scale(duration, 2, 1)));

    // Verify the end discard padding is rejected.
    assert!(!discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());
}

#[test]
fn initial_discard_and_discard_end_padding() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, false);
    assert!(!discard_helper.initialized());

    let timestamp = TimeDelta::ZERO;
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;

    let mut time_info = create_time_info(timestamp, duration);
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    // Set a discard padding equivalent to a quarter of the buffer.
    time_info.discard_padding = Some((TimeDelta::ZERO, scale(duration, 1, 4)));

    // Set an initial discard of a quarter of the buffer.
    let discard_frames = test_frames / 4;
    discard_helper.reset(discard_frames as usize);

    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());
    assert_eq!(timestamp, decoded_buffer.timestamp());
    assert_eq!(scale(duration, 1, 2), decoded_buffer.duration());
    assert_eq!(test_frames / 2, decoded_buffer.frame_count());
    assert_float_eq(
        discard_frames as f32 * DATA_STEP,
        extract_decoded_data(&decoded_buffer, 0),
    );
}

#[test]
fn initial_discard_and_discard_padding() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, false);
    assert!(!discard_helper.initialized());

    let timestamp = TimeDelta::ZERO;
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;

    let mut time_info = create_time_info(timestamp, duration);
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    // Set all the discard values to be different to ensure each is properly used.
    let discard_frames = test_frames / 4;
    time_info.discard_padding = Some((scale(duration, 1, 8), scale(duration, 1, 16)));
    discard_helper.reset(discard_frames as usize);

    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());
    assert_eq!(timestamp, decoded_buffer.timestamp());
    assert_eq!(
        duration - scale(duration, 1, 4) - scale(duration, 1, 8) - scale(duration, 1, 16),
        decoded_buffer.duration()
    );
    assert_eq!(
        test_frames - test_frames / 4 - test_frames / 8 - test_frames / 16,
        decoded_buffer.frame_count()
    );
}

#[test]
fn initial_discard_and_discard_padding_and_decoder_delay() {
    // Use a decoder delay of 5ms.
    let decoder_delay = SAMPLE_RATE / 100 / 2;
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, decoder_delay as usize, false);
    assert!(!discard_helper.initialized());
    discard_helper.reset(decoder_delay as usize);

    let timestamp = TimeDelta::ZERO;
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;

    let mut time_info = create_time_info(timestamp, duration);
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    // Set a discard padding equivalent to half of the buffer.
    time_info.discard_padding = Some((scale(duration, 1, 2), TimeDelta::ZERO));

    // All of the first buffer should be discarded, half from the initial delay
    // and another half from the front discard padding.
    assert!(!discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());

    // Processing another buffer that has front discard set to half the
    // buffer's duration should discard the back half of the buffer since
    // decoder_delay is half a buffer. The end padding should not be discarded
    // until another buffer is processed.
    time_info.timestamp += duration;
    time_info.discard_padding = Some((scale(duration, 1, 2), scale(duration, 1, 4)));
    decoded_buffer = create_decoded_buffer(test_frames);
    assert_float_eq(0.0, extract_decoded_data(&decoded_buffer, 0));
    assert_near(
        decoder_delay as f32 * DATA_STEP,
        extract_decoded_data(&decoded_buffer, decoder_delay),
        DATA_STEP / 1000.0,
    );
    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert_eq!(timestamp, decoded_buffer.timestamp());
    assert_eq!(scale(duration, 1, 2), decoded_buffer.duration());
    assert_eq!(test_frames / 2, decoded_buffer.frame_count());

    // Verify it was actually the latter half of the buffer that was removed.
    assert_float_eq(0.0, extract_decoded_data(&decoded_buffer, 0));

    // Verify the end discard padding is carried over to the next buffer. Use
    // duration / 2 for the end discard padding so that the next buffer has its
    // start entirely discarded.
    time_info.timestamp += duration;
    time_info.discard_padding = Some((TimeDelta::ZERO, scale(duration, 1, 2)));
    decoded_buffer = create_decoded_buffer(test_frames);
    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert_eq!(
        timestamp + scale(duration, 1, 2),
        decoded_buffer.timestamp()
    );
    assert_eq!(scale(duration, 3, 4), decoded_buffer.duration());
    assert_eq!(3 * test_frames / 4, decoded_buffer.frame_count());

    // Verify it was actually the second quarter of the buffer that was
    // removed.
    let discard_frames = test_frames / 4;
    assert_float_eq(0.0, extract_decoded_data(&decoded_buffer, 0));
    assert_float_eq(
        discard_frames as f32 * 2.0 * DATA_STEP,
        extract_decoded_data(&decoded_buffer, decoder_delay - discard_frames),
    );

    // One last test to ensure carryover discard from the start works.
    time_info.timestamp += duration;
    time_info.discard_padding = Some((TimeDelta::ZERO, TimeDelta::ZERO));
    decoded_buffer = create_decoded_buffer(test_frames);
    assert_float_eq(0.0, extract_decoded_data(&decoded_buffer, 0));
    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert_eq!(
        timestamp + scale(duration, 1, 2) + scale(duration, 3, 4),
        decoded_buffer.timestamp()
    );
    assert_eq!(scale(duration, 1, 2), decoded_buffer.duration());
    assert_eq!(test_frames / 2, decoded_buffer.frame_count());
    assert_float_eq(
        (test_frames / 2) as f32 * DATA_STEP,
        extract_decoded_data(&decoded_buffer, 0),
    );
}

#[test]
fn delayed_discard_initial_discard_and_discard_padding() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, true);
    assert!(!discard_helper.initialized());

    let timestamp = TimeDelta::ZERO;
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;

    let mut time_info = create_time_info(timestamp, duration);

    let discard_frames = test_frames / 4;
    time_info.discard_padding = Some((scale(duration, 1, 8), scale(duration, 1, 16)));
    discard_helper.reset(discard_frames as usize);

    assert!(!discard_helper.process_buffers(&time_info, None));
    assert!(discard_helper.initialized());

    time_info = create_time_info(timestamp + duration, duration);
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert_eq!(timestamp, decoded_buffer.timestamp());
    assert_eq!(
        duration - scale(duration, 1, 4) - scale(duration, 1, 8) - scale(duration, 1, 16),
        decoded_buffer.duration()
    );
    assert_eq!(
        test_frames - test_frames / 4 - test_frames / 8 - test_frames / 16,
        decoded_buffer.frame_count()
    );
}

#[test]
fn complete_discard() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, false);
    assert!(!discard_helper.initialized());

    let timestamp = TimeDelta::ZERO;
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;
    discard_helper.reset(0);

    let mut time_info = create_time_info(timestamp, duration);
    time_info.discard_padding = Some((INFINITE_DURATION, TimeDelta::ZERO));
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    assert!(!discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());
    time_info.timestamp = timestamp + duration;
    time_info.discard_padding = None;

    decoded_buffer = create_decoded_buffer(test_frames / 2);
    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert_eq!(timestamp, decoded_buffer.timestamp());
    assert_eq!(scale(duration, 1, 2), decoded_buffer.duration());
    assert_eq!(test_frames / 2, decoded_buffer.frame_count());
    assert_float_eq(0.0, extract_decoded_data(&decoded_buffer, 0));
}

#[test]
fn complete_discard_with_delayed_discard() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, true);
    assert!(!discard_helper.initialized());

    let timestamp = TimeDelta::ZERO;
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;
    discard_helper.reset(0);

    let mut time_info = create_time_info(timestamp, duration);
    time_info.discard_padding = Some((INFINITE_DURATION, TimeDelta::ZERO));
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    assert!(!discard_helper.process_buffers(&time_info, None));
    assert!(discard_helper.initialized());

    time_info.timestamp = timestamp + duration;
    time_info.discard_padding = None;
    assert!(!discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));

    time_info.timestamp = timestamp + scale(duration, 2, 1);
    decoded_buffer = create_decoded_buffer(test_frames / 2);
    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert_eq!(timestamp, decoded_buffer.timestamp());
    assert_eq!(scale(duration, 1, 2), decoded_buffer.duration());
    assert_eq!(test_frames / 2, decoded_buffer.frame_count());
    assert_float_eq(0.0, extract_decoded_data(&decoded_buffer, 0));
}

#[test]
fn complete_discard_with_initial_discard_decoder_delay() {
    let decoder_delay = SAMPLE_RATE / 100 / 2;
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, decoder_delay as usize, false);
    assert!(!discard_helper.initialized());
    discard_helper.reset(decoder_delay as usize);

    let timestamp = TimeDelta::ZERO;
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;

    let mut time_info = create_time_info(timestamp, duration);
    time_info.discard_padding = Some((INFINITE_DURATION, TimeDelta::ZERO));
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    assert!(!discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());
    time_info.timestamp = timestamp + duration;
    time_info.discard_padding = None;

    decoded_buffer = create_decoded_buffer(test_frames * 2);
    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert_eq!(timestamp, decoded_buffer.timestamp());
    assert_eq!(
        scale(duration, 2, 1) - scale(duration, 1, 2),
        decoded_buffer.duration()
    );
    assert_eq!(
        test_frames * 2 - decoder_delay,
        decoded_buffer.frame_count()
    );
    assert_float_eq(
        decoder_delay as f32 * DATA_STEP,
        extract_decoded_data(&decoded_buffer, 0),
    );
}

#[test]
fn negative_timestamp_empty_initial_buffer_resets() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, false);
    assert!(!discard_helper.initialized());

    let negative_timestamp = -milliseconds(10);
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;

    let time_info = create_time_info(negative_timestamp, duration);

    assert!(!discard_helper.process_buffers(&time_info, None));
    assert!(!discard_helper.initialized());

    let time_info = create_time_info(TimeDelta::ZERO, duration);
    let mut decoded_buffer = create_decoded_buffer(test_frames);
    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());
    assert_eq!(TimeDelta::ZERO, decoded_buffer.timestamp());
    assert_eq!(duration, decoded_buffer.duration());
}

#[test]
fn negative_timestamp_initial_discard_adjusts_timestamp() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, false);
    assert!(!discard_helper.initialized());

    let negative_timestamp = -milliseconds(5);
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;
    let discard_frames = discard_helper.time_delta_to_frames(-negative_timestamp) as i32;

    discard_helper.reset(discard_frames as usize);

    let time_info = create_time_info(negative_timestamp, duration);
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());
    assert_eq!(TimeDelta::ZERO, decoded_buffer.timestamp());
    assert_eq!(duration - (-negative_timestamp), decoded_buffer.duration());
    assert_eq!(test_frames - discard_frames, decoded_buffer.frame_count());
}

#[test]
fn negative_timestamp_front_discard_padding_adjusts_timestamp() {
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, 0, false);
    assert!(!discard_helper.initialized());

    let negative_timestamp = -milliseconds(5);
    let duration = milliseconds(10);
    let test_frames = discard_helper.time_delta_to_frames(duration) as i32;

    let mut time_info = create_time_info(negative_timestamp, duration);
    time_info.discard_padding = Some((-negative_timestamp, TimeDelta::ZERO));
    let mut decoded_buffer = create_decoded_buffer(test_frames);

    assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
    assert!(discard_helper.initialized());
    assert_eq!(TimeDelta::ZERO, decoded_buffer.timestamp());
    assert_eq!(duration - (-negative_timestamp), decoded_buffer.duration());
}

#[test]
fn front_discard_carryover_larger_than_decoder_delay() {
    const DECODER_DELAY: i32 = 128;
    const FRAMES_A: i32 = 576;
    const FRONT_DISCARD_A: i32 = FRAMES_A + 1;
    const FRAMES_B: i32 = 1024;
    const FRONT_DISCARD_B: i32 = 1;
    const PRIMED_FRAMES: i32 = FRAMES_B - DECODER_DELAY;

    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, DECODER_DELAY as usize, false);
    let mut timestamp = prime_decoder_delay(&mut discard_helper, DECODER_DELAY, FRAMES_B);

    let decoded_buffer = process(&mut discard_helper, timestamp, FRAMES_A, FRONT_DISCARD_A, 0);
    let Some(decoded_buffer) = decoded_buffer else {
        panic!("buffer A was discarded");
    };
    assert_eq!(frames_time(PRIMED_FRAMES), decoded_buffer.timestamp());
    assert_eq!(DECODER_DELAY, decoded_buffer.frame_count());

    timestamp += frames_time(FRAMES_A);
    let decoded_buffer = process(&mut discard_helper, timestamp, FRAMES_B, FRONT_DISCARD_B, 0);
    let Some(decoded_buffer) = decoded_buffer else {
        panic!("buffer B was discarded");
    };
    let carryover = FRONT_DISCARD_A - (FRAMES_A - DECODER_DELAY);
    let discarded_b = carryover + FRONT_DISCARD_B;
    assert_eq!(
        frames_time(PRIMED_FRAMES + DECODER_DELAY),
        decoded_buffer.timestamp()
    );
    assert_eq!(FRAMES_B - discarded_b, decoded_buffer.frame_count());
    assert_float_eq(
        discarded_b as f32 * DATA_STEP,
        extract_decoded_data(&decoded_buffer, 0),
    );
}

/// The C++ `AudioDiscardHelperDelayedEndDiscardTest` fixture.
struct DelayedEndDiscardFixture {
    discard_helper: AudioDiscardHelper,
    timestamp: TimeDelta,
}

const DECODER_DELAY: i32 = 240;
const FRAMES: i32 = 480;
const DEFAULT_END_DISCARD: i32 = 100;
const LARGE_CARRYOVER: i32 = DECODER_DELAY + 40;

impl DelayedEndDiscardFixture {
    fn new() -> Self {
        let mut fixture = Self {
            discard_helper: AudioDiscardHelper::new(SAMPLE_RATE, DECODER_DELAY as usize, false),
            timestamp: TimeDelta::ZERO,
        };
        fixture.prime();
        fixture
    }

    fn prime(&mut self) {
        self.timestamp = prime_decoder_delay(&mut self.discard_helper, DECODER_DELAY, FRAMES);
    }

    fn process_next(
        &mut self,
        frames: i32,
        front_discard: i32,
        end_discard: i32,
    ) -> Option<AudioBuffer> {
        let buffer = process(
            &mut self.discard_helper,
            self.timestamp,
            frames,
            front_discard,
            end_discard,
        );
        self.timestamp += frames_time(frames);
        buffer
    }

    fn next(&mut self) -> Option<AudioBuffer> {
        self.process_next(FRAMES, 0, 0)
    }
}

/// `FrontDiscardWithCarryover`.
fn front_discard_with_carryover(carryover: i32) -> i32 {
    (FRAMES - DECODER_DELAY) + carryover
}

#[test]
fn delayed_end_discard_dropped_when_carryover_consumes_buffer() {
    let mut f = DelayedEndDiscardFixture::new();
    assert!(f
        .process_next(
            FRAMES,
            front_discard_with_carryover(FRAMES),
            DEFAULT_END_DISCARD
        )
        .is_some());
    assert!(f.next().is_none());
    let buffer = f.next();
    let Some(buffer) = buffer else {
        panic!("buffer was discarded");
    };
    assert_eq!(FRAMES, buffer.frame_count());
}

#[test]
fn delayed_end_discard_cleared_on_reset() {
    let mut f = DelayedEndDiscardFixture::new();
    assert!(f.process_next(FRAMES, 0, DEFAULT_END_DISCARD).is_some());
    f.discard_helper.reset(0);
    let buffer = f.next();
    let Some(buffer) = buffer else {
        panic!("buffer was discarded");
    };
    assert_eq!(FRAMES, buffer.frame_count());
}

#[test]
fn delayed_end_discard_carryover_with_large_end_discard_keeps_max() {
    const END_DISCARD_EXCESS: i32 = 60;
    const END_DISCARD: i32 = DECODER_DELAY + END_DISCARD_EXCESS;
    const SMALL_CARRYOVER: i32 = 100;

    // One fixture, as in the C++: `Prime()` runs again for each carryover.
    let mut f = DelayedEndDiscardFixture::new();
    for carryover in [SMALL_CARRYOVER, LARGE_CARRYOVER] {
        f.prime();
        let buffer_a = f.process_next(FRAMES, front_discard_with_carryover(carryover), END_DISCARD);
        let Some(buffer_a) = buffer_a else {
            panic!("buffer A was discarded for carryover {carryover}");
        };
        assert_eq!(DECODER_DELAY - END_DISCARD_EXCESS, buffer_a.frame_count());

        let buffer_b = f.next();
        let Some(buffer_b) = buffer_b else {
            panic!("buffer B was discarded for carryover {carryover}");
        };
        let expected_discard = carryover.max(DECODER_DELAY);
        assert_eq!(FRAMES - expected_discard, buffer_b.frame_count());
        assert_float_eq(
            expected_discard as f32 * DATA_STEP,
            extract_decoded_data(&buffer_b, 0),
        );
    }
}

#[test]
fn delayed_end_discard_after_front_discard_carryover() {
    let mut f = DelayedEndDiscardFixture::new();
    const CARRYOVER: i32 = 80;
    assert!(f
        .process_next(
            FRAMES,
            front_discard_with_carryover(CARRYOVER),
            DEFAULT_END_DISCARD
        )
        .is_some());

    let buffer = f.next();
    let Some(buffer) = buffer else {
        panic!("buffer was discarded");
    };
    assert_eq!(
        FRAMES - CARRYOVER - DEFAULT_END_DISCARD,
        buffer.frame_count()
    );
    const REMAINING_PREV: i32 = DECODER_DELAY - CARRYOVER - DEFAULT_END_DISCARD;
    assert_float_eq(
        CARRYOVER as f32 * DATA_STEP,
        extract_decoded_data(&buffer, 0),
    );
    assert_float_eq(
        (DECODER_DELAY - DEFAULT_END_DISCARD - 1) as f32 * DATA_STEP,
        extract_decoded_data(&buffer, REMAINING_PREV - 1),
    );
    assert_float_eq(
        DECODER_DELAY as f32 * DATA_STEP,
        extract_decoded_data(&buffer, REMAINING_PREV),
    );
}

#[test]
fn delayed_end_discard_overlapping_front_discard_carryover() {
    let mut f = DelayedEndDiscardFixture::new();
    const CARRYOVER: i32 = 180;
    assert!(f
        .process_next(
            FRAMES,
            front_discard_with_carryover(CARRYOVER),
            DEFAULT_END_DISCARD
        )
        .is_some());

    let buffer = f.next();
    let Some(buffer) = buffer else {
        panic!("buffer was discarded");
    };
    assert_eq!(FRAMES - DECODER_DELAY, buffer.frame_count());
    assert_float_eq(
        DECODER_DELAY as f32 * DATA_STEP,
        extract_decoded_data(&buffer, 0),
    );
}

#[test]
fn delayed_end_discard_carryover_exceeds_decoder_delay() {
    let mut f = DelayedEndDiscardFixture::new();
    assert!(f
        .process_next(
            FRAMES,
            front_discard_with_carryover(LARGE_CARRYOVER),
            DEFAULT_END_DISCARD
        )
        .is_some());

    let buffer = f.next();
    let Some(buffer) = buffer else {
        panic!("buffer was discarded");
    };
    assert_eq!(FRAMES - LARGE_CARRYOVER, buffer.frame_count());
    assert_float_eq(
        LARGE_CARRYOVER as f32 * DATA_STEP,
        extract_decoded_data(&buffer, 0),
    );

    let next_buffer = f.next();
    let Some(next_buffer) = next_buffer else {
        panic!("next buffer was discarded");
    };
    assert_eq!(FRAMES, next_buffer.frame_count());
}

#[test]
fn delayed_end_discard_followed_by_front_discard() {
    let mut f = DelayedEndDiscardFixture::new();
    const FRONT_DISCARD: i32 = 60;
    assert!(f.process_next(FRAMES, 0, DEFAULT_END_DISCARD).is_some());

    let buffer = f.process_next(FRAMES, FRONT_DISCARD, 0);
    let Some(buffer) = buffer else {
        panic!("buffer was discarded");
    };
    assert_eq!(
        FRAMES - DEFAULT_END_DISCARD - FRONT_DISCARD,
        buffer.frame_count()
    );
    const REMAINING_PREV: i32 = DECODER_DELAY - DEFAULT_END_DISCARD;
    assert_float_eq(0.0, extract_decoded_data(&buffer, 0));
    assert_float_eq(
        (REMAINING_PREV - 1) as f32 * DATA_STEP,
        extract_decoded_data(&buffer, REMAINING_PREV - 1),
    );
    assert_float_eq(
        (DECODER_DELAY + FRONT_DISCARD) as f32 * DATA_STEP,
        extract_decoded_data(&buffer, REMAINING_PREV),
    );
}

#[test]
fn delayed_end_discard_consumes_remaining_buffer() {
    let mut f = DelayedEndDiscardFixture::new();
    const CARRYOVER: i32 = DECODER_DELAY - DEFAULT_END_DISCARD;
    assert!(f
        .process_next(
            FRAMES,
            front_discard_with_carryover(CARRYOVER),
            DEFAULT_END_DISCARD
        )
        .is_some());

    assert!(f.process_next(DECODER_DELAY, 0, 0).is_none());

    let buffer = f.next();
    let Some(buffer) = buffer else {
        panic!("buffer was discarded");
    };
    assert_eq!(frames_time(FRAMES), buffer.timestamp());
    assert_eq!(FRAMES, buffer.frame_count());
    assert_float_eq(0.0, extract_decoded_data(&buffer, 0));
}

#[test]
fn delayed_end_discard_short_buffer() {
    let mut f = DelayedEndDiscardFixture::new();
    const SHORT_FRAMES: i32 = 200;
    assert!(f.process_next(FRAMES, 0, DEFAULT_END_DISCARD).is_some());

    let buffer = f.process_next(SHORT_FRAMES, 0, 0);
    let Some(buffer) = buffer else {
        panic!("buffer was discarded");
    };
    const EXPECTED_FRAMES: i32 = DECODER_DELAY - DEFAULT_END_DISCARD;
    assert_eq!(EXPECTED_FRAMES, buffer.frame_count());
    assert_float_eq(0.0, extract_decoded_data(&buffer, 0));
    assert_float_eq(
        (EXPECTED_FRAMES - 1) as f32 * DATA_STEP,
        extract_decoded_data(&buffer, EXPECTED_FRAMES - 1),
    );
}

#[test]
fn delayed_end_discard_short_buffer_before_delayed_discard() {
    let mut f = DelayedEndDiscardFixture::new();
    const SHORT_FRAMES: i32 = 100;
    assert!(f.process_next(FRAMES, 0, DEFAULT_END_DISCARD).is_some());

    let buffer = f.process_next(SHORT_FRAMES, 0, 0);
    let Some(buffer) = buffer else {
        panic!("buffer was discarded");
    };
    assert_eq!(SHORT_FRAMES, buffer.frame_count());
    assert_float_eq(0.0, extract_decoded_data(&buffer, 0));
    assert_float_eq(
        (SHORT_FRAMES - 1) as f32 * DATA_STEP,
        extract_decoded_data(&buffer, SHORT_FRAMES - 1),
    );

    let next_buffer = f.next();
    let Some(next_buffer) = next_buffer else {
        panic!("next buffer was discarded");
    };
    assert_eq!(FRAMES, next_buffer.frame_count());
}

#[test]
fn time_info_queue() {
    let mut queue = TimeInfoQueue::new();

    // Empty queue returns the output's own timestamp/duration without discard.
    {
        let info = queue.take(milliseconds(10), milliseconds(20));
        assert_eq!(info.timestamp, milliseconds(10));
        assert_eq!(info.duration, milliseconds(20));
        assert_eq!(info.discard_padding, None);
    }

    // Skipped initial non-negative preroll packets (e.g. Opus seek preroll
    // dropped via csd-2) are dropped directly.
    {
        let padding = (TimeDelta::ZERO, milliseconds(3));
        queue.push(create_time_info(milliseconds(9920), milliseconds(20)));
        queue.push(create_time_info(milliseconds(9940), milliseconds(20)));
        queue.push(TimeInfo {
            timestamp: milliseconds(10000),
            duration: milliseconds(20),
            discard_padding: Some(padding),
        });
        let info = queue.take(milliseconds(10000), milliseconds(20));
        assert_eq!(info.timestamp, milliseconds(10000));
        assert_eq!(info.discard_padding, Some(padding));
        assert!(queue.is_empty());
    }

    // Non-monotonic timestamp reset with a dropped packet before the reset.
    {
        queue.clear();
        queue.push(create_time_info(milliseconds(10000), milliseconds(20)));
        queue.push(create_time_info(milliseconds(0), milliseconds(20)));
        queue.push(create_time_info(milliseconds(20), milliseconds(20)));
        let info = queue.take(milliseconds(0), milliseconds(20));
        assert_eq!(info.timestamp, milliseconds(0));
        assert_eq!(queue.size(), 1);
        assert_eq!(queue.front().timestamp, milliseconds(20));
    }

    // Split outputs carrying the previous packet's PTS or a midpoint PTS do not
    // consume the next queued packet's discard metadata.
    {
        queue.clear();
        let next_padding = (milliseconds(1), milliseconds(2));
        queue.push(create_time_info(milliseconds(0), milliseconds(20)));
        queue.push(TimeInfo {
            timestamp: milliseconds(20),
            duration: milliseconds(20),
            discard_padding: Some(next_padding),
        });
        let first = queue.take(milliseconds(0), milliseconds(10));
        assert_eq!(first.timestamp, milliseconds(0));
        let split_same_pts = queue.take(milliseconds(0), milliseconds(10));
        assert_eq!(split_same_pts.timestamp, milliseconds(0));
        assert_eq!(split_same_pts.discard_padding, None);
        assert_eq!(queue.size(), 1);
        let split_mid_pts = queue.take(milliseconds(10), milliseconds(10));
        assert_eq!(split_mid_pts.timestamp, milliseconds(10));
        assert_eq!(split_mid_pts.discard_padding, None);
        assert_eq!(queue.size(), 1);
        let second = queue.take(milliseconds(20), milliseconds(20));
        assert_eq!(second.timestamp, milliseconds(20));
        assert_eq!(second.discard_padding, Some(next_padding));
        assert!(queue.is_empty());
    }

    // 1us truncated AAC output timestamps match the queued entry (and a split
    // output repeating that truncated PTS stays classified as a split output).
    {
        queue.clear();
        let end_padding = (TimeDelta::ZERO, microseconds(500));
        queue.push(create_time_info(microseconds(0), microseconds(23220)));
        queue.push(create_time_info(microseconds(23220), microseconds(23220)));
        queue.push(TimeInfo {
            timestamp: microseconds(46440),
            duration: microseconds(23220),
            discard_padding: Some(end_padding),
        });
        assert_eq!(
            queue.take(microseconds(0), microseconds(23219)).timestamp,
            microseconds(0)
        );
        assert_eq!(
            queue
                .take(microseconds(23219), microseconds(11609))
                .timestamp,
            microseconds(23220)
        );
        let split = queue.take(microseconds(23219), microseconds(11610));
        assert_eq!(split.discard_padding, None);
        assert_eq!(queue.size(), 1);
        let last = queue.take(microseconds(46439), microseconds(23219));
        assert_eq!(last.timestamp, microseconds(46440));
        assert_eq!(last.discard_padding, Some(end_padding));
        assert!(queue.is_empty());
    }

    // Slightly early 1ms-quantized timestamps (midpoint >= next queued PTS) fall
    // through to FIFO pop instead of misclassifying as split outputs.
    {
        queue.clear();
        let end_padding = (TimeDelta::ZERO, milliseconds(4));
        queue.push(create_time_info(milliseconds(0), milliseconds(20)));
        queue.push(TimeInfo {
            timestamp: milliseconds(20),
            duration: milliseconds(20),
            discard_padding: Some(end_padding),
        });
        assert_eq!(
            queue.take(milliseconds(0), milliseconds(20)).timestamp,
            milliseconds(0)
        );
        let second = queue.take(milliseconds(19), milliseconds(20));
        assert_eq!(second.timestamp, milliseconds(20));
        assert_eq!(second.discard_padding, Some(end_padding));
        assert!(queue.is_empty());
    }

    // Rewritten smaller timestamps (e.g. reset to 0 after a seek) drain via FIFO.
    {
        queue.clear();
        let end_padding = (TimeDelta::ZERO, milliseconds(5));
        queue.push(create_time_info(milliseconds(5000), milliseconds(20)));
        queue.push(TimeInfo {
            timestamp: milliseconds(5020),
            duration: milliseconds(20),
            discard_padding: Some(end_padding),
        });
        let first = queue.take(milliseconds(0), milliseconds(20));
        assert_eq!(first.timestamp, milliseconds(5000));
        let second = queue.take(milliseconds(20), milliseconds(20));
        assert_eq!(second.timestamp, milliseconds(5020));
        assert_eq!(second.discard_padding, Some(end_padding));
        assert!(queue.is_empty());
    }

    // Missing or infinite output/queued timestamps fall back to FIFO without
    // crashing in the subtraction.
    {
        queue.clear();
        let end_padding = (TimeDelta::ZERO, milliseconds(2));
        queue.push(create_time_info(milliseconds(0), milliseconds(20)));
        queue.push(TimeInfo {
            timestamp: INFINITE_DURATION,
            duration: milliseconds(20),
            discard_padding: Some(end_padding),
        });
        let first = queue.take(NO_TIMESTAMP, milliseconds(20));
        assert_eq!(first.timestamp, milliseconds(0));
        let second = queue.take(INFINITE_DURATION, milliseconds(20));
        assert_eq!(second.timestamp, INFINITE_DURATION);
        assert_eq!(second.discard_padding, Some(end_padding));
        assert!(queue.is_empty());

        // Finite output against an infinite queued entry also avoids the
        // subtraction.
        queue.push(create_time_info(INFINITE_DURATION, milliseconds(20)));
        let third = queue.take(milliseconds(40), milliseconds(20));
        assert_eq!(third.timestamp, INFINITE_DURATION);
        assert!(queue.is_empty());
    }

    // Queue cap drops the oldest entries once MAX_SIZE is reached.
    {
        queue.clear();
        const OVERFLOW: usize = 10;
        for i in 0..(TimeInfoQueue::MAX_SIZE + OVERFLOW) {
            queue.push(create_time_info(milliseconds(i as i64), milliseconds(1)));
        }
        assert_eq!(queue.size(), TimeInfoQueue::MAX_SIZE);
        assert_eq!(queue.front().timestamp, milliseconds(OVERFLOW as i64));
    }
}

#[test]
fn complete_discard_with_decoder_delay_invalid_duration() {
    const TEST_FRAMES: i32 = 512;
    const DECODER_DELAY_CASE: usize = 128;
    let mut discard_helper = AudioDiscardHelper::new(SAMPLE_RATE, DECODER_DELAY_CASE, false);

    for invalid_duration in [
        NO_TIMESTAMP,
        TimeDelta::ZERO,
        milliseconds(-10),
        INFINITE_DURATION,
    ] {
        discard_helper.reset(0);
        let mut time_info = create_time_info(TimeDelta::ZERO, invalid_duration);
        time_info.discard_padding = Some((INFINITE_DURATION, TimeDelta::ZERO));
        let mut decoded_buffer = create_decoded_buffer(TEST_FRAMES);
        // Falls back to discarding all remaining frames in `decoded_buffer`
        // (from `decoder_delay` onward) without crashing on the conversion.
        assert!(discard_helper.process_buffers(&time_info, Some(&mut decoded_buffer)));
        assert_eq!(DECODER_DELAY_CASE as i32, decoded_buffer.frame_count());
    }
}
