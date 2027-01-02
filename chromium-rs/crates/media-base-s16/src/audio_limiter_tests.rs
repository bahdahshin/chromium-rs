// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `audio_limiter.rs`, ported from `media/base/audio_limiter_unittest.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use media_base_s1::audio_bus::AudioBus;
use media_base_s5::audio_timestamp_helper::AudioTimestampHelper;

use super::{AudioLimiter, OutputChannels};
use crate::test_support::{channel_samples, new_outputs, output_samples, SineWaveAudioSource};

const SAMPLE_RATE: i32 = 48000;
const CHANNELS: i32 = 2;
const BUFFER_SIZE: i32 = 960; // 20ms at 48khz
const FREQUENCY: f64 = 20.0;

/// The outputs that the limiter has handed back, in the order of the calls.
type Sink = Rc<RefCell<Vec<OutputChannels>>>;

/// A callback that stores its output channels in `sink`.
fn store_in(sink: &Sink) -> Box<dyn FnOnce(OutputChannels)> {
    let sink = Rc::clone(sink);
    Box::new(move |channels| sink.borrow_mut().push(channels))
}

fn sink() -> Sink {
    Rc::new(RefCell::new(Vec::new()))
}

/// Multiplies every sample of `bus` by `scale`.
fn scale_all(bus: &mut AudioBus<'_>, scale: f32) {
    for ch in 0..bus.channels() {
        for sample in bus.channel_mut(ch) {
            *sample *= scale;
        }
    }
}

/// Sets the first `n` frames of every channel of `bus` to `value`.
fn set_first_n_frames(bus: &mut AudioBus<'_>, n: usize, value: f32) {
    for ch in 0..bus.channels() {
        for sample in &mut bus.channel_mut(ch)[..n] {
            *sample = value;
        }
    }
}

/// The fixture of `LimiterTest`.
struct LimiterTest {
    limiter: AudioLimiter,
    audio_source: SineWaveAudioSource,
    source_bus: AudioBus<'static>,
    destination_frames: usize,
}

impl LimiterTest {
    fn new() -> Self {
        Self {
            limiter: AudioLimiter::new(SAMPLE_RATE, CHANNELS),
            audio_source: SineWaveAudioSource::new(CHANNELS, FREQUENCY, f64::from(SAMPLE_RATE)),
            source_bus: AudioBus::create(CHANNELS, BUFFER_SIZE),
            destination_frames: BUFFER_SIZE as usize,
        }
    }

    /// `FillWithSine`: fills `bus` with the next sine frames, scales it, and
    /// flips and slightly changes the second channel.
    fn fill_with_sine(audio_source: &mut SineWaveAudioSource, bus: &mut AudioBus<'_>, scale: f32) {
        audio_source.on_more_data(bus);
        if scale != 1.0 {
            scale_all(bus, scale);
        }
        assert_eq!(bus.channels(), CHANNELS);
        // Flip the values in this channel, and slightly change them. This makes
        // sure we catch errors from outputting to the wrong channels.
        for sample in bus.channel_mut(1) {
            *sample *= -0.99;
        }
    }
}

/// `AudioBusAreEqual`: the frames and the samples of two buses are equal.
fn audio_bus_are_equal(a: &AudioBus<'_>, b: &AudioBus<'_>) -> bool {
    a.frames() == b.frames()
        && a.channels() == b.channels()
        && channel_samples(a) == channel_samples(b)
}

/// The samples of `bus` equal the samples of the output channels.
fn bus_equals_outputs(bus: &AudioBus<'_>, outputs: &OutputChannels) -> bool {
    channel_samples(bus) == output_samples(outputs)
}

#[test]
fn empty_flush() {
    // Makes sure we can flush a limiter that has never had any input.
    let mut test = LimiterTest::new();
    test.limiter.flush();
}

#[test]
fn no_limiting_is_passthrough() {
    // Makes sure inputs and outputs are bit-wise identical when the limiter
    // isn't adjusting gain.
    let mut test = LimiterTest::new();
    LimiterTest::fill_with_sine(&mut test.audio_source, &mut test.source_bus, 1.0);

    let sink = sink();
    test.limiter.limit_peaks(
        &test.source_bus,
        new_outputs(CHANNELS as usize, test.destination_frames),
        store_in(&sink),
    );

    // The limiter has a delay. The output should not be filled at this point.
    assert!(sink.borrow().is_empty());

    test.limiter.flush();

    assert_eq!(sink.borrow().len(), 1);
    assert!(bus_equals_outputs(&test.source_bus, &sink.borrow()[0]));
}

