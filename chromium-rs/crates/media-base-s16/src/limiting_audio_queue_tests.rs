// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `limiting_audio_queue.rs`, ported from
//! `media/base/limiting_audio_queue_unittest.cc`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::time::TimeDelta;
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::channel_layout::ChannelLayout;
use media_base_s1::sample_format::SampleFormat;
use media_base_s3::audio_buffer::AudioBuffer;
use media_base_s5::audio_timestamp_helper::AudioTimestampHelper;

use super::LimitingAudioQueue;
use crate::test_support::{channel_samples, SineWaveAudioSource};

const SAMPLE_RATE: i32 = 48000;
const CHANNELS: i32 = 2;
const BUFFER_SIZE: i32 = 960; // 20ms at 48khz
const FREQUENCY: f64 = 20.0;
const MAX_AMPLITUDE: f32 = 1.0;
const CHANNEL_LAYOUT: ChannelLayout = ChannelLayout::Stereo;

/// `VerifyAudioBuffer`: the buffer has the format of the queue, `number_frames`
/// frames, and the samples of `expected` (one vector per channel).
fn verify_audio_buffer(buffer: &AudioBuffer, number_frames: i32, expected: &[Vec<f32>]) {
    assert_eq!(buffer.sample_rate(), SAMPLE_RATE);
    assert_eq!(buffer.channel_layout(), CHANNEL_LAYOUT);
    assert_eq!(buffer.channel_count(), CHANNELS);
    assert_eq!(buffer.sample_format(), SampleFormat::PlanarF32);
    assert_eq!(buffer.frame_count(), number_frames);
    assert_eq!(
        buffer.duration(),
        AudioTimestampHelper::frames_to_time(i64::from(number_frames), f64::from(SAMPLE_RATE))
    );

    for (ch, channel) in expected.iter().enumerate().take(CHANNELS as usize) {
        assert_eq!(channel, &buffer.planar_channel_cast::<f32>(ch));
    }
}

/// The first `num_frames` frames of `bus`, in a new bus.
fn copy_first_frames(bus: &AudioBus<'_>, num_frames: i32) -> AudioBus<'static> {
    let mut result = AudioBus::create(bus.channels(), num_frames);
    bus.copy_partial_frames_to(0, num_frames, 0, &mut result);
    result
}

/// The fixture of `LimitingAudioQueueTest`.
struct LimitingAudioQueueTest {
    audio_source: SineWaveAudioSource,
    limiting_queue: LimitingAudioQueue,
}

impl LimitingAudioQueueTest {
    fn new() -> Self {
        Self {
            audio_source: SineWaveAudioSource::new(CHANNELS, FREQUENCY, f64::from(SAMPLE_RATE)),
            limiting_queue: LimitingAudioQueue::new(
                CHANNEL_LAYOUT,
                SAMPLE_RATE,
                CHANNELS,
                BUFFER_SIZE,
            ),
        }
    }

    /// `FillWithSine`: fills `bus` with the next sine frames, scaled by `scale`.
    fn fill_with_sine(&mut self, bus: &mut AudioBus<'_>, scale: f32) {
        self.audio_source.on_more_data(bus);
        if scale != 1.0 {
            for ch in 0..bus.channels() {
                for sample in bus.channel_mut(ch) {
                    *sample *= scale;
                }
            }
        }
    }
}

#[test]
fn empty_flush() {
    // Makes sure we can flush a queue that has never had any input.
    let mut test = LimitingAudioQueueTest::new();
    test.limiting_queue.flush();
}

#[test]
fn flush_clear_flush() {
    // Makes sure we can flush a queue that has been cleared.
    let mut test = LimitingAudioQueueTest::new();
    test.limiting_queue.flush();
    test.limiting_queue.clear();
    test.limiting_queue.flush();
}

#[test]
fn no_limiting_is_passthrough() {
    // Makes sure inputs and outputs are identical when the limiter isn't
    // adjusting gain.
    let mut test = LimitingAudioQueueTest::new();
    let mut input = AudioBus::create(CHANNELS, BUFFER_SIZE);
    test.fill_with_sine(&mut input, 1.0);
    let expected = channel_samples(&input);

    let result: Rc<RefCell<Option<Arc<AudioBuffer>>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&result);
    test.limiting_queue.push(
        &input,
        BUFFER_SIZE,
        TimeDelta::from_micros(0),
        Box::new(move |buffer| {
            verify_audio_buffer(&buffer, BUFFER_SIZE, &expected);
            *sink.borrow_mut() = Some(buffer);
        }),
    );
    test.limiting_queue.flush();
    assert!(result.borrow().is_some());
}

