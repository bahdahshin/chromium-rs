// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `buffered_voice_isolation.rs`, ported from
//! `media/webrtc/voice_isolation/buffered_voice_isolation_unittest.cc`.
//!
//! The C++ mock is a gmock `NiceMock`. Here `MockInternal` has the results that
//! its `ProcessAudio` calls return, in order, and counts its calls. A call that
//! the C++ test does not expect is a failure here too, as in the mock.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use media_base_s14::voice_isolation_component::VoiceIsolationComponent;
use media_capabilities_s2::passthrough_voice_isolation::PassthroughVoiceIsolation;

use super::BufferedVoiceIsolation;

// Realistic configuration: a 20 ms internal frame at 48 kHz, driven by 10 ms
// external frames.
const INTERNAL_FRAME_SIZE: usize = 960;
const INTERNAL_FRAMES_PER_SECOND: usize = 50;
const EXTERNAL_FRAME_SIZE: usize = INTERNAL_FRAME_SIZE / 2;
const EXTERNAL_FRAMES_PER_SECOND: usize = INTERNAL_FRAMES_PER_SECOND * 2;
const NUM_STREAMED_FRAMES: usize = 10;

// Values used to tell apart the two external frames and the internal output.
const FIRST_INPUT_VALUE: f32 = 1.0;
const SECOND_INPUT_VALUE: f32 = 2.0;
const THIRD_INPUT_VALUE: f32 = 3.0;
const FIRST_HALF_OUTPUT_VALUE: f32 = 10.0;
const SECOND_HALF_OUTPUT_VALUE: f32 = 20.0;

/// What a `MockInternal` does on each `process_audio` call.
type OnProcess = Box<dyn FnMut(&[f32], &mut [f32])>;

/// The observable state of a `MockInternal` after the wrapper took it.
struct MockHandles {
    process_calls: Rc<Cell<usize>>,
    clear_calls: Rc<Cell<usize>>,
    // The results of the next `ProcessAudio` calls. A call after these gives
    // `None`, as gmock's default does.
    returns: Rc<RefCell<VecDeque<Option<f64>>>>,
}

/// An internal component with the configured sizes and rate.
struct MockInternal {
    frame_size: usize,
    frames_per_second: usize,
    delay: TimeDelta,
    handles: MockHandles,
    on_process: Option<OnProcess>,
}

impl MockInternal {
    fn new(frame_size: usize, frames_per_second: usize) -> (Self, MockHandles) {
        let handles = MockHandles {
            process_calls: Rc::new(Cell::new(0)),
            clear_calls: Rc::new(Cell::new(0)),
            returns: Rc::new(RefCell::new(VecDeque::new())),
        };
        let mock = Self {
            frame_size,
            frames_per_second,
            delay: TimeDelta::ZERO,
            handles: MockHandles {
                process_calls: Rc::clone(&handles.process_calls),
                clear_calls: Rc::clone(&handles.clear_calls),
                returns: Rc::clone(&handles.returns),
            },
            on_process: None,
        };
        (mock, handles)
    }

    /// The mock with the realistic configuration.
    fn realistic() -> (Self, MockHandles) {
        Self::new(INTERNAL_FRAME_SIZE, INTERNAL_FRAMES_PER_SECOND)
    }
}

impl VoiceIsolationComponent for MockInternal {
    fn process_audio(&mut self, input: &[f32], output: &mut [f32]) -> Option<f64> {
        self.handles
            .process_calls
            .set(self.handles.process_calls.get() + 1);
        if let Some(on_process) = self.on_process.as_mut() {
            on_process(input, output);
        }
        self.handles
            .returns
            .borrow_mut()
            .pop_front()
            .unwrap_or(None)
    }

    fn frame_size(&self) -> usize {
        self.frame_size
    }

    fn frames_per_second(&self) -> usize {
        self.frames_per_second
    }

    fn clear_buffers(&mut self) {
        self.handles
            .clear_calls
            .set(self.handles.clear_calls.get() + 1);
    }