#[test]
fn no_limiting_partial_buffer_is_passthrough() {
    // Makes sure inputs and outputs are bit-wise identical when the limiter
    // isn't adjusting gain.
    let mut test = LimiterTest::new();
    LimiterTest::fill_with_sine(&mut test.audio_source, &mut test.source_bus, 1.0);

    const PARTIAL_SIZE: i32 = BUFFER_SIZE - 256;

    let sink = sink();
    test.limiter.limit_peaks_partial(
        &test.source_bus,
        PARTIAL_SIZE,
        new_outputs(CHANNELS as usize, PARTIAL_SIZE as usize),
        store_in(&sink),
    );

    // The limiter has a delay. The output should not be filled at this point.
    assert!(sink.borrow().is_empty());

    test.limiter.flush();

    assert_eq!(sink.borrow().len(), 1);

    // Create a trimmed copy input for ease of comparison.
    let mut resized_input = AudioBus::create(CHANNELS, PARTIAL_SIZE);
    test.source_bus
        .copy_partial_frames_to(0, PARTIAL_SIZE, 0, &mut resized_input);

    assert!(bus_equals_outputs(&resized_input, &sink.borrow()[0]));
}

#[test]
fn with_limiting_compresses_signal() {
    // Makes sure the limiter adjust the signal appropriately.
    let longer_frame_size =
        AudioTimestampHelper::time_to_frames(TimeDelta::from_millis(500), f64::from(SAMPLE_RATE))
            as i32;

    let mut source_bus = AudioBus::create(CHANNELS, longer_frame_size);
    let mut audio_source = SineWaveAudioSource::new(CHANNELS, FREQUENCY, f64::from(SAMPLE_RATE));

    let amplitudes: [f32; 7] = [1.001, 1.1, 1.5, 2.0, 5.0, 100.0, 1000.0];

    for amplitude in amplitudes {
        LimiterTest::fill_with_sine(&mut audio_source, &mut source_bus, amplitude);

        let sink = sink();
        let mut limiter = AudioLimiter::new(SAMPLE_RATE, CHANNELS);
        limiter.limit_peaks(
            &source_bus,
            new_outputs(CHANNELS as usize, longer_frame_size as usize),
            store_in(&sink),
        );

        // The limiter has a delay. The output should not be filled at this point.
        assert!(sink.borrow().is_empty(), "amplitude {amplitude}");

        limiter.flush();

        assert_eq!(sink.borrow().len(), 1, "amplitude {amplitude}");

        let out_of_bounds = |sample: &f32| sample.abs() > 1.0f32;

        let mut out_of_bounds_before = 0;
        let mut out_of_bounds_after = 0;
        let destination = output_samples(&sink.borrow()[0]);
        for (src, dest) in channel_samples(&source_bus).iter().zip(&destination) {
            out_of_bounds_before += src.iter().filter(|s| out_of_bounds(s)).count();
            out_of_bounds_after += dest.iter().filter(|s| out_of_bounds(s)).count();
        }

        // Ensure we have out of bounds data for testing.
        assert!(out_of_bounds_before > 0, "amplitude {amplitude}");
        assert_eq!(out_of_bounds_after, 0, "amplitude {amplitude}");
    }
}

#[test]
fn multiple_calls() {
    // Makes sure the limiter writes to outputs in FIFO order.
    const ITERATIONS: usize = 5;

    let sink = sink();
    let mut inputs: Vec<AudioBus<'static>> = Vec::new();

    let mut test = LimiterTest::new();
    for _ in 0..ITERATIONS {
        // Create and fill a new input bus.
        let mut bus = AudioBus::create(CHANNELS, BUFFER_SIZE);
        LimiterTest::fill_with_sine(&mut test.audio_source, &mut bus, 1.0);
        inputs.push(bus);

        // Each output is checked against its input after the calls.
        test.limiter.limit_peaks(
            inputs.last().expect("input was just pushed"),
            new_outputs(CHANNELS as usize, BUFFER_SIZE as usize),
            store_in(&sink),
        );
    }

    // Ensure the inputs are different, otherwise this test wouldn't catch any
    // issues.
    assert!(!audio_bus_are_equal(&inputs[0], &inputs[1]));

    test.limiter.flush();

    let outputs = sink.borrow();
    assert_eq!(outputs.len(), ITERATIONS);
    for (i, output) in outputs.iter().enumerate() {
        assert!(bus_equals_outputs(&inputs[i], output), "iteration {i}");
    }
}