#[test]
fn clear_drops_pending_inputs() {
    // Makes sure that calling clear() drops both pending output callbacks, and
    // does not include past data in the following buffers.
    const GUARD_VALUE: f32 = 0.5;

    let mut test = LimitingAudioQueueTest::new();

    // Fill the first channel with GUARD_VALUE.
    let mut input = AudioBus::create(CHANNELS, BUFFER_SIZE);
    input.zero();
    for sample in input.channel_mut(0) {
        *sample = GUARD_VALUE;
    }

    // Feed in data into the queue and clear it.
    let first_buffer_emitted = Rc::new(RefCell::new(false));
    let first_sink = Rc::clone(&first_buffer_emitted);
    test.limiting_queue.push(
        &input,
        BUFFER_SIZE,
        TimeDelta::from_micros(0),
        Box::new(move |_| *first_sink.borrow_mut() = true),
    );

    test.limiting_queue.clear();

    // Feed zeros into the limiter queue. There shouldn't be any guard values
    // from the first buffer in the output.
    input.zero();

    let second_buffer_emitted = Rc::new(RefCell::new(false));
    let has_values_from_first_buffer = Rc::new(RefCell::new(false));
    let second_sink = Rc::clone(&second_buffer_emitted);
    let values_sink = Rc::clone(&has_values_from_first_buffer);
    test.limiting_queue.push(
        &input,
        BUFFER_SIZE,
        TimeDelta::from_micros(0),
        Box::new(move |buffer| {
            let channel = buffer.planar_channel_cast::<f32>(0);
            *values_sink.borrow_mut() |= channel.contains(&GUARD_VALUE);
            *second_sink.borrow_mut() = true;
        }),
    );

    test.limiting_queue.flush();

    assert!(!*first_buffer_emitted.borrow());
    assert!(*second_buffer_emitted.borrow());
    assert!(!*has_values_from_first_buffer.borrow());
}

#[test]
fn no_limiting_partial_buffer_is_passthrough() {
    // Makes sure inputs and outputs are identical when the limiter isn't
    // adjusting gain.
    let mut test = LimitingAudioQueueTest::new();
    let mut input = AudioBus::create(CHANNELS, BUFFER_SIZE);
    test.fill_with_sine(&mut input, 1.0);

    const PARTIAL_BUFFER: i32 = BUFFER_SIZE / 4;

    let partial_buffer = copy_first_frames(&input, PARTIAL_BUFFER);
    let expected = channel_samples(&partial_buffer);

    let result: Rc<RefCell<Option<Arc<AudioBuffer>>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&result);
    test.limiting_queue.push(
        &input,
        PARTIAL_BUFFER,
        TimeDelta::from_micros(0),
        Box::new(move |buffer| {
            verify_audio_buffer(&buffer, PARTIAL_BUFFER, &expected);
            *sink.borrow_mut() = Some(buffer);
        }),
    );
    test.limiting_queue.flush();

    assert!(result.borrow().is_some());
}

#[test]
fn limiting_compresses_gain() {
    let mut test = LimitingAudioQueueTest::new();
    let mut input = AudioBus::create(CHANNELS, BUFFER_SIZE);
    test.fill_with_sine(&mut input, 2.0);

    let has_out_of_range_value = Rc::new(RefCell::new(false));
    let result: Rc<RefCell<Option<Arc<AudioBuffer>>>> = Rc::new(RefCell::new(None));
    let range_sink = Rc::clone(&has_out_of_range_value);
    let sink = Rc::clone(&result);
    test.limiting_queue.push(
        &input,
        BUFFER_SIZE,
        TimeDelta::from_micros(0),
        Box::new(move |buffer| {
            for ch in 0..CHANNELS as usize {
                let out_of_range = buffer
                    .planar_channel_cast::<f32>(ch)
                    .iter()
                    .any(|sample| sample.abs() > MAX_AMPLITUDE);
                *range_sink.borrow_mut() |= out_of_range;
            }
            *sink.borrow_mut() = Some(buffer);
        }),
    );
    test.limiting_queue.flush();

    assert!(!*has_out_of_range_value.borrow());
    assert!(result.borrow().is_some());
}

#[test]
fn multiple_buffers() {
    let mut test = LimitingAudioQueueTest::new();
    let mut input = AudioBus::create(CHANNELS, BUFFER_SIZE);
    test.fill_with_sine(&mut input, 2.0);

    // Use arbitrary buffer sizes.
    let buffer_size_sequence = [
        BUFFER_SIZE,
        BUFFER_SIZE / 2,
        BUFFER_SIZE / 4,
        BUFFER_SIZE,
        BUFFER_SIZE - 16,
    ];

    let buffer_count = Rc::new(RefCell::new(0usize));
    let mut current_timestamp = TimeDelta::from_micros(0);

    for size in buffer_size_sequence {
        let duration =
            AudioTimestampHelper::frames_to_time(i64::from(size), f64::from(SAMPLE_RATE));
        let expected_timestamp = current_timestamp;
        let count = Rc::clone(&buffer_count);
        test.limiting_queue.push(
            &input,
            size,
            current_timestamp,
            Box::new(move |buffer| {
                assert_eq!(buffer.frame_count(), size);
                assert_eq!(buffer.duration(), duration);
                assert_eq!(buffer.timestamp(), expected_timestamp);
                *count.borrow_mut() += 1;
            }),
        );

        current_timestamp += duration;
    }

    test.limiting_queue.flush();

    assert_eq!(*buffer_count.borrow(), buffer_size_sequence.len());
}