    fn algorithmic_delay(&self) -> TimeDelta {
        self.delay
    }
}

fn create_with_passthrough() -> BufferedVoiceIsolation {
    BufferedVoiceIsolation::new(Some(Box::new(PassthroughVoiceIsolation::new(
        INTERNAL_FRAME_SIZE,
        INTERNAL_FRAMES_PER_SECOND,
    ))))
}

/// Checks that the external frame size is half, and the calling frequency
/// double, those of the internal component.
#[test]
fn frame_size_and_frames_per_second() {
    let (mock, _) = MockInternal::realistic();
    let buffered = BufferedVoiceIsolation::new(Some(Box::new(mock)));
    assert_eq!(buffered.frame_size(), EXTERNAL_FRAME_SIZE);
    assert_eq!(buffered.frames_per_second(), EXTERNAL_FRAMES_PER_SECOND);
}

/// Checks that the buffering adds one external frame, 10 ms at 48 kHz, on top of
/// the delay of the internal component.
#[test]
fn algorithmic_delay_adds_one_external_frame() {
    let internal_delay = TimeDelta::from_millis(5);
    let external_frame_duration = TimeDelta::from_millis(10);

    let (mut mock, _) = MockInternal::realistic();
    mock.delay = internal_delay;
    let buffered = BufferedVoiceIsolation::new(Some(Box::new(mock)));

    assert_eq!(
        buffered.algorithmic_delay(),
        internal_delay + external_frame_duration
    );
}

/// Checks that two external frames are concatenated into one internal call and
/// that the internal output is returned half by half, one frame behind.
#[test]
fn process_audio_buffering() {
    let (mut mock, handles) = MockInternal::realistic();
    mock.on_process = Some(Box::new(|input: &[f32], output: &mut [f32]| {
        assert_eq!(input.len(), INTERNAL_FRAME_SIZE);
        assert_eq!(output.len(), INTERNAL_FRAME_SIZE);
        assert!(input[..EXTERNAL_FRAME_SIZE]
            .iter()
            .all(|&s| s == FIRST_INPUT_VALUE));
        assert!(input[EXTERNAL_FRAME_SIZE..]
            .iter()
            .all(|&s| s == SECOND_INPUT_VALUE));
        output[..EXTERNAL_FRAME_SIZE].fill(FIRST_HALF_OUTPUT_VALUE);
        output[EXTERNAL_FRAME_SIZE..].fill(SECOND_HALF_OUTPUT_VALUE);
    }));
    let mut buffered = BufferedVoiceIsolation::new(Some(Box::new(mock)));

    // First call: only buffers the input and outputs silence.
    let input1 = vec![FIRST_INPUT_VALUE; EXTERNAL_FRAME_SIZE];
    let mut output1 = vec![FIRST_INPUT_VALUE; EXTERNAL_FRAME_SIZE];
    buffered.process_audio(&input1, &mut output1);
    assert!(output1.iter().all(|&s| s == 0.0));
    assert_eq!(handles.process_calls.get(), 0);

    // Second call: runs the internal component on both frames and outputs the
    // first half of its output.
    let input2 = vec![SECOND_INPUT_VALUE; EXTERNAL_FRAME_SIZE];
    let mut output2 = vec![0.0; EXTERNAL_FRAME_SIZE];
    buffered.process_audio(&input2, &mut output2);
    assert!(output2.iter().all(|&s| s == FIRST_HALF_OUTPUT_VALUE));
    assert_eq!(handles.process_calls.get(), 1);

    // Third call: only buffers and outputs the second half of the previous
    // internal output.
    let input3 = vec![THIRD_INPUT_VALUE; EXTERNAL_FRAME_SIZE];
    let mut output3 = vec![0.0; EXTERNAL_FRAME_SIZE];
    buffered.process_audio(&input3, &mut output3);
    assert!(output3.iter().all(|&s| s == SECOND_HALF_OUTPUT_VALUE));
    assert_eq!(handles.process_calls.get(), 1);
}