#[test]
fn multiple_calls_partial_buffer() {
    // Makes sure the limiter writes to outputs in FIFO order, and handles
    // partial inputs.
    const ITERATIONS: usize = 5;

    // Choose an arbitrary data size which isn't a multiple of 2.
    const PARTIAL_SIZE: i32 = BUFFER_SIZE / 2 + 3;

    let sink = sink();
    let mut inputs: Vec<AudioBus<'static>> = Vec::new();

    let mut test = LimiterTest::new();
    for _ in 0..ITERATIONS {
        // Create and fill a new input bus.
        let mut bus = AudioBus::create(CHANNELS, BUFFER_SIZE);
        LimiterTest::fill_with_sine(&mut test.audio_source, &mut bus, 1.0);
        inputs.push(bus);

        test.limiter.limit_peaks_partial(
            inputs.last().expect("input was just pushed"),
            PARTIAL_SIZE,
            new_outputs(CHANNELS as usize, PARTIAL_SIZE as usize),
            store_in(&sink),
        );
    }

    test.limiter.flush();

    let outputs = sink.borrow();
    assert_eq!(outputs.len(), ITERATIONS);
    for (i, output) in outputs.iter().enumerate() {
        // Copy the input to a smaller bus, for ease of comparison.
        let mut resized_input = AudioBus::create(CHANNELS, PARTIAL_SIZE);
        inputs[i].copy_partial_frames_to(0, PARTIAL_SIZE, 0, &mut resized_input);
        assert!(bus_equals_outputs(&resized_input, output), "iteration {i}");
    }
}

#[test]
fn with_limiting_then_no_limiting_returns_to_passthrough() {
    // Makes sure the limiter eventually returns to bit-wise identical
    // passthrough of audio data, after limiting outputs.
    let max_iterations = TimeDelta::from_millis(600).in_micros()
        / AudioTimestampHelper::frames_to_time(i64::from(BUFFER_SIZE), f64::from(SAMPLE_RATE))
            .in_micros();

    let sink = sink();
    let mut inputs: Vec<AudioBus<'static>> = Vec::new();

    let mut test = LimiterTest::new();
    for i in 0..max_iterations {
        let mut bus = AudioBus::create(CHANNELS, BUFFER_SIZE);

        // Create an input bus which needs to be limited as the first bus, and
        // quiet audio thereafter.
        if i == 0 {
            LimiterTest::fill_with_sine(&mut test.audio_source, &mut bus, 1000.0);
        } else {
            LimiterTest::fill_with_sine(&mut test.audio_source, &mut bus, 1.0);
        }

        inputs.push(bus);

        test.limiter.limit_peaks(
            inputs.last().expect("input was just pushed"),
            new_outputs(CHANNELS as usize, BUFFER_SIZE as usize),
            store_in(&sink),
        );
    }

    // Each output is checked against its input, in the order of the outputs.
    let mut returned_to_passthrough = false;
    let outputs = sink.borrow();
    for (iteration, output) in outputs.iter().enumerate() {
        if iteration == 0 {
            assert!(!bus_equals_outputs(&inputs[iteration], output));
        } else {
            let was_passthrough = bus_equals_outputs(&inputs[iteration], output);

            if returned_to_passthrough {
                // Once a previous iteration was passthrough, all other
                // iterations should be passthrough.
                assert!(was_passthrough, "iteration {iteration}");
            }

            returned_to_passthrough = was_passthrough;
        }
    }

    assert!(returned_to_passthrough);
}

