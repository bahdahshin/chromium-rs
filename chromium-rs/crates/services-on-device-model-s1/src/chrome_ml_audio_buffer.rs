// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/ml/chrome_ml_audio_buffer.h` and `.cc`.

/// `ml::AudioBuffer`: interleaved float samples with their format.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioBuffer {
    pub sample_rate_hz: i32,
    pub num_channels: i32,
    pub num_frames: i32,
    pub data: Vec<f32>,
}
