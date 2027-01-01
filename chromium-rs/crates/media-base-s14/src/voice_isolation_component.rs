// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/webrtc/voice_isolation/voice_isolation_component.h`.
//!
//! The interface of a component that removes background noise from audio.
//! Implementations are elsewhere.

use chromium_base::time::TimeDelta;

/// Results of creating the voice isolation component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceIsolationCreationResult {
    /// The component was created.
    Success = 0,
    /// The interpreter could not be created.
    InterpreterCreationFailed = 1,
    /// The delegate could not be created.
    DelegateCreationFailed = 2,
    /// The tensors could not be allocated.
    TensorAllocationFailed = 3,
    /// The model is not compatible.
    IncompatibleModel = 4,
    /// The warm-up failed.
    WarmupFailed = 5,
}

/// The largest value of `VoiceIsolationCreationResult`.
pub const VOICE_ISOLATION_CREATION_RESULT_MAX: VoiceIsolationCreationResult =
    VoiceIsolationCreationResult::WarmupFailed;

/// Removes background noise from audio, frame by frame.
pub trait VoiceIsolationComponent {
    /// Processes `input` into `output`. Returns the effort of the processing, if
    /// it gives one.
    fn process_audio(&mut self, input: &[f32], output: &mut [f32]) -> Option<f64>;

    /// Returns the number of samples in one frame.
    fn frame_size(&self) -> usize;

    /// Returns the number of frames per second.
    fn frames_per_second(&self) -> usize;

    /// Drops the buffered audio.
    fn clear_buffers(&mut self);

    /// Returns the delay that the processing adds.
    fn algorithmic_delay(&self) -> TimeDelta;
}