#[test]
fn outputs_filled_sequentially() {
    // Makes sure the output callback is called immediately after an output is
    // filled, before we start filling the next output.
    let mut test = LimiterTest::new();
    LimiterTest::fill_with_sine(&mut test.audio_source, &mut test.source_bus, 1.0);

    // A second destination, with a special value at the first sample. It is
    // moved into the limiter only after the first call, so its value can be
    // checked once it comes back.
    const GUARD_SAMPLE_VALUE: f32 = 12345.0;
    let mut other_destination = new_outputs(CHANNELS as usize, BUFFER_SIZE as usize);
    other_destination[0][..4].copy_from_slice(&GUARD_SAMPLE_VALUE.to_ne_bytes());

    let first_sink = sink();
    test.limiter.limit_peaks(
        &test.source_bus,
        new_outputs(CHANNELS as usize, BUFFER_SIZE as usize),
        store_in(&first_sink),
    );

    // The limiter has a delay. The output should not be filled at this point.
    assert!(first_sink.borrow().is_empty());

    let second_sink = sink();
    test.limiter.limit_peaks(
        &test.source_bus,
        std::mem::take(&mut other_destination),
        store_in(&second_sink),
    );

    // The first output is filled during the second call, so its callback has
    // run by the time the call returns.
    assert_eq!(first_sink.borrow().len(), 1);
    assert!(second_sink.borrow().is_empty());

    // The second output is only partly written, so its first sample changed.
    test.limiter.flush();
    let second = second_sink.borrow();
    assert_eq!(second.len(), 1);
    assert_ne!(output_samples(&second[0])[0][0], GUARD_SAMPLE_VALUE);
}

#[test]
fn variable_sizes() {
    // Makes sure the limiter handles buffers of various sizes, including
    // buffers that are smaller than its attack time. Also makes sure that one
    // input pushed in can trigger multiple outputs to be filled at once.
    let tiny_buffer_size =
        AudioTimestampHelper::time_to_frames(TimeDelta::from_millis(1), f64::from(SAMPLE_RATE))
            as i32;

    let sink = sink();
    let mut inputs: Vec<AudioBus<'static>> = Vec::new();

    let mut test = LimiterTest::new();
    // Push in 4ms' worth of data, when the limiter's internal delay is 5ms.
    for frames in [tiny_buffer_size, 2 * tiny_buffer_size, tiny_buffer_size] {
        let mut input = AudioBus::create(CHANNELS, frames);
        LimiterTest::fill_with_sine(&mut test.audio_source, &mut input, 1.0);
        test.limiter.limit_peaks(
            &input,
            new_outputs(CHANNELS as usize, frames as usize),
            store_in(&sink),
        );
        inputs.push(input);
    }

    // We shouldn't have pushed enough data into the limiter for the first
    // inputs to be written out.
    assert_eq!(sink.borrow().len(), 0);

    test.limiter.flush();

    assert_eq!(inputs.len(), sink.borrow().len());

    let outputs = sink.borrow();
    for (i, input) in inputs.iter().enumerate() {
        assert!(bus_equals_outputs(input, &outputs[i]), "input {i}");
    }
}

#[test]
fn edge_case_numbers() {
    // Makes sure inputs and outputs are bit-wise identical when the limiter
    // isn't adjusting gain, except for the special numbers, which are zeros.
    let special_numbers = [
        f32::NAN,
        // The signaling NaN of C++ `std::numeric_limits<float>`.
        f32::from_bits(0x7fa0_0000),
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];

    const NUMBER_FRAMES: usize = 5;

    for special_number in special_numbers {
        let mut test = LimiterTest::new();
        LimiterTest::fill_with_sine(&mut test.audio_source, &mut test.source_bus, 1.0);
        // Set an edge-case number in the first few frames.
        set_first_n_frames(&mut test.source_bus, NUMBER_FRAMES, special_number);

        let sink = sink();
        test.limiter.limit_peaks(
            &test.source_bus,
            new_outputs(CHANNELS as usize, test.destination_frames),
            store_in(&sink),
        );
        test.limiter.flush();

        // The edge-case numbers are treated as zeros. Update the input for
        // ease of comparison.
        set_first_n_frames(&mut test.source_bus, NUMBER_FRAMES, 0.0);

        let outputs = sink.borrow();
        assert_eq!(outputs.len(), 1);
        assert!(bus_equals_outputs(&test.source_bus, &outputs[0]));
    }
}