/// Checks that the internal component is called once every two external calls.
#[test]
fn correct_total_number_of_calls() {
    let (mock, handles) = MockInternal::realistic();
    let mut buffered = BufferedVoiceIsolation::new(Some(Box::new(mock)));

    let input = vec![FIRST_INPUT_VALUE; EXTERNAL_FRAME_SIZE];
    let mut output = vec![0.0; EXTERNAL_FRAME_SIZE];
    for _ in 0..NUM_STREAMED_FRAMES {
        buffered.process_audio(&input, &mut output);
    }

    assert_eq!(handles.process_calls.get(), NUM_STREAMED_FRAMES / 2);
}

/// Streams constant-valued frames through a passthrough component and checks
/// that each output equals the previous input, i.e. exactly one external frame
/// of latency.
#[test]
fn streaming_adds_one_external_frame_of_latency() {
    let mut buffered = create_with_passthrough();
    let mut input = vec![0.0f32; EXTERNAL_FRAME_SIZE];
    let mut output = vec![0.0f32; EXTERNAL_FRAME_SIZE];

    for frame in 0..NUM_STREAMED_FRAMES {
        input.fill((frame + 1) as f32);
        buffered.process_audio(&input, &mut output);
        assert!(output.iter().all(|&s| s == frame as f32), "frame {frame}");
    }
}

/// Checks that the input and the output may be the same buffer, as used by
/// VoiceIsolation for multi-channel audio after downmixing into the first output
/// channel.
#[test]
fn in_place_processing_adds_one_external_frame_of_latency() {
    let mut buffered = create_with_passthrough();
    let mut buffer = vec![0.0f32; EXTERNAL_FRAME_SIZE];

    for frame in 0..NUM_STREAMED_FRAMES {
        buffer.fill((frame + 1) as f32);
        buffered.process_audio_in_place(&mut buffer);
        assert!(buffer.iter().all(|&s| s == frame as f32), "frame {frame}");
    }
}

/// Checks that `clear_buffers` drops the buffered audio and restarts at the
/// first half, even when called in the middle of an internal frame.
#[test]
fn clear_buffers_resets_phase_and_history() {
    let mut buffered = create_with_passthrough();
    let mut input = vec![FIRST_INPUT_VALUE; EXTERNAL_FRAME_SIZE];
    let mut output = vec![0.0f32; EXTERNAL_FRAME_SIZE];

    // Leave the wrapper mid-frame with non-zero history.
    buffered.process_audio(&input, &mut output);
    buffered.process_audio(&input, &mut output);
    buffered.process_audio(&input, &mut output);

    // After a reset, the first call outputs silence again.
    buffered.clear_buffers();
    input.fill(SECOND_INPUT_VALUE);
    buffered.process_audio(&input, &mut output);
    assert!(output.iter().all(|&s| s == 0.0));

    // The second call completes a fresh internal frame.
    buffered.process_audio(&input, &mut output);
    assert!(output.iter().all(|&s| s == SECOND_INPUT_VALUE));
}

/// Checks that `clear_buffers` is forwarded to the internal component.
#[test]
fn clear_buffers_propagates_to_internal_component() {
    let (mock, handles) = MockInternal::realistic();
    let mut buffered = BufferedVoiceIsolation::new(Some(Box::new(mock)));

    buffered.clear_buffers();

    assert_eq!(handles.clear_calls.get(), 1);
}

#[test]
fn holds_noise_power_across_frames_and_resets_on_clear() {
    const FIRST_NOISE_POWER: f64 = 0.125;
    const SECOND_NOISE_POWER: f64 = 0.375;

    let (mock, handles) = MockInternal::realistic();
    handles
        .returns
        .borrow_mut()
        .extend([Some(FIRST_NOISE_POWER), Some(SECOND_NOISE_POWER)]);
    let mut buffered = BufferedVoiceIsolation::new(Some(Box::new(mock)));

    let input = vec![FIRST_INPUT_VALUE; EXTERNAL_FRAME_SIZE];
    let mut output = vec![0.0; EXTERNAL_FRAME_SIZE];

    // The first call only buffers the first half and does not run the inner
    // stage.
    assert_eq!(buffered.process_audio(&input, &mut output), None);
    assert_eq!(handles.process_calls.get(), 0);

    // The second call runs the inner stage and returns its noise power estimate.
    assert_eq!(
        buffered.process_audio(&input, &mut output),
        Some(FIRST_NOISE_POWER)
    );
    assert_eq!(handles.process_calls.get(), 1);

    // The next first-half call holds the previous estimate without running the
    // inner stage.
    assert_eq!(
        buffered.process_audio(&input, &mut output),
        Some(FIRST_NOISE_POWER)
    );
    assert_eq!(handles.process_calls.get(), 1);

    // The next second-half call updates the estimate.
    assert_eq!(
        buffered.process_audio(&input, &mut output),
        Some(SECOND_NOISE_POWER)
    );
    assert_eq!(handles.process_calls.get(), 2);

    // `clear_buffers` resets the held estimate back to `None`.
    buffered.clear_buffers();
    assert_eq!(handles.clear_calls.get(), 1);
    assert_eq!(buffered.process_audio(&input, &mut output), None);
    assert_eq!(handles.process_calls.get(), 2);
}

#[test]
fn holds_none_when_inner_returns_none() {
    let (mock, handles) = MockInternal::realistic();
    handles.returns.borrow_mut().push_back(None);
    let mut buffered = BufferedVoiceIsolation::new(Some(Box::new(mock)));

    let input = vec![FIRST_INPUT_VALUE; EXTERNAL_FRAME_SIZE];
    let mut output = vec![0.0; EXTERNAL_FRAME_SIZE];

    // The first call only buffers the first half and does not run the inner
    // stage.
    assert_eq!(buffered.process_audio(&input, &mut output), None);
    assert_eq!(handles.process_calls.get(), 0);

    // The second call runs the inner stage, which returns None while priming.
    assert_eq!(buffered.process_audio(&input, &mut output), None);
    assert_eq!(handles.process_calls.get(), 1);

    // The third call (the next first half) holds None without running the inner
    // stage.
    assert_eq!(buffered.process_audio(&input, &mut output), None);
    assert_eq!(handles.process_calls.get(), 1);
}

#[test]
#[should_panic]
fn odd_internal_frame_size_crashes() {
    let (mock, _) = MockInternal::new(INTERNAL_FRAME_SIZE + 1, INTERNAL_FRAMES_PER_SECOND);
    let _ = BufferedVoiceIsolation::new(Some(Box::new(mock)));
}

/// A zero frame size is even, so it must be rejected by its own check.
#[test]
#[should_panic]
fn zero_internal_frame_size_crashes() {
    let (mock, _) = MockInternal::new(0, INTERNAL_FRAMES_PER_SECOND);
    let _ = BufferedVoiceIsolation::new(Some(Box::new(mock)));
}

/// A zero rate would otherwise only fail later, inside `algorithmic_delay`.
#[test]
#[should_panic]
fn zero_internal_frames_per_second_crashes() {
    let (mock, _) = MockInternal::new(INTERNAL_FRAME_SIZE, 0);
    let _ = BufferedVoiceIsolation::new(Some(Box::new(mock)));
}

#[test]
#[should_panic]
fn null_internal_component_crashes() {
    let _ = BufferedVoiceIsolation::new(None);
}

#[test]
#[should_panic]
fn wrong_input_size_crashes() {
    let mut buffered = create_with_passthrough();
    let input = vec![0.0f32; EXTERNAL_FRAME_SIZE + 1];
    let mut output = vec![0.0f32; EXTERNAL_FRAME_SIZE];
    buffered.process_audio(&input, &mut output);
}

#[test]
#[should_panic]
fn wrong_output_size_crashes() {
    let mut buffered = create_with_passthrough();
    let input = vec![0.0f32; EXTERNAL_FRAME_SIZE];
    let mut output = vec![0.0f32; EXTERNAL_FRAME_SIZE + 1];
    buffered.process_audio(&input, &mut output);
}
